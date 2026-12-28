//! Reading a request: what it asks for, and which bytes.
//!
//! The listener understands exactly two kinds of address, the page and a
//! numbered file, and two methods, `GET` and `HEAD`. Everything else gets the
//! same answer as an unknown link.

use super::token::ShareToken;

/// Bytes of request line and headers accepted.
pub const MAX_HEAD_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    /// Anything that could carry an upload; refused without reading a body.
    Other,
}

/// The parts of a request the listener acts on.
#[derive(Clone, PartialEq, Eq)]
pub struct RequestHead {
    pub method: Method,
    target: String,
    pub range: Option<String>,
    pub if_range: Option<String>,
}

impl std::fmt::Debug for RequestHead {
    /// The target holds the token, so it is not printed.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RequestHead")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

/// A request that is not well-formed HTTP/1.x.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

impl RequestHead {
    /// Parses everything up to and including the blank line.
    pub fn parse(bytes: &[u8]) -> Result<Self, Malformed> {
        let text = std::str::from_utf8(bytes).map_err(|_| Malformed)?;
        let mut lines = text.split("\r\n");
        let mut request = lines.next().ok_or(Malformed)?.split(' ');
        let (Some(method), Some(target), Some(version), None) = (
            request.next(),
            request.next(),
            request.next(),
            request.next(),
        ) else {
            return Err(Malformed);
        };
        if !matches!(version, "HTTP/1.1" | "HTTP/1.0") || !target.starts_with('/') {
            return Err(Malformed);
        }
        let mut head = Self {
            method: match method {
                "GET" => Method::Get,
                "HEAD" => Method::Head,
                _ => Method::Other,
            },
            target: target.to_string(),
            range: None,
            if_range: None,
        };
        for line in lines.take_while(|line| !line.is_empty()) {
            let (name, value) = line.split_once(':').ok_or(Malformed)?;
            let slot = if name.eq_ignore_ascii_case("range") {
                &mut head.range
            } else if name.eq_ignore_ascii_case("if-range") {
                &mut head.if_range
            } else {
                continue;
            };
            if slot.replace(value.trim().to_string()).is_some() {
                return Err(Malformed);
            }
        }
        Ok(head)
    }

    /// What this request names, for a share of `files` files.
    pub fn route(&self, token: &ShareToken, files: usize) -> Route {
        let path = self.target.split(['?', '#']).next().unwrap_or("");
        let Some(rest) = path.strip_prefix("/s/") else {
            return Route::Unknown;
        };
        let (candidate, item) = match rest.split_once('/') {
            Some((candidate, item)) => (candidate, item),
            None => (rest, ""),
        };
        if !token.matches(candidate) {
            return Route::Unknown;
        }
        if item.is_empty() {
            return Route::Page;
        }
        match file_index(item, files) {
            Some(index) => Route::File(index),
            None => Route::Unknown,
        }
    }
}

/// `1` to `files`, written exactly that way. Not a name and not a path.
fn file_index(item: &str, files: usize) -> Option<usize> {
    let plain = item.len() <= 3
        && !item.starts_with('0')
        && !item.is_empty()
        && item.bytes().all(|byte| byte.is_ascii_digit());
    let number: usize = plain.then(|| item.parse().ok()).flatten()?;
    (number <= files).then(|| number - 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// The page that names the shared files.
    Page,
    /// One shared file, by position.
    File(usize),
    /// A wrong token, an unknown position or any other address. These are not
    /// told apart, so a probe learns nothing.
    Unknown,
}

/// The path of the page in a link.
pub fn page_path(token: &ShareToken) -> String {
    format!("/s/{}/", token.expose())
}

/// The path of the file at `index` in a link.
pub fn file_path(token: &ShareToken, index: usize) -> String {
    format!("/s/{}/{}", token.expose(), index + 1)
}

/// The bytes a request may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    Full,
    /// `length` bytes from `start`; never empty.
    Partial {
        start: u64,
        length: u64,
    },
    /// Outside the file.
    Unsatisfiable,
}

/// Resolves `Range` and `If-Range` against a file of `size` bytes whose
/// current validator is `etag`.
///
/// Several ranges at once, other units and malformed values are ignored, which
/// RFC 9110 allows and which costs a download instead of a guess.
pub fn requested_range(head: &RequestHead, etag: &str, size: u64) -> ByteRange {
    if head.if_range.as_deref().is_some_and(|value| value != etag) {
        return ByteRange::Full;
    }
    let Some((first, last)) = head
        .range
        .as_deref()
        .and_then(|value| value.strip_prefix("bytes="))
        .filter(|value| !value.contains(','))
        .and_then(|value| value.trim().split_once('-'))
    else {
        return ByteRange::Full;
    };
    let number = |text: &str| -> Option<u64> {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    let (start, end) = match (first, last) {
        ("", last) => match number(last) {
            Some(0) => return ByteRange::Unsatisfiable,
            Some(suffix) => (size.saturating_sub(suffix), size),
            None => return ByteRange::Full,
        },
        (first, "") => match number(first) {
            Some(start) => (start, size),
            None => return ByteRange::Full,
        },
        (first, last) => match (number(first), number(last)) {
            (Some(start), Some(last)) if start <= last => (start, last.saturating_add(1).min(size)),
            _ => return ByteRange::Full,
        },
    };
    if start >= size {
        return ByteRange::Unsatisfiable;
    }
    ByteRange::Partial {
        start,
        length: end - start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(target: &str) -> RequestHead {
        RequestHead::parse(format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap()
    }

    fn ranged(range: &str, if_range: Option<&str>) -> RequestHead {
        let extra = if_range
            .map(|value| format!("If-Range: {value}\r\n"))
            .unwrap_or_default();
        RequestHead::parse(format!("GET / HTTP/1.1\r\nRANGE: {range}\r\n{extra}\r\n").as_bytes())
            .unwrap()
    }

    #[test]
    fn a_request_names_a_file_only_by_position() {
        let token = ShareToken::generate();
        let base = page_path(&token);
        assert_eq!(get(&base).route(&token, 3), Route::Page);
        assert_eq!(
            get(base.trim_end_matches('/')).route(&token, 3),
            Route::Page
        );
        assert_eq!(
            get(&format!("{base}?ref=chat")).route(&token, 3),
            Route::Page
        );
        assert_eq!(get(&file_path(&token, 0)).route(&token, 3), Route::File(0));
        assert_eq!(get(&file_path(&token, 2)).route(&token, 3), Route::File(2));
        for item in [
            "0",
            "4",
            "01",
            "+1",
            "-1",
            "1/",
            "1/..",
            "..",
            "../1",
            "%31",
            "%2e%2e",
            "notes.txt",
            "/etc/passwd",
            "1;",
            "99999999999999999999",
        ] {
            assert_eq!(
                get(&format!("{base}{item}")).route(&token, 3),
                Route::Unknown,
                "{item}"
            );
        }
    }

    #[test]
    fn a_wrong_token_and_an_unknown_address_read_the_same() {
        let token = ShareToken::generate();
        let other = ShareToken::generate();
        for target in [
            "/".to_string(),
            "/s".to_string(),
            "/s/".to_string(),
            "/s//1".to_string(),
            "/favicon.ico".to_string(),
            page_path(&other),
            file_path(&other, 0),
            format!("/S/{}/", token.expose()),
        ] {
            assert_eq!(get(&target).route(&token, 1), Route::Unknown, "{target}");
        }
    }

    #[test]
    fn malformed_heads_are_refused() {
        for head in [
            "",
            "GET / HTTP/1.1 extra\r\n\r\n",
            "GET /\r\n\r\n",
            "GET http://x/ HTTP/1.1\r\n\r\n",
            "GET / HTTP/2\r\n\r\n",
            "GET / HTTP/1.1\r\nnocolon\r\n\r\n",
            "GET / HTTP/1.1\r\nRange: bytes=0-1\r\nRange: bytes=2-3\r\n\r\n",
        ] {
            assert_eq!(
                RequestHead::parse(head.as_bytes()),
                Err(Malformed),
                "{head:?}"
            );
        }
        assert_eq!(RequestHead::parse(&[0xff, 0xfe]), Err(Malformed));
        let upload = RequestHead::parse(b"PUT /s/x HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!(upload.method, Method::Other);
    }

    #[test]
    fn debug_output_hides_the_target() {
        let token = ShareToken::generate();
        assert!(!format!("{:?}", get(&page_path(&token))).contains(token.expose()));
    }

    #[test]
    fn ranges_resolve_inside_the_file_or_not_at_all() {
        let partial = |start, length| ByteRange::Partial { start, length };
        for (range, expected) in [
            ("bytes=0-", partial(0, 100)),
            ("bytes=40-", partial(40, 60)),
            ("bytes=0-0", partial(0, 1)),
            ("bytes=90-500", partial(90, 10)),
            ("bytes=-10", partial(90, 10)),
            ("bytes=-500", partial(0, 100)),
            ("bytes=100-", ByteRange::Unsatisfiable),
            ("bytes=-0", ByteRange::Unsatisfiable),
            ("bytes=5-2", ByteRange::Full),
            ("bytes=0-1,5-6", ByteRange::Full),
            ("items=0-1", ByteRange::Full),
            ("bytes=a-b", ByteRange::Full),
            ("bytes=99999999999999999999-", ByteRange::Full),
        ] {
            assert_eq!(
                requested_range(&ranged(range, None), "\"a\"", 100),
                expected,
                "{range}"
            );
        }
        assert_eq!(
            requested_range(&ranged("bytes=0-", None), "\"a\"", 0),
            ByteRange::Unsatisfiable
        );
    }

    #[test]
    fn a_changed_validator_restarts_the_download() {
        assert_eq!(
            requested_range(&ranged("bytes=40-", Some("\"old\"")), "\"new\"", 100),
            ByteRange::Full
        );
        assert_eq!(
            requested_range(&ranged("bytes=40-", Some("\"new\"")), "\"new\"", 100),
            ByteRange::Partial {
                start: 40,
                length: 60
            }
        );
    }
}
