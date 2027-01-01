//! The page an inbox link opens (#636).
//!
//! It has one button to choose files and sends each of them to its own address,
//! one after another. It names nothing of this Mac: not the folder, not what
//! others sent. Its script is the one written here, allowed by a nonce; the page
//! loads nothing and can reach no other address.

use super::http::FILE_NAME_HEADER;
use super::page::time_left;
use crate::byte_format::format_bytes;

/// The page's own security policy for one answer.
pub fn content_security_policy(nonce: &str) -> String {
    format!(
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
}

/// The whole page. `bytes_left` is what the link still takes.
pub fn render(nonce: &str, seconds_left: u64, bytes_left: u64) -> String {
    format!(
        concat!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
            "<meta name=\"robots\" content=\"noindex, nofollow\">",
            "<title>Send files</title><style>{style}</style></head><body><main>",
            "<h1>Send files</h1>",
            "<p>This link stops working in {left}. It takes up to {size} more.</p>",
            "<noscript><p>Turn on JavaScript for this page to send files.</p></noscript>",
            "<label class=\"pick\"><input id=\"pick\" type=\"file\" multiple>Choose files</label>",
            "<ul id=\"list\" aria-live=\"polite\"></ul>",
            "<p>Files go straight to the other computer over this network, without encryption. Keep this page open and the screen on until they are sent.</p>",
            "</main><script nonce=\"{nonce}\">{script}</script></body></html>"
        ),
        style = STYLE,
        left = time_left(seconds_left),
        size = format_bytes(bytes_left),
        nonce = nonce,
        script = SCRIPT
            .replace("LIMIT", &bytes_left.to_string())
            .replace("FILE_NAME_HEADER", FILE_NAME_HEADER),
    )
}

const STYLE: &str = concat!(
    ":root{color-scheme:light dark}",
    "body{font:16px/1.5 system-ui,sans-serif;margin:0;padding:10vh 20px 40px;background:Canvas;color:CanvasText}",
    "main{max-width:520px;margin:auto}h1{font-size:21px;margin:0 0 4px}p{margin:0 0 20px;opacity:.75}",
    ".pick{display:block;position:relative;padding:15px;border-radius:12px;background:CanvasText;color:Canvas;text-align:center;font-weight:500;cursor:pointer}",
    ".pick input{position:absolute;inset:0;opacity:0;width:100%;cursor:pointer}",
    ".pick:focus-within{outline:2px solid CanvasText;outline-offset:2px}",
    "ul{list-style:none;margin:20px 0;padding:0}",
    "li{padding:12px 0;border-top:1px solid color-mix(in srgb,CanvasText 15%,transparent)}",
    "li div{display:flex;gap:16px;justify-content:space-between;align-items:baseline}",
    "li span{min-width:0;overflow-wrap:anywhere}li small{flex:none;opacity:.7}",
    "li.bad small{flex:1;text-align:right;opacity:1}",
    "progress{display:block;width:100%;height:4px;margin-top:8px;accent-color:CanvasText}",
    "button{font:inherit;padding:4px 12px;margin-top:6px;border-radius:8px;border:1px solid color-mix(in srgb,CanvasText 30%,transparent);background:none;color:inherit}",
);

/// Sends one file at a time, as the body of its own request. Names are set as
/// text, never as markup.
const SCRIPT: &str = r#"
(() => {
  const pick = document.getElementById('pick'), list = document.getElementById('list');
  const waiting = []; let busy = false, left = LIMIT;
  const row = (file) => {
    const item = document.createElement('li'), line = document.createElement('div');
    const name = document.createElement('span'), state = document.createElement('small');
    const bar = document.createElement('progress');
    name.textContent = file.name; name.dir = 'auto'; state.textContent = 'Waiting'; bar.max = 1; bar.value = 0;
    line.append(name, state); item.append(line, bar); list.append(item);
    return { file, item, state, bar };
  };
  const fail = (job, text, again) => {
    job.item.className = 'bad'; job.state.textContent = text; job.bar.remove();
    if (!again) return;
    const button = document.createElement('button');
    button.textContent = 'Try again';
    button.onclick = () => { job.item.remove(); waiting.push(row(job.file)); next(); };
    job.item.append(button);
  };
  const next = () => {
    if (busy || !waiting.length) return;
    const job = waiting.shift();
    if (job.file.size > left) { fail(job, 'Too large for this link'); return next(); }
    busy = true;
    const done = () => { busy = false; next(); };
    const request = new XMLHttpRequest();
    request.open('PUT', location.pathname);
    request.setRequestHeader('FILE_NAME_HEADER', encodeURIComponent(job.file.name));
    request.setRequestHeader('Content-Type', 'application/octet-stream');
    request.upload.onprogress = (event) => {
      const part = event.total ? event.loaded / event.total : 1;
      job.bar.value = part; job.state.textContent = part < 1 ? Math.floor(part * 100) + '%' : 'Finishing';
    };
    request.onload = () => {
      if (request.status === 201) { left -= job.file.size; job.bar.remove(); job.state.textContent = 'Sent'; }
      else fail(job, request.responseText || 'Not sent', request.status >= 500);
      done();
    };
    request.onerror = () => { fail(job, 'Connection lost', true); done(); };
    request.send(job.file);
  };
  pick.onchange = () => { for (const file of pick.files) waiting.push(row(file)); pick.value = ''; next(); };
  addEventListener('beforeunload', (event) => { if (busy) event.preventDefault(); });
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_runs_only_its_own_script_and_loads_nothing() {
        let page = render("abc123", 3_600, 10 * 1024 * 1024 * 1024);
        assert!(page.contains("1 hour"));
        assert_eq!(page.matches("<script").count(), 1);
        assert!(page.contains("<script nonce=\"abc123\">"));
        for loader in [
            "src=",
            "http://",
            "https://",
            "url(",
            "<form",
            "<link",
            "innerHTML",
        ] {
            assert!(!page.contains(loader), "{loader}");
        }
        assert!(page.contains("let busy = false, left = 10737418240;"));
        assert!(page.contains("setRequestHeader('X-File-Name'"));
        let policy = content_security_policy("abc123");
        assert!(policy.contains("script-src 'nonce-abc123'"));
        assert!(policy.contains("default-src 'none'") && !policy.contains("unsafe-eval"));
    }
}
