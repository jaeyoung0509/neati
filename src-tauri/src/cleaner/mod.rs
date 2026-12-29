pub mod executor;
pub(crate) mod history;
pub mod owner_providers;
pub mod process_guard;
pub mod providers;

pub use executor::CleanExecutor;
#[cfg(target_os = "macos")]
pub(crate) use owner_providers::homebrew_cleanup::trusted_brew;
pub use owner_providers::{
    OwnerProviderRegistry, OwnerScan, OwnerScanContext, OwnerScopedProvider, ProcessView,
};
pub use process_guard::SysinfoProcessProbe;
pub use providers::{LifecycleProvider, LifecycleProviderRegistry};
