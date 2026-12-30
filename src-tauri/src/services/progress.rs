//! Progress sinks the application services emit into.
//!
//! Cleanup and scan events are domain events, so their sinks are defined in
//! `neati_core` next to the events themselves. The reviewed-storage and
//! provider-usage events are desktop DTOs, so their sinks live here.
//!
//! A service emits a domain event and stops there; only [`crate::events`]
//! knows the transport is a Tauri `Channel`.

use crate::models::{
    AiProviderUsage, DeveloperArtifactScanEvent, DiskMapProgress, IdenticalSearchProgress,
    LargeFileScanEvent,
};
use neati_core::application::dto::temporary_storage::TemporaryStorageEvent;

pub trait TemporaryStorageSink: Send + Sync {
    fn emit(&self, event: TemporaryStorageEvent);
}
impl<F: Fn(TemporaryStorageEvent) + Send + Sync> TemporaryStorageSink for F {
    fn emit(&self, event: TemporaryStorageEvent) {
        self(event);
    }
}

pub trait IdenticalSearchSink: Send + Sync {
    fn emit(&self, progress: IdenticalSearchProgress);
}
impl<F: Fn(IdenticalSearchProgress) + Send + Sync> IdenticalSearchSink for F {
    fn emit(&self, progress: IdenticalSearchProgress) {
        self(progress);
    }
}

pub trait DiskMapSink: Send + Sync {
    fn emit(&self, progress: DiskMapProgress);
}
impl<F: Fn(DiskMapProgress) + Send + Sync> DiskMapSink for F {
    fn emit(&self, progress: DiskMapProgress) {
        self(progress);
    }
}

pub trait LargeFileScanSink: Send + Sync {
    fn emit(&self, event: LargeFileScanEvent);
}

pub trait DeveloperArtifactScanSink: Send + Sync {
    fn emit(&self, event: DeveloperArtifactScanEvent);
}

pub trait ProviderUsageSink: Send + Sync {
    fn emit(&self, usage: AiProviderUsage);
}

impl<F> LargeFileScanSink for F
where
    F: Fn(LargeFileScanEvent) + Send + Sync,
{
    fn emit(&self, event: LargeFileScanEvent) {
        self(event);
    }
}

impl<F> DeveloperArtifactScanSink for F
where
    F: Fn(DeveloperArtifactScanEvent) + Send + Sync,
{
    fn emit(&self, event: DeveloperArtifactScanEvent) {
        self(event);
    }
}

impl<F> ProviderUsageSink for F
where
    F: Fn(AiProviderUsage) + Send + Sync,
{
    fn emit(&self, usage: AiProviderUsage) {
        self(usage);
    }
}
