//! File names: as a recipient sees them, and as a hint of what is inside.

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
