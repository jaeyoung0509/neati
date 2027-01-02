//! What a run did, in the words every interface uses for it.

use crate::models::CleanStatus;

/// "3 items and part of 1 more". `None` when nothing went.
pub fn taken(whole: u64, partly: u64) -> Option<String> {
    Some(match (whole, partly) {
        (0, 0) => return None,
        (0, partly) => format!("part of {}", items(partly)),
        (whole, 0) => items(whole),
        (whole, partly) => format!("{} and part of {partly} more", items(whole)),
    })
}

/// How a unit that is still there ended, whole or in part.
pub const LEFT: [(CleanStatus, &str); 3] = [
    (CleanStatus::Partial, "Partly removed"),
    (CleanStatus::Skipped, "Left alone"),
    (CleanStatus::Failed, "Not removed"),
];

fn items(count: u64) -> String {
    format!("{count} {}", if count == 1 { "item" } else { "items" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_never_counted_as_a_whole_item() {
        assert_eq!(taken(0, 0), None);
        assert_eq!(taken(1, 0).unwrap(), "1 item");
        assert_eq!(taken(0, 1).unwrap(), "part of 1 item");
        assert_eq!(taken(3, 2).unwrap(), "3 items and part of 2 more");
    }

    #[test]
    fn everything_but_a_success_has_a_word() {
        for status in [
            CleanStatus::Partial,
            CleanStatus::Skipped,
            CleanStatus::Failed,
        ] {
            assert!(LEFT.iter().any(|(left, _)| *left == status));
        }
    }
}
