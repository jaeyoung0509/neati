//! The sharing workflow against real loopback listeners. No test opens a real
//! tunnel: the tunnel is a stand-in, or a script named `cloudflared`.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use neati_core::domain::share::http::page_path;
use neati_core::domain::share::ShareToken;
use neati_platform::file_share::{ShareListener, ShareOffer};
use neati_platform::PlatformEnvironment;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use uuid::Uuid;

use super::desk::ShareDesk;
use crate::file_share::picker::ShareFilePicker;
use crate::file_share::transport::{
    NativeShareTransport, RunningTunnel, ShareTransport, StartCancel,
};
use crate::models::{ShareEnd, ShareReach, ShareTerms};
use crate::services::ports::PortFuture;

const HOST: &str = "https://quiet-river-demo.trycloudflare.com";

/// Whether `address` still answers for this share. A bare connection proves
/// nothing: a test running beside this one may have been given the freed port.
async fn serves(address: SocketAddr, token: &ShareToken) -> bool {
    let Ok(mut stream) = TcpStream::connect(address).await else {
        return false;
    };
    let request = format!("GET {} HTTP/1.1\r\n\r\n", page_path(token));
    if stream.write_all(request.as_bytes()).await.is_err() {
        return false;
    }
    let mut start = [0; 12];
    matches!(
        tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut start)).await,
        Ok(Ok(_)) if &start == b"HTTP/1.1 200"
    )
}

struct Picks(Vec<PathBuf>);

impl ShareFilePicker for Picks {
    fn pick(&self) -> Result<Vec<PathBuf>, String> {
        Ok(self.0.clone())
    }
}

/// Listens on loopback whatever address it is asked for, and remembers what
/// that was.
struct FakeTransport {
    address: Option<Ipv4Addr>,
    tunnel: bool,
    /// Makes a tunnel wait until it is cancelled.
    slow: bool,
    listens: Mutex<Vec<Ipv4Addr>>,
    listening: Mutex<Vec<(SocketAddr, ShareToken)>>,
    opened: AtomicUsize,
    stopped: Arc<AtomicUsize>,
    alive: watch::Sender<bool>,
}

impl Default for FakeTransport {
    fn default() -> Self {
        Self {
            address: Some(Ipv4Addr::new(192, 168, 7, 7)),
            tunnel: true,
            slow: false,
            listens: Mutex::default(),
            listening: Mutex::default(),
            opened: AtomicUsize::new(0),
            stopped: Arc::default(),
            alive: watch::channel(true).0,
        }
    }
}

struct FakeTunnel {
    stopped: Arc<AtomicUsize>,
    done: bool,
    alive: watch::Receiver<bool>,
}

impl RunningTunnel for FakeTunnel {
    fn url(&self) -> String {
        HOST.to_string()
    }

    fn ended(&self) -> PortFuture<'static, ()> {
        let mut alive = self.alive.clone();
        Box::pin(async move {
            let _ = alive.wait_for(|alive| !alive).await;
        })
    }

    fn stop(&mut self) {
        if !std::mem::replace(&mut self.done, true) {
            self.stopped.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl ShareTransport for FakeTransport {
    fn local_address(&self) -> Option<Ipv4Addr> {
        self.address
    }

    fn tunnel_available(&self) -> bool {
        self.tunnel
    }

    fn listen(
        &self,
        address: Ipv4Addr,
        offer: ShareOffer,
    ) -> PortFuture<'_, Result<ShareListener, String>> {
        Box::pin(async move {
            self.listens.lock().unwrap().push(address);
            let token = offer.token.clone();
            let listener = ShareListener::start(Ipv4Addr::LOCALHOST.into(), offer)
                .await
                .map_err(|error| error.to_string())?;
            self.listening
                .lock()
                .unwrap()
                .push((listener.address(), token));
            Ok(listener)
        })
    }

    fn open_tunnel(
        &self,
        _origin: SocketAddr,
        cancel: StartCancel,
    ) -> PortFuture<'_, Result<Box<dyn RunningTunnel>, String>> {
        Box::pin(async move {
            self.opened.fetch_add(1, Ordering::SeqCst);
            if self.slow {
                while !cancel.is_cancelled() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                return Err("cancelled".to_string());
            }
            Ok(Box::new(FakeTunnel {
                stopped: self.stopped.clone(),
                done: false,
                alive: self.alive.subscribe(),
            }) as Box<dyn RunningTunnel>)
        })
    }
}

struct Fixture {
    _folder: tempfile::TempDir,
    transport: Arc<FakeTransport>,
    desk: Arc<ShareDesk>,
}

fn fixture(files: &[(&str, &str)], transport: FakeTransport, minute: Duration) -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let paths = files
        .iter()
        .map(|(name, content)| {
            let path = folder.path().join(name);
            std::fs::write(&path, content).unwrap();
            path
        })
        .collect();
    let transport = Arc::new(transport);
    let desk = ShareDesk::new(Arc::new(Picks(paths)), transport.clone()).with_minute(minute);
    Fixture {
        _folder: folder,
        transport,
        desk: Arc::new(desk),
    }
}

fn plain(transport: FakeTransport) -> Fixture {
    fixture(
        &[("report.txt", "hello")],
        transport,
        Duration::from_secs(60),
    )
}

fn terms(reach: ShareReach) -> ShareTerms {
    ShareTerms {
        reach,
        lifetime_minutes: 15,
        max_downloads: 5,
    }
}

impl Fixture {
    async fn confirmation(&self, reach: ShareReach) -> Uuid {
        let selection = self.desk.choose_files().await.unwrap().unwrap();
        self.desk.confirm(selection.id, terms(reach)).unwrap().id
    }

    /// Whether the last share still answers.
    async fn reachable(&self) -> bool {
        let last = self.transport.listening.lock().unwrap().last().cloned();
        let (address, token) = last.unwrap();
        serves(address, &token).await
    }

    async fn until_ended(&self) -> Option<ShareEnd> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let status = self.desk.status();
            if status.active.is_none() && !status.starting {
                return status.last_end;
            }
            assert!(Instant::now() < deadline, "the share is still running");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

#[tokio::test]
async fn nothing_listens_until_a_person_starts_a_confirmed_share() {
    let share = plain(FakeTransport::default());
    share.desk.status();
    let selection = share.desk.choose_files().await.unwrap().unwrap();
    let confirmation = share
        .desk
        .confirm(selection.id, terms(ShareReach::Public))
        .unwrap();
    assert_eq!(confirmation.files[0].name, "report.txt");
    assert_eq!(confirmation.total_bytes, 5);
    assert!(share.transport.listens.lock().unwrap().is_empty());
    assert_eq!(share.transport.opened.load(Ordering::SeqCst), 0);
    // Neither a made-up id nor the id of the pick starts anything.
    assert!(share.desk.start(Uuid::new_v4(), true).await.is_err());
    assert!(share.desk.start(selection.id, true).await.is_err());
    assert!(share.transport.listens.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_public_share_listens_only_on_loopback_behind_the_tunnel() {
    let share = plain(FakeTransport::default());
    let id = share.confirmation(ShareReach::Public).await;
    let active = share.desk.start(id, false).await.unwrap();
    assert_eq!(
        *share.transport.listens.lock().unwrap(),
        [Ipv4Addr::LOCALHOST]
    );
    assert!(active.url.starts_with(&format!("{HOST}/s/")));
    assert!((14 * 60..=15 * 60).contains(&active.seconds_left));
}

#[tokio::test]
async fn the_local_network_is_a_separate_choice_that_opens_no_tunnel() {
    let share = plain(FakeTransport::default());
    let id = share.confirmation(ShareReach::LocalNetwork).await;
    let active = share.desk.start(id, false).await.unwrap();
    assert_eq!(
        *share.transport.listens.lock().unwrap(),
        [Ipv4Addr::new(192, 168, 7, 7)]
    );
    assert_eq!(share.transport.opened.load(Ordering::SeqCst), 0);
    assert!(active.url.starts_with("http://"));

    // The link serves the picked file, from the identity that was picked.
    let rest = active.url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host).await.unwrap();
    stream
        .write_all(format!("GET /{path}1 HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("hello"));
}

#[tokio::test]
async fn ids_work_once_and_only_one_share_runs() {
    let share = plain(FakeTransport::default());
    let first = share.confirmation(ShareReach::LocalNetwork).await;
    let second = share.confirmation(ShareReach::Public).await;
    share.desk.start(first, false).await.unwrap();
    let refusal = share.desk.start(second, false).await.unwrap_err();
    assert!(refusal.contains("Stop the running share"), "{refusal}");
    share.desk.stop().await;
    // The refused start did not use up its confirmation; the first did.
    assert!(share.desk.start(first, false).await.is_err());
    share.desk.start(second, false).await.unwrap();
}

#[tokio::test]
async fn likely_secrets_need_an_explicit_yes() {
    let share = fixture(
        &[("server.pem", "x"), ("report.txt", "hello")],
        FakeTransport::default(),
        Duration::from_secs(60),
    );
    let selection = share.desk.choose_files().await.unwrap().unwrap();
    let confirmation = share
        .desk
        .confirm(selection.id, terms(ShareReach::Public))
        .unwrap();
    assert!(confirmation.needs_secret_consent);
    let refusal = share.desk.start(confirmation.id, false).await.unwrap_err();
    assert!(refusal.contains("may hold secrets"), "{refusal}");
    assert!(share.transport.listens.lock().unwrap().is_empty());
    share.desk.start(confirmation.id, true).await.unwrap();
}

#[tokio::test]
async fn stopping_ends_the_listener_and_the_tunnel() {
    let share = plain(FakeTransport::default());
    let id = share.confirmation(ShareReach::Public).await;
    share.desk.start(id, false).await.unwrap();
    assert!(share.reachable().await);
    share.desk.stop().await;
    share.desk.stop().await;
    assert_eq!(share.until_ended().await, Some(ShareEnd::Stopped));
    assert!(!share.reachable().await);
    assert_eq!(share.transport.stopped.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn expiry_ends_the_listener_and_the_tunnel() {
    let share = fixture(
        &[("report.txt", "hello")],
        FakeTransport::default(),
        Duration::from_millis(20),
    );
    let id = share.confirmation(ShareReach::Public).await;
    share.desk.start(id, false).await.unwrap();
    assert_eq!(share.until_ended().await, Some(ShareEnd::Expired));
    assert!(!share.reachable().await);
    let deadline = Instant::now() + Duration::from_secs(5);
    while share.transport.stopped.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the tunnel is still running");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_lost_tunnel_ends_the_share() {
    let share = plain(FakeTransport::default());
    let id = share.confirmation(ShareReach::Public).await;
    share.desk.start(id, false).await.unwrap();
    share.transport.alive.send_replace(false);
    assert_eq!(share.until_ended().await, Some(ShareEnd::TunnelEnded));
    let deadline = Instant::now() + Duration::from_secs(5);
    while share.reachable().await {
        assert!(Instant::now() < deadline, "the listener is still open");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn quitting_ends_everything_before_it_returns() {
    let share = plain(FakeTransport::default());
    let id = share.confirmation(ShareReach::Public).await;
    share.desk.start(id, false).await.unwrap();
    share.desk.shut_down();
    assert_eq!(share.transport.stopped.load(Ordering::SeqCst), 1);
    assert!(share.desk.status().active.is_none());
}

#[tokio::test]
async fn a_start_can_be_stopped_while_the_tunnel_connects() {
    let share = plain(FakeTransport {
        slow: true,
        ..FakeTransport::default()
    });
    let id = share.confirmation(ShareReach::Public).await;
    let desk = share.desk.clone();
    let start = tokio::spawn(async move { desk.start(id, false).await });
    while !share.desk.status().starting || share.transport.opened.load(Ordering::SeqCst) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    share.desk.stop().await;
    assert!(start.await.unwrap().is_err());
    assert!(!share.desk.status().starting);
    assert!(!share.reachable().await);
}

#[tokio::test]
async fn a_missing_tunnel_program_or_network_is_refused_before_a_confirmation() {
    let share = plain(FakeTransport {
        tunnel: false,
        address: None,
        ..FakeTransport::default()
    });
    let status = share.desk.status();
    assert!(!status.tunnel_available);
    assert_eq!(status.tunnel_install_command, "brew install cloudflared");
    let selection = share.desk.choose_files().await.unwrap().unwrap();
    let refusal = share
        .desk
        .confirm(selection.id, terms(ShareReach::Public))
        .unwrap_err();
    assert!(refusal.contains("brew install cloudflared"), "{refusal}");
    assert!(share
        .desk
        .confirm(selection.id, terms(ShareReach::LocalNetwork))
        .is_err());
}

#[tokio::test]
async fn terms_outside_the_offered_choices_are_refused() {
    let share = plain(FakeTransport::default());
    let selection = share.desk.choose_files().await.unwrap().unwrap();
    let endless = ShareTerms {
        lifetime_minutes: 1_000_000,
        ..terms(ShareReach::Public)
    };
    assert!(share.desk.confirm(selection.id, endless).is_err());
}

#[tokio::test]
async fn a_file_that_changed_after_the_pick_is_not_shared() {
    let share = plain(FakeTransport::default());
    let id = share.confirmation(ShareReach::LocalNetwork).await;
    std::fs::write(share._folder.path().join("report.txt"), "something else").unwrap();
    let refusal = share.desk.start(id, false).await.unwrap_err();
    assert!(refusal.contains("changed"), "{refusal}");
    assert!(share.transport.listens.lock().unwrap().is_empty());
    assert!(!share.desk.status().starting);
}

#[tokio::test]
async fn a_pick_nobody_uses_is_closed_without_another_visit() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("report.txt");
    std::fs::write(&path, "hello").unwrap();
    let desk = ShareDesk::new(
        Arc::new(Picks(vec![path])),
        Arc::new(FakeTransport::default()),
    )
    .with_selection_ttl(Duration::from_millis(100));
    desk.choose_files().await.unwrap().unwrap();
    assert_eq!(desk.held_selections(), 1);
    let deadline = Instant::now() + Duration::from_secs(10);
    while desk.held_selections() > 0 {
        assert!(Instant::now() < deadline, "the files are still open");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn too_many_files_and_a_closed_dialog_hold_nothing() {
    let none = fixture(&[], FakeTransport::default(), Duration::from_secs(60));
    assert_eq!(none.desk.choose_files().await.unwrap(), None);
    let names: Vec<String> = (0..21).map(|index| format!("{index}.txt")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x")).collect();
    let many = fixture(&files, FakeTransport::default(), Duration::from_secs(60));
    assert!(many.desk.choose_files().await.unwrap_err().contains("20"));
}

/// The whole native path with a script in place of `cloudflared`, and what it
/// leaves in the log.
#[cfg(unix)]
#[tokio::test]
async fn a_native_public_share_runs_and_logs_nothing_that_identifies_it() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("cloudflared");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\necho 'INF |  {HOST}  |' >&2\necho 'INF Registered tunnel connection' >&2\nsleep 2\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let file = folder.path().join("very-private-name.txt");
    std::fs::write(&file, "hello").unwrap();
    let environment = PlatformEnvironment::native()
        .with_only_stated_tools()
        .with_tool("cloudflared", &program);
    let desk = ShareDesk::new(
        Arc::new(Picks(vec![file])),
        Arc::new(NativeShareTransport::new(Arc::new(environment))),
    );
    assert!(desk.status().tunnel_available);
    let selection = desk.choose_files().await.unwrap().unwrap();
    let confirmation = desk
        .confirm(selection.id, terms(ShareReach::Public))
        .unwrap();
    let active = desk.start(confirmation.id, false).await.unwrap();
    assert!(active.url.starts_with(HOST));

    let deadline = Instant::now() + Duration::from_secs(20);
    while desk.status().active.is_some() {
        assert!(Instant::now() < deadline, "the share is still running");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(desk.status().last_end, Some(ShareEnd::TunnelEnded));
    let log = std::fs::read_to_string(crate::diagnostics::log_file_path()).unwrap();
    assert!(log.contains("The share tunnel ended before the share did."));
    let token = active.url.rsplit('/').nth(1).unwrap();
    assert!(token.len() > 32);
    for private in [token, "very-private-name", "quiet-river-demo"] {
        assert!(!log.contains(private), "the log holds a share detail");
    }
}

#[test]
fn a_missing_cloudflared_is_reported_as_missing() {
    let environment = PlatformEnvironment::native().with_missing_tool("cloudflared");
    let transport = NativeShareTransport::new(Arc::new(environment));
    assert!(!transport.tunnel_available());
}
