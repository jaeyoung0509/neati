use std::path::Path;
use std::sync::{Arc, OnceLock};

use neati_core::domain::app_names;

use crate::applications::installed::InstalledApps;
use crate::cache_providers::{CacheProviderRegistry, CacheProviderScanner};
use crate::cleaner::{LifecycleProviderRegistry, OwnerProviderRegistry};
use crate::models::{
    CancellationProbe, ScanEvent, ScanItem, ScanProgressSink, ScanRequest, ScanResult, Signature,
};
use crate::scanner::{coverage, ScanEngine, ScanSources, SCAN_INCOMPLETE};
use crate::services::app_identities::AppIdentities;
use crate::signatures::SignatureRegistry;
use neati_platform::PlatformEnvironment;

/// Application service responsible for running framework-independent system cleanup scans.
///
/// Encapsulates the signature catalog and environment description. Receives neutral
/// progress sinks and cancellation probes rather than desktop UI framework channels.
pub struct ScanService {
    registry: Arc<SignatureRegistry>,
    lifecycle_providers: Arc<LifecycleProviderRegistry>,
    owner_providers: Arc<OwnerProviderRegistry>,
    cache_providers: Arc<dyn CacheProviderScanner>,
    environment: Arc<PlatformEnvironment>,
    /// What the apps on this Mac are called. Without it, only well-known apps
    /// have their name.
    apps: Option<Arc<AppIdentities>>,
}

impl ScanService {
    pub fn new(
        registry: Arc<SignatureRegistry>,
        lifecycle_providers: Arc<LifecycleProviderRegistry>,
        owner_providers: Arc<OwnerProviderRegistry>,
        environment: Arc<PlatformEnvironment>,
    ) -> Self {
        Self::new_with_cache_providers(
            registry,
            lifecycle_providers,
            owner_providers,
            Arc::new(CacheProviderRegistry),
            environment,
        )
    }

    pub(crate) fn new_with_cache_providers(
        registry: Arc<SignatureRegistry>,
        lifecycle_providers: Arc<LifecycleProviderRegistry>,
        owner_providers: Arc<OwnerProviderRegistry>,
        cache_providers: Arc<dyn CacheProviderScanner>,
        environment: Arc<PlatformEnvironment>,
    ) -> Self {
        Self {
            registry,
            lifecycle_providers,
            owner_providers,
            cache_providers,
            environment,
            apps: None,
        }
    }

    pub fn with_app_names(mut self, apps: Arc<AppIdentities>) -> Self {
        self.apps = Some(apps);
        self
    }

    /// Executes a scan synchronously using the provided request, progress sink, and cancellation probe.
    pub fn scan(
        &self,
        request: &ScanRequest,
        progress: &dyn ScanProgressSink,
        cancellation: &dyn CancellationProbe,
    ) -> ScanResult {
        let names = FolderNames::new(&self.registry, self.apps.as_deref());
        let mut result = ScanEngine::scan_with_cache_providers(
            &ScanSources {
                registry: &self.registry,
                lifecycle_providers: &self.lifecycle_providers,
                owner_providers: &self.owner_providers,
                environment: &self.environment,
            },
            self.cache_providers.as_ref(),
            request,
            cancellation,
            &crate::applications::RunningApplications::probe,
            |event| {
                progress.emit(match event {
                    ScanEvent::ItemFound { mut item } => {
                        names.apply(&mut item);
                        ScanEvent::ItemFound { item }
                    }
                    ScanEvent::Finished { mut result } => {
                        names.apply_all(&mut result);
                        ScanEvent::Finished { result }
                    }
                    other => other,
                });
            },
        );
        names.apply_all(&mut result);
        result
    }

    pub fn merge_slices(&self, slices: &[ScanResult]) -> Option<ScanResult> {
        ScanEngine::merge_slices(&self.registry, &self.environment, slices)
    }
}

/// Calls a row by its app where the scan could only name the folder, and says
/// which app that is (#643).
///
/// This is the last thing that happens to a row and changes nothing else about
/// it. The id, the owner and the path keep the folder's own name: saved
/// choices, `--only` and the planner compare those.
struct FolderNames<'a> {
    registry: &'a SignatureRegistry,
    apps: Option<&'a AppIdentities>,
    /// Read when the first row needs it, and once for the whole scan.
    installed: OnceLock<Arc<InstalledApps>>,
}

impl<'a> FolderNames<'a> {
    fn new(registry: &'a SignatureRegistry, apps: Option<&'a AppIdentities>) -> Self {
        Self {
            registry,
            apps,
            installed: OnceLock::new(),
        }
    }

    fn apply_all(&self, result: &mut ScanResult) {
        for category in &mut result.categories {
            category.items.iter_mut().for_each(|item| self.apply(item));
        }
    }

    fn apply(&self, item: &mut ScanItem) {
        let signature = item
            .signature_id
            .strip_prefix(coverage::PREFIX)
            .unwrap_or(&item.signature_id);
        if !self
            .registry
            .get(signature)
            .is_some_and(names_rows_after_folders)
        {
            return;
        }
        let installed = self
            .installed
            .get_or_init(|| self.apps.map(AppIdentities::current).unwrap_or_default());
        let Some(named) = app_names::place_name(Path::new(&item.path), installed.as_ref()) else {
            return;
        };
        item.name = if item.name.ends_with(SCAN_INCOMPLETE) {
            named.title + SCAN_INCOMPLETE
        } else {
            named.title
        };
        item.app = named.app;
    }
}

/// A signature that says of nobody that the folders it finds are theirs.
fn names_rows_after_folders(signature: &Signature) -> bool {
    !signature.ownership().is_known()
        && (signature.unit_kind().is_enumerated_child()
            || signature.paths.iter().any(|path| path.contains('*')))
}

#[cfg(test)]
#[path = "scan_service_tests.rs"]
mod tests;
