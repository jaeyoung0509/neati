//! Agent session records as the window and the CLI see them (#508, #509).
//!
//! Only derived facts cross IPC: identity, the project folder, dates, sizes,
//! and a capped title from the first prompt. No other transcript text, no
//! session file path beyond the project folder, and never a secret value: a
//! secret finding is a kind and a count.

use serde::{Deserialize, Serialize};

/// The tools whose session files neati reads.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionTool {
    /// Claude Code: `~/.claude/projects/<folder>/<session>.jsonl`.
    Claude,
    /// Codex: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` and
    /// `~/.codex/archived_sessions`.
    Codex,
}

impl AgentSessionTool {
    pub const ALL: [AgentSessionTool; 2] = [AgentSessionTool::Claude, AgentSessionTool::Codex];

    /// The folder a bundle keeps this tool's files under, and the CLI name.
    pub fn slug(self) -> &'static str {
        match self {
            AgentSessionTool::Claude => "claude",
            AgentSessionTool::Codex => "codex",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentSessionTool::Claude => "Claude Code",
            AgentSessionTool::Codex => "Codex",
        }
    }
}

/// Whether a session's project folder is on this Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProjectFolderState {
    Present,
    /// The recorded folder is gone: the session is orphaned.
    Missing,
    /// No folder was recorded, or it is not checked (a network location).
    Unknown,
}

/// Why a session's details are incomplete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionIssue {
    /// The file could not be opened or read.
    Unreadable,
    /// The first bytes held no record neati recognises.
    NoRecords,
    /// The read budget ran out; dates come from the file.
    NotRead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentSessionSummary {
    /// Opaque, stable reference for selection and `--only`.
    pub key: String,
    pub tool: AgentSessionTool,
    pub session_id: String,
    /// The working directory the session recorded first.
    pub cwd: Option<String>,
    /// The first prompt, capped. Shown locally only and never logged.
    pub title: Option<String>,
    /// Unix seconds.
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub started_at: Option<u64>,
    /// Unix seconds.
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub last_activity_at: Option<u64>,
    /// The dates come from the session's records rather than the file's.
    pub dates_from_records: bool,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub size_bytes: u64,
    pub file_count: u32,
    /// Codex keeps archived sessions apart.
    pub archived: bool,
    pub issue: Option<AgentSessionIssue>,
    /// Unix seconds after which the tool may delete the session by itself,
    /// when its retention is known.
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub deleted_after: Option<u64>,
    /// Whether neati holds a copy the person asked it to keep.
    pub kept: Option<KeptCopyState>,
}

/// How a kept copy compares with the session's file now (#588).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum KeptCopyState {
    /// The file has not changed since it was copied.
    Current,
    /// The session went on after the newest copy.
    Older,
}

/// Where a tool's session retention comes from (#588).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SessionRetentionSource {
    /// Nothing is set, so the tool's documented default applies.
    Default,
    /// The person's own settings file.
    Settings,
    /// Settings an organization manages.
    Managed,
    /// A setting exists but could not be read. No date is stated.
    Unreadable,
    /// The tool documents no deletion of its session files.
    NotDocumented,
}

/// How long a tool keeps sessions before it deletes them itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionRetention {
    pub days: Option<u32>,
    pub source: SessionRetentionSource,
}

/// A copy of one session in neati's own folder (#588).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct KeptSession {
    /// Opaque reference for restoring it.
    pub id: String,
    pub tool: AgentSessionTool,
    pub title: Option<String>,
    pub cwd: Option<String>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub last_activity_at: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub kept_at: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    /// The tool still has the session, here or where it moved it. Only a
    /// missing file says no.
    pub original_present: bool,
}

/// What keeping copies did. The tool's own files are never changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionKeepOutcome {
    pub kept: u32,
    /// A copy of these as they are now already existed.
    pub already_kept: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    pub failed: Vec<SessionKeepFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionKeepFailure {
    pub key: String,
    pub message: String,
}

/// One conversation held for one confirmed deletion (#588).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionDeletePreview {
    pub id: uuid::Uuid,
    pub key: String,
    pub tool: AgentSessionTool,
    pub session_id: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub last_activity_at: Option<u64>,
    pub files: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    pub kept: Option<KeptCopyState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionDeleteOutcome {
    pub files: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentSessionProject {
    /// Opaque group reference.
    pub key: String,
    pub cwd: Option<String>,
    pub display_name: String,
    pub folder: ProjectFolderState,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub total_bytes: u64,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub last_activity_at: Option<u64>,
    pub sessions: Vec<AgentSessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentSessionToolTotal {
    pub tool: AgentSessionTool,
    /// The tool's session folder exists on this Mac.
    pub present: bool,
    pub sessions: u32,
    pub files: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    pub retention: SessionRetention,
}

/// The read-only inventory (#508).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentSessionInventory {
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub observed_at: u64,
    pub projects: Vec<AgentSessionProject>,
    pub tools: Vec<AgentSessionToolTotal>,
    /// Copies in neati's own folder, newest first (#588).
    pub kept_copies: Vec<KeptSession>,
    /// A file cap or the read budget was reached.
    pub truncated: bool,
    pub cancelled: bool,
    pub incomplete_reasons: Vec<String>,
}

/// A likely secret shape found while preparing a bundle. Values are never
/// kept, only counted.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum SecretKind {
    /// `-----BEGIN … PRIVATE KEY-----`
    PrivateKey,
    /// `sk-ant-…`
    AnthropicKey,
    /// `sk-…`
    OpenaiStyleKey,
    /// `ghp_…`
    GithubToken,
    /// `github_pat_…`
    GithubFineGrainedToken,
    /// `AKIA…`
    AwsAccessKey,
    /// `xoxb-…` / `xoxp-…`
    SlackToken,
}

impl SecretKind {
    pub const ALL: [SecretKind; 7] = [
        SecretKind::PrivateKey,
        SecretKind::AnthropicKey,
        SecretKind::OpenaiStyleKey,
        SecretKind::GithubToken,
        SecretKind::GithubFineGrainedToken,
        SecretKind::AwsAccessKey,
        SecretKind::SlackToken,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SecretKind::PrivateKey => "private key block",
            SecretKind::AnthropicKey => "Anthropic key (sk-ant-)",
            SecretKind::OpenaiStyleKey => "API key (sk-)",
            SecretKind::GithubToken => "GitHub token (ghp_)",
            SecretKind::GithubFineGrainedToken => "GitHub token (github_pat_)",
            SecretKind::AwsAccessKey => "AWS access key (AKIA)",
            SecretKind::SlackToken => "Slack token (xoxb-/xoxp-)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SecretFinding {
    pub kind: SecretKind,
    pub count: u32,
}

/// A held export, before the person picks where it goes (#509).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionExportPreview {
    /// One-shot id the export submits.
    pub id: uuid::Uuid,
    pub sessions: u32,
    pub files: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    /// Counts per kind. Not empty means the person must confirm.
    pub findings: Vec<SecretFinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionExportOutcome {
    /// Where the bundle was written.
    pub path: String,
    pub sessions: u32,
    pub files: u32,
    /// Session bytes in the bundle, before compression.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub archive_bytes: u64,
    pub findings: Vec<SecretFinding>,
}

/// One session in a bundle that was read and verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionBundleEntry {
    pub tool: AgentSessionTool,
    pub session_id: String,
    pub original_cwd: Option<String>,
    pub files: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    /// Files that already exist here and would be kept, not replaced.
    pub existing_files: u32,
    /// Claude Code's folder for the files, when it is another project's than
    /// the recorded one.
    pub other_folder: Option<String>,
}

/// A recorded project folder and whether it exists on this Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionBundleProject {
    pub original_cwd: String,
    pub folder: ProjectFolderState,
    pub sessions: u32,
}

/// A verified bundle held for one import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionBundlePreview {
    pub id: uuid::Uuid,
    /// The bundle's file name, for display.
    pub name: String,
    pub neati_version: String,
    pub sessions: Vec<SessionBundleEntry>,
    pub projects: Vec<SessionBundleProject>,
}

/// Rewrite `from` to `to` in the imported sessions' `cwd` fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionRemap {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SessionImportOutcome {
    pub sessions: u32,
    pub written_files: u32,
    /// Files that already existed and were kept.
    pub kept_existing: Vec<String>,
    /// Files whose `cwd` fields were rewritten by a remap.
    pub rewritten_files: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(size_bytes: u64) -> AgentSessionSummary {
        AgentSessionSummary {
            key: "k".into(),
            tool: AgentSessionTool::Codex,
            session_id: "s".into(),
            cwd: None,
            title: None,
            started_at: Some(crate::ipc_numeric::MAX_SAFE_INTEGER),
            last_activity_at: None,
            dates_from_records: false,
            size_bytes,
            file_count: 1,
            archived: false,
            issue: None,
            deleted_after: None,
            kept: None,
        }
    }

    #[test]
    fn session_integers_beyond_javascript_precision_are_refused() {
        assert!(serde_json::to_string(&summary(crate::ipc_numeric::MAX_SAFE_INTEGER + 1)).is_err());
        let mut late = summary(1);
        late.last_activity_at = Some(crate::ipc_numeric::MAX_SAFE_INTEGER + 1);
        assert!(serde_json::to_string(&late).is_err());
        let json = serde_json::to_value(summary(crate::ipc_numeric::MAX_SAFE_INTEGER))
            .expect("safe integers serialize");
        assert_eq!(json["size_bytes"], crate::ipc_numeric::MAX_SAFE_INTEGER);
        assert_eq!(json["tool"], "codex");
    }

    #[test]
    fn every_byte_total_is_guarded() {
        let too_big = crate::ipc_numeric::MAX_SAFE_INTEGER + 1;
        let mut soon = summary(1);
        soon.deleted_after = Some(too_big);
        assert!(serde_json::to_string(&soon).is_err());
        let copy = |last_activity_at, kept_at, bytes| KeptSession {
            id: "c".into(),
            tool: AgentSessionTool::Claude,
            title: None,
            cwd: None,
            last_activity_at,
            kept_at,
            bytes,
            original_present: false,
        };
        assert!(serde_json::to_string(&copy(1, 1, 1)).is_ok());
        for refused in [
            copy(too_big, 1, 1),
            copy(1, too_big, 1),
            copy(1, 1, too_big),
        ] {
            assert!(serde_json::to_string(&refused).is_err());
        }
        let deleted = SessionDeleteOutcome {
            files: 1,
            bytes: too_big,
        };
        assert!(serde_json::to_string(&deleted).is_err());
        let kept = SessionKeepOutcome {
            kept: 1,
            already_kept: 0,
            bytes: too_big,
            failed: vec![],
        };
        assert!(serde_json::to_string(&kept).is_err());
        let tool = AgentSessionToolTotal {
            tool: AgentSessionTool::Claude,
            present: true,
            sessions: 1,
            files: 1,
            bytes: too_big,
            retention: SessionRetention {
                days: None,
                source: SessionRetentionSource::NotDocumented,
            },
        };
        assert!(serde_json::to_string(&tool).is_err());
        let project = AgentSessionProject {
            key: "p".into(),
            cwd: None,
            display_name: "p".into(),
            folder: ProjectFolderState::Unknown,
            total_bytes: too_big,
            last_activity_at: None,
            sessions: vec![],
        };
        assert!(serde_json::to_string(&project).is_err());
        let inventory = AgentSessionInventory {
            observed_at: too_big,
            projects: vec![],
            tools: vec![],
            kept_copies: vec![],
            truncated: false,
            cancelled: false,
            incomplete_reasons: vec![],
        };
        assert!(serde_json::to_string(&inventory).is_err());
        let preview = SessionExportPreview {
            id: uuid::Uuid::nil(),
            sessions: 1,
            files: 1,
            bytes: too_big,
            findings: vec![],
        };
        assert!(serde_json::to_string(&preview).is_err());
        let outcome = SessionExportOutcome {
            path: "/tmp/x".into(),
            sessions: 1,
            files: 1,
            bytes: 1,
            archive_bytes: too_big,
            findings: vec![],
        };
        assert!(serde_json::to_string(&outcome).is_err());
        let entry = SessionBundleEntry {
            tool: AgentSessionTool::Claude,
            session_id: "s".into(),
            original_cwd: None,
            files: 1,
            bytes: too_big,
            existing_files: 0,
            other_folder: None,
        };
        assert!(serde_json::to_string(&entry).is_err());
    }

    #[test]
    fn a_finding_is_a_kind_and_a_count() {
        let json = serde_json::to_value(SecretFinding {
            kind: SecretKind::AnthropicKey,
            count: 2,
        })
        .expect("serializes");
        assert_eq!(
            json,
            serde_json::json!({ "kind": "anthropic_key", "count": 2 })
        );
    }
}
