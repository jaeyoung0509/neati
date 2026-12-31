//! Opening a tool as one of the person's accounts (#590).
//!
//! Each extra account is a configuration folder the person confirmed in
//! Settings. A tool uses it when one environment variable names it, so
//! opening an account is starting the tool with that variable. neati copies
//! no credential, reads none, and changes nothing about the account that is
//! signed in elsewhere.
//!
//! Terminal is asked to open a small script instead of being scripted, which
//! needs no Automation permission. The script holds only the folder and the
//! tool's name, is readable by this person alone, and removes itself first.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use neati_platform::PlatformEnvironment;

use crate::ai_providers::accounts;
use crate::models::{NeatiSettings, ProviderId};
use crate::services::SettingsAuthority;

/// Scripts left by a Terminal that never opened them are removed after this.
const STALE_SCRIPT_SECS: u64 = 60 * 60;
const SCRIPT_FOLDER: &str = "open-account";

/// How one account is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCommand {
    pub program: &'static str,
    pub variable: &'static str,
    /// The account's folder; `None` is the tool's default account.
    pub folder: Option<PathBuf>,
}

impl AccountCommand {
    /// The command as a person would type it in their own shell.
    pub fn shell_text(&self) -> String {
        match &self.folder {
            Some(folder) => format!(
                "env {}={} {}",
                self.variable,
                quoted(&folder.to_string_lossy()),
                self.program
            ),
            None => self.program.to_string(),
        }
    }

    /// A script Terminal can open: the person's own shell finds the tool the
    /// way it does for them.
    fn script(&self) -> String {
        format!(
            "#!/bin/zsh\nrm -f -- \"$0\"\ncd\nexec \"${{SHELL:-/bin/zsh}}\" -l -i -c {}\n",
            quoted(&self.shell_text())
        )
    }
}

/// Single quotes: nothing inside is interpreted by a POSIX shell, nor by fish
/// once [`is_plain`] has refused a backslash.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

pub trait OpenAccounts: Send + Sync {
    /// How to start `provider` as `account`, by the id the usage view shows
    /// or by its label. `None` is the default account.
    fn command(
        &self,
        provider: ProviderId,
        account: Option<&str>,
    ) -> Result<AccountCommand, String>;
    /// Opens it in Terminal.
    fn open(&self, provider: ProviderId, account: Option<&str>) -> Result<(), String>;
}

pub struct AccountLaunchService {
    environment: Arc<PlatformEnvironment>,
    settings: Arc<SettingsAuthority>,
}

impl AccountLaunchService {
    pub fn new(environment: Arc<PlatformEnvironment>, settings: Arc<SettingsAuthority>) -> Self {
        Self {
            environment,
            settings,
        }
    }
}

fn command_for(
    settings: &NeatiSettings,
    environment: &PlatformEnvironment,
    provider: ProviderId,
    account: Option<&str>,
) -> Result<AccountCommand, String> {
    let (program, variable) = match provider {
        ProviderId::Claude => ("claude", "CLAUDE_CONFIG_DIR"),
        ProviderId::Codex => ("codex", "CODEX_HOME"),
        _ => {
            return Err("Only Claude Code and Codex can be opened as another account.".to_string())
        }
    };
    let folder = account
        .map(|account| accounts::folder_of(settings, environment, provider, account))
        .transpose()?;
    if folder.as_deref().is_some_and(|folder| !is_plain(folder)) {
        return Err("This account's folder name cannot be used in a command.".to_string());
    }
    Ok(AccountCommand {
        program,
        variable,
        folder,
    })
}

/// A control character could end the quoted word in some terminals, fish reads
/// a backslash inside single quotes as an escape, and a lossy name would be
/// another folder.
fn is_plain(folder: &Path) -> bool {
    folder
        .to_str()
        .is_some_and(|text| !text.chars().any(|c| c.is_control() || c == '\\'))
}

impl OpenAccounts for AccountLaunchService {
    fn command(
        &self,
        provider: ProviderId,
        account: Option<&str>,
    ) -> Result<AccountCommand, String> {
        command_for(
            &self.settings.snapshot()?,
            &self.environment,
            provider,
            account,
        )
    }

    fn open(&self, provider: ProviderId, account: Option<&str>) -> Result<(), String> {
        let command = self.command(provider, account)?;
        let folder = crate::settings_store::config_dir(&self.environment)
            .ok_or_else(|| "neati's own folder is unknown.".to_string())?
            .join(SCRIPT_FOLDER);
        let script = write_script(&folder, &command.script(), neati_platform::unix_timestamp())?;
        neati_platform::system_actions::open_in_terminal(&script)
    }
}

/// Writes a new private script, after removing ones Terminal never opened.
fn write_script(folder: &Path, text: &str, now: u64) -> Result<PathBuf, String> {
    let failed = |error: std::io::Error| format!("The account could not be opened: {error}");
    std::fs::create_dir_all(folder).map_err(failed)?;
    if !std::fs::symlink_metadata(folder).map_err(failed)?.is_dir() {
        return Err("neati's own folder was replaced by a link.".to_string());
    }
    for entry in std::fs::read_dir(folder).map_err(failed)?.flatten() {
        let stale = entry.path().extension().is_some_and(|e| e == "command")
            && entry
                .metadata()
                .ok()
                .and_then(|metadata| metadata.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .is_some_and(|time| now.saturating_sub(time.as_secs()) > STALE_SCRIPT_SECS);
        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let path = folder.join(format!("{}.command", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o700);
    }
    let mut file = options.open(&path).map_err(failed)?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(failed)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AiProfileTool, AiToolProfile};
    use neati_platform::PathFlavor;

    fn account(folder: &str) -> (tempfile::TempDir, PlatformEnvironment, NeatiSettings) {
        let home = tempfile::tempdir_in(
            std::env::temp_dir()
                .canonicalize()
                .expect("temporary folder"),
        )
        .expect("home");
        let path = home.path().join(folder);
        std::fs::create_dir(&path).expect("account folder");
        let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(home.path());
        let settings = NeatiSettings {
            ai_tool_profiles: vec![AiToolProfile {
                tool: AiProfileTool::Claude,
                path: path.to_string_lossy().into_owned(),
                label: Some("Work".into()),
            }],
            ..NeatiSettings::default()
        };
        (home, environment, settings)
    }

    #[test]
    fn an_account_is_found_by_id_or_label_and_only_for_its_tool() {
        let (home, environment, settings) = account(".claude-work");
        let folder = home.path().join(".claude-work");
        let id = accounts::identities(&settings.ai_tool_profiles)[0]
            .id
            .clone();
        for name in [id.as_str(), "Work", "work"] {
            let command =
                command_for(&settings, &environment, ProviderId::Claude, Some(name)).unwrap();
            assert_eq!(command.folder.as_deref(), Some(folder.as_path()));
            assert_eq!(command.variable, "CLAUDE_CONFIG_DIR");
        }
        for (provider, name) in [
            (ProviderId::Codex, "Work"),
            (ProviderId::Claude, "Other"),
            (ProviderId::Cursor, "Work"),
        ] {
            assert!(command_for(&settings, &environment, provider, Some(name)).is_err());
        }
        let default = command_for(&settings, &environment, ProviderId::Codex, None).unwrap();
        assert_eq!(default.shell_text(), "codex");
    }

    #[test]
    fn a_folder_that_is_gone_is_refused() {
        let (home, environment, settings) = account(".claude-work");
        std::fs::remove_dir(home.path().join(".claude-work")).unwrap();
        assert!(command_for(&settings, &environment, ProviderId::Claude, Some("Work")).is_err());
    }

    /// The script really runs, in a real shell, with a folder name that tries
    /// to break out of its quotes.
    #[cfg(unix)]
    #[test]
    fn the_script_names_the_folder_exactly_and_removes_itself() {
        use std::os::unix::fs::PermissionsExt;
        let (home, environment, settings) = account(".claude-it's $(touch pwned) \"x\"");
        let folder = home.path().join(".claude-it's $(touch pwned) \"x\"");
        let command =
            command_for(&settings, &environment, ProviderId::Claude, Some("Work")).unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let fake = bin.join("claude");
        std::fs::write(
            &fake,
            "#!/bin/sh\nprintf %s \"$CLAUDE_CONFIG_DIR\" > \"$HOME/seen\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let script = write_script(&home.path().join("scripts"), &command.script(), 0).unwrap();
        assert_eq!(
            std::fs::metadata(&script).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let status = std::process::Command::new("/bin/sh")
            .arg(&script)
            .env_clear()
            .env("HOME", home.path())
            .env("SHELL", "/bin/sh")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .stdin(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            std::fs::read_to_string(home.path().join("seen")).unwrap(),
            folder.to_string_lossy()
        );
        assert!(!script.exists());
        assert!(!home.path().join("pwned").exists());
    }

    #[test]
    fn an_old_script_is_swept_and_a_new_one_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let now = neati_platform::unix_timestamp();
        let first = write_script(folder.path(), "a", now).unwrap();
        let second = write_script(folder.path(), "b", now).unwrap();
        assert!(first.exists());
        write_script(folder.path(), "c", now + STALE_SCRIPT_SECS + 60).unwrap();
        assert!(!first.exists() && !second.exists());
    }

    /// fish ends the quoted word at the quote after an escaped backslash.
    #[cfg(unix)]
    #[test]
    fn a_folder_name_fish_reads_differently_is_refused() {
        let (_home, environment, settings) = account(".claude-a\\';touch hacked;#");
        assert!(command_for(&settings, &environment, ProviderId::Claude, Some("Work")).is_err());
    }
}
