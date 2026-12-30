//! Reviewed-storage progress adapted onto a Tauri `Channel`.

use tauri::ipc::Channel;

use crate::models::TemporaryStorageEvent;
use crate::models::{
    DeveloperArtifactScanEvent, DiskMapProgress, IdenticalSearchProgress, LargeFileScanEvent,
};
use crate::services::progress::TemporaryStorageSink;
use crate::services::progress::{
    DeveloperArtifactScanSink, DiskMapSink, IdenticalSearchSink, LargeFileScanSink,
};

pub struct TauriTemporaryStorageProgress {
    channel: Channel<TemporaryStorageEvent>,
}
impl TauriTemporaryStorageProgress {
    pub fn new(channel: Channel<TemporaryStorageEvent>) -> Self {
        Self { channel }
    }
}
impl TemporaryStorageSink for TauriTemporaryStorageProgress {
    fn emit(&self, event: TemporaryStorageEvent) {
        let _ = self.channel.send(event);
    }
}

pub struct TauriIdenticalSearchProgress {
    channel: Channel<IdenticalSearchProgress>,
}

impl TauriIdenticalSearchProgress {
    pub fn new(channel: Channel<IdenticalSearchProgress>) -> Self {
        Self { channel }
    }
}

impl IdenticalSearchSink for TauriIdenticalSearchProgress {
    fn emit(&self, progress: IdenticalSearchProgress) {
        let _ = self.channel.send(progress);
    }
}

pub struct TauriDiskMapProgress {
    channel: Channel<DiskMapProgress>,
}

impl TauriDiskMapProgress {
    pub fn new(channel: Channel<DiskMapProgress>) -> Self {
        Self { channel }
    }
}

impl DiskMapSink for TauriDiskMapProgress {
    fn emit(&self, progress: DiskMapProgress) {
        let _ = self.channel.send(progress);
    }
}

/// Forwards large-file scan progress to the channel the WebView owns.
pub struct TauriLargeFileScanProgress {
    channel: Channel<LargeFileScanEvent>,
}

impl TauriLargeFileScanProgress {
    pub fn new(channel: Channel<LargeFileScanEvent>) -> Self {
        Self { channel }
    }
}

impl LargeFileScanSink for TauriLargeFileScanProgress {
    fn emit(&self, event: LargeFileScanEvent) {
        let _ = self.channel.send(event);
    }
}

/// Forwards developer-artifact scan progress to the channel the WebView owns.
pub struct TauriDeveloperArtifactProgress {
    channel: Channel<DeveloperArtifactScanEvent>,
}

impl TauriDeveloperArtifactProgress {
    pub fn new(channel: Channel<DeveloperArtifactScanEvent>) -> Self {
        Self { channel }
    }
}

impl DeveloperArtifactScanSink for TauriDeveloperArtifactProgress {
    fn emit(&self, event: DeveloperArtifactScanEvent) {
        let _ = self.channel.send(event);
    }
}
