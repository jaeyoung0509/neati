//! The system dialog that picks files to share.
//!
//! The window never submits a path. The AppleScript is static, and each path
//! ends with a NUL, the one character a path cannot hold, so a name with a
//! line break cannot read as a second path.

use std::path::PathBuf;

pub trait ShareFilePicker: Send + Sync {
    /// The picked entries; empty when the dialog was closed.
    fn pick(&self) -> Result<Vec<PathBuf>, String>;
}

pub struct NativeShareFilePicker;

#[cfg(target_os = "macos")]
const SCRIPT: &str = r#"
try
    set chosenFiles to choose file with prompt "Choose files to share" with multiple selections allowed
    set answer to ""
    repeat with chosenFile in chosenFiles
        set answer to answer & POSIX path of chosenFile & (character id 0)
    end repeat
    return answer
on error number -128
    return ""
end try
"#;

impl ShareFilePicker for NativeShareFilePicker {
    #[cfg(target_os = "macos")]
    fn pick(&self) -> Result<Vec<PathBuf>, String> {
        let output = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", SCRIPT])
            .output()
            .map_err(|_| "The file dialog could not be opened.".to_string())?;
        if !output.status.success() {
            return Err("The file dialog could not be opened.".to_string());
        }
        Ok(picked_paths(&output.stdout))
    }

    #[cfg(not(target_os = "macos"))]
    fn pick(&self) -> Result<Vec<PathBuf>, String> {
        Err("neati can share files only from macOS so far.".to_string())
    }
}

/// Everything before each NUL; what follows the last one is osascript's own
/// line end.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn picked_paths(answer: &[u8]) -> Vec<PathBuf> {
    let mut parts: Vec<&[u8]> = answer.split(|byte| *byte == 0).collect();
    parts.pop();
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| PathBuf::from(String::from_utf8_lossy(part).into_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_in_a_name_is_not_a_second_path() {
        assert_eq!(
            picked_paths(b"/a/one.txt\0/a/two\n/etc/hosts\0\n"),
            [
                PathBuf::from("/a/one.txt"),
                PathBuf::from("/a/two\n/etc/hosts")
            ]
        );
        assert!(picked_paths(b"\n").is_empty());
        assert!(picked_paths(b"").is_empty());
    }
}
