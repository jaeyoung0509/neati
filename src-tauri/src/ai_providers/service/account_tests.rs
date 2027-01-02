//! Usage by account (#579), collected through an adapter that answers from
//! the name of the folder it is pointed at.

use super::*;
use crate::ai_providers::InMemoryCredentialStore;
use crate::models::{
    AiProfileTool, AiToolProfile, LimitScope, NeatiSettings, UsageCollectionStatus, UsageWindow,
};
use neati_platform::{PathFlavor, PlatformEnvironment};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct FolderAdapter {
    default_fails: bool,
    active: AtomicUsize,
    most_active: AtomicUsize,
    asked: Mutex<Vec<String>>,
}

fn live(id: ProviderId, used_percent: f64) -> AiProviderUsage {
    let mut usage = base_provider(id, id.as_str(), "Test");
    usage.connected = true;
    usage.installed = true;
    usage.windows = vec![UsageWindow {
        label: "5h".into(),
        scope: LimitScope::Account,
        used_percent,
        resets_at: None,
    }];
    usage
}

impl ProviderAdapter for FolderAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Claude
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderRegistry::find(ProviderId::Claude)
            .unwrap()
            .to_descriptor()
    }

    fn collect(&self, _ctx: &CollectionContext<'_>) -> Result<AiProviderUsage, ProviderError> {
        if self.default_fails {
            return Err(ProviderError::Timeout);
        }
        Ok(live(ProviderId::Claude, 10.0))
    }

    fn collect_account(
        &self,
        _ctx: &CollectionContext<'_>,
        profile: &Path,
    ) -> Result<AiProviderUsage, ProviderError> {
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_active.fetch_max(active, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(20));
        self.active.fetch_sub(1, Ordering::SeqCst);
        let name = profile.file_name().unwrap().to_string_lossy().into_owned();
        self.asked.lock().unwrap().push(name.clone());
        match name.as_str() {
            ".claude-timeout" => Err(ProviderError::Timeout),
            ".claude-out" => Err(ProviderError::AuthenticationFailed(
                "Run `claude auth login`".into(),
            )),
            ".claude-panic" => panic!("fixture panic"),
            ".claude-disconnected" => {
                let mut usage = live(ProviderId::Claude, 99.0);
                usage.connected = false;
                usage.collection_status = Some(UsageCollectionStatus::UnsupportedAccount);
                Ok(usage)
            }
            _ => Ok(live(ProviderId::Claude, 42.0)),
        }
    }
}

/// A home with one real folder per name, and the request its profiles make.
fn request(home: &Path, names: &[&str]) -> UsageRequest {
    let settings = NeatiSettings {
        ai_accounts_quota_providers: vec![ProviderId::Claude],
        ai_tool_profiles: names
            .iter()
            .map(|name| {
                let path = home.join(name);
                std::fs::create_dir_all(&path).unwrap();
                AiToolProfile {
                    tool: AiProfileTool::Claude,
                    path: path.to_string_lossy().into_owned(),
                    label: None,
                }
            })
            .collect(),
        ..NeatiSettings::default()
    };
    let environment =
        Arc::new(PlatformEnvironment::simulated(PathFlavor::current()).with_home(home));
    UsageRequest::from_settings(&settings, &environment)
}

fn collect(
    adapter: Arc<FolderAdapter>,
    request: &UsageRequest,
    previous: Option<&AiUsageSnapshot>,
) -> (AiUsageSnapshot, Vec<AiProviderUsage>) {
    let mut service = ProviderCollectionService::new_empty(Arc::new(
        neati_platform::PlatformEnvironment::simulated(neati_platform::PathFlavor::Posix),
    ));
    service.register(adapter);
    let progress = Arc::new(Mutex::new(Vec::new()));
    let seen = progress.clone();
    let snapshot = service.collect_request(
        Arc::new(InMemoryCredentialStore::new()),
        request,
        previous,
        move |usage| seen.lock().unwrap().push(usage),
    );
    let progress = std::mem::take(&mut *progress.lock().unwrap());
    (snapshot, progress)
}

fn labels(usage: &AiProviderUsage) -> Vec<&str> {
    usage.accounts.iter().map(|a| a.label.as_str()).collect()
}

#[test]
fn one_account_failing_never_hides_the_others_or_the_default() {
    let home = tempfile::tempdir().unwrap();
    let request = request(
        home.path(),
        &[
            ".claude-out",
            ".claude-work",
            ".claude-panic",
            ".claude-gone",
            ".claude-timeout",
            ".claude-disconnected",
        ],
    );
    std::fs::remove_dir(home.path().join(".claude-gone")).unwrap();
    let adapter = Arc::new(FolderAdapter::default());
    let (snapshot, progress) = collect(adapter.clone(), &request, None);

    let claude = &snapshot.providers[0];
    assert!(claude.connected);
    assert_eq!(claude.windows[0].used_percent, 10.0);
    assert_eq!(
        labels(claude),
        ["Out", "Work", "Panic", "Gone", "Timeout", "Disconnected"],
        "settings order"
    );
    use UsageCollectionStatus as Status;
    let [out, work, panic, gone, timeout, disconnected] = &claude.accounts[..] else {
        panic!("one row per account");
    };
    assert!(work.connected);
    assert_eq!(work.windows[0].used_percent, 42.0);
    assert!(matches!(out.collection_status, Some(Status::SignedOut)));
    assert!(matches!(panic.collection_status, Some(Status::Unavailable)));
    assert!(matches!(gone.collection_status, Some(Status::Unavailable)));
    assert!(matches!(timeout.collection_status, Some(Status::Timeout)));
    assert!(matches!(
        disconnected.collection_status,
        Some(Status::UnsupportedAccount)
    ));
    for failed in [out, panic, gone, timeout, disconnected] {
        assert!(!failed.connected);
        assert!(failed.windows.is_empty(), "never a percentage");
        assert!(!failed.status_message.is_empty());
        assert!(!failed
            .status_message
            .contains(&*home.path().to_string_lossy()));
    }
    // The tool's own advice signs in the default account.
    assert!(!out.status_message.contains("claude auth login"));
    assert!(!adapter
        .asked
        .lock()
        .unwrap()
        .contains(&".claude-gone".to_string()));
    // The last thing reported is the whole row.
    assert_eq!(labels(progress.last().unwrap()).len(), 6);
}

#[cfg(unix)]
#[test]
fn a_profile_that_became_a_link_is_not_asked() {
    let home = tempfile::tempdir().unwrap();
    let request = request(home.path(), &[".claude-work", ".claude-real"]);
    let work = home.path().join(".claude-work");
    std::fs::remove_dir(&work).unwrap();
    std::os::unix::fs::symlink(home.path().join(".claude-real"), &work).unwrap();
    let adapter = Arc::new(FolderAdapter::default());
    let (snapshot, _) = collect(adapter.clone(), &request, None);
    assert!(!snapshot.providers[0].accounts[0].connected);
    assert!(snapshot.providers[0].accounts[1].connected);
    assert_eq!(*adapter.asked.lock().unwrap(), [".claude-real"]);
}

#[test]
fn a_failed_default_account_does_not_hide_the_extra_ones() {
    let home = tempfile::tempdir().unwrap();
    let request = request(home.path(), &[".claude-work"]);
    let adapter = Arc::new(FolderAdapter {
        default_fails: true,
        ..FolderAdapter::default()
    });
    let (snapshot, _) = collect(adapter, &request, None);
    let claude = &snapshot.providers[0];
    assert!(!claude.connected);
    assert!(matches!(
        claude.collection_status,
        Some(UsageCollectionStatus::Timeout)
    ));
    // A tool that answered too late is still there.
    assert!(claude.installed);
    assert!(claude.accounts[0].connected);
    assert_eq!(claude.accounts[0].windows[0].used_percent, 42.0);
}

#[test]
fn only_what_was_not_found_or_has_no_key_is_not_here() {
    let installed = |id: ProviderId, error: ProviderError| {
        let descriptor = ProviderRegistry::find(id).unwrap().to_descriptor();
        map_error_to_usage(&descriptor, error).installed
    };
    for error in [
        ProviderError::Timeout,
        ProviderError::InvalidResponse("no limits".into()),
        ProviderError::CliFailed("exited with status 1".into()),
        ProviderError::AuthenticationFailed("Run `claude auth login`".into()),
    ] {
        for id in [ProviderId::Claude, ProviderId::Codex, ProviderId::XaiApi] {
            assert!(installed(id, error.clone()), "{id:?}: {error}");
        }
    }
    assert!(!installed(
        ProviderId::Codex,
        ProviderError::CliNotInstalled("codex".into())
    ));
    assert!(!installed(
        ProviderId::XaiApi,
        ProviderError::CredentialMissing
    ));
}

#[test]
fn at_most_three_accounts_are_asked_at_once() {
    let home = tempfile::tempdir().unwrap();
    let request = request(
        home.path(),
        &[
            ".claude-a",
            ".claude-b",
            ".claude-c",
            ".claude-d",
            ".claude-e",
            ".claude-f",
        ],
    );
    let adapter = Arc::new(FolderAdapter::default());
    let (snapshot, _) = collect(adapter.clone(), &request, None);
    assert_eq!(snapshot.providers[0].accounts.len(), 6);
    assert!(adapter.most_active.load(Ordering::SeqCst) <= MAX_ACCOUNT_CONCURRENCY);
}

/// While an account is being asked its last reading stays on the row, but the
/// result never carries an old reading or a removed account.
#[test]
fn an_earlier_reading_is_progress_only_and_a_removed_account_is_gone() {
    let home = tempfile::tempdir().unwrap();
    let both = request(home.path(), &[".claude-timeout", ".claude-removed"]);
    let mut held = live(ProviderId::Claude, 5.0);
    held.accounts = both
        .accounts
        .iter()
        .map(|account| account.answered(live(ProviderId::Claude, 77.0)))
        .collect();
    let previous = AiUsageSnapshot {
        providers: vec![held],
        fetched_at: 1,
    };
    assert!(both.is_answered_by(&previous));

    let remaining = request(home.path(), &[".claude-timeout"]);
    assert!(
        !remaining.is_answered_by(&previous),
        "a cache with a removed account does not answer"
    );
    assert_ne!(both.accounts_key(), remaining.accounts_key());

    let (snapshot, progress) = collect(
        Arc::new(FolderAdapter::default()),
        &remaining,
        Some(&previous),
    );
    assert!(progress.iter().all(|row| labels(row) == ["Timeout"]));
    assert!(progress[0].accounts[0].connected, "the earlier reading");
    let account = &snapshot.providers[0].accounts[0];
    assert!(!account.connected);
    assert!(account.windows.is_empty());
}

#[test]
fn a_renamed_account_is_not_answered_by_the_old_label() {
    let home = tempfile::tempdir().unwrap();
    let before = request(home.path(), &[".claude-work"]);
    let (snapshot, _) = collect(Arc::new(FolderAdapter::default()), &before, None);
    assert!(before.is_answered_by(&snapshot));
    let mut renamed = before.clone();
    renamed.accounts[0].identity.label = "Acme".into();
    assert!(!renamed.is_answered_by(&snapshot));
    assert_ne!(before.accounts_key(), renamed.accounts_key());
}
