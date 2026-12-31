//! The system's own dialogs for choosing files and folders on macOS.
//!
//! The script is static and the question travels as an argument, so nothing is
//! ever interpolated into it. Each path ends with a NUL, the one character a
//! path cannot hold: a name with a line break cannot read as a second path.
//! Closing a dialog is an empty answer, not an error.

use std::path::PathBuf;

/// What one dialog lets the person choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    File,
    Files,
    /// An application bundle; starts in the applications folder.
    Application,
    Folder,
    /// A folder whose name may start with a dot; starts in the home folder.
    HiddenFolder,
    /// Where to write a new file, with the name it is offered.
    NewFile(&'static str),
}

impl Choice {
    fn expression(self) -> &'static str {
        match self {
            Self::File => "choose file with prompt question",
            Self::Files => "choose file with prompt question with multiple selections allowed",
            Self::Application => {
                "choose file with prompt question of type {\"com.apple.application-bundle\"} \
                 default location (path to applications folder)"
            }
            Self::Folder => "choose folder with prompt question",
            Self::HiddenFolder => {
                "choose folder with prompt question default location (path to home folder) \
                 with invisibles"
            }
            Self::NewFile(_) => {
                "choose file name with prompt question default name (item 2 of arguments)"
            }
        }
    }

    fn script(self) -> String {
        format!(
            r#"on run arguments
    set question to item 1 of arguments
    try
        set chosen to {}
        if class of chosen is not list then set chosen to {{chosen}}
        set answer to ""
        repeat with one in chosen
            set answer to answer & POSIX path of one & (character id 0)
        end repeat
        return answer
    on error number -128
        return ""
    end try
end run"#,
            self.expression()
        )
    }
}

/// Asks `question` and waits for the answer; empty when the dialog was closed.
#[cfg(target_os = "macos")]
pub fn choose(choice: Choice, question: &'static str) -> Result<Vec<PathBuf>, String> {
    let mut command = std::process::Command::new("/usr/bin/osascript");
    command.args(["-e", &choice.script(), question]);
    if let Choice::NewFile(name) = choice {
        command.arg(name);
    }
    match command.output() {
        Ok(output) if output.status.success() => Ok(chosen_paths(&output.stdout)),
        _ => Err("The system dialog could not be opened.".to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn choose(_choice: Choice, _question: &'static str) -> Result<Vec<PathBuf>, String> {
    Err("This dialog is available on macOS only.".to_string())
}

/// The one answer of a dialog that takes one.
pub fn choose_one(choice: Choice, question: &'static str) -> Result<Option<PathBuf>, String> {
    choose(choice, question).map(|paths| paths.into_iter().next())
}

/// Everything before each NUL; what follows the last one is osascript's own
/// line end. The dialog ends a folder with a slash, which no other source of
/// the same path does.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn chosen_paths(answer: &[u8]) -> Vec<PathBuf> {
    let mut parts: Vec<&[u8]> = answer.split(|byte| *byte == 0).collect();
    parts.pop();
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| {
            let text = String::from_utf8_lossy(part);
            let trimmed = text.trim_end_matches('/');
            PathBuf::from(if trimmed.is_empty() { "/" } else { trimmed })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_in_a_name_is_not_a_second_path() {
        assert_eq!(
            chosen_paths(b"/a/one.txt\0/a/two\n/etc/hosts\0\n"),
            [
                PathBuf::from("/a/one.txt"),
                PathBuf::from("/a/two\n/etc/hosts")
            ]
        );
        assert!(chosen_paths(b"\n").is_empty());
        assert!(chosen_paths(b"").is_empty());
    }

    #[test]
    fn a_folder_reads_like_the_same_folder_from_elsewhere() {
        assert_eq!(
            chosen_paths(b"/work/api/\0\n"),
            [PathBuf::from("/work/api")]
        );
        assert_eq!(
            chosen_paths(b"/\0\n")[0].as_os_str(),
            std::ffi::OsStr::new("/")
        );
    }

    /// The compiler reads every script; nothing is shown.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_understands_every_script() {
        let folder = tempfile::tempdir().unwrap();
        for choice in [
            Choice::File,
            Choice::Files,
            Choice::Application,
            Choice::Folder,
            Choice::HiddenFolder,
            Choice::NewFile("a.txt"),
        ] {
            let output = std::process::Command::new("/usr/bin/osacompile")
                .arg("-o")
                .arg(folder.path().join("dialog.scpt"))
                .args(["-e", &choice.script()])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{choice:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}
