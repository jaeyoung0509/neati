//! rustup's toolchains: which are there, and what asks for each.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use neati_platform::subprocess::run_with_timeout;
use neati_platform::PlatformEnvironment;

const TIMEOUT: Duration = Duration::from_secs(2 * 60);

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
        let output = run_with_timeout(command, TIMEOUT)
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

/// The toolchain a project's own file asks for.
pub fn asked_for_in(project: &Path) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct File {
        toolchain: Table,
    }
    #[derive(serde::Deserialize)]
    struct Table {
        channel: Option<String>,
    }
    let read = |name: &str| {
        let path = project.join(name);
        let found = std::fs::symlink_metadata(&path).ok()?;
        (found.is_file() && found.len() < 64 * 1024)
            .then(|| std::fs::read_to_string(path).ok())
            .flatten()
    };
    // `rust-toolchain` wins, and may be one plain line.
    let text = read("rust-toolchain").or_else(|| read("rust-toolchain.toml"))?;
    let channel = match toml::from_str::<File>(&text) {
        Ok(file) => file.toolchain.channel?,
        Err(_) => text.trim().to_string(),
    };
    is_toolchain(&channel).then_some(channel)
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
        assert_eq!(asked_for_in(project.path()), None);
        let toml = project.path().join("rust-toolchain.toml");
        std::fs::write(&toml, "[toolchain]\nchannel = \"1.95.0\"\n").unwrap();
        assert_eq!(asked_for_in(project.path()).as_deref(), Some("1.95.0"));
        std::fs::write(
            project.path().join("rust-toolchain"),
            "nightly-2026-01-01\n",
        )
        .unwrap();
        assert_eq!(
            asked_for_in(project.path()).as_deref(),
            Some("nightly-2026-01-01")
        );
        std::fs::write(project.path().join("rust-toolchain"), "--help").unwrap();
        assert_eq!(asked_for_in(project.path()), None);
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
