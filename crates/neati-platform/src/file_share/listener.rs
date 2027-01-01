//! The listener of one share: its page and its files, `GET` and `HEAD` only.
//! Connections, deadlines and the end are [`super::serving`].

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::share::http::requested_range;
use neati_core::domain::share::names::content_disposition;
use neati_core::domain::share::page::{self, PageFile, CONTENT_SECURITY_POLICY};
use neati_core::domain::share::{
    ByteRange, DownloadLedger, Method, RequestHead, Route, ShareToken,
};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use super::files::PickedFile;
use super::serving::{
    head_of, not_found, say, write, ListenerEnd, Served, Serving, PIECE_BYTES, PIECE_TIMEOUT,
};
use crate::clock::continuous_now;

/// What a listener hands out, and until when.
#[derive(Debug)]
pub struct ShareOffer {
    pub token: ShareToken,
    pub files: Vec<(String, Arc<PickedFile>)>,
    pub max_downloads: u32,
    pub lifetime: Duration,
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

impl Served for Share {
    fn time_left(&self) -> Duration {
        self.ends_at.saturating_sub(continuous_now())
    }

    async fn answer(&self, stream: &mut TcpStream, head: &[u8], _body: Vec<u8>) -> io::Result<()> {
        respond(stream, self, head).await
    }
}

/// A running listener. Dropping it stops it.
#[derive(Debug)]
pub struct ShareListener {
    share: Arc<Share>,
    serving: Serving,
}

impl ShareListener {
    /// Binds `address` on a free port and starts serving. Must run inside a
    /// Tokio runtime.
    pub async fn start(address: IpAddr, offer: ShareOffer) -> io::Result<Self> {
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
        Ok(Self {
            serving: Serving::start(address, share.clone()).await?,
            share,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.serving.address()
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
        self.serving.stop();
    }

    /// Resolves once the socket is closed and every transfer has ended.
    pub fn ended(&self) -> impl std::future::Future<Output = ListenerEnd> + Send + 'static {
        self.serving.ended()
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
    if matches!(head.method, Method::Put | Method::Other) {
        return say(stream, "405 Method Not Allowed", "Not allowed.", false).await;
    }
    match route {
        Route::Page => send_page(stream, share, head_only).await,
        Route::File(index) => send_file(stream, share, &share.files[index], &head).await,
        Route::Unknown => Ok(()),
    }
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
        CONTENT_SECURITY_POLICY,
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
                CONTENT_SECURITY_POLICY,
                &format!("Content-Range: bytes */{size}\r\nContent-Length: 0\r\n"),
            );
            return write(stream, answer.as_bytes()).await;
        }
    };
    let answer = head_of(
        status,
        CONTENT_SECURITY_POLICY,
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
        let deadline = tokio::time::Instant::now() + PIECE_TIMEOUT;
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
