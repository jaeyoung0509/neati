//! A small HTTP/1.1 listener for one share.
//!
//! It exists only while a share runs. One request per connection, `GET` and
//! `HEAD` only, a fixed number of connections, and a deadline on every read
//! and write. When the time is up, or the owner stops it, the socket closes
//! and running transfers are cut off.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::share::http::{requested_range, MAX_HEAD_BYTES};
use neati_core::domain::share::names::content_disposition;
use neati_core::domain::share::page::{self, PageFile, CONTENT_SECURITY_POLICY};
use neati_core::domain::share::{
    ByteRange, DownloadLedger, Method, RequestHead, Route, ShareToken,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;
use tokio::time::timeout;

use super::files::PickedFile;
use crate::clock::continuous_now;

/// Connections served at once; more are turned away.
pub const MAX_CONNECTIONS: usize = 16;
/// One address of the network may hold this many: what a browser opens to one
/// site. A tunnel brings everybody in from this Mac, so that is not counted.
const MAX_PER_PEER: usize = 6;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one piece may take to leave this machine, however little of it
/// moves at a time.
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);
const PIECE_BYTES: usize = 256 * 1024;
/// Timers stop while the Mac sleeps, so the end is looked at again this often.
/// Nothing is served late in between: every request and piece checks it too.
const EXPIRY_CHECK: Duration = Duration::from_secs(10);

/// What a listener hands out, and until when.
#[derive(Debug)]
pub struct ShareOffer {
    pub token: ShareToken,
    pub files: Vec<(String, Arc<PickedFile>)>,
    pub max_downloads: u32,
    pub lifetime: Duration,
}

/// Why a listener closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerEnd {
    Stopped,
    Expired,
}

/// One file's counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareProgress {
    pub started: u32,
    pub completed: u32,
    pub changed: bool,
}

#[derive(Debug)]
struct SharedFile {
    name: String,
    file: Arc<PickedFile>,
    /// A strong validator that says nothing about the file.
    etag: String,
    ledger: Mutex<DownloadLedger>,
}

impl SharedFile {
    fn ledger(&self) -> MutexGuard<'_, DownloadLedger> {
        self.ledger
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[derive(Debug)]
struct Share {
    token: ShareToken,
    files: Vec<SharedFile>,
    max_downloads: u32,
    ends_at: Duration,
    transfers: AtomicU32,
}

impl Share {
    fn time_left(&self) -> Duration {
        self.ends_at.saturating_sub(continuous_now())
    }

    fn expired(&self) -> bool {
        self.time_left().is_zero()
    }
}

/// A running listener. Dropping it stops it.
#[derive(Debug)]
pub struct ShareListener {
    address: SocketAddr,
    share: Arc<Share>,
    stop: watch::Sender<bool>,
    ended: watch::Receiver<Option<ListenerEnd>>,
}

impl ShareListener {
    /// Binds `address` on a free port and starts serving. Must run inside a
    /// Tokio runtime.
    pub async fn start(address: IpAddr, offer: ShareOffer) -> io::Result<Self> {
        let listener = TcpListener::bind((address, 0)).await?;
        let address = listener.local_addr()?;
        let share = Arc::new(Share {
            token: offer.token,
            files: offer
                .files
                .into_iter()
                .map(|(name, file)| SharedFile {
                    ledger: Mutex::new(DownloadLedger::new(offer.max_downloads, file.size())),
                    etag: format!("\"{}\"", uuid::Uuid::new_v4().simple()),
                    name,
                    file,
                })
                .collect(),
            max_downloads: offer.max_downloads,
            ends_at: continuous_now() + offer.lifetime,
            transfers: AtomicU32::new(0),
        });
        let (stop, stopped) = watch::channel(false);
        let (end, ended) = watch::channel(None);
        let served = share.clone();
        tokio::spawn(async move {
            let reason = serve(listener, served, stopped).await;
            end.send_replace(Some(reason));
        });
        Ok(Self {
            address,
            share,
            stop,
            ended,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn time_left(&self) -> Duration {
        self.share.time_left()
    }

    /// Transfers running right now.
    pub fn transfers(&self) -> u32 {
        self.share.transfers.load(Ordering::Relaxed)
    }

    /// Counters in the order the files were offered.
    pub fn progress(&self) -> Vec<ShareProgress> {
        self.share
            .files
            .iter()
            .map(|file| {
                let ledger = file.ledger();
                ShareProgress {
                    started: ledger.started(),
                    completed: ledger.completed(),
                    changed: !file.file.is_unchanged(),
                }
            })
            .collect()
    }

    /// Closes the socket and cuts running transfers. Safe to call twice.
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }

    /// Resolves once the socket is closed and every transfer has ended.
    pub fn ended(&self) -> impl std::future::Future<Output = ListenerEnd> + Send + 'static {
        let mut ended = self.ended.clone();
        async move {
            let reason = ended.wait_for(Option::is_some).await;
            reason
                .ok()
                .and_then(|reason| *reason)
                .unwrap_or(ListenerEnd::Stopped)
        }
    }
}

impl Drop for ShareListener {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn serve(
    listener: TcpListener,
    share: Arc<Share>,
    mut stopped: watch::Receiver<bool>,
) -> ListenerEnd {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut connections = JoinSet::new();
    let peers = Peers::default();
    let end = loop {
        if share.expired() {
            break ListenerEnd::Expired;
        }
        tokio::select! {
            biased;
            // An error means the owner is gone, which is a stop as well.
            _ = asked_to_stop(&mut stopped) => break ListenerEnd::Stopped,
            _ = tokio::time::sleep(share.time_left().min(EXPIRY_CHECK)) => {}
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept() => match accepted {
                Ok((stream, from)) => {
                    match (peers.admit(from.ip()), slots.clone().try_acquire_owned()) {
                        (Some(peer), Ok(slot)) => {
                            connections.spawn(answer(stream, share.clone(), (slot, peer)));
                        }
                        _ => turn_away(stream),
                    }
                }
                // Out of descriptors, or the peer left before the accept.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            },
        }
    };
    drop(listener);
    connections.shutdown().await;
    end
}

/// How many connections each address holds.
#[derive(Clone, Default)]
struct Peers(Arc<Mutex<HashMap<IpAddr, usize>>>);

/// One connection's place, given back when it ends.
struct Peer(Option<(Peers, IpAddr)>);

impl Peers {
    fn held(&self) -> MutexGuard<'_, HashMap<IpAddr, usize>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn admit(&self, address: IpAddr) -> Option<Peer> {
        let address = address.to_canonical();
        if address.is_loopback() {
            return Some(Peer(None));
        }
        let mut held = self.held();
        let count = held.entry(address).or_default();
        if *count >= MAX_PER_PEER {
            return None;
        }
        *count += 1;
        Some(Peer(Some((self.clone(), address))))
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let Some((peers, address)) = &self.0 else {
            return;
        };
        let mut held = peers.held();
        if let Some(count) = held.get_mut(address) {
            *count -= 1;
            if *count == 0 {
                held.remove(address);
            }
        }
    }
}

async fn asked_to_stop(stopped: &mut watch::Receiver<bool>) {
    let _ = stopped.wait_for(|stop| *stop).await;
}

/// Says "busy" if that takes no waiting, and closes.
fn turn_away(stream: TcpStream) {
    let _ = stream.try_write(
        b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 5\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
}

async fn answer(mut stream: TcpStream, share: Arc<Share>, _place: (OwnedSemaphorePermit, Peer)) {
    let Ok(Some(head)) = timeout(HEAD_TIMEOUT, read_head(&mut stream)).await else {
        return;
    };
    // A failed write means the recipient left; there is nobody to tell.
    let _ = respond(&mut stream, &share, &head).await;
    let _ = timeout(HEAD_TIMEOUT, stream.shutdown()).await;
}

/// The request up to its blank line, or `None` when it is too long or the
/// peer stopped early.
async fn read_head(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut head = Vec::with_capacity(1024);
    let mut piece = [0; 1024];
    loop {
        let read = stream.read(&mut piece).await.ok()?;
        if read == 0 {
            return None;
        }
        let from = head.len().saturating_sub(3);
        head.extend_from_slice(&piece[..read]);
        if let Some(end) = head[from..]
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
        {
            head.truncate(from + end + 4);
            return (head.len() <= MAX_HEAD_BYTES).then_some(head);
        }
        if head.len() > MAX_HEAD_BYTES {
            return None;
        }
    }
}

async fn respond(stream: &mut TcpStream, share: &Share, head: &[u8]) -> io::Result<()> {
    let Ok(head) = RequestHead::parse(head) else {
        return say(stream, "400 Bad Request", "Bad request.", false).await;
    };
    let head_only = head.method == Method::Head;
    if share.expired() {
        return not_found(stream, head_only).await;
    }
    let route = head.route(&share.token, share.files.len());
    if route == Route::Unknown {
        return not_found(stream, head_only).await;
    }
    if head.method == Method::Other {
        return say(stream, "405 Method Not Allowed", "Not allowed.", false).await;
    }
    match route {
        Route::Page => send_page(stream, share, head_only).await,
        Route::File(index) => send_file(stream, share, &share.files[index], &head).await,
        Route::Unknown => Ok(()),
    }
}

async fn write(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    timeout(WRITE_TIMEOUT, stream.write_all(bytes))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

/// Headers every answer carries. `no-store` and `no-transform` also keep a
/// proxy in between from keeping a copy or recompressing it.
fn head_of(status: &str, extra: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n\
         Cache-Control: private, no-store, no-transform\r\n\
         Referrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\n\
         X-Robots-Tag: noindex, nofollow, noarchive\r\n\
         Content-Security-Policy: {CONTENT_SECURITY_POLICY}\r\n\
         Connection: close\r\n\
         {extra}\r\n"
    )
}

async fn say(stream: &mut TcpStream, status: &str, text: &str, head_only: bool) -> io::Result<()> {
    let mut answer = head_of(
        status,
        &format!(
            "Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n",
            text.len()
        ),
    );
    if !head_only {
        answer.push_str(text);
    }
    write(stream, answer.as_bytes()).await
}

async fn not_found(stream: &mut TcpStream, head_only: bool) -> io::Result<()> {
    say(
        stream,
        "404 Not Found",
        "This link does not exist or has ended.",
        head_only,
    )
    .await
}

async fn send_page(stream: &mut TcpStream, share: &Share, head_only: bool) -> io::Result<()> {
    let files: Vec<PageFile> = share
        .files
        .iter()
        .map(|file| PageFile {
            name: file.name.clone(),
            size: file.file.size(),
            used_up: file.ledger().started() >= share.max_downloads,
        })
        .collect();
    let page = page::render(&share.token, &files, share.time_left().as_secs());
    let mut answer = head_of(
        "200 OK",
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

/// Counts one running transfer for as long as it lives.
struct Transfer<'a> {
    share: &'a Share,
    file: &'a SharedFile,
    start: u64,
    length: u64,
    sent: u64,
}

impl Drop for Transfer<'_> {
    /// Also runs when the listener cuts the connection off.
    fn drop(&mut self) {
        self.file
            .ledger()
            .settle(self.start, self.length, self.sent);
        self.share.transfers.fetch_sub(1, Ordering::Relaxed);
    }
}

async fn send_file(
    stream: &mut TcpStream,
    share: &Share,
    shared: &SharedFile,
    head: &RequestHead,
) -> io::Result<()> {
    let size = shared.file.size();
    let head_only = head.method == Method::Head;
    if !shared.file.is_unchanged() {
        return say(
            stream,
            "410 Gone",
            "This file changed after it was shared. Ask for a new link.",
            head_only,
        )
        .await;
    }
    let (status, start, length, range) = match requested_range(head, &shared.etag, size) {
        ByteRange::Full => ("200 OK", 0, size, String::new()),
        ByteRange::Partial { start, length } => (
            "206 Partial Content",
            start,
            length,
            format!(
                "Content-Range: bytes {start}-{}/{size}\r\n",
                start + length - 1
            ),
        ),
        ByteRange::Unsatisfiable => {
            let answer = head_of(
                "416 Range Not Satisfiable",
                &format!("Content-Range: bytes */{size}\r\nContent-Length: 0\r\n"),
            );
            return write(stream, answer.as_bytes()).await;
        }
    };
    let answer = head_of(
        status,
        &format!(
            "Content-Type: application/octet-stream\r\n\
             Content-Length: {length}\r\n\
             Content-Disposition: {}\r\n\
             Accept-Ranges: bytes\r\n\
             ETag: {}\r\n{range}",
            content_disposition(&shared.name),
            shared.etag,
        ),
    );
    if head_only {
        return write(stream, answer.as_bytes()).await;
    }
    if shared.ledger().admit(start, length).is_err() {
        return say(
            stream,
            "403 Forbidden",
            "The download limit for this file has been reached. Ask for a new link.",
            false,
        )
        .await;
    }
    share.transfers.fetch_add(1, Ordering::Relaxed);
    let mut transfer = Transfer {
        share,
        file: shared,
        start,
        length,
        sent: 0,
    };
    write(stream, answer.as_bytes()).await?;
    let mut buffer = Vec::new();
    while transfer.sent < length {
        let offset = start + transfer.sent;
        let wanted = usize::try_from(length - transfer.sent)
            .unwrap_or(PIECE_BYTES)
            .min(PIECE_BYTES);
        let file = shared.file.clone();
        let mut piece = std::mem::take(&mut buffer);
        // Disk reads block, so they stay off the threads that serve sockets.
        let (piece, read) = tokio::task::spawn_blocking(move || {
            piece.resize(wanted, 0);
            let read = file.read_at(&mut piece, offset);
            // Looked at after the read, so bytes of an edited file never leave.
            (
                piece,
                read.map(|read| if file.is_unchanged() { read } else { 0 }),
            )
        })
        .await
        .map_err(io::Error::other)?;
        let read = read?;
        if read == 0 || share.expired() {
            // The declared length is not reached, so the recipient sees a
            // broken download and not a complete one.
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut rest = &piece[..read];
        let deadline = tokio::time::Instant::now() + WRITE_TIMEOUT;
        while !rest.is_empty() {
            // Counted as it goes, so a recipient that leaves inside a piece
            // is still charged for what it got.
            let sent = tokio::time::timeout_at(deadline, stream.write(rest))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
            if sent == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            transfer.sent += sent as u64;
            rest = &rest[sent..];
        }
        buffer = piece;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
