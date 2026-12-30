//! Sharing blocks between files is offered on macOS only (#616).

use std::sync::Arc;

use super::progress::IdenticalSearchSink;
use crate::models::{IdenticalReport, SharedOutcome};

const UNAVAILABLE: &str = "Only macOS can store identical files once.";

#[derive(Default)]
pub struct IdenticalFiles;

impl IdenticalFiles {
    pub async fn find(
        self: &Arc<Self>,
        _progress: Arc<dyn IdenticalSearchSink>,
    ) -> Result<IdenticalReport, String> {
        Err(UNAVAILABLE.to_string())
    }

    pub fn cancel(&self) {}

    pub fn share(&self, _id: &str) -> Result<SharedOutcome, String> {
        Err(UNAVAILABLE.to_string())
    }
}
