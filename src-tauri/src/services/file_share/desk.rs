//! Holding picks and confirmations, and running one share.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use neati_core::domain::share::http::page_path;
use neati_core::domain::share::{ShareEnd, ShareReach, ShareTerms, ShareToken, MAX_FILES};
use neati_core::domain::LeaseStore;
use neati_platform::file_share::{ListenerEnd, ShareListener, ShareOffer};
use uuid::Uuid;

use crate::blocking::run_blocking;
use crate::file_share::inspect::{inspect, InspectedFile};
use crate::file_share::picker::ShareFilePicker;
use crate::file_share::transport::{RunningTunnel, ShareTransport, StartCancel};
use crate::models::{
    ActiveShare, FileShareStatus, ShareConfirmation, ShareFile, ShareSelection, SharedFileProgress,
};

/// How long picked files stay open while the person decides.
pub const SELECTION_TTL: Duration = Duration::from_secs(15 * 60);
/// How long a shown confirmation may still be accepted.
pub const CONFIRMATION_TTL: Duration = Duration::from_secs(5 * 60);
const HELD: usize = 2;
/// Shown for the person to run; neati never runs it.
pub const INSTALL_COMMAND: &str = "brew install cloudflared";

type Files = Arc<Vec<InspectedFile>>;

/// What a confirmation froze.
#[derive(Clone)]
struct Confirmed {
    selection: String,
    files: Files,
    terms: ShareTerms,
}

struct Running {
    id: Uuid,
    terms: ShareTerms,
    url: String,
    files: Files,
    listener: ShareListener,
    tunnel: Option<Box<dyn RunningTunnel>>,
}

impl Running {
    /// The listener goes first, so nothing is served while the tunnel says
    /// goodbye. Blocks for a moment when there is a tunnel.
    fn close(mut self) {
        self.listener.stop();
        if let Some(tunnel) = self.tunnel.as_mut() {
            tunnel.stop();
        }
    }

    fn view(&self) -> ActiveShare {
        ActiveShare {
            terms: self.terms,
            url: self.url.clone(),
            seconds_left: self.listener.time_left().as_secs(),
            files: self
                .files
                .iter()
                .zip(self.listener.progress())
                .map(|(file, progress)| SharedFileProgress {
                    name: file.summary.name.clone(),
                    size_bytes: file.summary.size_bytes,
                    started: progress.started,
                    completed: progress.completed,
                    changed: progress.changed,
                })
                .collect(),
            transfers: self.listener.transfers(),
        }
    }
}

#[derive(Default)]
enum Slot {
    #[default]
    Free,
    Starting(StartCancel),
    Running(Box<Running>),
}

#[derive(Default)]
struct Current {
    slot: Slot,
    last_end: Option<ShareEnd>,
}

type Shared = Arc<Mutex<Current>>;
pub(super) type Held<L> = Arc<Mutex<LeaseStore<L, Instant, Duration>>>;

pub(super) fn held<L>(ttl: Duration) -> Held<L> {
    Arc::new(Mutex::new(LeaseStore::new(HELD, ttl)))
}

/// Holds `lease` for `ttl` and then closes its files, whether or not anyone
/// comes back to look.
pub(super) fn hold<L: Send + 'static>(store: &Held<L>, id: Uuid, lease: L, ttl: Duration) {
    lock(store).insert(id.to_string(), lease, Instant::now());
    let store = store.clone();
    tokio::spawn(async move {
        tokio::time::sleep(ttl + Duration::from_millis(50)).await;
        lock(&store).prune(Instant::now());
    });
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn expired() -> String {
    "This review expired or was already used. Choose the files again.".to_string()
}

/// Only fixed sentences reach the log: no name, path, token or address.
pub(super) fn log(message: &'static str) {
    crate::diagnostics::log_error("file-share", message);
}

pub struct ShareDesk {
    picker: Arc<dyn ShareFilePicker>,
    transport: Arc<dyn ShareTransport>,
    selections: Held<Files>,
    confirmations: Held<Confirmed>,
    current: Shared,
    /// [`SELECTION_TTL`]; tests shorten it.
    selection_ttl: Duration,
    /// How long one minute of a chosen lifetime lasts; tests shorten it.
    minute: Duration,
}

impl ShareDesk {
    pub fn new(picker: Arc<dyn ShareFilePicker>, transport: Arc<dyn ShareTransport>) -> Self {
        Self {
            picker,
            transport,
            selections: held(SELECTION_TTL),
            confirmations: held(CONFIRMATION_TTL),
            selection_ttl: SELECTION_TTL,
            current: Shared::default(),
            minute: Duration::from_secs(60),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_minute(mut self, minute: Duration) -> Self {
        self.minute = minute;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_selection_ttl(mut self, ttl: Duration) -> Self {
        self.selections = held(ttl);
        self.selection_ttl = ttl;
        self
    }

    /// Picks held right now, expired or not.
    #[cfg(test)]
    pub(crate) fn held_selections(&self) -> usize {
        lock(&self.selections).len()
    }

    pub fn status(&self) -> FileShareStatus {
        let tunnel_available = self.transport.tunnel_available();
        let local_address = self
            .transport
            .local_address()
            .map(|address| address.to_string());
        let current = lock(&self.current);
        FileShareStatus {
            tunnel_available,
            tunnel_install_command: INSTALL_COMMAND.to_string(),
            local_address,
            starting: matches!(current.slot, Slot::Starting(_)),
            active: match &current.slot {
                Slot::Running(running) => Some(running.view()),
                _ => None,
            },
            last_end: current.last_end,
        }
    }

    /// Opens the system dialog and looks at what was picked. `None` when the
    /// dialog was closed.
    pub async fn choose_files(&self) -> Result<Option<ShareSelection>, String> {
        let picker = self.picker.clone();
        let looked_at = run_blocking(
            move || {
                let paths = picker.pick()?;
                if paths.len() > MAX_FILES {
                    return Err(format!("Choose at most {MAX_FILES} files at once."));
                }
                Ok(paths.iter().map(|path| inspect(path)).collect::<Vec<_>>())
            },
            "file share dialog",
        )
        .await?;
        if looked_at.is_empty() {
            return Ok(None);
        }
        let mut files = Vec::new();
        let mut refused = Vec::new();
        for result in looked_at {
            match result {
                Ok(file) => files.push(file),
                Err(refusal) => refused.push(refusal),
            }
        }
        let id = Uuid::new_v4();
        let summaries = summaries(&files);
        hold(&self.selections, id, Arc::new(files), self.selection_ttl);
        Ok(Some(ShareSelection {
            id,
            files: summaries,
            refused,
        }))
    }

    /// Freezes the picked files and the chosen terms into one confirmation.
    /// Starts nothing.
    pub fn confirm(&self, selection: Uuid, terms: ShareTerms) -> Result<ShareConfirmation, String> {
        terms.validate()?;
        let selection = selection.to_string();
        let files = lock(&self.selections)
            .peek(&selection, Instant::now())
            .cloned()
            .ok_or_else(expired)?;
        if files.is_empty() {
            return Err("None of the chosen files can be shared.".to_string());
        }
        self.check_reach(terms.reach)?;
        let id = Uuid::new_v4();
        let summaries = summaries(&files);
        let confirmation = ShareConfirmation {
            id,
            terms,
            total_bytes: summaries
                .iter()
                .fold(0, |sum, file| sum.saturating_add(file.size_bytes)),
            needs_secret_consent: summaries.iter().any(|file| file.warning.is_some()),
            files: summaries,
        };
        hold(
            &self.confirmations,
            id,
            Confirmed {
                selection,
                files,
                terms,
            },
            CONFIRMATION_TTL,
        );
        Ok(confirmation)
    }

    fn check_reach(&self, reach: ShareReach) -> Result<(), String> {
        match reach {
            ShareReach::LocalNetwork if self.transport.local_address().is_none() => {
                Err("This Mac has no private network address right now.".to_string())
            }
            ShareReach::Public if !self.transport.tunnel_available() => Err(format!(
                "cloudflared is not installed on this Mac. Install it with: {INSTALL_COMMAND}"
            )),
            _ => Ok(()),
        }
    }

    /// Starts exactly the confirmed share. A confirmation starts one share.
    pub async fn start(
        &self,
        confirmation: Uuid,
        include_likely_secrets: bool,
    ) -> Result<ActiveShare, String> {
        let key = confirmation.to_string();
        let confirmed = lock(&self.confirmations)
            .peek(&key, Instant::now())
            .cloned()
            .ok_or_else(expired)?;
        if !include_likely_secrets
            && confirmed
                .files
                .iter()
                .any(|file| file.summary.warning.is_some())
        {
            return Err(
                "Some files may hold secrets. Confirm that they may be shared.".to_string(),
            );
        }
        let cancel = StartCancel::default();
        {
            let mut current = lock(&self.current);
            if !matches!(current.slot, Slot::Free) {
                return Err("Stop the running share first.".to_string());
            }
            current.slot = Slot::Starting(cancel.clone());
            current.last_end = None;
        }
        // From here on the slot is given back on every way out, including a
        // caller that goes away.
        let mut claim = Claim {
            current: &self.current,
            armed: true,
        };
        lock(&self.confirmations)
            .take(&key, Instant::now())
            .ok_or_else(expired)?;
        if confirmed.files.iter().any(|file| !file.file.is_unchanged()) {
            return Err("A file changed after you chose it. Choose the files again.".to_string());
        }

        let selection = confirmed.selection.clone();
        let running = self.open(confirmed, cancel.clone()).await?;
        let id = running.id;
        let view = running.view();
        let listener_ended = running.listener.ended();
        let tunnel_ended = running.tunnel.as_ref().map(|tunnel| tunnel.ended());
        // Decided under the lock `stop` takes, so a stop is never missed.
        let refused = {
            let mut current = lock(&self.current);
            if cancel.is_cancelled() {
                Some(running)
            } else {
                current.slot = Slot::Running(Box::new(running));
                claim.armed = false;
                None
            }
        };
        if let Some(running) = refused {
            close(running).await;
            return Err("Sharing was stopped before it started.".to_string());
        }
        // Kept until now, so a start that failed can be tried again without
        // picking the files again.
        lock(&self.selections).take(&selection, Instant::now());
        let current = self.current.clone();
        tokio::spawn(async move {
            let tunnel_ended = async {
                match tunnel_ended {
                    Some(ended) => ended.await,
                    None => std::future::pending().await,
                }
            };
            let end = tokio::select! {
                end = listener_ended => match end {
                    ListenerEnd::Expired => ShareEnd::Expired,
                    ListenerEnd::Stopped => ShareEnd::Stopped,
                },
                () = tunnel_ended => ShareEnd::TunnelEnded,
            };
            finish(&current, Some(id), end).await;
        });
        Ok(view)
    }

    async fn open(&self, confirmed: Confirmed, cancel: StartCancel) -> Result<Running, String> {
        let Confirmed { files, terms, .. } = confirmed;
        let token = ShareToken::generate();
        let address = match terms.reach {
            ShareReach::LocalNetwork => self
                .transport
                .local_address()
                .ok_or_else(|| "This Mac has no private network address right now.".to_string())?,
            ShareReach::Public => std::net::Ipv4Addr::LOCALHOST,
        };
        let offer = ShareOffer {
            token: token.clone(),
            files: files
                .iter()
                .map(|file| (file.summary.name.clone(), file.file.clone()))
                .collect(),
            max_downloads: terms.max_downloads,
            lifetime: self.minute * terms.lifetime_minutes,
        };
        let listener = self
            .transport
            .listen(address, offer)
            .await
            .inspect_err(|_| log("The share listener could not start."))?;
        // Dropping the listener on an error below closes it.
        let tunnel = match terms.reach {
            ShareReach::LocalNetwork => None,
            ShareReach::Public => Some(
                self.transport
                    .open_tunnel(listener.address(), cancel)
                    .await
                    .inspect_err(|_| log("The share tunnel could not start."))?,
            ),
        };
        let base = match &tunnel {
            Some(tunnel) => tunnel.url(),
            None => format!("http://{}", listener.address()),
        };
        Ok(Running {
            id: Uuid::new_v4(),
            terms,
            url: format!("{base}{}", page_path(&token)),
            files,
            listener,
            tunnel,
        })
    }

    /// Ends the share, or the start of one. Does nothing when there is none.
    pub async fn stop(&self) {
        if let Slot::Starting(cancel) = &lock(&self.current).slot {
            cancel.cancel();
            return;
        }
        finish(&self.current, None, ShareEnd::Stopped).await;
    }

    /// Ends everything before neati quits. Blocks for a moment when a tunnel
    /// runs.
    pub fn shut_down(&self) {
        let slot = std::mem::take(&mut lock(&self.current).slot);
        match slot {
            Slot::Free => {}
            Slot::Starting(cancel) => cancel.cancel(),
            Slot::Running(running) => running.close(),
        }
    }
}

fn summaries(files: &[InspectedFile]) -> Vec<ShareFile> {
    files.iter().map(|file| file.summary.clone()).collect()
}

/// Frees a claimed slot unless a share took it over.
struct Claim<'a> {
    current: &'a Shared,
    armed: bool,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if self.armed {
            let mut current = lock(self.current);
            if matches!(current.slot, Slot::Starting(_)) {
                current.slot = Slot::Free;
            }
        }
    }
}

async fn close(running: Running) {
    let closed: Result<(), String> = run_blocking(
        move || {
            running.close();
            Ok(())
        },
        "file share stop",
    )
    .await;
    // A dead worker has dropped the share, which ends it as well.
    let _ = closed;
}

/// Ends the running share, or only the one called `id`, so a late end of an
/// earlier share cannot touch the next.
async fn finish(current: &Shared, id: Option<Uuid>, end: ShareEnd) {
    let running = {
        let mut current = lock(current);
        let ours =
            matches!(&current.slot, Slot::Running(running) if id.is_none_or(|id| id == running.id));
        if !ours {
            return;
        }
        current.last_end = Some(end);
        match std::mem::take(&mut current.slot) {
            Slot::Running(running) => running,
            _ => return,
        }
    };
    if end == ShareEnd::TunnelEnded {
        log("The share tunnel ended before the share did.");
    }
    close(*running).await;
}
