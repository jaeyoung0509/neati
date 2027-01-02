//! neati's platform layer: the native surfaces the runtime itself owns —
//! platform description and probing, user-root and known-folder resolution,
//! process control, bounded child execution, system actions, atomic file
//! replacement, and the Trash adapter — behind narrow ports.
//!
//! The desktop crate depends on this crate; this crate never depends on the
//! desktop crate or on Tauri. That direction is the point of the layer: a
//! module that owns WebView IPC, tray or window lifecycle, or desktop
//! composition lives in `neati-desktop`, and the platform facts a scan, a
//! service, or a future CLI all need live here.
//!
//! Two rules keep the layer honest:
//!
//! * Product semantics stay in `neati-core`. This crate asks for the
//!   capability snapshot and the platform vocabulary from there and adds the
//!   native probing that produces them.
//! * Windows behavior is described, not host-dependent. Where a rule can be
//!   expressed as a pure function of a stated [`path_algebra::PathFlavor`], it
//!   is, so a macOS runner asserts the same Windows rule a Windows runner does
//!   instead of only compiling it.
//!
//! Native code that belongs to a different bounded context stays with its
//! owner inside the desktop crate, because the boundary here is ownership, not
//! "no OS call outside this crate":
//!
//! * `ai_providers::credentials` — keychain and Windows Credential Manager.
//! * `safety::{tree_deleter, symlink, toctou}` — the handle-level identity and
//!   deletion-safety primitives, which belong to the safety layer that reasons
//!   about them.
//! * `scanner::size` — allocated-size measurement on Windows.
//! * `metrics`, `power`, `dev_ports`, `process_owner`, `diagnostics` — process
//!   and machine introspection for their own features.
//!
//! Moving those is separate work with its own invariants; claiming otherwise
//! would make this crate's boundary unverifiable.

pub mod app_facts;
pub mod artifact_ownership;
pub mod capabilities;
pub mod clock;
pub mod description;
pub mod dialogs;
pub mod environment;
pub mod file_ops;
pub mod file_share;
pub mod framework_metadata;
pub mod heat;
pub mod input_idle;
pub mod local_events;
pub mod login_item;
pub mod path_algebra;
pub mod paths;
pub mod process;
pub mod recycle_bin;
pub mod selector;
#[cfg(target_os = "macos")]
pub mod shared_blocks;
pub mod subprocess;
pub mod system_actions;
pub mod temporary_storage;
pub use capabilities::NativePlatformCapabilities;
pub use clock::{continuous_now, modified_seconds, unix_seconds, unix_timestamp};
pub use description::{
    EnvironmentFixture, EnvironmentShape, KnownFolder, PlatformEnvironment, ProfileShape,
    ToolResolution, VolumeIdentity,
};
pub use environment::{RuntimeEnvironment, SecurityPolicyState};
pub use path_algebra::PathFlavor;
pub use paths::{NativePlatformPaths, PlatformPathsProvider};
pub use process::{request_graceful_stop, terminate_process, GracefulStopOutcome, TerminationMode};
pub use recycle_bin::{
    MockRecycleBinBackend, NativeRecycleBinBackend, RecycleBinBackend, RecycleBinError,
    RecycleBinObservation,
};
pub use selector::{
    validate_pattern_syntax, ContinuationLost, PathSelector, SelectionFailure, SelectionPage,
    SelectorComponent, SelectorCursor, SelectorError, SELECTOR_PAGE_LIMIT,
};
pub use subprocess::{
    run_for_whole_output, run_for_whole_output_cancellable, run_with_timeout,
    run_with_timeout_cancellable, set_error_sink, SubprocessError,
};
pub use system_actions::{NativeSystemActions, SystemActionProvider};

use neati_core::domain::platform::PlatformCapabilities;

/// Narrow provider boundary for platform capability discovery.
///
/// More specific providers (paths, system actions, process lifecycle, and
/// filesystem safety) are separate traits, so no caller receives one object
/// that can do everything to a machine.
pub trait PlatformCapabilitiesProvider: Send + Sync {
    fn capabilities(&self) -> PlatformCapabilities;
}

pub(crate) fn digest_hex(bytes: impl AsRef<[u8]>) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bytes = bytes.as_ref();
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

pub mod open_files;

pub mod empty_trash;

pub mod removal;
pub use neati_core::domain::cleanup::RemovalError;
pub use removal::{MockRemovalBackend, NativeRemovalBackend, RemovalBackend};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{digest_hex, NativePlatformCapabilities, PathFlavor, PlatformCapabilitiesProvider};
    use neati_core::domain::platform::{PlatformCapabilities, PlatformFeatureStatus, PlatformKind};

    struct MockCapabilitiesProvider(PlatformCapabilities);

    impl PlatformCapabilitiesProvider for MockCapabilitiesProvider {
        fn capabilities(&self) -> PlatformCapabilities {
            self.0.clone()
        }
    }

    #[test]
    fn native_provider_reports_the_compiled_platform() {
        let capabilities = NativePlatformCapabilities::new(
            Arc::new(super::PlatformEnvironment::simulated(PathFlavor::current())),
            Arc::new(|_| true),
        )
        .capabilities();

        #[cfg(target_os = "macos")]
        assert_eq!(capabilities.platform, PlatformKind::Macos);
        #[cfg(target_os = "windows")]
        assert_eq!(capabilities.platform, PlatformKind::Windows);
        #[cfg(target_os = "linux")]
        assert_eq!(capabilities.platform, PlatformKind::Linux);
    }

    #[test]
    fn capability_provider_can_be_injected_with_a_deterministic_mock() {
        let provider = MockCapabilitiesProvider(PlatformCapabilities::windows());
        let capabilities = provider.capabilities();

        assert_eq!(capabilities.platform, PlatformKind::Windows);
        assert_eq!(
            capabilities.app_uninstall.status,
            PlatformFeatureStatus::Unavailable
        );
    }

    #[test]
    fn digest_hex_preserves_the_sha1_fingerprint_encoding() {
        use sha1::{Digest, Sha1};

        assert_eq!(
            digest_hex(Sha1::digest(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }
}
