use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AwakeBehavior {
    PreventSystemSleep,
    KeepDisplayAwake,
}

impl AwakeBehavior {
    pub fn display_name(&self) -> &'static str {
        match self {
            AwakeBehavior::PreventSystemSleep => "Keep Computer Awake",
            AwakeBehavior::KeepDisplayAwake => "Keep Computer + Display Awake",
        }
    }
}

/// What a Keep awake timer starts with: how long the last one ran and whether
/// it kept the screen on, so the next one is a single press (#640).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct AwakeTimerSettings {
    /// Unset runs until the person stops it.
    pub minutes: Option<u32>,
    pub behavior: AwakeBehavior,
}

impl AwakeTimerSettings {
    const MINUTES: std::ops::RangeInclusive<u32> = 15..=24 * 60;

    pub fn sanitize(mut self) -> Self {
        self.minutes = self
            .minutes
            .map(|minutes| minutes.clamp(*Self::MINUTES.start(), *Self::MINUTES.end()));
        self
    }
}

impl Default for AwakeTimerSettings {
    fn default() -> Self {
        Self {
            minutes: Some(60),
            behavior: AwakeBehavior::PreventSystemSleep,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PowerCondition {
    #[default]
    Always,
    AcPowerOnly,
}

impl PowerCondition {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::AcPowerOnly => "Only while plugged in",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PowerSourceType {
    Ac,
    Battery,
    #[default]
    Unknown,
}

impl PowerSourceType {
    pub fn is_ac(&self) -> bool {
        matches!(self, Self::Ac)
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Ac => "Plugged In (AC)",
            Self::Battery => "Battery Power",
            Self::Unknown => "Unknown Power Source",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AwakeRuleStatus {
    Active,
    WaitingApplication,
    WaitingAgent,
    WaitingProcess,
    WaitingPower,
    InvalidApplication,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AwakeAgentId {
    Codex,
    Claude,
    Antigravity,
    #[serde(rename = "opencode")]
    OpenCode,
}

impl AwakeAgentId {
    pub const ALL: [Self; 4] = [Self::Codex, Self::Claude, Self::Antigravity, Self::OpenCode];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Antigravity => "Antigravity",
            Self::OpenCode => "OpenCode / OMP",
        }
    }

    /// The adapter id is shared with Agent Activity so a typed Keep Awake rule
    /// cannot invent its own process-signature table.
    pub const fn adapter_id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "antigravity",
            Self::OpenCode => "opencode",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ApplicationIdentity {
    pub display_name: String,
    pub executable_name: String,
    pub path: String,
}

/// Where macOS keeps the apps it updates apart from itself, which is Safari.
/// The person finds a link to it in `/Applications`, and a rule follows it.
const LINKED_APPS: &str = "/System/Volumes/Preboot/Cryptexes/App/System/Applications";

/// A path as the person finds it. The dialog and the process list both name the
/// file behind the link, and so did what older versions saved.
pub fn as_the_person_finds_it(path: std::path::PathBuf) -> std::path::PathBuf {
    match path.strip_prefix(LINKED_APPS) {
        Ok(inside) => std::path::Path::new("/Applications").join(inside),
        Err(_) => path,
    }
}

impl ApplicationIdentity {
    pub fn is_structurally_valid(&self) -> bool {
        let executable_name = self.executable_name.trim();
        let is_basename = !executable_name.is_empty()
            && executable_name != "."
            && executable_name != ".."
            && !executable_name.contains(['/', '\\']);

        !self.display_name.trim().is_empty()
            && is_basename
            && std::path::Path::new(&self.path).is_absolute()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AwakeRule {
    pub id: String,
    pub app_name: String,
    pub executable_pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_process_pattern: Option<String>,
    /// Native picker identity for the primary application. When present, this
    /// is a typed rule. Sanitization derives the legacy name/pattern mirrors
    /// from this identity so they cannot drift, and matching ignores them.
    #[serde(default)]
    pub application: Option<ApplicationIdentity>,
    /// Allowlisted agent adapters. Semantics are explicit any-of (OR).
    #[serde(default)]
    pub agent_ids: Vec<AwakeAgentId>,
    pub behavior: AwakeBehavior,
    #[serde(default)]
    pub power_condition: PowerCondition,
    pub enabled: bool,
}

/// What neati offers before the person added anything: an id, a name, the
/// programs it stands for, and the ones of which one has to run as well.
const BUILT_IN_RULES: [(&str, &str, &str, Option<&str>); 8] = [
    ("rule.codex", "Codex", "codex", None),
    (
        "rule.claude",
        "Claude Code / Claude Desktop",
        "claude",
        None,
    ),
    ("rule.warp", "Warp", "warp", None),
    ("rule.opencode", "Opencode", "opencode", None),
    ("rule.omp", "OMP (Opencode)", "omp", None),
    (
        "rule.warp-codex",
        "Warp + Codex/OMP (compound)",
        "warp",
        Some("codex|opencode|omp|claude"),
    ),
    ("rule.docker", "Docker Desktop", "com.docker.backend", None),
    (
        "rule.terminal",
        "Terminal / iTerm2 / Ghostty",
        "Terminal|iTerm2|ghostty",
        None,
    ),
];

impl AwakeRule {
    /// The rules neati comes with, all of them off.
    pub fn built_in() -> Vec<Self> {
        BUILT_IN_RULES
            .into_iter()
            .map(|(id, name, programs, also)| Self {
                id: id.to_owned(),
                app_name: name.to_owned(),
                executable_pattern: programs.to_owned(),
                requires_process_pattern: also.map(str::to_owned),
                application: None,
                agent_ids: Vec::new(),
                behavior: AwakeBehavior::PreventSystemSleep,
                power_condition: PowerCondition::AcPowerOnly,
                enabled: false,
            })
            .collect()
    }

    /// It still looks for what it came with, and those are names of programs.
    /// What a person typed can be any part of a command.
    pub fn names_programs(&self) -> bool {
        BUILT_IN_RULES.iter().any(|(id, _, programs, also)| {
            self.id == *id
                && self.executable_pattern == *programs
                && self.requires_process_pattern.as_deref() == *also
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SelectedApplication {
    pub name: String,
    pub executable_pattern: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AwakeRuleEvaluation {
    pub rule_id: String,
    pub status: AwakeRuleStatus,
    pub is_process_running: bool,
    pub is_power_eligible: bool,
}

/// What keeps the computer awake right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AwakeTrigger {
    /// A session the person started; `manual_expires_at` is unset when it has no end.
    Manual,
    /// An enabled rule that matches; `active_process_name` names what matched.
    Rule,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct AwakeState {
    pub is_active: bool,
    pub behavior: Option<AwakeBehavior>,
    pub trigger: Option<AwakeTrigger>,
    pub active_process_name: Option<String>,
    pub active_rule_id: Option<String>,
    /// Epoch **seconds**.
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub manual_expires_at: Option<u64>,
    pub active_rules_count: usize,
    pub power_source: PowerSourceType,
    pub last_error: Option<String>,
    /// The lid can be closed and this Mac goes on, which keeps it awake as well
    /// (#640). Nothing here decides that, so the command adds it.
    #[serde(default)]
    pub lid_ready: bool,
    pub rule_evaluations: Vec<AwakeRuleEvaluation>,
    /// Health of the background loop that produces this state, so the
    /// interface never presents a stale evaluation as current.
    #[serde(default)]
    pub evaluation_health: crate::runtime_health::BackgroundLoopHealth,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backward_compatible_deserialization_defaults_to_always() {
        let legacy_json = r#"{
            "id": "legacy.rule",
            "app_name": "Legacy App",
            "executable_pattern": "legacy_bin",
            "behavior": "prevent_system_sleep",
            "enabled": true
        }"#;

        let rule: AwakeRule = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(rule.power_condition, PowerCondition::Always);
        assert_eq!(rule.requires_process_pattern, None);
        assert_eq!(rule.application, None);
        assert!(rule.agent_ids.is_empty());
    }

    #[test]
    fn safari_is_where_the_person_finds_it() {
        let found = |path: &str| as_the_person_finds_it(path.into());
        let real = "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app";
        // What the process list names, and what the dialog returns.
        assert_eq!(
            found(&format!("{real}/Contents/MacOS/Safari")),
            std::path::PathBuf::from("/Applications/Safari.app/Contents/MacOS/Safari")
        );
        assert_eq!(
            found(real),
            std::path::PathBuf::from("/Applications/Safari.app")
        );
        let helper = "/System/Volumes/Preboot/Cryptexes/App/usr/libexec/SafariLaunchAgent";
        assert_eq!(found(helper), std::path::PathBuf::from(helper));
    }

    #[test]
    fn a_rule_names_programs_until_somebody_changes_what_it_looks_for() {
        let rules = AwakeRule::built_in();
        assert!(rules.iter().all(|rule| !rule.enabled));
        assert!(rules.iter().all(AwakeRule::names_programs));
        let edited = |change: fn(&mut AwakeRule)| {
            let mut rule = rules[0].clone();
            change(&mut rule);
            rule.names_programs()
        };
        assert!(edited(|rule| rule.enabled = true));
        assert!(edited(|rule| rule.app_name = "Mine".into()));
        assert!(!edited(|rule| rule.executable_pattern = "codex exec".into()));
        assert!(!edited(
            |rule| rule.requires_process_pattern = Some("node".into())
        ));
        // The same words in a rule of the person's own are only words.
        assert!(!edited(|rule| rule.id = "rule.1700000000000".into()));
    }

    #[test]
    fn typed_rule_round_trips_application_identity_and_known_agents() {
        let app_path = std::env::current_dir().unwrap().join("Warp.app");
        let rule = AwakeRule {
            id: "rule.warp-agents".into(),
            app_name: "Warp".into(),
            executable_pattern: "Warp".into(),
            requires_process_pattern: None,
            application: Some(ApplicationIdentity {
                display_name: "Warp".into(),
                executable_name: "stable".into(),
                path: app_path.to_string_lossy().into_owned(),
            }),
            agent_ids: vec![AwakeAgentId::Codex, AwakeAgentId::OpenCode],
            behavior: AwakeBehavior::PreventSystemSleep,
            power_condition: PowerCondition::AcPowerOnly,
            enabled: false,
        };

        let encoded = serde_json::to_string(&rule).unwrap();
        let decoded: AwakeRule = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, rule);
        assert!(decoded.application.unwrap().is_structurally_valid());
    }

    #[test]
    fn application_identity_rejects_non_basename_executables() {
        for executable_name in ["", "..", "Contents/MacOS/stable", r"bin\\stable.exe"] {
            let identity = ApplicationIdentity {
                display_name: "Warp".into(),
                executable_name: executable_name.into(),
                path: std::env::current_dir()
                    .unwrap()
                    .join("Warp.app")
                    .to_string_lossy()
                    .into_owned(),
            };
            assert!(!identity.is_structurally_valid(), "{executable_name}");
        }
    }
}
