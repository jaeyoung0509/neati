//! Fetching a public file, with limits. An address may come from an app's own
//! bundle, so it is treated as untrusted: https only, no address that points
//! into this Mac or its network, and a bounded answer.

use flate2::read::GzDecoder;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_ENCODING};
use reqwest::Url;
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

const MAX_REDIRECTS: usize = 5;

pub trait PublicWeb: Send + Sync {
    /// The body, or `None` for any refusal, failure or answer over `limit`.
    fn fetch(&self, url: &str, limit: u64, timeout: Duration) -> Option<Vec<u8>>;
}

#[derive(Default)]
pub struct NativePublicWeb {
    client: OnceLock<Option<reqwest::blocking::Client>>,
}

impl NativePublicWeb {
    fn client(&self) -> Option<&reqwest::blocking::Client> {
        self.client
            .get_or_init(|| {
                let follow = reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() > MAX_REDIRECTS || !is_public(attempt.url()) {
                        attempt.stop()
                    } else {
                        attempt.follow()
                    }
                });
                reqwest::blocking::Client::builder()
                    .user_agent("neati")
                    .connect_timeout(Duration::from_secs(5))
                    .redirect(follow)
                    .referer(false)
                    .build()
                    .ok()
            })
            .as_ref()
    }
}

impl PublicWeb for NativePublicWeb {
    fn fetch(&self, url: &str, limit: u64, timeout: Duration) -> Option<Vec<u8>> {
        let url = Url::parse(url).ok().filter(is_public)?;
        let response = self
            .client()?
            .get(url)
            .header(ACCEPT_ENCODING, "gzip")
            .timeout(timeout)
            .send()
            .ok()
            .filter(|response| response.status().is_success())?;
        let zipped = response
            .headers()
            .get(CONTENT_ENCODING)
            .is_some_and(|encoding| encoding.as_bytes().eq_ignore_ascii_case(b"gzip"));
        if zipped {
            bounded(GzDecoder::new(response), limit)
        } else {
            bounded(response, limit)
        }
    }
}

fn bounded(reader: impl Read, limit: u64) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    reader.take(limit + 1).read_to_end(&mut body).ok()?;
    (body.len() as u64 <= limit).then_some(body)
}

/// A named https host on the standard port. A feed on a bare number or a local
/// name would let a bundle make neati ask something inside the network.
fn is_public(url: &Url) -> bool {
    let named = url.host_str().is_some_and(|host| {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let last = host.rsplit('.').next().unwrap_or("");
        host.contains('.')
            && last
                .chars()
                .any(|character| character.is_ascii_alphabetic())
            && ![
                "local",
                "localhost",
                "internal",
                "lan",
                "home",
                "arpa",
                "test",
            ]
            .contains(&last)
    });
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && named
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_public_https_address_is_asked() {
        let public = |url: &str| Url::parse(url).is_ok_and(|url| is_public(&url));
        assert!(public("https://example.com/appcast.xml"));
        assert!(public("https://updates.example.co.kr/a?b=c"));
        for url in [
            "http://example.com/appcast.xml",
            "https://127.0.0.1/x",
            "https://2130706433/x",
            "https://[::1]/x",
            "https://localhost/x",
            "https://nas.local/x",
            "https://router/x",
            "https://user@example.com/x",
            "https://example.com:8443/x",
            "file:///etc/hosts",
        ] {
            assert!(!public(url), "{url}");
        }
    }

    #[test]
    fn an_answer_over_the_limit_is_dropped_whole() {
        assert_eq!(bounded(&b"four"[..], 4).as_deref(), Some(&b"four"[..]));
        assert_eq!(bounded(&b"fives"[..], 4), None);
    }
}
