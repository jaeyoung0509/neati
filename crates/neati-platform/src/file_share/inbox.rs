//! The listener of one inbox (#636): its page, and `PUT` of one file at a time
//! to it. Connections, deadlines and the end are [`super::serving`].
//!
//! A file is booked and refused on its declared length, written in pieces to a
//! name of neati's own, and gets its real name only once every byte arrived.
//! Anything else ends with the unfinished file removed.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::share::inbox::{InboxLedger, InboxRefusal, KEEP_FREE_BYTES};
use neati_core::domain::share::names::received_name;
use neati_core::domain::share::{receive_page, Method, RequestHead, Route, ShareToken};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::RwLock;
use tokio::time::{timeout, timeout_at};

use super::inbox_folder::{InboxFolder, IncomingFile};
use super::serving::{
    head_of, not_found, say, write, ListenerEnd, Served, Serving, PIECE_BYTES, PIECE_TIMEOUT,
};
use crate::clock::continuous_now;

/// How long the rest of a refused upload is read and dropped, so the sender
/// gets to see the answer instead of a reset connection.
const REFUSED_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an ended inbox waits for the disk. One that hangs must not keep
/// the inbox open.
const DISK_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a picked folder cannot receive files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderRefusal {
    NotAFolder,
    /// The home folder itself, a hidden folder or the Library. Files there are
    /// read by other programs as settings.
    Protected,
    Unreadable,
}

impl FolderRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            Self::NotAFolder => "Choose a regular folder, not a link or an app.",
            Self::Protected => {
                "Choose another folder: not the home folder itself, a hidden one or one in Library."
            }
            Self::Unreadable => "neati could not open this folder.",
        }
    }
}

/// A file that arrived whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedFile {
    pub name: String,
    pub size: u64,
}

/// What an inbox has taken in so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InboxProgress {
    pub received: Vec<ReceivedFile>,
    /// Uploads running right now, their bytes and how many of those are here.
    pub arriving: u32,
    pub arriving_bytes: u64,
    pub arrived_bytes: u64,
}

#[derive(Debug, Default)]
struct Taken {
    ledger: InboxLedger,
    received: Vec<ReceivedFile>,
    arriving: Vec<Arc<Arrival>>,
}

type Shared = Arc<Mutex<Taken>>;

fn lock(taken: &Shared) -> MutexGuard<'_, Taken> {
    taken
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Debug)]
struct Arrival {
    length: u64,
    written: AtomicU64,
}

#[derive(Debug)]
struct Inbox {
    token: ShareToken,
    folder: Arc<InboxFolder>,
    ends_at: Duration,
    taken: Shared,
    /// Read by every piece of disk work while it runs, so that taking it for
    /// writing waits for all of them.
    disk: Arc<RwLock<()>>,
}

impl Inbox {
    /// Runs `work` off the threads that serve sockets. It goes on when its
    /// connection is cut, and [`Served::settled`] waits for it.
    async fn on_disk<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let busy = self.disk.clone().read_owned().await;
        // A result nobody waits for any more is dropped before `busy`, and an
        // unfinished file is removed by that.
        let (done, _busy) = tokio::task::spawn_blocking(move || (work(), busy))
            .await
            .map_err(io::Error::other)?;
        done
    }

    fn taken(&self) -> MutexGuard<'_, Taken> {
        lock(&self.taken)
    }

    /// What a sender may still send, by the inbox's own limit and the disk.
    fn bytes_left(&self) -> u64 {
        let free = self.folder.free_bytes().unwrap_or(0);
        self.taken()
            .ledger
            .bytes_left()
            .min(free.saturating_sub(KEEP_FREE_BYTES))
    }
}

/// A running inbox. Dropping it stops it.
#[derive(Debug)]
pub struct InboxListener {
    inbox: Arc<Inbox>,
    serving: Serving,
}

impl InboxListener {
    /// Binds `address` on a free port and starts taking files. Must run inside
    /// a Tokio runtime.
    pub async fn start(
        address: IpAddr,
        token: ShareToken,
        folder: Arc<InboxFolder>,
        lifetime: Duration,
    ) -> io::Result<Self> {
        let inbox = Arc::new(Inbox {
            token,
            folder,
            ends_at: continuous_now() + lifetime,
            taken: Shared::default(),
            disk: Arc::default(),
        });
        Ok(Self {
            serving: Serving::start(address, inbox.clone()).await?,
            inbox,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.serving.address()
    }

    pub fn time_left(&self) -> Duration {
        self.inbox.time_left()
    }

    pub fn progress(&self) -> InboxProgress {
        let taken = self.inbox.taken();
        InboxProgress {
            received: taken.received.clone(),
            arriving: u32::try_from(taken.arriving.len()).unwrap_or(u32::MAX),
            arriving_bytes: taken.arriving.iter().map(|one| one.length).sum(),
            arrived_bytes: taken
                .arriving
                .iter()
                .map(|one| one.written.load(Ordering::Relaxed))
                .sum(),
        }
    }

    /// Closes the socket and cuts running uploads. Safe to call twice.
    pub fn stop(&self) {
        self.serving.stop();
    }

    /// Whether [`Self::ended`] has resolved.
    pub fn has_ended(&self) -> bool {
        self.serving.has_ended()
    }

    /// Resolves once the socket is closed and every upload has ended: a file is
    /// in [`Self::progress`] by then, or not in the folder.
    pub fn ended(&self) -> impl std::future::Future<Output = ListenerEnd> + Send + 'static {
        self.serving.ended()
    }
}

impl Served for Inbox {
    fn time_left(&self) -> Duration {
        self.ends_at.saturating_sub(continuous_now())
    }

    async fn settled(&self) {
        let _ = timeout(DISK_TIMEOUT, self.disk.write()).await;
    }

    async fn answer(&self, stream: &mut TcpStream, head: &[u8], body: Vec<u8>) -> io::Result<()> {
        let Ok(head) = RequestHead::parse(head) else {
            return say(stream, "400 Bad Request", "Bad request.", false).await;
        };
        let head_only = head.method == Method::Head;
        // An inbox hands out no files, so the page is its only address.
        if self.expired() || head.route(&self.token, 0) != Route::Page {
            return not_found(stream, head_only).await;
        }
        match head.method {
            Method::Get | Method::Head => send_page(stream, self, head_only).await,
            Method::Put => {
                let (status, text) = match take_in(stream, self, &head, body).await? {
                    Ok(()) => ("201 Created", "Sent."),
                    Err(refusal) => refusal,
                };
                say(stream, status, text, false).await?;
                if status != "201 Created" {
                    drop_the_rest(stream).await;
                }
                Ok(())
            }
            Method::Other => say(stream, "405 Method Not Allowed", "Not allowed.", false).await,
        }
    }
}

async fn send_page(stream: &mut TcpStream, inbox: &Inbox, head_only: bool) -> io::Result<()> {
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let page = receive_page::render(&nonce, inbox.time_left().as_secs(), inbox.bytes_left());
    let mut answer = head_of(
        "200 OK",
        &receive_page::content_security_policy(&nonce),
        &format!(
            "Content-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n",
            page.len()
        ),
    );
    if !head_only {
        answer.push_str(&page);
    }
    write(stream, answer.as_bytes()).await
}

/// Ends the answer and reads on for a moment. The place of this connection is
/// held meanwhile, so the time is short whatever the sender does.
async fn drop_the_rest(stream: &mut TcpStream) {
    use tokio::io::AsyncWriteExt;
    let deadline = tokio::time::Instant::now() + REFUSED_TIMEOUT;
    let _ = timeout_at(deadline, stream.shutdown()).await;
    let mut piece = vec![0; 64 * 1024];
    while let Ok(Ok(1..)) = timeout_at(deadline, stream.read(&mut piece)).await {}
}

type Refusal = (&'static str, &'static str);

const NOT_SAVED: Refusal = (
    "500 Internal Server Error",
    "The other computer could not save this file.",
);

/// One booked upload. Dropping it gives the booking back and removes the
/// unfinished file, also when the listener cuts the connection off.
struct Upload {
    taken: Shared,
    arrival: Arc<Arrival>,
    file: Option<Arc<IncomingFile>>,
}

impl Upload {
    fn admit(inbox: &Inbox, length: u64) -> Result<Self, InboxRefusal> {
        let free = inbox.folder.free_bytes().unwrap_or(0);
        let arrival = Arc::new(Arrival {
            length,
            written: AtomicU64::new(0),
        });
        let mut taken = inbox.taken();
        taken.ledger.admit(length, free)?;
        taken.arriving.push(arrival.clone());
        Ok(Self {
            taken: inbox.taken.clone(),
            arrival,
            file: None,
        })
    }

    fn written(&self) -> u64 {
        self.arrival.written.load(Ordering::Relaxed)
    }

    fn wrote(&self, length: u64) {
        self.arrival.written.fetch_add(length, Ordering::Relaxed);
        lock(&self.taken).ledger.wrote(length);
    }

    /// Names the finished file and lists it. One step that a cut connection
    /// cannot split: a file that got its name is always listed.
    fn finish(mut self, wanted: &str) -> io::Result<()> {
        let file = self
            .file
            .take()
            .and_then(Arc::into_inner)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let name = file.place(wanted)?;
        let mut taken = lock(&self.taken);
        taken
            .arriving
            .retain(|one| !Arc::ptr_eq(one, &self.arrival));
        taken.received.push(ReceivedFile {
            name,
            size: self.arrival.length,
        });
        Ok(())
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        // The file goes first: an upload that is not listed left nothing.
        self.file = None;
        let mut taken = lock(&self.taken);
        let running = taken.arriving.len();
        taken
            .arriving
            .retain(|one| !Arc::ptr_eq(one, &self.arrival));
        // A finished upload is not among them any more and keeps its booking.
        if taken.arriving.len() < running {
            taken.ledger.give_back(
                self.arrival.length,
                self.arrival.written.load(Ordering::Relaxed),
            );
        }
    }
}

/// Takes one file in. An `Err` outside is a connection that broke; one inside
/// is what the sender is told.
async fn take_in(
    stream: &mut TcpStream,
    inbox: &Inbox,
    head: &RequestHead,
    early: Vec<u8>,
) -> io::Result<Result<(), Refusal>> {
    let (Some(length), false) = (head.content_length, head.encoded_body) else {
        return Ok(Err((
            "411 Length Required",
            "The size of the file has to be stated first.",
        )));
    };
    let Some(name) = head.file_name.as_deref().map(received_name) else {
        return Ok(Err(("400 Bad Request", "The file has no name.")));
    };
    let mut upload = match Upload::admit(inbox, length) {
        Ok(upload) => upload,
        Err(refusal) => {
            let status = match refusal {
                InboxRefusal::TooManyFiles => "403 Forbidden",
                InboxRefusal::TooManyBytes => "413 Content Too Large",
                InboxRefusal::DiskFull => "507 Insufficient Storage",
            };
            return Ok(Err((status, refusal.message())));
        }
    };
    let folder = inbox.folder.clone();
    let Ok(file) = inbox.on_disk(move || folder.create()).await else {
        return Ok(Err(NOT_SAVED));
    };
    let file = Arc::new(file);
    upload.file = Some(file.clone());
    if head.expects_continue && early.is_empty() {
        write(stream, b"HTTP/1.1 100 Continue\r\n\r\n").await?;
    }

    // What came with the head, and never more than was declared.
    let mut piece = early;
    piece.truncate(usize::try_from(length).unwrap_or(usize::MAX));
    while upload.written() < length {
        let wanted = usize::try_from(length - upload.written())
            .unwrap_or(PIECE_BYTES)
            .min(PIECE_BYTES);
        let deadline = tokio::time::Instant::now() + PIECE_TIMEOUT;
        let mut filled = piece.len();
        piece.resize(wanted.max(filled), 0);
        while filled < wanted {
            let read = timeout_at(deadline, stream.read(&mut piece[filled..]))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
            if read == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            filled += read;
        }
        if inbox.expired() {
            return Ok(Err(("410 Gone", "This link has ended.")));
        }
        let (target, offset) = (file.clone(), upload.written());
        let Ok(written) = inbox
            .on_disk(move || {
                target.write_at(&piece, offset)?;
                Ok(piece)
            })
            .await
        else {
            return Ok(Err(NOT_SAVED));
        };
        upload.wrote(written.len() as u64);
        piece = written;
        piece.clear();
    }
    drop(file);
    Ok(inbox
        .on_disk(move || upload.finish(&name))
        .await
        .map_err(|_| NOT_SAVED))
}

#[cfg(all(test, target_os = "macos"))]
mod tests;
