//! A first look at a picked file: can it be shared, and should the person
//! think twice.

use std::path::Path;
use std::sync::Arc;

use neati_core::domain::share::names::{display_name, looks_like_credential};
use neati_platform::file_share::PickedFile;
use unicode_normalization::UnicodeNormalization;

use crate::agent_sessions::secrets::SecretScanner;
use crate::models::{ShareFile, ShareFileWarning, ShareRefusedFile};

/// Bytes of each file checked for likely secrets. Keys live in small files;
/// reading a whole video would only delay the person.
pub const CHECKED_BYTES: u64 = 16 * 1024 * 1024;

/// A picked file, held open, with what the person is told about it.
#[derive(Debug, Clone)]
pub struct InspectedFile {
    pub file: Arc<PickedFile>,
    pub summary: ShareFile,
}

/// The name a recipient sees. macOS stores names decomposed, which other
/// systems show as separate letters, so Hangul and accents are composed.
fn shared_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    display_name(&name.nfc().collect::<String>())
}

/// Opens and checks `path`. The path is not used again after this.
pub fn inspect(path: &Path) -> Result<InspectedFile, ShareRefusedFile> {
    let name = shared_name(path);
    let refuse = |reason: &str| ShareRefusedFile {
        name: name.clone(),
        reason: reason.to_string(),
    };
    let file = PickedFile::open(path).map_err(|refusal| refuse(refusal.reason()))?;
    let likely_secrets =
        count_likely_secrets(&file).map_err(|_| refuse("neati could not read this file."))?;
    let credential_name = looks_like_credential(&name);
    let warning = (credential_name || likely_secrets > 0).then_some(ShareFileWarning {
        credential_name,
        likely_secrets,
    });
    Ok(InspectedFile {
        summary: ShareFile {
            name,
            size_bytes: file.size(),
            warning,
            partly_checked: file.size() > CHECKED_BYTES,
        },
        file: Arc::new(file),
    })
}

/// How many likely secrets the checked part holds. Only the count leaves.
fn count_likely_secrets(file: &PickedFile) -> std::io::Result<u32> {
    let mut scanner = SecretScanner::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut offset = 0;
    while offset < CHECKED_BYTES {
        let read = file.read_at(&mut buffer, offset)?;
        if read == 0 {
            break;
        }
        scanner.feed(&buffer[..read]);
        offset += read as u64;
    }
    Ok(scanner
        .finish()
        .findings()
        .iter()
        .fold(0u32, |sum, finding| sum.saturating_add(finding.count)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_sessions::secrets::fake_token;

    #[test]
    fn a_likely_secret_is_counted_and_never_carried() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notes.txt");
        let token = fake_token("ghp_", 36);
        std::fs::write(&path, format!("token: {token}\n")).unwrap();
        let inspected = inspect(&path).unwrap();
        assert_eq!(
            inspected.summary.warning,
            Some(ShareFileWarning {
                credential_name: false,
                likely_secrets: 1
            })
        );
        assert!(!format!("{inspected:?}").contains(&token));
    }

    #[test]
    fn a_credential_name_is_enough_for_a_warning() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("server.pem");
        std::fs::write(&path, "nothing token shaped").unwrap();
        assert!(inspect(&path).unwrap().summary.warning.is_some());
        let plain = folder.path().join("report.txt");
        std::fs::write(&plain, "hello").unwrap();
        assert_eq!(inspect(&plain).unwrap().summary.warning, None);
    }

    #[test]
    fn a_decomposed_korean_name_is_composed_for_the_recipient() {
        let decomposed: String = "보고서.txt".nfd().collect();
        assert_ne!(decomposed, "보고서.txt");
        assert_eq!(shared_name(Path::new(&decomposed)), "보고서.txt");
    }

    #[test]
    fn a_folder_is_refused_by_name_without_its_path() {
        let folder = tempfile::tempdir().unwrap();
        let bundle = folder.path().join("Tool.app");
        std::fs::create_dir(&bundle).unwrap();
        let refused = inspect(&bundle).unwrap_err();
        assert_eq!(refused.name, "Tool.app");
        assert!(refused.reason.contains("Compress"));
        assert!(!refused.reason.contains('/'));
    }
}
