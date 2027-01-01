//! Receiving files into one picked folder (#636).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use neati_core::domain::share::http::page_path;
use neati_core::domain::share::inbox::validate_lifetime;
use neati_core::domain::share::{ShareEnd, ShareToken};
use neati_platform::file_share::{InboxFolder, InboxListener, InboxProgress, ListenerEnd};
use neati_platform::SystemActionProvider;
use uuid::Uuid;

use super::desk::{held, hold, lock, log, Held, SELECTION_TTL};
use crate::blocking::run_blocking;
use crate::file_share::picker::InboxFolderPicker;
use crate::file_share::transport::InboxTransport;
use crate::models::{ActiveInbox, EndedInbox, FileInboxStatus, InboxFile, InboxSelection};

const NO_NETWORK: &str = "This Mac has no private network address right now.";

/// A picked folder, held open, and how it is called in the window.
#[derive(Clone)]
struct Picked {
    folder: Arc<InboxFolder>,
    label: String,
}

struct Running {
    id: Uuid,
    url: String,
    picked: Picked,
    listener: InboxListener,
}

impl Running {
    fn view(&self) -> ActiveInbox {
        let progress = self.listener.progress();
        ActiveInbox {
            url: self.url.clone(),
            seconds_left: self.listener.time_left().as_secs(),
            folder: self.picked.label.clone(),
            arriving: progress.arriving,
            arriving_bytes: progress.arriving_bytes,
            arrived_bytes: progress.arrived_bytes,
            files: files(progress),
        }
    }
}

/// An inbox that is over. Its folder is closed, so a disk can be ejected.
struct Ended {
    view: EndedInbox,
    folder: Option<PathBuf>,
}

#[derive(Default)]
struct Current {
    running: Option<Running>,
    last: Option<Ended>,
}

type Shared = Arc<Mutex<Current>>;

pub struct InboxDesk {
    picker: Arc<dyn InboxFolderPicker>,
    transport: Arc<dyn InboxTransport>,
    actions: Arc<dyn SystemActionProvider>,
    home: Option<PathBuf>,
    selections: Held<Picked>,
    current: Shared,
    /// Held while an inbox starts or stops, so neither overtakes the other.
    changing: tokio::sync::Mutex<()>,
    /// How long one minute of a chosen lifetime lasts; tests shorten it.
    minute: Duration,
}

impl InboxDesk {
    pub fn new(
        picker: Arc<dyn InboxFolderPicker>,
        transport: Arc<dyn InboxTransport>,
        actions: Arc<dyn SystemActionProvider>,
        home: Option<PathBuf>,
    ) -> Self {
        Self {
            picker,
            transport,
            actions,
            home,
            selections: held(SELECTION_TTL),
            current: Shared::default(),
            changing: tokio::sync::Mutex::default(),
            minute: Duration::from_secs(60),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_minute(mut self, minute: Duration) -> Self {
        self.minute = minute;
        self
    }

    pub fn status(&self) -> FileInboxStatus {
        let local_address = self
            .transport
            .local_address()
            .map(|address| address.to_string());
        let current = lock(&self.current);
        FileInboxStatus {
            local_address,
            active: current.running.as_ref().map(Running::view),
            last: current.last.as_ref().map(|last| last.view.clone()),
        }
    }

    /// Opens the system dialog and the picked folder. `None` when the dialog
    /// was closed. Nothing is written yet.
    pub async fn choose_folder(&self) -> Result<Option<InboxSelection>, String> {
        let picker = self.picker.clone();
        let home = self
            .home
            .clone()
            .ok_or_else(|| "neati could not find your home folder.".to_string())?;
        let picked = run_blocking(
            move || {
                let Some(path) = picker.pick()? else {
                    return Ok::<_, String>(None);
                };
                let folder = InboxFolder::open(&path, &home)
                    .map_err(|refusal| refusal.reason().to_string())?;
                Ok(Some(Picked {
                    folder: Arc::new(folder),
                    label: label(&path, &home),
                }))
            },
            "receive folder dialog",
        )
        .await?;
        let Some(picked) = picked else {
            return Ok(None);
        };
        let id = Uuid::new_v4();
        let folder = picked.label.clone();
        hold(&self.selections, id, picked, SELECTION_TTL);
        Ok(Some(InboxSelection { id, folder }))
    }

    /// Starts taking files into the picked folder.
    pub async fn start(
        &self,
        selection: Uuid,
        lifetime_minutes: u32,
    ) -> Result<ActiveInbox, String> {
        validate_lifetime(lifetime_minutes)?;
        let _changing = self.changing.lock().await;
        if lock(&self.current).running.is_some() {
            return Err("Stop receiving first.".to_string());
        }
        let address = self
            .transport
            .local_address()
            .ok_or_else(|| NO_NETWORK.to_string())?;
        let key = selection.to_string();
        let picked = lock(&self.selections)
            .peek(&key, Instant::now())
            .cloned()
            .ok_or_else(|| "This choice expired. Choose the folder again.".to_string())?;
        // Found out now, and not by the first person who sends something.
        let folder = picked.folder.clone();
        run_blocking(
            move || {
                folder
                    .create()
                    .map(drop)
                    .map_err(|_| "neati cannot save files in this folder.".to_string())
            },
            "receive folder check",
        )
        .await?;
        let token = ShareToken::generate();
        let listener = self
            .transport
            .receive(
                address,
                token.clone(),
                picked.folder.clone(),
                self.minute * lifetime_minutes,
            )
            .await
            .inspect_err(|_| log("The inbox listener could not start."))?;
        lock(&self.selections).take(&key, Instant::now());
        let running = Running {
            id: Uuid::new_v4(),
            url: format!("http://{}{}", listener.address(), page_path(&token)),
            picked,
            listener,
        };
        let (id, view, ended) = (running.id, running.view(), running.listener.ended());
        {
            let mut current = lock(&self.current);
            current.running = Some(running);
            current.last = None;
        }
        let current = self.current.clone();
        tokio::spawn(async move {
            let end = match ended.await {
                ListenerEnd::Expired => ShareEnd::Expired,
                ListenerEnd::Stopped => ShareEnd::Stopped,
            };
            finish(&current, id, end);
        });
        Ok(view)
    }

    /// Ends the inbox once running uploads are cut off and cleared away. Does
    /// nothing when there is none.
    pub async fn stop(&self) {
        let _changing = self.changing.lock().await;
        let (id, ended) = match &lock(&self.current).running {
            Some(running) => {
                running.listener.stop();
                (running.id, running.listener.ended())
            }
            None => return,
        };
        ended.await;
        finish(&self.current, id, ShareEnd::Stopped);
    }

    /// Shows the newest received file in Finder, or the folder when nothing
    /// arrived or the file is gone.
    pub fn reveal(&self) -> Result<(), String> {
        let (folder, newest) = {
            let current = lock(&self.current);
            match (&current.running, &current.last) {
                (Some(running), _) => (
                    running.picked.folder.path().ok(),
                    files(running.listener.progress()).pop(),
                ),
                (None, Some(last)) => (last.folder.clone(), last.view.files.last().cloned()),
                (None, None) => (None, None),
            }
        };
        let folder = folder.ok_or_else(|| "The folder is not there any more.".to_string())?;
        let target = newest
            .map(|file| folder.join(file.name))
            .filter(|path| std::fs::symlink_metadata(path).is_ok())
            .unwrap_or(folder);
        self.actions.reveal_path(&target)
    }

    /// Ends the inbox before neati quits. Waits a moment for cut uploads to
    /// clear their unfinished files away.
    pub fn shut_down(&self) {
        let Some(running) = lock(&self.current).running.take() else {
            return;
        };
        running.listener.stop();
        let deadline = Instant::now() + Duration::from_secs(1);
        while running.listener.progress().arriving > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn files(progress: InboxProgress) -> Vec<InboxFile> {
    progress
        .received
        .into_iter()
        .map(|file| InboxFile {
            name: file.name,
            size_bytes: file.size,
        })
        .collect()
}

/// `~/Downloads`, or the whole path outside the home folder.
fn label(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(inside) => format!("~/{}", inside.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Files what the inbox called `id` took in and closes its folder. An end that
/// comes late cannot touch the next inbox.
fn finish(current: &Shared, id: Uuid, end: ShareEnd) {
    let mut current = lock(current);
    let Some(running) = current.running.take_if(|running| running.id == id) else {
        return;
    };
    current.last = Some(Ended {
        folder: running.picked.folder.path().ok(),
        view: EndedInbox {
            end,
            folder: running.picked.label.clone(),
            files: files(running.listener.progress()),
        },
    });
}
