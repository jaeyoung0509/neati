//! What neati adds to an agent's own settings, and taking it out again.
//!
//! Claude Code and Codex run hooks a person configured. Connecting one adds a
//! hook that starts neati's own short command (`agent-event`) for the few
//! events that say whether the agent waits (#613). Everything else in the file
//! stays as it is. Other tools have no such hook here; for them only the marker
//! an old neati left can be removed.

use crate::models::{AgentIntegrationInfo, AgentIntegrationResult};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// The marker neati wrote before it had a real hook.
const LEGACY_MARKER: &str = "neati-agent-activity";
/// The word between neati's program and the tool in the command it adds.
pub const EVENT_COMMAND: &str = "agent-event";
/// Settings files are small; a larger one is not one of these.
const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
const HOOK_TIMEOUT_SECONDS: u64 = 5;

/// An agent whose hooks can tell neati that it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookedTool {
    Claude,
    Codex,
}

impl HookedTool {
    pub fn from_id(tool_id: &str) -> Option<Self> {
        match tool_id {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    fn config_file(self) -> &'static str {
        match self {
            Self::Claude => "settings.json",
            Self::Codex => "hooks.json",
        }
    }

    /// The events neati hears, with the matcher that keeps the rest away.
    fn events(self) -> &'static [(&'static str, Option<&'static str>)] {
        match self {
            Self::Claude => &[
                (
                    "Notification",
                    Some("permission_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input"),
                ),
                ("Stop", None),
                ("UserPromptSubmit", None),
                ("SessionEnd", None),
            ],
            Self::Codex => &[
                ("PermissionRequest", None),
                ("Stop", None),
                ("UserPromptSubmit", None),
                ("SessionEnd", None),
            ],
        }
    }
}

/// The accounts of one tool: each keeps its settings in its own folder.
pub struct Hooks {
    tool: HookedTool,
    folders: Vec<PathBuf>,
    home: PathBuf,
}

impl Hooks {
    pub fn new(
        tool: HookedTool,
        home: &Path,
        extra_folders: impl IntoIterator<Item = PathBuf>,
    ) -> Self {
        let folder = match tool {
            HookedTool::Claude => home.join(".claude"),
            HookedTool::Codex => home.join(".codex"),
        };
        Self {
            tool,
            folders: std::iter::once(folder)
                .chain(extra_folders)
                .filter(|folder| folder.is_dir())
                .collect(),
            home: home.to_path_buf(),
        }
    }

    pub fn info(&self) -> AgentIntegrationInfo {
        AgentIntegrationInfo {
            tool_id: self.tool.id().to_string(),
            display_name: self.tool.display_name().to_string(),
            supported: true,
            installed: !self.folders.is_empty(),
            integration_active: !self.folders.is_empty()
                && self.files().all(|file| is_connected(&file, self.tool)),
            config_path: self
                .files()
                .next()
                .map(|file| crate::privacy::paths::display_path_with_home(&file, Some(&self.home))),
            description: String::new(),
        }
    }

    /// Adds neati's hook to every account's file, or to none: the files are
    /// all read and checked before the first is written.
    pub fn connect(&self, program: &Path) -> Result<AgentIntegrationResult, String> {
        if self.folders.is_empty() {
            return Err(format!(
                "{} was not found on this Mac.",
                self.tool.display_name()
            ));
        }
        let command = event_command(program, self.tool)?;
        let edits = self
            .files()
            .map(|file| {
                self.refuse_link_out_of_profile(&file)?;
                Edit::of(&file, |config| {
                    if config.get("disableAllHooks").and_then(Value::as_bool) == Some(true) {
                        return Err(format!(
                            "Hooks are turned off in {}’s settings, so it cannot tell neati anything.",
                            self.tool.display_name()
                        ));
                    }
                    remove_ours(config, self.tool);
                    add_ours(config, self.tool, &command)
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        write_all(edits)?;
        Ok(self.result(format!("{} is connected.", self.tool.display_name())))
    }

    /// An extra profile is a folder the person confirmed; a file elsewhere
    /// that its settings link to is not. The tool's own folder may link to a
    /// dotfiles folder.
    fn refuse_link_out_of_profile(&self, file: &Path) -> Result<(), String> {
        let Some(folder) = self
            .folders
            .iter()
            .skip(1)
            .find(|folder| file.starts_with(folder))
        else {
            return Ok(());
        };
        let inside = match (file.canonicalize(), folder.canonicalize()) {
            (Ok(file), Ok(folder)) => file.starts_with(folder),
            _ => !file.is_symlink(),
        };
        if inside {
            Ok(())
        } else {
            Err(format!(
                "The settings file of an extra {} profile links to another folder, so neati did not change it.",
                self.tool.display_name()
            ))
        }
    }

    pub fn disconnect(&self) -> Result<AgentIntegrationResult, String> {
        let edits = self
            .files()
            .filter(|file| file.exists())
            .map(|file| {
                self.refuse_link_out_of_profile(&file)?;
                Edit::of(&file, |config| {
                    remove_ours(config, self.tool);
                    Ok(())
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        write_all(edits)?;
        Ok(self.result(format!("{} is disconnected.", self.tool.display_name())))
    }

    fn files(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.folders
            .iter()
            .map(|folder| folder.join(self.tool.config_file()))
    }

    fn result(&self, message: String) -> AgentIntegrationResult {
        AgentIntegrationResult {
            tool_id: self.tool.id().to_string(),
            success: true,
            message,
        }
    }
}

/// The shell line an agent runs. It does nothing once neati is gone, and never
/// fails: a hook that fails can hold the agent up.
fn event_command(program: &Path, tool: HookedTool) -> Result<String, String> {
    let program = program
        .to_str()
        .filter(|path| path.starts_with('/') && !path.contains(['\'', '\n']))
        .ok_or("neati is in a folder whose name an agent’s settings cannot hold.")?;
    Ok(format!(
        "test -x '{program}' && '{program}' {EVENT_COMMAND} {} $PPID || true",
        tool.id()
    ))
}

fn is_ours(handler: &Value, tool: HookedTool) -> bool {
    handler
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| command.contains(&format!("' {EVENT_COMMAND} {} $PPID", tool.id())))
}

fn add_ours(
    config: &mut Map<String, Value>,
    tool: HookedTool,
    command: &str,
) -> Result<(), String> {
    let unexpected = || {
        format!(
            "{}’s hooks are written in a way neati does not know.",
            tool.display_name()
        )
    };
    let hooks = config
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(unexpected)?;
    for (event, matcher) in tool.events() {
        let mut group = Map::new();
        if let Some(matcher) = matcher {
            group.insert("matcher".into(), json!(matcher));
        }
        group.insert(
            "hooks".into(),
            json!([{ "type": "command", "command": command, "timeout": HOOK_TIMEOUT_SECONDS }]),
        );
        hooks
            .entry(*event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(unexpected)?
            .push(Value::Object(group));
    }
    Ok(())
}

/// Takes out exactly what neati added, and the containers only it filled.
/// `shift_remove`, because `remove` moves the last key into the gap.
fn remove_ours(config: &mut Map<String, Value>, tool: HookedTool) {
    let Some(hooks) = config.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };
    let mut removed = hooks.shift_remove(LEGACY_MARKER).is_some();
    hooks.retain(|_, groups| {
        let Some(groups) = groups.as_array_mut() else {
            return true;
        };
        let mut touched = false;
        groups.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = handlers.len();
            handlers.retain(|handler| !is_ours(handler, tool));
            let took = handlers.len() < before;
            touched |= took;
            !(took && handlers.is_empty())
        });
        removed |= touched;
        !(touched && groups.is_empty())
    });
    if removed && hooks.is_empty() {
        config.shift_remove("hooks");
    }
}

fn is_connected(file: &Path, tool: HookedTool) -> bool {
    let Ok((_, config)) = read_config(file) else {
        return false;
    };
    let Some(hooks) = config.get("hooks").and_then(Value::as_object) else {
        return false;
    };
    tool.events().iter().all(|(event, _)| {
        hooks
            .get(*event)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten()
            .any(|handler| is_ours(handler, tool))
    })
}

/// One settings file with its new content, ready to be written.
struct Edit {
    file: PathBuf,
    before: Option<String>,
    config: Value,
}

impl Edit {
    fn of(
        file: &Path,
        change: impl FnOnce(&mut Map<String, Value>) -> Result<(), String>,
    ) -> Result<Self, String> {
        // People keep these files in a dotfiles folder and link to them.
        // Writing goes to the file itself, so the link stays a link.
        let file = if file.is_symlink() {
            file.canonicalize()
                .map_err(|error| format!("The settings file could not be found: {error}"))?
        } else {
            file.to_path_buf()
        };
        let (before, mut config) = read_config(&file)?;
        change(&mut config)?;
        Ok(Self {
            file,
            before,
            config: Value::Object(config),
        })
    }

    fn write(self) -> Result<(), String> {
        match &self.before {
            Some(before) => {
                let now = std::fs::read_to_string(&self.file)
                    .map_err(|error| format!("The settings file could not be read: {error}"))?;
                if now != *before {
                    return Err("The settings file changed just now. Try again.".to_string());
                }
                atomic_write_json(&self.file, &self.config)
            }
            None => {
                let mut text = serde_json::to_string_pretty(&self.config)
                    .map_err(|error| error.to_string())?;
                text.push('\n');
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&self.file)
                    .and_then(|mut file| file.write_all(text.as_bytes()))
                    .map_err(|error| format!("The settings file could not be written: {error}"))
            }
        }
    }
}

fn write_all(edits: Vec<Edit>) -> Result<(), String> {
    edits.into_iter().try_for_each(Edit::write)
}

fn read_config(file: &Path) -> Result<(Option<String>, Map<String, Value>), String> {
    let text = match std::fs::metadata(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((None, Map::new()))
        }
        Err(error) => return Err(format!("The settings file could not be read: {error}")),
        Ok(found) if !found.is_file() || found.len() > MAX_CONFIG_BYTES => {
            return Err("The settings file is not one neati can change.".to_string())
        }
        Ok(_) => std::fs::read_to_string(file)
            .map_err(|error| format!("The settings file could not be read: {error}"))?,
    };
    // Never quote the file: it may hold a token.
    match serde_json::from_str(&text) {
        Ok(Value::Object(config)) => Ok((Some(text), config)),
        _ => Err("The settings file is not plain JSON, so neati leaves it alone.".to_string()),
    }
}

/// Tools without a hook neati can use, and where an old neati left its marker.
fn legacy_tool(tool_id: &str) -> (&'static str, Option<&'static str>) {
    match tool_id {
        "antigravity" => ("Antigravity", Some(".gemini/antigravity/hooks.json")),
        "cursor" => ("Cursor Agent CLI", Some(".cursor/hooks.json")),
        "grok" => ("Grok Build", Some(".grok/hooks.json")),
        "copilot" => ("GitHub Copilot CLI", Some(".copilot/hooks.json")),
        "gemini" => ("Gemini CLI", None),
        "opencode" => ("OpenCode", None),
        _ => ("Unknown tool", None),
    }
}

pub fn legacy_info(tool_id: &str, home: &Path) -> AgentIntegrationInfo {
    let (display_name, config) = legacy_tool(tool_id);
    let file = config.map(|config| home.join(config));
    AgentIntegrationInfo {
        tool_id: tool_id.to_string(),
        display_name: display_name.to_string(),
        supported: false,
        installed: file.as_deref().is_some_and(Path::exists),
        integration_active: file.as_deref().is_some_and(has_legacy_marker),
        // Display paths must never leak the absolute home location across IPC.
        config_path: file
            .map(|file| crate::privacy::paths::display_path_with_home(&file, Some(home))),
        description: String::new(),
    }
}

pub fn remove_legacy_marker(tool_id: &str, home: &Path) -> Result<AgentIntegrationResult, String> {
    let (display_name, Some(config)) = legacy_tool(tool_id) else {
        return Err("neati never added anything to this tool.".to_string());
    };
    let file = home.join(config);
    if file.exists() {
        let edit = Edit::of(&file, |config| {
            match config.get_mut("hooks") {
                Some(Value::Array(hooks)) => hooks
                    .retain(|item| item.get("id").and_then(Value::as_str) != Some(LEGACY_MARKER)),
                Some(Value::Object(hooks)) => {
                    hooks.shift_remove(LEGACY_MARKER);
                }
                _ => {}
            }
            Ok(())
        })?;
        edit.write()?;
    }
    Ok(AgentIntegrationResult {
        tool_id: tool_id.to_string(),
        success: true,
        message: format!("What an older neati added to {display_name} is gone."),
    })
}

fn has_legacy_marker(file: &Path) -> bool {
    let Ok((_, config)) = read_config(file) else {
        return false;
    };
    match config.get("hooks") {
        Some(Value::Object(hooks)) => hooks.contains_key(LEGACY_MARKER),
        Some(Value::Array(hooks)) => hooks
            .iter()
            .any(|item| item.get("id").and_then(Value::as_str) == Some(LEGACY_MARKER)),
        _ => false,
    }
}

fn atomic_write_json(path: &Path, value: &Value) -> Result<(), String> {
    let mut serialized = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Failed to serialize JSON: {e}"))?;
    serialized.push('\n');
    // A third-party settings file may hold credentials, so refuse to rewrite
    // when its current permissions cannot be read and preserved instead of
    // replacing it with a wider mode.
    let permissions = std::fs::metadata(path)
        .map_err(|e| format!("Failed to read config permissions: {e}"))?
        .permissions();
    let temp_path = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    let written = neati_platform::file_ops::create_private(&temp_path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, serialized.as_bytes()));
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp_path);
        return Err(format!("Failed to write temporary config: {error}"));
    }
    if let Err(error) = std::fs::set_permissions(&temp_path, permissions) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(format!("Failed to preserve config permissions: {error}"));
    }
    // `atomic_replace` uses ReplaceFileW on Windows, which keeps the replaced
    // file's ACL, and a plain rename on Unix where the temp mode is already set.
    if let Err(error) = neati_platform::file_ops::atomic_replace(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(format!("Failed to atomically replace config file: {error}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = "/Applications/neati.app/Contents/MacOS/Neati";

    /// A home whose Claude and Codex folders exist, with this settings file.
    fn home_with(tool: HookedTool, config: Option<&Value>) -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        for folder in [".claude", ".codex"] {
            std::fs::create_dir(home.path().join(folder)).unwrap();
        }
        let file = Hooks::new(tool, home.path(), []).files().next().unwrap();
        if let Some(config) = config {
            std::fs::write(&file, serde_json::to_string_pretty(config).unwrap() + "\n").unwrap();
        }
        (home, file)
    }

    fn read(file: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn an_extra_profile_never_changes_a_file_outside_its_folder() {
        let (home, own) = home_with(HookedTool::Claude, None);
        let dotfiles = home.path().join("dotfiles");
        std::fs::create_dir(&dotfiles).unwrap();
        let linked = dotfiles.join("claude.json");
        std::fs::write(&linked, "{}\n").unwrap();
        std::os::unix::fs::symlink(&linked, &own).unwrap();
        // The tool's own folder may keep its settings elsewhere.
        let hooks = Hooks::new(HookedTool::Claude, home.path(), []);
        hooks.connect(Path::new(PROGRAM)).unwrap();
        hooks.disconnect().unwrap();

        let extra = home.path().join("claude-work");
        std::fs::create_dir(&extra).unwrap();
        let other = home.path().join("other.json");
        std::fs::write(&other, "{}\n").unwrap();
        std::os::unix::fs::symlink(&other, extra.join("settings.json")).unwrap();
        let hooks = Hooks::new(HookedTool::Claude, home.path(), [extra]);
        assert!(hooks.connect(Path::new(PROGRAM)).is_err());
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "{}\n");
        assert!(!is_connected(&own, HookedTool::Claude));
    }

    #[test]
    fn connecting_adds_its_events_and_disconnecting_restores_the_file_exactly() {
        // Keys out of alphabetical order, as people and tools write them.
        let mine = json!({
            "statusLine": { "type": "command", "command": "line" },
            "model": "opus",
            "hooks": {
                "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }],
                "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "guard" }] }]
            },
            "env": { "TOKEN": "keep" }
        });
        for tool in [HookedTool::Claude, HookedTool::Codex] {
            let (home, file) = home_with(tool, Some(&mine));
            let before = std::fs::read_to_string(&file).unwrap();
            let hooks = Hooks::new(tool, home.path(), []);
            assert!(!hooks.info().integration_active);

            hooks.connect(Path::new(PROGRAM)).unwrap();
            hooks.connect(Path::new(PROGRAM)).unwrap();

            assert!(hooks.info().integration_active);
            let config = read(&file);
            // Once, beside the person's own.
            assert_eq!(config["hooks"]["Stop"].as_array().unwrap().len(), 2);
            assert_eq!(config["hooks"]["Stop"][0], mine["hooks"]["Stop"][0]);
            assert_eq!(config["env"]["TOKEN"], "keep");

            hooks.disconnect().unwrap();
            assert!(!hooks.info().integration_active);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        }
    }

    #[test]
    fn disconnecting_keeps_the_order_of_what_was_added_after_connecting() {
        let mine = json!({ "statusLine": "line", "model": "opus" });
        let (home, file) = home_with(HookedTool::Claude, Some(&mine));
        let hooks = Hooks::new(HookedTool::Claude, home.path(), []);
        hooks.connect(Path::new(PROGRAM)).unwrap();

        // Another tool writes behind neati's hooks.
        let mut config = read(&file);
        config["theme"] = json!("dark");
        config["env"] = json!({});
        std::fs::write(&file, serde_json::to_string_pretty(&config).unwrap()).unwrap();
        hooks.disconnect().unwrap();

        let left = read(&file);
        let keys: Vec<_> = left.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["statusLine", "model", "theme", "env"]);
    }

    #[test]
    fn a_missing_file_is_created_and_every_account_is_connected() {
        let (home, file) = home_with(HookedTool::Claude, None);
        let work = home.path().join(".claude-work");
        std::fs::create_dir(&work).unwrap();
        let hooks = Hooks::new(HookedTool::Claude, home.path(), [work.clone()]);

        hooks.connect(Path::new(PROGRAM)).unwrap();

        assert!(is_connected(&file, HookedTool::Claude));
        assert!(is_connected(
            &work.join("settings.json"),
            HookedTool::Claude
        ));
        assert!(hooks.info().integration_active);
        std::fs::remove_file(work.join("settings.json")).unwrap();
        assert!(
            !hooks.info().integration_active,
            "one account is not connected"
        );
    }

    #[test]
    fn a_file_neati_does_not_understand_is_left_alone() {
        for text in [
            "{ // comment\n }",
            "[]",
            r#"{"hooks":[]}"#,
            r#"{"hooks":{"Stop":{}}}"#,
            r#"{"disableAllHooks":true}"#,
        ] {
            let (home, file) = home_with(HookedTool::Claude, None);
            std::fs::write(&file, text).unwrap();
            let error = Hooks::new(HookedTool::Claude, home.path(), [])
                .connect(Path::new(PROGRAM))
                .unwrap_err();
            assert!(!error.contains(text), "the file is never quoted");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn a_tool_that_is_not_there_is_not_connected() {
        let home = tempfile::tempdir().unwrap();
        let hooks = Hooks::new(HookedTool::Codex, home.path(), []);
        assert!(!hooks.info().installed);
        assert!(hooks.connect(Path::new(PROGRAM)).is_err());
        assert!(!home.path().join(".codex").exists());
    }

    #[test]
    fn the_command_cannot_be_broken_out_of() {
        for program in ["Neati", "/a'; rm -rf ~; '/Neati", "/a\nb/Neati"] {
            assert!(event_command(Path::new(program), HookedTool::Claude).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_command_is_quiet_and_successful_without_neati() {
        let command = event_command(Path::new("/nowhere/Neati"), HookedTool::Claude).unwrap();
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", &command])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    #[test]
    fn the_old_marker_goes_and_the_persons_hooks_stay() {
        let (home, file) = home_with(
            HookedTool::Claude,
            Some(
                &json!({ "hooks": { LEGACY_MARKER: { "type": "neati_local" }, "user-hook": { "type": "command" } } }),
            ),
        );
        Hooks::new(HookedTool::Claude, home.path(), [])
            .disconnect()
            .unwrap();
        assert_eq!(
            read(&file),
            json!({ "hooks": { "user-hook": { "type": "command" } } })
        );

        let cursor = home.path().join(".cursor/hooks.json");
        std::fs::create_dir(cursor.parent().unwrap()).unwrap();
        std::fs::write(
            &cursor,
            json!({ "hooks": [{ "id": LEGACY_MARKER }, { "id": "mine" }] }).to_string(),
        )
        .unwrap();
        assert!(legacy_info("cursor", home.path()).integration_active);
        remove_legacy_marker("cursor", home.path()).unwrap();
        assert!(!legacy_info("cursor", home.path()).integration_active);
        assert_eq!(read(&cursor), json!({ "hooks": [{ "id": "mine" }] }));
    }

    #[test]
    fn the_config_path_is_masked_before_ipc() {
        let (home, _) = home_with(HookedTool::Claude, None);
        let shown = Hooks::new(HookedTool::Claude, home.path(), [])
            .info()
            .config_path
            .unwrap();
        assert!(!shown.starts_with('/'), "absolute path leaked: {shown}");
        assert!(shown.ends_with("settings.json"));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_stays_a_link_and_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let (home, file) = home_with(HookedTool::Claude, None);
        let real = home.path().join("dotfiles.json");
        std::fs::write(&real, "{}").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();

        Hooks::new(HookedTool::Claude, home.path(), [])
            .connect(Path::new(PROGRAM))
            .unwrap();

        assert!(file.is_symlink());
        assert!(is_connected(&real, HookedTool::Claude));
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
