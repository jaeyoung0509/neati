//! File names: as a recipient sees them, as a hint of what is inside, and as
//! one a sender chose becomes the name of a file on this Mac.

use crate::domain::cleanup::structured::{classify_structured_state, PathFacts};
use crate::domain::{EntryKind, StructuredStateKind};

/// Shown when nothing of a name is left.
const UNNAMED: &str = "file";

/// Characters that change how surrounding text reads without being visible,
/// so `invoice<U+202E>fdp.exe` cannot pose as `invoiceexe.pdf`.
fn is_direction_control(character: char) -> bool {
    matches!(
        character,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// `name` without control characters, direction overrides or separators.
pub fn display_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|character| !is_direction_control(*character))
        .map(|character| match character {
            '/' | '\\' => '_',
            other if other.is_control() => '_',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.chars().all(|character| character == '.') {
        UNNAMED.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Bytes a received name may have: what one folder entry holds, less room for
/// the number that keeps two of a name apart.
const MAX_RECEIVED_BYTES: usize = 240;

/// The name a received file gets in the chosen folder.
///
/// `encoded` is whatever the sender said, percent-encoded. The answer is always
/// one visible file name: no separator, no leading dot (which would hide it, or
/// make it a setting some program reads), and short enough to create.
pub fn received_name(encoded: &str) -> String {
    let decoded = String::from_utf8_lossy(&percent_decode(encoded)).into_owned();
    let cleaned: String = display_name(&decoded)
        .chars()
        // Finder shows a colon as a slash.
        .map(|character| if character == ':' { '_' } else { character })
        .collect();
    let visible = cleaned.trim_start_matches(['.', ' ']).trim_end();
    if visible.is_empty() {
        return UNNAMED.to_string();
    }
    let (stem, extension) = split_extension(visible);
    let room = MAX_RECEIVED_BYTES - extension.len();
    let mut end = stem.len().min(room);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", &stem[..end])
}

/// `name` as the `number`th of its kind, the way Finder counts: `a 2.txt`.
pub fn numbered_name(name: &str, number: u32) -> String {
    if number < 2 {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name);
    format!("{stem} {number}{extension}")
}

/// Splits before a short last extension; a longer one is part of the name.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 16 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// Undoes percent-encoding. A `%` that encodes nothing stays as it is.
fn percent_decode(text: &str) -> Vec<u8> {
    let digit = |byte: Option<&u8>| byte.and_then(|byte| char::from(*byte).to_digit(16));
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match (
            bytes[index],
            digit(bytes.get(index + 1)),
            digit(bytes.get(index + 2)),
        ) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                index += 3;
            }
            (byte, ..) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    decoded
}

/// Whether a file of this name usually holds a key, a token or a password.
///
/// The names cleanup protects as credentials, plus the shapes that only
/// matter once a file leaves this Mac.
pub fn looks_like_credential(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    classify_structured_state(PathFacts::new(&lower, EntryKind::File))
        == Some(StructuredStateKind::Credential)
        || matches!(
            lower.as_str(),
            "credentials" | ".npmrc" | ".pypirc" | ".git-credentials" | "id_dsa"
        )
        || lower.starts_with(".env.")
        || lower.ends_with(".env")
        || lower.ends_with(".ppk")
        || lower.ends_with("-keypair.json")
}

/// `Content-Disposition` for a download named `name` (RFC 6266, RFC 8187).
///
/// Always an attachment, so no browser renders a shared file on the link's
/// own origin.
pub fn content_disposition(name: &str) -> String {
    let name = display_name(name);
    let fallback: String = name
        .chars()
        .map(|character| match character {
            '"' | '%' => '_',
            other if other.is_ascii_graphic() || other == ' ' => other,
            _ => '_',
        })
        .collect();
    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_mislead_or_leave_its_header() {
        assert_eq!(display_name("report.pdf"), "report.pdf");
        assert_eq!(display_name("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        assert_eq!(display_name("../a\\b\r\nX: y"), ".._a_b__X: y");
        assert_eq!(display_name("  "), "file");
        assert_eq!(display_name(".."), "file");
        let header = content_disposition("a\"b\r\nSet-Cookie: x.txt");
        assert!(!header.contains('\r') && !header.contains('\n'));
        assert!(header.starts_with("attachment; filename=\"a_b__Set-Cookie: x.txt\";"));
    }

    #[test]
    fn a_sent_name_becomes_one_visible_file_name() {
        for (sent, kept) in [
            ("report.pdf", "report.pdf"),
            ("%ED%95%9C%EA%B8%80.txt", "한글.txt"),
            ("..%2F..%2Fetc%2Fpasswd", "_.._etc_passwd"),
            ("../../.zshrc", "_.._.zshrc"),
            (".zshrc", "zshrc"),
            ("%2Essh", "ssh"),
            ("a%00b%0Ac.txt", "a_b_c.txt"),
            ("C%3A%5Cx.txt", "C__x.txt"),
            ("invoice%E2%80%AEfdp.exe", "invoicefdp.exe"),
            ("100%.txt", "100%.txt"),
            ("", "file"),
            ("%2E%2E", "file"),
            ("...", "file"),
            ("%FF.bin", "\u{FFFD}.bin"),
        ] {
            let name = received_name(sent);
            assert_eq!(name, kept, "{sent}");
            assert!(!name.contains(['/', '\0']) && !name.starts_with('.'));
        }
        let long = received_name(&format!("{}.jpeg", "가".repeat(400)));
        assert!(long.len() <= MAX_RECEIVED_BYTES && long.ends_with("가.jpeg"));
    }

    #[test]
    fn two_of_a_name_are_counted_before_the_extension() {
        assert_eq!(numbered_name("a.txt", 1), "a.txt");
        assert_eq!(numbered_name("a.txt", 2), "a 2.txt");
        assert_eq!(numbered_name("README", 3), "README 3");
        assert_eq!(
            numbered_name("v1.release notes and more", 2),
            "v1.release notes and more 2"
        );
    }

    #[test]
    fn names_that_usually_hold_secrets_are_noticed() {
        for name in [
            ".env",
            ".ENV.production",
            "prod.env",
            "id_ed25519",
            "server.pem",
            "Login.kdbx",
            "credentials.json",
            "wallet-keypair.json",
            ".npmrc",
        ] {
            assert!(looks_like_credential(name), "{name}");
        }
        for name in [
            "report.pdf",
            "environment.txt",
            "keynote.key.pdf",
            "notes.md",
        ] {
            assert!(!looks_like_credential(name), "{name}");
        }
    }

    #[test]
    fn korean_names_survive_in_the_encoded_form() {
        assert_eq!(
            content_disposition("한글.txt"),
            "attachment; filename=\"__.txt\"; filename*=UTF-8''%ED%95%9C%EA%B8%80.txt"
        );
    }
}
