//! What an agent's hook says, reduced to what neati may know (#613).
//!
//! The hook starts `Neati agent-event <tool> <pid>` with the agent's own JSON
//! on stdin. That JSON can hold the prompt and the answer, so this module
//! reads the few named fields and nothing else leaves the command.

pub mod owner_app;

use neati_core::domain::agent_waits::Signal;
use serde::{Deserialize, Serialize};

pub const SOCKET_FILE_NAME: &str = "agent-events.sock";
/// A prompt with pasted text is large, and it is dropped here.
pub const MAX_HOOK_INPUT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_FIELD_BYTES: usize = 4096;

/// One event on its way from the command to the running app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMessage {
    pub tool_id: String,
    pub session_id: String,
    pub signal: Signal,
    #[serde(default)]
    pub cwd: Option<String>,
    /// Only its modification time is ever read.
    #[serde(default)]
    pub transcript: Option<String>,
    #[serde(default)]
    pub pid: Option<u32>,
}

/// The fields neati reads. Serde skips every other one without keeping it.
#[derive(Deserialize)]
struct HookInput {
    hook_event_name: String,
    session_id: String,
    cwd: Option<String>,
    transcript_path: Option<String>,
    notification_type: Option<String>,
}

/// The message for one hook call, or nothing when it says nothing about
/// waiting.
pub fn from_hook(tool_id: &str, input: &[u8], pid: Option<u32>) -> Option<AgentMessage> {
    let tool = crate::agent_activity::hooks::HookedTool::from_id(tool_id)?;
    let input: HookInput = serde_json::from_slice(input).ok()?;
    let signal = match input.hook_event_name.as_str() {
        "Notification" => match input.notification_type.as_deref()? {
            "permission_prompt" => Signal::Approval,
            "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => Signal::Input,
            _ => return None,
        },
        "PermissionRequest" => Signal::Approval,
        "Stop" => Signal::Answered,
        "UserPromptSubmit" => Signal::Working,
        "SessionEnd" => Signal::Ended,
        _ => return None,
    };
    AgentMessage {
        tool_id: tool.id().to_string(),
        session_id: input.session_id,
        signal,
        cwd: input.cwd,
        transcript: input.transcript_path,
        pid,
    }
    .checked()
}

impl AgentMessage {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice::<Self>(bytes).ok()?.checked()
    }

    /// Any program of this person can write to the socket, so both ends check.
    fn checked(self) -> Option<Self> {
        let plain = |text: &str| text.len() <= MAX_FIELD_BYTES && !text.contains(char::is_control);
        let whole = |path: &Option<String>| {
            path.as_deref()
                .is_none_or(|path| plain(path) && std::path::Path::new(path).is_absolute())
        };
        (crate::agent_activity::hooks::HookedTool::from_id(&self.tool_id).is_some()
            && !self.session_id.trim().is_empty()
            && self.session_id.len() <= 256
            && plain(&self.session_id)
            && whole(&self.cwd)
            && whole(&self.transcript)
            && self
                .pid
                .is_none_or(|pid| pid > 1 && i32::try_from(pid).is_ok()))
        .then_some(self)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn hook(event: &str, more: &str) -> Vec<u8> {
        format!(
            r#"{{"session_id":"s1","transcript_path":"/h/.claude/p/s1.jsonl","cwd":"/h/work","hook_event_name":"{event}"{more}}}"#
        )
        .into_bytes()
    }

    #[test]
    fn each_event_becomes_one_plain_signal() {
        for (event, more, signal) in [
            (
                "Notification",
                r#","notification_type":"permission_prompt""#,
                Some(Signal::Approval),
            ),
            (
                "Notification",
                r#","notification_type":"elicitation_dialog""#,
                Some(Signal::Input),
            ),
            (
                "Notification",
                r#","notification_type":"idle_prompt""#,
                None,
            ),
            ("Notification", "", None),
            ("PermissionRequest", "", Some(Signal::Approval)),
            ("Stop", "", Some(Signal::Answered)),
            ("UserPromptSubmit", "", Some(Signal::Working)),
            ("SessionEnd", "", Some(Signal::Ended)),
            ("PreToolUse", "", None),
        ] {
            let message = from_hook("claude", &hook(event, more), Some(42));
            assert_eq!(
                message.map(|message| message.signal),
                signal,
                "{event}{more}"
            );
        }
        assert!(from_hook("cursor", &hook("Stop", ""), None).is_none());
        assert!(from_hook("claude", b"not json", None).is_none());
    }

    #[test]
    fn the_prompt_and_the_answer_never_leave_the_command() {
        let message = from_hook(
            "codex",
            &hook(
                "Stop",
                r#","prompt":"SECRET","last_assistant_message":"SECRET","message":"SECRET""#,
            ),
            Some(42),
        )
        .unwrap();
        let sent = serde_json::to_string(&message).unwrap();
        assert!(!sent.contains("SECRET"), "{sent}");
        assert_eq!(AgentMessage::parse(sent.as_bytes()), Some(message));
    }

    #[test]
    fn a_strange_message_is_dropped() {
        let good = from_hook("claude", &hook("Stop", ""), Some(42)).unwrap();
        for bad in [
            AgentMessage {
                tool_id: "other".into(),
                ..good.clone()
            },
            AgentMessage {
                session_id: " ".into(),
                ..good.clone()
            },
            AgentMessage {
                session_id: "a\nb".into(),
                ..good.clone()
            },
            AgentMessage {
                cwd: Some("relative".into()),
                ..good.clone()
            },
            AgentMessage {
                transcript: Some("../x".into()),
                ..good.clone()
            },
            AgentMessage {
                pid: Some(1),
                ..good.clone()
            },
        ] {
            let sent = serde_json::to_vec(&bad).unwrap();
            assert_eq!(AgentMessage::parse(&sent), None, "{bad:?}");
        }
    }
}
