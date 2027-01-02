//! Outcomes the interfaces are tested with.

use crate::models::CleanStatus;

use super::ports::{CleanOutcome, CleanPreview, UnitOutcome};

/// One unit of every ending: a cache that went, one whose removal stopped
/// midway, a project that was left alone and one that could not be removed.
pub(crate) fn one_of_each() -> CleanOutcome {
    let unit = |name: &str, status, message: &str| UnitOutcome {
        reference: format!("ref:{name}"),
        name: name.to_string(),
        status,
        message: message.to_string(),
    };
    CleanOutcome {
        reclaimed_bytes: 1 << 30,
        units: vec![
            unit("gone", CleanStatus::Success, ""),
            unit("half", CleanStatus::Partial, "Stopped midway."),
            unit("kept", CleanStatus::Skipped, "A build is using it."),
            unit("stuck", CleanStatus::Failed, "Permission denied."),
        ],
    }
}

/// A run that removed everything `preview` chose.
pub(crate) fn all_gone(preview: &CleanPreview) -> CleanOutcome {
    CleanOutcome {
        reclaimed_bytes: preview.total_bytes,
        units: preview
            .chosen
            .iter()
            .map(|unit| UnitOutcome::of(unit, CleanStatus::Success, ""))
            .collect(),
    }
}
