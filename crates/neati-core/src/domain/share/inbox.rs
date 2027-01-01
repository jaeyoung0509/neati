//! What one inbox takes in (#636).
//!
//! Anyone with the link can send, so an inbox is bounded as a whole: how many
//! files, how many bytes, and how much of the disk has to stay free whatever is
//! on its way. An upload is booked at its declared length before a byte of it
//! is read, and one that breaks off gives its booking back.

use super::LIFETIME_MINUTES;

/// Files one inbox takes.
pub const MAX_RECEIVED_FILES: u32 = 200;
/// Bytes one inbox takes, over all files.
pub const MAX_RECEIVED_BYTES: u64 = 50 * 1024 * 1024 * 1024;
/// Bytes of the disk an inbox never uses.
pub const KEEP_FREE_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// Lifetimes outside the offered choices are refused, never clamped.
pub fn validate_lifetime(minutes: u32) -> Result<(), String> {
    if LIFETIME_MINUTES.contains(&minutes) {
        Ok(())
    } else {
        Err("Choose one of the offered lifetimes.".to_string())
    }
}

/// Why an upload is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxRefusal {
    TooManyFiles,
    TooManyBytes,
    DiskFull,
}

impl InboxRefusal {
    /// What the sender is told. It says nothing about this Mac but that.
    pub fn message(self) -> &'static str {
        match self {
            Self::TooManyFiles => "This link has taken as many files as it can.",
            Self::TooManyBytes => "This file is larger than this link still takes.",
            Self::DiskFull => "There is not enough free space for this file.",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InboxLedger {
    files: u32,
    bytes: u64,
    /// Booked bytes that are not on the disk yet.
    awaited: u64,
}

impl InboxLedger {
    /// Books one file of `length` bytes while the disk has `free` bytes left.
    pub fn admit(&mut self, length: u64, free: u64) -> Result<(), InboxRefusal> {
        if self.files >= MAX_RECEIVED_FILES {
            return Err(InboxRefusal::TooManyFiles);
        }
        if length > self.bytes_left() {
            return Err(InboxRefusal::TooManyBytes);
        }
        let needed = length
            .saturating_add(self.awaited)
            .saturating_add(KEEP_FREE_BYTES);
        if needed > free {
            return Err(InboxRefusal::DiskFull);
        }
        self.files += 1;
        self.bytes += length;
        self.awaited += length;
        Ok(())
    }

    /// `length` booked bytes reached the disk.
    pub fn wrote(&mut self, length: u64) {
        self.awaited = self.awaited.saturating_sub(length);
    }

    /// Gives back an upload of `length` that broke off after `written` bytes.
    pub fn give_back(&mut self, length: u64, written: u64) {
        self.files = self.files.saturating_sub(1);
        self.bytes = self.bytes.saturating_sub(length);
        self.awaited = self
            .awaited
            .saturating_sub(length.saturating_sub(written.min(length)));
    }

    pub fn bytes_left(&self) -> u64 {
        MAX_RECEIVED_BYTES.saturating_sub(self.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn files_and_bytes_are_bounded_over_the_whole_inbox() {
        let mut ledger = InboxLedger::default();
        for _ in 0..MAX_RECEIVED_FILES {
            assert_eq!(ledger.admit(0, u64::MAX), Ok(()));
        }
        assert_eq!(ledger.admit(0, u64::MAX), Err(InboxRefusal::TooManyFiles));

        let mut ledger = InboxLedger::default();
        ledger.admit(MAX_RECEIVED_BYTES - 1, u64::MAX).unwrap();
        assert_eq!(ledger.admit(2, u64::MAX), Err(InboxRefusal::TooManyBytes));
        assert_eq!(ledger.admit(1, u64::MAX), Ok(()));
        assert_eq!(
            InboxLedger::default().admit(u64::MAX, u64::MAX),
            Err(InboxRefusal::TooManyBytes)
        );
    }

    #[test]
    fn free_space_counts_what_is_still_on_its_way() {
        let mut ledger = InboxLedger::default();
        assert_eq!(ledger.admit(3 * GIB, 7 * GIB), Err(InboxRefusal::DiskFull));
        assert_eq!(ledger.admit(3 * GIB, 9 * GIB), Ok(()));
        // The first is not written yet, so the disk still reports 9 GiB.
        assert_eq!(ledger.admit(2 * GIB, 9 * GIB), Err(InboxRefusal::DiskFull));
        ledger.wrote(3 * GIB);
        assert_eq!(ledger.admit(GIB, 6 * GIB), Ok(()));
    }

    #[test]
    fn an_upload_that_broke_off_gives_its_place_back() {
        let mut ledger = InboxLedger::default();
        for _ in 0..MAX_RECEIVED_FILES * 2 {
            ledger.admit(GIB, 6 * GIB).unwrap();
            ledger.wrote(GIB / 4);
            ledger.give_back(GIB, GIB / 4);
        }
        assert_eq!(ledger.bytes_left(), MAX_RECEIVED_BYTES);
        assert_eq!(ledger.admit(GIB, 6 * GIB), Ok(()));
    }

    #[test]
    fn only_the_offered_lifetimes_are_accepted() {
        assert!(validate_lifetime(60).is_ok());
        assert!(validate_lifetime(0).is_err() && validate_lifetime(61).is_err());
    }
}
