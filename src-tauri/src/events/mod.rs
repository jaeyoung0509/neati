//! Tauri transport adapters for the events the application services emit.
//!
//! An application service states what happened and stops there: cleanup and
//! scan progress arrive as `neati-core` sinks, reviewed-storage and provider
//! progress as the sinks in [`crate::services::progress`]. The adapters here
//! are the only code that knows the transport is a Tauri `Channel` or the
//! notification plugin, which is what keeps the framework out of every service
//! and lets a service be exercised without a Tauri runtime.

pub mod agent_waits;
pub mod ai;
pub mod cleanup;
pub mod navigation;
pub mod notifications;
pub mod one_button;
pub mod scan;
pub mod storage;
