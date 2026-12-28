//! Counting one file's downloads against its cap.
//!
//! A request that begins at the first byte starts a download and uses one of
//! the allowed ones. A request that begins later continues an interrupted
//! download and uses none. Every byte, of either kind, is charged to one
//! budget: the started downloads times the size, plus [`RESEND_BYTES`] each
//! for bytes that left this Mac and never reached the recipient. So a resume
//! works, and a request for "everything but the first byte" does not hand out
//! another copy of a large file. A file smaller than the allowance can be
//! fetched about twice per download; the cap limits spread and traffic, and
//! the link stays the authorization.

/// Bytes one download may send again. Sockets and the tunnel take in several
/// megabytes a broken connection never delivers.
pub const RESEND_BYTES: u64 = 16 * 1024 * 1024;

/// Why a request gets no bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadRefusal {
    LimitReached,
}

#[derive(Debug, Clone)]
pub struct DownloadLedger {
    limit: u32,
    size: u64,
    started: u32,
    completed: u32,
    /// Bytes sent, and bytes promised to running requests.
    booked: u64,
}

impl DownloadLedger {
    pub fn new(limit: u32, size: u64) -> Self {
        Self {
            limit,
            size,
            started: 0,
            completed: 0,
            booked: 0,
        }
    }

    fn budget(&self) -> u64 {
        let each = self.size.saturating_add(self.size.min(RESEND_BYTES));
        each.saturating_mul(u64::from(self.started))
    }

    /// Books `length` bytes from `start`, or refuses.
    pub fn admit(&mut self, start: u64, length: u64) -> Result<(), DownloadRefusal> {
        let booked = self.booked.saturating_add(length);
        if start == 0 {
            if self.started >= self.limit {
                return Err(DownloadRefusal::LimitReached);
            }
            self.started += 1;
        } else if booked > self.budget() {
            return Err(DownloadRefusal::LimitReached);
        }
        self.booked = booked;
        Ok(())
    }

    /// Closes a booked request once `sent` of its bytes went out; the rest is
    /// given back.
    pub fn settle(&mut self, start: u64, length: u64, sent: u64) {
        self.booked = self
            .booked
            .saturating_sub(length.saturating_sub(sent.min(length)));
        if sent >= length && start.saturating_add(length) >= self.size {
            self.completed = self.completed.saturating_add(1);
        }
    }

    /// Downloads begun, out of the limit.
    pub fn started(&self) -> u32 {
        self.started
    }

    /// Downloads sent through to the last byte. Asking for the end again does
    /// not make more of them than were begun.
    pub fn completed(&self) -> u32 {
        self.completed.min(self.started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_counts_downloads_that_begin_at_the_first_byte() {
        let mut ledger = DownloadLedger::new(2, 100);
        assert_eq!(ledger.admit(0, 100), Ok(()));
        ledger.settle(0, 100, 100);
        assert_eq!(ledger.admit(0, 100), Ok(()));
        ledger.settle(0, 100, 30);
        assert_eq!(ledger.admit(0, 100), Err(DownloadRefusal::LimitReached));
        assert_eq!((ledger.started(), ledger.completed()), (2, 1));
    }

    #[test]
    fn an_interrupted_download_resumes_without_using_another() {
        let mut ledger = DownloadLedger::new(1, 100);
        ledger.admit(0, 100).unwrap();
        ledger.settle(0, 100, 10);
        // A flaky connection breaks off again and again; only bytes that went
        // out are counted, so the last piece still arrives.
        for start in [10, 20, 30, 40, 50, 60, 70, 80] {
            assert_eq!(ledger.admit(start, 100 - start), Ok(()), "from {start}");
            ledger.settle(start, 100 - start, 10);
        }
        assert_eq!(ledger.admit(90, 10), Ok(()));
        ledger.settle(90, 10, 10);
        assert_eq!((ledger.started(), ledger.completed()), (1, 1));
    }

    #[test]
    fn a_range_that_skips_the_first_byte_cannot_go_around_the_cap() {
        let size = 10 * RESEND_BYTES;
        let mut ledger = DownloadLedger::new(1, size);
        let refused = Err(DownloadRefusal::LimitReached);
        assert_eq!(ledger.admit(1, size - 1), refused, "nothing was started");
        ledger.admit(0, size).unwrap();
        assert_eq!(ledger.admit(1, size - 1), refused, "while the first runs");
        ledger.settle(0, size, size);
        assert_eq!(ledger.admit(1, size - 1), refused, "after it was sent");
        // Pieces add up to the allowance for lost bytes and no further.
        for piece in 0..16 {
            let start = size - RESEND_BYTES + piece * RESEND_BYTES / 16;
            assert_eq!(ledger.admit(start, RESEND_BYTES / 16), Ok(()));
            ledger.settle(start, RESEND_BYTES / 16, RESEND_BYTES / 16);
        }
        assert_eq!(ledger.admit(size - 1, 1), refused);
        assert_eq!((ledger.started(), ledger.completed()), (1, 1));
    }

    #[test]
    fn a_large_download_that_broke_off_can_be_finished() {
        let size = 10 * RESEND_BYTES;
        let mut ledger = DownloadLedger::new(1, size);
        ledger.admit(0, size).unwrap();
        // More left this Mac than arrived.
        ledger.settle(0, size, size / 2);
        let arrived = size / 2 - RESEND_BYTES / 2;
        assert_eq!(ledger.admit(arrived, size - arrived), Ok(()));
    }

    #[test]
    fn an_empty_file_still_counts() {
        let mut ledger = DownloadLedger::new(1, 0);
        ledger.admit(0, 0).unwrap();
        ledger.settle(0, 0, 0);
        assert_eq!((ledger.started(), ledger.completed()), (1, 1));
        assert!(ledger.admit(0, 0).is_err());
    }
}
