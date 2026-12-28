use serde::{Deserialize, Serialize};

/// A CLI tool whose configuration lives in one home dot-directory and can be
/// duplicated per account (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, and equivalents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AiProfileTool {
    Claude,
    Codex,
    Gemini,
    Opencode,
    Cursor,
}

impl AiProfileTool {
    pub const ALL: [Self; 5] = [
        Self::Claude,
        Self::Codex,
        Self::Gemini,
        Self::Opencode,
        Self::Cursor,
    ];

    /// The default profile directory name under the home folder.
    pub fn default_dir_name(self) -> &'static str {
        match self {
            Self::Claude => ".claude",
            Self::Codex => ".codex",
            Self::Gemini => ".gemini",
            Self::Opencode => ".opencode",
            Self::Cursor => ".cursor",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini / Antigravity",
            Self::Opencode => "OpenCode",
            Self::Cursor => "Cursor",
        }
    }
}

/// An extra profile directory the person confirmed for one tool.
///
/// It widens what neati *measures*, never what it may remove: only
/// observation-only catalog entries are projected onto it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
pub struct AiToolProfile {
    pub tool: AiProfileTool,
    /// Absolute path of the profile directory.
    pub path: String,
    /// The name the person chose for this account; without one, a name is
    /// derived from the folder.
    #[serde(default)]
    pub label: Option<String>,
}

/// The longest account label kept, in characters.
pub const MAX_PROFILE_LABEL_CHARS: usize = 24;

/// A label fit to show: no control characters, trimmed, bounded. Nothing left
/// means no label.
pub fn sanitize_profile_label(label: &str) -> Option<String> {
    let printable: String = label.chars().filter(|c| !c.is_control()).collect();
    let bounded: String = printable
        .trim()
        .chars()
        .take(MAX_PROFILE_LABEL_CHARS)
        .collect();
    let bounded = bounded.trim_end();
    (!bounded.is_empty()).then(|| bounded.to_string())
}

impl AiToolProfile {
    /// Whether both name the same folder for the same tool; the label is not
    /// part of what a profile is.
    pub fn same_folder(&self, other: &Self) -> bool {
        use std::path::Path;
        self.tool == other.tool && Path::new(self.path.trim()) == Path::new(other.path.trim())
    }
}

/// A directory that looks like another profile. A suggestion is only a hint
/// for Settings; it is measured only after the person adds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiToolProfileSuggestion {
    pub tool: AiProfileTool,
    pub path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_trimmed_printable_and_bounded() {
        assert_eq!(
            sanitize_profile_label("  Work\u{1b}[31m\n ").as_deref(),
            Some("Work[31m")
        );
        assert_eq!(sanitize_profile_label(" \t\n "), None);
        // Characters are counted, not bytes, and no trailing space is left.
        assert_eq!(
            sanitize_profile_label(&"가".repeat(30)).map(|label| label.chars().count()),
            Some(MAX_PROFILE_LABEL_CHARS)
        );
        assert_eq!(
            sanitize_profile_label("abcdefghijklmnopqrstuvw xyz").as_deref(),
            Some("abcdefghijklmnopqrstuvw")
        );
    }
}
