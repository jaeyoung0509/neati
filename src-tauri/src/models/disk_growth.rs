//! How the disk changed between two recorded scans (#589).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DiskGrowth {
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub since: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub until: u64,
    pub days: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub free_before: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub free_after: u64,
    /// The locations that grew by a notable amount, largest first.
    pub grown: Vec<LocationGrowth>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct LocationGrowth {
    pub signature_id: String,
    pub name: String,
    pub description: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub grown_by: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_numeric::MAX_SAFE_INTEGER;

    fn growth(bytes: u64) -> DiskGrowth {
        DiskGrowth {
            since: 1,
            until: 2,
            days: 7,
            free_before: MAX_SAFE_INTEGER,
            free_after: 1,
            grown: vec![LocationGrowth {
                signature_id: "ai.codex.cache".into(),
                name: "Codex".into(),
                description: String::new(),
                bytes,
                grown_by: 1,
            }],
        }
    }

    #[test]
    fn growth_crosses_ipc_only_in_the_safe_integer_range() {
        let json = serde_json::to_value(growth(MAX_SAFE_INTEGER)).unwrap();
        assert_eq!(json["grown"][0]["bytes"], MAX_SAFE_INTEGER);
        assert!(serde_json::to_string(&growth(MAX_SAFE_INTEGER + 1)).is_err());
    }
}
