//! What a disk alert says, and when. Pure: the readings are arguments.

use neati_core::byte_format::format_bytes;
use serde::{Deserialize, Serialize};

/// What was already said, kept across restarts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskAlertState {
    /// The limit this shortage was announced for. `None` while there is room.
    pub said_below: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskAlert {
    pub title: String,
    pub body: String,
}

/// How much room must come back before a new shortage is news. Free space
/// moves by itself, and a reading that hovers at the limit is one shortage.
fn recovered_at(limit: u64) -> u64 {
    limit.saturating_add(limit / 4)
}

/// One check. `ready` is what the last scan found ready to clean, when known.
pub fn check(
    free: u64,
    limit: u64,
    ready: Option<u64>,
    state: DiskAlertState,
) -> (Option<DiskAlert>, DiskAlertState) {
    if free >= recovered_at(limit) {
        return (None, DiskAlertState::default());
    }
    // A limit the person lowered since is a new question; a raised one is not.
    let said = state.said_below.is_some_and(|said| said <= limit);
    if free >= limit || said {
        return (None, state);
    }
    let body = match ready.filter(|bytes| *bytes > 0) {
        Some(bytes) => format!(
            "{} was ready to clean at the last scan. Open neati to clean it.",
            format_bytes(bytes)
        ),
        None => "Open neati to see what can go.".to_string(),
    };
    (
        Some(DiskAlert {
            title: format!("{} free on this Mac", format_bytes(free)),
            body,
        }),
        DiskAlertState {
            said_below: Some(limit),
        },
    )
}
