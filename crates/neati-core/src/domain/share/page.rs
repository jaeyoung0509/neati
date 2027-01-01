//! The page a link opens.
//!
//! It names exactly the shared files to someone who already has the link. The
//! page exists because chat apps fetch a pasted link to preview it: a preview
//! gets this page and never uses up a download. It has no script, loads
//! nothing and asks for nothing.

use super::http::file_path;
use super::names::display_name;
use super::token::ShareToken;
use crate::byte_format::format_bytes;

/// One file as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFile {
    pub name: String,
    pub size: u64,
    /// No download of it may start any more.
    pub used_up: bool,
}

/// What the page's own security policy allows: its inline styles only.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Time left in the words a recipient needs, rounded down.
pub(super) fn time_left(seconds: u64) -> String {
    let plural =
        |count: u64, unit: &str| format!("{count} {unit}{}", if count == 1 { "" } else { "s" });
    match seconds {
        0..=59 => "less than a minute".to_string(),
        60..=3599 => plural(seconds / 60, "minute"),
        _ => {
            let minutes = (seconds % 3600) / 60;
            let hours = plural(seconds / 3600, "hour");
            if minutes == 0 {
                hours
            } else {
                format!("{hours} {}", plural(minutes, "minute"))
            }
        }
    }
}

/// The whole page.
pub fn render(token: &ShareToken, files: &[PageFile], seconds_left: u64) -> String {
    let mut rows = String::new();
    for (index, file) in files.iter().enumerate() {
        let name = escape(&display_name(&file.name));
        let action = if file.used_up {
            "<span class=\"off\">Download limit reached</span>".to_string()
        } else {
            format!(
                "<a href=\"{}\" rel=\"noreferrer\" aria-label=\"Download {name}\">Download</a>",
                file_path(token, index)
            )
        };
        rows.push_str(&format!(
            "<li><div><bdi>{name}</bdi><small>{}</small></div>{action}</li>",
            format_bytes(file.size)
        ));
    }
    let count = files.len();
    format!(
        concat!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
            "<meta name=\"robots\" content=\"noindex, nofollow\">",
            "<title>Shared files</title><style>",
            ":root{{color-scheme:light dark}}",
            "body{{font:15px/1.5 system-ui,sans-serif;margin:0;padding:10vh 20px 40px;background:Canvas;color:CanvasText}}",
            "main{{max-width:520px;margin:auto}}h1{{font-size:20px;margin:0 0 4px}}p{{margin:0 0 20px;opacity:.75}}",
            "ul{{list-style:none;margin:0 0 20px;padding:0}}",
            "li{{display:flex;gap:16px;align-items:center;justify-content:space-between;padding:14px 0;border-top:1px solid color-mix(in srgb,CanvasText 15%,transparent)}}",
            "div{{min-width:0;overflow-wrap:anywhere}}small{{display:block;opacity:.7}}",
            "a{{flex:none;padding:8px 14px;border-radius:9px;background:CanvasText;color:Canvas;text-decoration:none;font-weight:500}}",
            "a:focus-visible{{outline:2px solid CanvasText;outline-offset:2px}}.off{{flex:none;opacity:.7}}",
            "</style></head><body><main><h1>{count} shared {noun}</h1>",
            "<p>This link stops working in {left}.</p><ul>{rows}</ul>",
            "<p>Sent directly from someone's computer with neati. Open files only if you know who sent the link.</p>",
            "</main></body></html>"
        ),
        count = count,
        noun = if count == 1 { "file" } else { "files" },
        left = time_left(seconds_left),
        rows = rows,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_names_only_the_shared_files_and_escapes_them() {
        let token = ShareToken::generate();
        let page = render(
            &token,
            &[
                PageFile {
                    name: "<script>alert(1)</script>\".txt".into(),
                    size: 2048,
                    used_up: false,
                },
                PageFile {
                    name: "done.zip".into(),
                    size: 1,
                    used_up: true,
                },
            ],
            3_720,
        );
        assert!(!page.contains("<script"));
        assert!(page.contains("&lt;script&gt;alert(1)&lt;_script&gt;&quot;.txt"));
        assert!(page.contains("2 shared files"));
        assert!(page.contains("1 hour 2 minutes"));
        assert!(page.contains(&file_path(&token, 0)));
        assert!(!page.contains(&file_path(&token, 1)));
        assert!(page.contains("Download limit reached"));
        // It must not fetch anything from anywhere.
        for loader in ["src=", "http://", "https://", "url(", "<form", "<link"] {
            assert!(!page.contains(loader), "{loader}");
        }
    }

    #[test]
    fn the_time_left_is_never_overstated() {
        assert_eq!(time_left(0), "less than a minute");
        assert_eq!(time_left(119), "1 minute");
        assert_eq!(time_left(3_600), "1 hour");
        assert_eq!(time_left(86_399), "23 hours 59 minutes");
    }
}
