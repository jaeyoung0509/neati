//! rustup's toolchains: which are there, and what asks for each.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use neati_platform::subprocess::run_for_whole_output;
use neati_platform::PlatformEnvironment;

const TIMEOUT: Duration = Duration::from_secs(2 * 60);
const LARGEST_TOOLCHAIN_FILE: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toolchain {
    pub name: String,
    pub path: PathBuf,
    pub default: bool,
}

pub trait Rustup: Send + Sync {
    /// `None` when rustup is not on this Mac.
    fn toolchains(&self) -> Result<Option<Vec<Toolchain>>, String>;
    /// Folders set to a toolchain, with its name.
    fn overrides(&self) -> Result<Vec<(PathBuf, String)>, String>;
    fn uninstall(&self, name: &str) -> Result<(), String>;
}

pub struct NativeRustup {
    environment: Arc<PlatformEnvironment>,
}

impl NativeRustup {
    pub fn new(environment: Arc<PlatformEnvironment>) -> Self {
        Self { environment }
    }

    fn run(&self, arguments: &[&str]) -> Result<Option<String>, String> {
        let Some(rustup) = crate::tooling::resolve_with("rustup", &self.environment) else {
            return Ok(None);
        };
        let mut command = Command::new(rustup);
        command
            .args(arguments)
            // From a project, rustup would answer for that project and could
            // download the toolchain it names.
            .current_dir("/")
            .env_remove("RUSTUP_TOOLCHAIN")
            .env("NO_COLOR", "1")
            .stdin(std::process::Stdio::null());
        let output = run_for_whole_output(command, TIMEOUT)
            .map_err(|_| "rustup did not finish. Try again later.".to_string())?;
        if output.status.success() {
            return Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()));
        }
        let reason = String::from_utf8_lossy(&output.stderr);
        let reason = reason
            .lines()
            .find_map(|line| line.trim().strip_prefix("error: "))
            .map(crate::diagnostics::sanitize_log)
            .map(|reason| reason.chars().take(200).collect::<String>());
        Err(match reason {
            Some(reason) => format!("rustup stopped: {reason}"),
            None => "rustup stopped without saying why.".to_string(),
        })
    }
}

impl Rustup for NativeRustup {
    fn toolchains(&self) -> Result<Option<Vec<Toolchain>>, String> {
        Ok(self
            .run(&["toolchain", "list", "-v"])?
            .map(|said| parse_toolchains(&said)))
    }

    fn overrides(&self) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(self
            .run(&["override", "list"])?
            .map(|said| parse_overrides(&said))
            .unwrap_or_default())
    }

    fn uninstall(&self, name: &str) -> Result<(), String> {
        if !is_toolchain(name) {
            return Err("rustup has no such toolchain.".to_string());
        }
        self.run(&["toolchain", "uninstall", name]).map(drop)
    }
}

fn is_toolchain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
}

/// `stable-aarch64-apple-darwin (active, default) /path`
fn parse_toolchains(said: &str) -> Vec<Toolchain> {
    said.lines()
        .filter_map(|line| {
            let (before, path) = line.split_at(line.find(" /")?);
            let (name, marks) = before.split_once(' ').unwrap_or((before, ""));
            is_toolchain(name).then(|| Toolchain {
                name: name.to_string(),
                path: PathBuf::from(path.trim()),
                default: marks.contains("default") || marks.contains("active"),
            })
        })
        .collect()
}

/// `/path/to/project    1.89.0-aarch64-apple-darwin`
fn parse_overrides(said: &str) -> Vec<(PathBuf, String)> {
    said.lines()
        .filter(|line| line.starts_with('/'))
        .filter_map(|line| {
            let line = line.trim_end();
            let name = line.rsplit(char::is_whitespace).next()?;
            let folder = line[..line.len() - name.len()].trim_end();
            // "(not exist)" can follow a folder that is gone.
            let folder = folder.strip_suffix("(not exist)").unwrap_or(folder);
            is_toolchain(name).then(|| (PathBuf::from(folder.trim_end()), name.to_string()))
        })
        .collect()
}

/// Whether rustup keeps this one itself: a real folder named after it in a
/// `toolchains` folder. A linked one is another program's.
pub fn is_owned(toolchain: &Toolchain) -> bool {
    let path = &toolchain.path;
    path.file_name()
        .is_some_and(|name| name == toolchain.name.as_str())
        && path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|folder| folder == "toolchains")
        && std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

/// What a folder's own toolchain file asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asks {
    /// There is none, or it leaves the choice to rustup.
    Nothing,
    For(String),
    /// There is one, and neati cannot tell what it asks for.
    Unclear,
}

pub fn asked_for_in(project: &Path) -> Asks {
    // `rust-toolchain` wins, and may be one plain line.
    for name in ["rust-toolchain", "rust-toolchain.toml"] {
        match toolchain_file(&project.join(name)) {
            Ok(Some(text)) => return asks_for(&text),
            Ok(None) => {}
            Err(_) => return Asks::Unclear,
        }
    }
    Asks::Nothing
}

/// `None` when there is no such file. rustup follows a link, so this does too.
fn toolchain_file(path: &Path) -> io::Result<Option<String>> {
    let found = match std::fs::metadata(path) {
        // A link that leads nowhere can lead to a disk that is not connected.
        Err(error) if error.kind() == io::ErrorKind::NotFound && !path.is_symlink() => {
            return Ok(None)
        }
        found => found?,
    };
    if found.is_dir() {
        return Ok(None);
    }
    if !found.is_file() || found.len() > LARGEST_TOOLCHAIN_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    std::fs::read_to_string(path).map(Some)
}

fn asks_for(text: &str) -> Asks {
    #[derive(serde::Deserialize)]
    struct File {
        toolchain: Table,
    }
    #[derive(serde::Deserialize)]
    struct Table {
        channel: Option<String>,
    }
    let text = text.trim();
    let channel = match toml::from_str::<File>(text) {
        Ok(file) => file.toolchain.channel.unwrap_or_default(),
        Err(_) => text.to_string(),
    };
    if channel.is_empty() {
        // Empty, or it names only components or a folder of its own.
        Asks::Nothing
    } else if is_toolchain(&channel) {
        Asks::For(channel)
    } else {
        Asks::Unclear
    }
}

/// `1.89.0` asks for `1.89.0-aarch64-apple-darwin`, and not for `1.89.0-sbf`.
pub fn answers_to(name: &str, channel: &str) -> bool {
    name == channel
        || name
            .strip_prefix(channel)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|host| host.starts_with("aarch64-") || host.starts_with("x86_64-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_answers_are_read() {
        let read = parse_toolchains(
            "stable-aarch64-apple-darwin (active, default) /Users/a b/.rustup/toolchains/stable-aarch64-apple-darwin\n\
             1.89.0-sbpf-solana-v1.52 /Users/a/solana/rust\nno installed toolchains\n",
        );
        assert_eq!(read.len(), 2);
        assert!(read[0].default && !read[1].default);
        assert!(read[0].path.starts_with("/Users/a b"));

        assert!(parse_overrides("no overrides").is_empty());
        assert_eq!(
            parse_overrides("/Users/a/my work\t1.89.0-aarch64-apple-darwin"),
            [(
                PathBuf::from("/Users/a/my work"),
                "1.89.0-aarch64-apple-darwin".to_string()
            )]
        );
    }

    #[test]
    fn a_channel_asks_only_for_its_own_toolchain() {
        assert!(answers_to("1.89.0-aarch64-apple-darwin", "1.89.0"));
        assert!(answers_to(
            "1.89.0-aarch64-apple-darwin",
            "1.89.0-aarch64-apple-darwin"
        ));
        assert!(!answers_to("1.89.0-sbpf-solana-v1.52", "1.89.0"));
        assert!(!answers_to("1.89.0-aarch64-apple-darwin", "1.8"));
    }

    #[test]
    fn a_project_says_what_it_asks_for_in_both_formats() {
        let project = tempfile::tempdir().unwrap();
        let plain = project.path().join("rust-toolchain");
        let toml = project.path().join("rust-toolchain.toml");
        let asks = || asked_for_in(project.path());
        assert_eq!(asks(), Asks::Nothing);
        std::fs::write(&toml, "[toolchain]\nchannel = \"1.95.0\"\n").unwrap();
        assert_eq!(asks(), Asks::For("1.95.0".into()));
        std::fs::write(&toml, "[toolchain]\ncomponents = [\"rustfmt\"]\n").unwrap();
        assert_eq!(asks(), Asks::Nothing);
        std::fs::write(&plain, "nightly-2026-01-01\n").unwrap();
        assert_eq!(asks(), Asks::For("nightly-2026-01-01".into()));
        std::fs::write(&plain, " \n").unwrap();
        assert_eq!(asks(), Asks::Nothing);
    }

    #[test]
    fn a_file_that_cannot_be_understood_is_not_the_same_as_none() {
        let project = tempfile::tempdir().unwrap();
        let toml = project.path().join("rust-toolchain.toml");
        for text in [
            "--help",
            "[toolchain\nchannel = \"1.95.0\"",
            "[toolchain]\nchannel = \"a b\"",
        ] {
            std::fs::write(&toml, text).unwrap();
            assert_eq!(asked_for_in(project.path()), Asks::Unclear, "{text}");
        }
        let large = format!(
            "[toolchain]\nchannel = \"1.95.0\"\n# {}",
            "x".repeat(usize::try_from(LARGEST_TOOLCHAIN_FILE).unwrap())
        );
        std::fs::write(&toml, large).unwrap();
        assert_eq!(asked_for_in(project.path()), Asks::Unclear);
        std::fs::write(&toml, b"[toolchain]\nchannel = \"1.95.0\" # \xff").unwrap();
        assert_eq!(asked_for_in(project.path()), Asks::Unclear);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_is_read_the_way_rustup_reads_it() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = tempfile::tempdir().unwrap();
        let shared = root.path().join("shared.toml");
        let project = root.path().join("app");
        let link = project.join("rust-toolchain.toml");
        std::fs::create_dir_all(&project).unwrap();
        symlink(&shared, &link).unwrap();
        assert_eq!(asked_for_in(&project), Asks::Unclear, "it leads nowhere");
        std::fs::write(&shared, "[toolchain]\nchannel = \"1.95.0\"").unwrap();
        assert_eq!(asked_for_in(&project), Asks::For("1.95.0".into()));
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(asked_for_in(&project), Asks::Unclear, "it is locked");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_toolchain_is_not_rustups() {
        let home = tempfile::tempdir().unwrap();
        let toolchains = home.path().join("toolchains");
        let other = home.path().join("solana/rust");
        std::fs::create_dir_all(toolchains.join("1.95.0")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(&other, toolchains.join("linked")).unwrap();
        let owned = |name: &str, path: PathBuf| {
            is_owned(&Toolchain {
                name: name.into(),
                path,
                default: false,
            })
        };
        assert!(owned("1.95.0", toolchains.join("1.95.0")));
        assert!(!owned("linked", toolchains.join("linked")));
        assert!(!owned("linked", other));
        assert!(!owned("gone", toolchains.join("gone")));
    }
}
