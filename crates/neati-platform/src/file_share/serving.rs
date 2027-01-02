//! A small HTTP/1.1 server for one link.
//!
//! It exists only while a share or an inbox runs. One request per connection,
//! a fixed number of connections, and a deadline on every read and write. When
//! the time is up, or the owner stops it, the socket closes and running
//! transfers are cut off.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::share::http::MAX_HEAD_BYTES;
use neati_core::domain::share::page::CONTENT_SECURITY_POLICY;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;
use tokio::time::timeout;

/// Connections served at once; more are turned away.
pub const MAX_CONNECTIONS: usize = 16;
/// One address of the network may hold this many: what a browser opens to one
/// site. A tunnel brings everybody in from this Mac, so that is not counted.
pub(super) const MAX_PER_PEER: usize = 6;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one piece may take to leave or reach this machine, however little
/// of it moves at a time.
pub(super) const PIECE_TIMEOUT: Duration = Duration::from_secs(60);
pub(super) const PIECE_BYTES: usize = 256 * 1024;
/// Timers stop while the Mac sleeps, so the end is looked at again this often.
/// Nothing is served late in between: every request and piece checks it too.
const EXPIRY_CHECK: Duration = Duration::from_secs(10);

/// Why a listener closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerEnd {
    Stopped,
    Expired,
}

/// What answers the requests of one link.
pub(super) trait Served: Send + Sync + 'static {
    fn time_left(&self) -> Duration;

    fn expired(&self) -> bool {
        self.time_left().is_zero()
    }

    /// Answers one request. `body` is what arrived together with the head.
    fn answer(
        &self,
        stream: &mut TcpStream,
        head: &[u8],
        body: Vec<u8>,
    ) -> impl Future<Output = io::Result<()>> + Send;

    /// Waits for what cut connections had already handed to the disk.
    fn settled(&self) -> impl Future<Output = ()> + Send {
        async {}
    }
}

/// A running server. Dropping it stops it.
#[derive(Debug)]
pub(super) struct Serving {
    address: SocketAddr,
    stop: watch::Sender<bool>,
    ended: watch::Receiver<Option<ListenerEnd>>,
}

impl Serving {
    /// Binds `address` on a free port and starts serving. Must run inside a
    /// Tokio runtime.
    pub(super) async fn start(address: IpAddr, served: Arc<impl Served>) -> io::Result<Self> {
        let listener = TcpListener::bind((address, 0)).await?;
        let address = listener.local_addr()?;
        let (stop, stopped) = watch::channel(false);
        let (end, ended) = watch::channel(None);
        tokio::spawn(async move {
            let reason = serve(listener, served, stopped).await;
            end.send_replace(Some(reason));
        });
        Ok(Self {
            address,
            stop,
            ended,
        })
    }

    pub(super) fn address(&self) -> SocketAddr {
        self.address
    }

    pub(super) fn stop(&self) {
        self.stop.send_replace(true);
    }

    pub(super) fn has_ended(&self) -> bool {
        self.ended.borrow().is_some()
    }

    pub(super) fn ended(&self) -> impl Future<Output = ListenerEnd> + Send + 'static {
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

impl Drop for Serving {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn serve(
    listener: TcpListener,
    served: Arc<impl Served>,
    mut stopped: watch::Receiver<bool>,
) -> ListenerEnd {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut connections = JoinSet::new();
    let peers = Peers::default();
    let end = loop {
        if served.expired() {
            break ListenerEnd::Expired;
        }
        tokio::select! {
            biased;
            // An error means the owner is gone, which is a stop as well.
            _ = asked_to_stop(&mut stopped) => break ListenerEnd::Stopped,
            _ = tokio::time::sleep(served.time_left().min(EXPIRY_CHECK)) => {}
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept() => match accepted {
                Ok((stream, from)) => {
                    match (peers.admit(from.ip()), slots.clone().try_acquire_owned()) {
                        (Some(peer), Ok(slot)) => {
                            connections.spawn(converse(stream, served.clone(), (slot, peer)));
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
    served.settled().await;
    end
}

/// How many connections each address holds.
#[derive(Clone, Default)]
pub(super) struct Peers(Arc<Mutex<HashMap<IpAddr, usize>>>);

/// One connection's place, given back when it ends.
pub(super) struct Peer(Option<(Peers, IpAddr)>);

impl Peers {
    fn held(&self) -> MutexGuard<'_, HashMap<IpAddr, usize>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn admit(&self, address: IpAddr) -> Option<Peer> {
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

async fn converse(
    mut stream: TcpStream,
    served: Arc<impl Served>,
    _place: (OwnedSemaphorePermit, Peer),
) {
    let Ok(Some((head, body))) = timeout(HEAD_TIMEOUT, read_head(&mut stream)).await else {
        return;
    };
    // A failed write means the other side left; there is nobody to tell.
    let _ = served.answer(&mut stream, &head, body).await;
    let _ = timeout(HEAD_TIMEOUT, stream.shutdown()).await;
}

/// The request up to its blank line and what came after it, or `None` when it
/// is too long or the peer stopped early.
async fn read_head(stream: &mut TcpStream) -> Option<(Vec<u8>, Vec<u8>)> {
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
            let body = head.split_off(from + end + 4);
            return (head.len() <= MAX_HEAD_BYTES).then_some((head, body));
        }
        if head.len() > MAX_HEAD_BYTES {
            return None;
        }
    }
}

pub(super) async fn write(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    timeout(PIECE_TIMEOUT, stream.write_all(bytes))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

/// Headers every answer carries. `no-store` and `no-transform` also keep a
/// proxy in between from keeping a copy or recompressing it.
pub(super) fn head_of(status: &str, policy: &str, extra: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n\
         Cache-Control: private, no-store, no-transform\r\n\
         Referrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\n\
         X-Robots-Tag: noindex, nofollow, noarchive\r\n\
         Content-Security-Policy: {policy}\r\n\
         Connection: close\r\n\
         {extra}\r\n"
    )
}

pub(super) async fn say(
    stream: &mut TcpStream,
    status: &str,
    text: &str,
    head_only: bool,
) -> io::Result<()> {
    let mut answer = head_of(
        status,
        CONTENT_SECURITY_POLICY,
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

pub(super) async fn not_found(stream: &mut TcpStream, head_only: bool) -> io::Result<()> {
    say(
        stream,
        "404 Not Found",
        "This link does not exist or has ended.",
        head_only,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One device of the network must not keep everyone else out.
    #[test]
    fn one_address_cannot_take_every_place() {
        let peers = Peers::default();
        let stranger: IpAddr = "192.168.1.9".parse().unwrap();
        let mapped: IpAddr = "::ffff:192.168.1.9".parse().unwrap();
        let mut held: Vec<Peer> = (0..MAX_PER_PEER)
            .map(|_| peers.admit(stranger).expect("a place"))
            .collect();
        assert!(peers.admit(stranger).is_none());
        assert!(peers.admit(mapped).is_none(), "the same address");
        assert!(peers.admit("192.168.1.10".parse().unwrap()).is_some());
        // Everyone who comes through the tunnel arrives from this Mac.
        let local: Vec<_> = (0..MAX_CONNECTIONS)
            .map(|_| peers.admit("127.0.0.1".parse().unwrap()))
            .collect();
        assert!(local.iter().all(Option::is_some));

        held.pop();
        assert!(peers.admit(stranger).is_some());
        held.clear();
        assert!(peers.held().is_empty());
    }
}
