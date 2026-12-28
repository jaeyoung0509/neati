//! When a tool deletes its own old sessions (#588).
//!
//! Claude Code documents `cleanupPeriodDays`: transcripts older than that many
//! days go, 30 when nothing is set, and never fewer than one
//! (<https://code.claude.com/docs/en/settings>). neati reads that one number
//! from the managed settings and the person's own settings file and drops the
//! rest of the document at once. A setting it cannot read gives no date.
//!
//! Codex documents no such setting for its session files, so nothing is said
//! about when one goes.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::models::{AgentSessionTool, SessionRetention, SessionRetentionSource};

use super::SessionRoots;

const CLAUDE_DEFAULT_DAYS: u32 = 30;
const MANAGED_FOLDER: &str = "/Library/Application Support/ClaudeCode";
/// A settings file larger than this is not one.
const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;
const MAX_MANAGED_FILES: usize = 64;
const DAY: u64 = 86_400;

/// The files that can set Claude Code's retention for this person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionSources {
    pub claude_settings: Option<PathBuf>,
    pub managed_folder: Option<PathBuf>,
}

impl RetentionSources {
    pub fn native(roots: &SessionRoots) -> Self {
        Self {
            claude_settings: roots
                .claude_projects
                .parent()
                .map(|folder| folder.join("settings.json")),
            managed_folder: cfg!(target_os = "macos").then(|| PathBuf::from(MANAGED_FOLDER)),
        }
    }
}

enum Setting {
    Absent,
    Days(u32),
    Unreadable,
}

pub fn retention(tool: AgentSessionTool, sources: &RetentionSources) -> SessionRetention {
    let stated = |days, source| SessionRetention {
        days: Some(days),
        source,
    };
    let unknown = |source| SessionRetention { days: None, source };
    if tool == AgentSessionTool::Codex {
        return unknown(SessionRetentionSource::NotDocumented);
    }
    let managed = sources
        .managed_folder
        .as_deref()
        .map_or(Setting::Absent, managed_setting);
    match managed {
        Setting::Days(days) => return stated(days, SessionRetentionSource::Managed),
        Setting::Unreadable => return unknown(SessionRetentionSource::Unreadable),
        Setting::Absent => {}
    }
    match sources
        .claude_settings
        .as_deref()
        .map_or(Setting::Unreadable, read_setting)
    {
        Setting::Days(days) => stated(days, SessionRetentionSource::Settings),
        Setting::Absent => stated(CLAUDE_DEFAULT_DAYS, SessionRetentionSource::Default),
        Setting::Unreadable => unknown(SessionRetentionSource::Unreadable),
    }
}

/// The day a file last changed at `modified` may be deleted.
pub fn deleted_after(retention: &SessionRetention, modified: Option<u64>) -> Option<u64> {
    let days = u64::from(retention.days?);
    modified?.checked_add(days.checked_mul(DAY)?)
}

/// `managed-settings.json`, then the drop-ins in name order; the last one that
/// states a value decides.
fn managed_setting(folder: &Path) -> Setting {
    let mut files = vec![folder.join("managed-settings.json")];
    if let Ok(entries) = std::fs::read_dir(folder.join("managed-settings.d")) {
        let mut drop_ins: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .collect();
        if drop_ins.len() > MAX_MANAGED_FILES {
            return Setting::Unreadable;
        }
        drop_ins.sort();
        files.extend(drop_ins);
    }
    let mut decided = Setting::Absent;
    for file in files {
        match read_setting(&file) {
            Setting::Absent => {}
            Setting::Unreadable => return Setting::Unreadable,
            days => decided = days,
        }
    }
    decided
}

/// Reads one number out of a settings file. A person may keep the file as a
/// link into their dotfiles; reading through it changes nothing.
fn read_setting(path: &Path) -> Setting {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Setting::Absent,
        Err(_) => return Setting::Unreadable,
    };
    if !file
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_SETTINGS_BYTES)
    {
        return Setting::Unreadable;
    }
    #[derive(serde::Deserialize)]
    struct Document {
        #[serde(rename = "cleanupPeriodDays")]
        cleanup_period_days: Option<serde_json::Value>,
    }
    let mut text = String::new();
    if file
        .take(MAX_SETTINGS_BYTES)
        .read_to_string(&mut text)
        .is_err()
    {
        return Setting::Unreadable;
    }
    match serde_json::from_str::<Document>(&text) {
        Ok(Document {
            cleanup_period_days: None,
        }) => Setting::Absent,
        Ok(Document {
            cleanup_period_days: Some(value),
        }) => value
            .as_u64()
            .and_then(|days| u32::try_from(days).ok())
            .filter(|days| *days >= 1)
            .map_or(Setting::Unreadable, Setting::Days),
        Err(_) => Setting::Unreadable,
    }
}
