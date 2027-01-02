use super::accounts::{AccountRequest, UsageRequest};
use super::credentials::CredentialStore;
use super::registry::ProviderRegistry;
use super::support::{base_provider, failed_provider};
use super::{CollectionContext, ProviderAdapter, ProviderDescriptor, ProviderError};
use crate::models::{AiAccountUsage, AiProviderUsage, AiUsageSnapshot, ProviderId, UsageSupport};
use neati_platform::unix_timestamp;
use neati_platform::PlatformEnvironment;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const DEFAULT_MAX_CONCURRENCY: usize = 4;
/// Extra accounts asked at once, beside the providers themselves.
pub const MAX_ACCOUNT_CONCURRENCY: usize = 3;

/// The client is built on first use: loading and checking the system root
/// certificates takes over 100 ms, and most launches and commands never make a
/// request (#581).
struct SafeClientInner {
    client: OnceLock<reqwest::blocking::Client>,
}

impl Drop for SafeClientInner {
    fn drop(&mut self) {
        if let Some(client) = self.client.take() {
            if tokio::runtime::Handle::try_current().is_ok() {
                let _ = std::thread::spawn(move || drop(client)).join();
            } else {
                drop(client);
            }
        }
    }
}

#[derive(Clone)]
pub struct HttpClientWrapper(Arc<SafeClientInner>);

impl Default for HttpClientWrapper {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClientWrapper {
    pub fn new() -> Self {
        Self(Arc::new(SafeClientInner {
            client: OnceLock::new(),
        }))
    }

    pub fn client(&self) -> &reqwest::blocking::Client {
        self.0.client.get_or_init(|| {
            let build = || {
                reqwest::blocking::Client::builder()
                    .connect_timeout(Duration::from_secs(3))
                    .timeout(Duration::from_secs(5))
                    .build()
                    .unwrap_or_default()
            };
            // A blocking client may not be built on a runtime thread.
            if tokio::runtime::Handle::try_current().is_ok() {
                std::thread::spawn(build).join().unwrap_or_default()
            } else {
                build()
            }
        })
    }

    #[cfg(test)]
    pub(crate) fn is_built(&self) -> bool {
        self.0.client.get().is_some()
    }
}

pub struct ProviderCollectionService {
    adapters: HashMap<ProviderId, Arc<dyn ProviderAdapter>>,
    max_concurrency: usize,
    http_client: HttpClientWrapper,
    environment: Arc<PlatformEnvironment>,
}

impl ProviderCollectionService {
    /// Every provider neati knows, with their tools looked up in
    /// `environment`.
    pub fn new(environment: Arc<PlatformEnvironment>) -> Self {
        let mut service = Self::new_empty(environment);
        service.register(Arc::new(super::codex::CodexAdapter));
        service.register(Arc::new(super::claude::ClaudeAdapter));
        service.register(Arc::new(super::opencode::OpenCodeAdapter));
        service.register(Arc::new(super::openrouter::OpenRouterAdapter));
        service.register(Arc::new(super::antigravity::AntigravityAdapter));
        service.register(Arc::new(super::cursor::CursorAdapter));
        service.register(Arc::new(super::xai::GrokBuildAdapter));
        service.register(Arc::new(super::xai::XaiApiAdapter));
        service.register(Arc::new(super::openai::OpenAiApiAdapter));
        service.register(Arc::new(super::anthropic::AnthropicApiAdapter));
        service.register(Arc::new(super::meta::MuseCodeAdapter));
        service.register(Arc::new(super::meta::MetaModelApiAdapter));
        service.register(Arc::new(super::mistral::MistralApiAdapter));
        service.register(Arc::new(super::fireworks::FireworksApiAdapter));
        service
    }

    pub fn new_empty(environment: Arc<PlatformEnvironment>) -> Self {
        Self {
            environment,
            adapters: HashMap::new(),
            max_concurrency: DEFAULT_MAX_CONCURRENCY,
            http_client: HttpClientWrapper::new(),
        }
    }

    pub fn with_concurrency(mut self, max: usize) -> Self {
        self.max_concurrency = max.max(1);
        self
    }

    pub fn register(&mut self, adapter: Arc<dyn ProviderAdapter>) {
        self.adapters.insert(adapter.id(), adapter);
    }

    /// Collects the default account of each provider.
    pub fn collect_parallel<F>(
        &self,
        credentials: Arc<dyn CredentialStore>,
        provider_ids: &[ProviderId],
        on_provider: F,
    ) -> AiUsageSnapshot
    where
        F: Fn(AiProviderUsage) + Send + Sync + 'static,
    {
        self.collect_request(
            credentials,
            &UsageRequest::default_accounts(provider_ids.to_vec()),
            None,
            on_provider,
        )
    }

    /// Collects each provider and the extra accounts the request names (#579).
    ///
    /// `on_provider` gets a provider's row when its default account answers
    /// and again as its accounts do. Until an account answers, that row shows
    /// its reading from `previous`, so a refresh does not make it blink; the
    /// returned snapshot holds only what this collection observed.
    pub fn collect_request<F>(
        &self,
        credentials: Arc<dyn CredentialStore>,
        request: &UsageRequest,
        previous: Option<&AiUsageSnapshot>,
        on_provider: F,
    ) -> AiUsageSnapshot
    where
        F: Fn(AiProviderUsage) + Send + Sync + 'static,
    {
        let collection = Arc::new(Collection {
            adapters: self.adapters.clone(),
            credentials,
            http_client: self.http_client.clone(),
            environment: self.environment.clone(),
            rows: Mutex::new(rows(request, previous)),
            on_provider,
        });
        let providers: Vec<(usize, ProviderId)> =
            request.providers.iter().copied().enumerate().collect();
        let accounts: Vec<(usize, usize, AccountRequest)> = collection
            .lock_rows()
            .iter()
            .enumerate()
            .flat_map(|(row, provider)| {
                provider
                    .accounts
                    .iter()
                    .enumerate()
                    .map(move |(slot, account)| (row, slot, account.request.clone()))
            })
            .collect();

        // Accounts have their own bound: each one is another CLI process, and
        // a slow one must not hold up a provider's default account.
        let mut handles = spawn_workers(self.max_concurrency, providers, {
            let collection = collection.clone();
            move |(row, id)| collection.provider(row, id)
        });
        handles.extend(spawn_workers(MAX_ACCOUNT_CONCURRENCY, accounts, {
            let collection = collection.clone();
            move |(row, slot, request)| collection.account(row, slot, &request)
        }));
        for handle in handles {
            if let Err(panic) = handle.join() {
                crate::diagnostics::log_error(
                    "provider",
                    &format!(
                        "Usage collector worker panicked: {}",
                        panic_payload_text(panic.as_ref())
                    ),
                );
            }
        }

        let providers = std::mem::take(&mut *collection.lock_rows())
            .into_iter()
            .map(Row::into_usage)
            .collect();
        AiUsageSnapshot {
            providers,
            fetched_at: unix_timestamp(),
        }
    }
}

/// Runs `work` for each task on at most `limit` threads.
fn spawn_workers<T: Send + 'static>(
    limit: usize,
    tasks: Vec<T>,
    work: impl Fn(T) + Send + Sync + 'static,
) -> Vec<std::thread::JoinHandle<()>> {
    let workers = limit.min(tasks.len());
    let tasks = Arc::new(Mutex::new(tasks.into_iter()));
    let work = Arc::new(work);
    (0..workers)
        .map(|_| {
            let tasks = tasks.clone();
            let work = work.clone();
            std::thread::spawn(move || loop {
                let task = tasks.lock().unwrap_or_else(|p| p.into_inner()).next();
                let Some(task) = task else {
                    break;
                };
                work(task);
            })
        })
        .collect()
}

/// One provider's row while it is being collected.
struct Row {
    id: ProviderId,
    usage: Option<AiProviderUsage>,
    accounts: Vec<AccountSlot>,
}

struct AccountSlot {
    request: AccountRequest,
    previous: Option<AiAccountUsage>,
    observed: Option<AiAccountUsage>,
}

fn rows(request: &UsageRequest, previous: Option<&AiUsageSnapshot>) -> Vec<Row> {
    let previous_account = |account: &AccountRequest| {
        let identity = &account.identity;
        previous?
            .providers
            .iter()
            .find(|provider| provider.id == identity.provider)?
            .accounts
            .iter()
            .find(|held| held.id == identity.id && held.label == identity.label)
            .cloned()
    };
    request
        .providers
        .iter()
        .map(|id| Row {
            id: *id,
            usage: None,
            accounts: request
                .accounts_of(*id)
                .map(|account| AccountSlot {
                    request: account.clone(),
                    previous: previous_account(account),
                    observed: None,
                })
                .collect(),
        })
        .collect()
}

impl Row {
    /// What can be shown now, once the default account has answered.
    fn progress(&self) -> Option<AiProviderUsage> {
        let mut usage = self.usage.clone()?;
        usage.accounts = self
            .accounts
            .iter()
            .filter_map(|slot| slot.observed.as_ref().or(slot.previous.as_ref()))
            .cloned()
            .collect();
        Some(usage)
    }

    fn into_usage(self) -> AiProviderUsage {
        let mut usage = self
            .usage
            .unwrap_or_else(|| failed_provider(self.id, provider_name(self.id), "Missing result"));
        usage.accounts = self
            .accounts
            .into_iter()
            .map(|slot| {
                slot.observed
                    .unwrap_or_else(|| slot.request.unavailable("Missing result".into()))
            })
            .collect();
        usage
    }
}

/// What the workers of one collection share.
struct Collection<F> {
    adapters: HashMap<ProviderId, Arc<dyn ProviderAdapter>>,
    credentials: Arc<dyn CredentialStore>,
    http_client: HttpClientWrapper,
    environment: Arc<PlatformEnvironment>,
    rows: Mutex<Vec<Row>>,
    on_provider: F,
}

impl<F: Fn(AiProviderUsage)> Collection<F> {
    fn lock_rows(&self) -> std::sync::MutexGuard<'_, Vec<Row>> {
        self.rows.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn context(&self) -> CollectionContext<'_> {
        CollectionContext {
            credentials: &*self.credentials,
            http_client: self.http_client.client(),
            environment: &self.environment,
        }
    }

    /// Records an observation and reports the row it changed. Reported under
    /// the lock, so an older row can never arrive after a newer one.
    fn record(&self, row: usize, change: impl FnOnce(&mut Row)) {
        let mut rows = self.lock_rows();
        change(&mut rows[row]);
        if let Some(usage) = rows[row].progress() {
            (self.on_provider)(usage);
        }
    }

    fn provider(&self, row: usize, id: ProviderId) {
        let usage = match self.adapters.get(&id) {
            Some(adapter) => {
                let progress = |usage| self.record(row, |row| row.usage = Some(usage));
                guarded(|| adapter.collect_with_progress(&self.context(), &progress))
                    .unwrap_or_else(|failure| {
                        failure.into_usage(&adapter.descriptor(), provider_name(id))
                    })
            }
            None => failed_provider(id, provider_name(id), "Unknown provider"),
        };
        self.record(row, |row| row.usage = Some(usage));
    }

    fn account(&self, row: usize, slot: usize, request: &AccountRequest) {
        let id = request.identity.provider;
        let usage = match (self.adapters.get(&id), request.validated_folder()) {
            (None, _) => request.unavailable("Unknown provider".into()),
            (_, Err(refusal)) => {
                request.unavailable(format!("This profile folder was not used. {refusal}"))
            }
            (Some(adapter), Ok(folder)) => request.answered(
                guarded(|| adapter.collect_account(&self.context(), &folder)).unwrap_or_else(
                    |failure| failure.into_usage(&adapter.descriptor(), provider_name(id)),
                ),
            ),
        };
        self.record(row, |row| row.accounts[slot].observed = Some(usage));
    }
}

enum CollectorFailure {
    Reported(ProviderError),
    Panicked(String),
}

impl CollectorFailure {
    fn into_usage(self, descriptor: &ProviderDescriptor, name: &str) -> AiProviderUsage {
        match self {
            Self::Reported(error) => map_error_to_usage(descriptor, error),
            // The payload is the cause, but the row crosses IPC: sanitize what
            // the user sees; the raw text is in the diagnostics log.
            Self::Panicked(payload) => failed_provider(
                descriptor.id,
                name,
                &crate::diagnostics::sanitize_log(&format!(
                    "Collector panicked unexpectedly: {payload}"
                )),
            ),
        }
    }
}

/// Runs one adapter so that its failure, even a panic, stays its own.
fn guarded(
    collect: impl FnOnce() -> Result<AiProviderUsage, ProviderError>,
) -> Result<AiProviderUsage, CollectorFailure> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(collect)) {
        Ok(result) => result.map_err(CollectorFailure::Reported),
        Err(panic) => {
            let payload = panic_payload_text(panic.as_ref());
            crate::diagnostics::log_error(
                "provider",
                &format!("Collector panicked unexpectedly: {payload}"),
            );
            Err(CollectorFailure::Panicked(payload))
        }
    }
}

fn provider_name(id: ProviderId) -> &'static str {
    ProviderRegistry::find(id)
        .map(|descriptor| descriptor.display_name)
        .unwrap_or("Unknown provider")
}

/// The text of a panic payload, for the provider failure message and the log.
///
/// `catch_unwind` and `JoinHandle::join` hand back the payload as `dyn Any`;
/// that message is the only record of what the collector was doing when it
/// died, and it used to be discarded.
fn panic_payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&'static str>() {
        (*text).to_string()
    } else {
        "no message".to_string()
    }
}

fn map_error_to_usage(descriptor: &ProviderDescriptor, err: ProviderError) -> AiProviderUsage {
    let auth_label = match descriptor.credential_kind {
        super::registry::CredentialKind::None => "Local Account",
        super::registry::CredentialKind::ApiKey => "API Key",
        super::registry::CredentialKind::OAuth => "OAuth",
        super::registry::CredentialKind::Cli => "CLI",
    };
    let mut usage = base_provider(descriptor.id, &descriptor.display_name, auth_label);
    usage.support = UsageSupport::Manual;
    usage.connected = false;
    // What answered late, badly or not at all is still here; only a program
    // that was not found and a service without a key are not.
    usage.installed = !matches!(
        err,
        ProviderError::CliNotInstalled(_) | ProviderError::CredentialMissing
    );
    usage.model_vendor = descriptor.model_vendor.clone();
    usage.model_identity = descriptor.model_identity.clone();
    use crate::models::UsageCollectionStatus;
    usage.collection_status = Some(match &err {
        ProviderError::Timeout => UsageCollectionStatus::Timeout,
        ProviderError::InvalidResponse(_) => UsageCollectionStatus::ProtocolError,
        ProviderError::CliNotInstalled(_) => UsageCollectionStatus::NotInstalled,
        ProviderError::CredentialMissing | ProviderError::AuthenticationFailed(_) => {
            UsageCollectionStatus::SignedOut
        }
        _ => UsageCollectionStatus::Unavailable,
    });
    usage.status_message = match err {
        ProviderError::CredentialMissing => "API key not configured in secure settings.".into(),
        // Each provider states what the person has to do; that is the message.
        ProviderError::AuthenticationFailed(msg) => msg,
        ProviderError::Network(msg) => format!("Network error: {msg}"),
        ProviderError::InvalidResponse(msg) => format!("Invalid response: {msg}"),
        ProviderError::CliNotInstalled(msg) => format!("CLI not detected: {msg}"),
        ProviderError::CliFailed(msg) => format!("CLI execution failed: {msg}"),
        ProviderError::ExecutionFailed(msg) => format!("Execution failed: {msg}"),
        ProviderError::Timeout => "Collection timed out.".into(),
        ProviderError::Unsupported(msg) => format!("Unsupported: {msg}"),
    };
    // Provider errors can echo a request URL or subprocess output. Redact before
    // the text crosses IPC, even though current providers keep keys in headers.
    usage.status_message = crate::diagnostics::sanitize_log(&usage.status_message);
    usage
}

#[cfg(test)]
mod client_tests {
    use super::*;

    #[test]
    fn the_http_client_is_built_on_first_use_and_shared_by_its_clones() {
        let service = ProviderCollectionService::new(Arc::new(PlatformEnvironment::simulated(
            neati_platform::PathFlavor::Posix,
        )));
        assert!(!service.http_client.is_built());
        let clone = service.http_client.clone();
        let first: *const _ = clone.client();
        assert!(service.http_client.is_built());
        assert!(std::ptr::eq(first, service.http_client.client()));
    }

    #[test]
    fn a_client_first_used_and_dropped_on_a_runtime_thread_does_not_panic() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let wrapper = HttpClientWrapper::new();
            let _ = wrapper.client();
            assert!(wrapper.is_built());
        });
    }
}

#[cfg(test)]
mod account_tests;
