//! Sending picked files from this Mac over one expiring link (#580).
//!
//! These are the rules of a share, with no socket, file or process in them:
//! which terms a person may choose, what the link's secret is, which request
//! names which file, which bytes a request may have, and how downloads count
//! against the cap. The listener and the tunnel live in `neati-platform`; the
//! workflow that asks the person lives in the desktop crate.
//!
//! A request can only ever name a file by its position in the share. No path,
//! file name or folder is read from a request for one.
//!
//! [`inbox`] holds the rules of the other direction (#636): one folder that
//! takes files in over an expiring link. There a name does come from the other
//! side; [`names::received_name`] turns it into one plain file name.

pub mod http;
pub mod inbox;
pub mod ledger;
pub mod names;
pub mod page;
pub mod receive_page;
pub mod token;

use serde::{Deserialize, Serialize};

pub use http::{ByteRange, Method, RequestHead, Route};
pub use ledger::{DownloadLedger, DownloadRefusal};
pub use token::ShareToken;

/// Files one share may hold.
pub const MAX_FILES: usize = 20;
/// Lifetimes a person may choose, in minutes. The last one is the hard limit.
pub const LIFETIME_MINUTES: [u32; 4] = [15, 60, 240, 1440];
/// Downloads per file a person may choose.
pub const DOWNLOAD_LIMITS: [u32; 3] = [1, 5, 25];

/// Who can reach a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ShareReach {
    /// Devices on the network this Mac is connected to.
    LocalNetwork,
    /// Anyone on the internet who has the link, through a tunnel.
    Public,
}

/// Why a share is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ShareEnd {
    /// The person stopped it, or quit neati.
    Stopped,
    /// Its time ran out.
    Expired,
    /// The tunnel program ended, so the public address is gone.
    TunnelEnded,
}

/// What a person chose for one share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ShareTerms {
    pub reach: ShareReach,
    pub lifetime_minutes: u32,
    /// Downloads allowed per file.
    pub max_downloads: u32,
}

impl ShareTerms {
    /// Terms outside the offered choices are refused, never clamped: a share
    /// must run on exactly what its confirmation said.
    pub fn validate(&self) -> Result<(), String> {
        if !LIFETIME_MINUTES.contains(&self.lifetime_minutes) {
            return Err("Choose one of the offered lifetimes.".to_string());
        }
        if !DOWNLOAD_LIMITS.contains(&self.max_downloads) {
            return Err("Choose one of the offered download limits.".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_offered_terms_are_accepted() {
        let terms = ShareTerms {
            reach: ShareReach::Public,
            lifetime_minutes: 60,
            max_downloads: 5,
        };
        assert_eq!(terms.validate(), Ok(()));
        for lifetime_minutes in [0, 14, 1441, u32::MAX] {
            assert!(ShareTerms {
                lifetime_minutes,
                ..terms
            }
            .validate()
            .is_err());
        }
        for max_downloads in [0, 26, u32::MAX] {
            assert!(ShareTerms {
                max_downloads,
                ..terms
            }
            .validate()
            .is_err());
        }
    }
}
