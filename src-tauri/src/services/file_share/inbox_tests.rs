//! The receiving workflow against real loopback listeners and temporary folders.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use neati_core::domain::share::ShareToken;
use neati_platform::file_share::{InboxFolder, InboxListener};
use neati_platform::SystemActionProvider;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use uuid::Uuid;

use super::inbox::InboxDesk;
use crate::file_share::picker::InboxFolderPicker;
use crate::file_share::transport::InboxTransport;
use crate::models::{InboxFile, ShareEnd};
use crate::services::ports::PortFuture;

struct Picks(Option<PathBuf>);

impl InboxFolderPicker for Picks {
    fn pick(&self) -> Result<Option<PathBuf>, String> {
        Ok(self.0.clone())
    }
}

/// Listens on loopback whatever address it is asked for, and remembers it.
struct Loopback {
    address: Option<Ipv4Addr>,
    asked: Mutex<Vec<Ipv4Addr>>,
}

impl InboxTransport for Loopback {
    fn local_address(&self) -> Option<Ipv4Addr> {
        self.address
    }

    fn receive(
        &self,
        address: Ipv4Addr,
        token: ShareToken,
        folder: Arc<InboxFolder>,
        lifetime: Duration,
    ) -> PortFuture<'_, Result<InboxListener, String>> {
        Box::pin(async move {
            self.asked.lock().unwrap().push(address);
            InboxListener::start(Ipv4Addr::LOCALHOST.into(), token, folder, lifetime)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

#[derive(Default)]
struct Shown(Mutex<Vec<PathBuf>>);

impl SystemActionProvider for Shown {
    fn reveal_path(&self, path: &Path) -> Result<(), String> {
        self.0.lock().unwrap().push(path.to_path_buf());
        Ok(())
    }
    fn open_folder(&self, _path: &Path) -> Result<(), String> {
        unreachable!("an inbox only shows")
    }
    fn open_terminal(&self, _path: &Path) -> Result<(), String> {
        unreachable!("an inbox only shows")
    }
    fn open_storage_settings(&self) -> Result<(), String> {
        unreachable!("an inbox only shows")
    }
    fn open_full_disk_access_settings(&self) -> Result<(), String> {
        unreachable!("an inbox only shows")
    }
}

struct Fixture {
    home: tempfile::TempDir,
    shown: Arc<Shown>,
    transport: Arc<Loopback>,
    desk: InboxDesk,
}

const MINUTE: Duration = Duration::from_secs(60);

fn fixture(folder: &str, address: Option<Ipv4Addr>, minute: Duration) -> Fixture {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(folder)).unwrap();
    let shown = Arc::new(Shown::default());
    let transport = Arc::new(Loopback {
        address,
        asked: Mutex::default(),
    });
    let desk = InboxDesk::new(
        Arc::new(Picks(Some(home.path().join(folder)))),
        transport.clone(),
        shown.clone(),
        Some(home.path().to_path_buf()),
    )
    .with_minute(minute);
    Fixture {
        home,
        shown,
        transport,
        desk,
    }
}

const HERE: Option<Ipv4Addr> = Some(Ipv4Addr::new(192, 168, 7, 7));

/// Sends one file to the link and answers the status line.
async fn send(url: &str, name: &str, content: &str) -> std::io::Result<String> {
    let (host, path) = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .unwrap();
    let mut stream = TcpStream::connect(host).await?;
    let request = format!(
        "PUT /{path} HTTP/1.1\r\nContent-Length: {}\r\nX-File-Name: {name}\r\n\r\n{content}",
        content.len()
    );
    stream.write_all(request.as_bytes()).await?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await?;
    Ok(answer.lines().next().unwrap_or_default().to_string())
}

#[tokio::test]
async fn a_started_inbox_takes_files_until_it_is_stopped() {
    let inbox = fixture("In", HERE, MINUTE);
    let picked = inbox.desk.choose_folder().await.unwrap().unwrap();
    assert_eq!(picked.folder, "~/In");
    // Picking opens nothing.
    assert!(inbox.transport.asked.lock().unwrap().is_empty());
    let active = inbox.desk.start(picked.id, 60).await.unwrap();
    assert_eq!(*inbox.transport.asked.lock().unwrap(), [HERE.unwrap()]);
    assert_eq!(
        send(&active.url, "a.txt", "hello").await.unwrap(),
        "HTTP/1.1 201 Created"
    );
    let file = InboxFile {
        name: "a.txt".into(),
        size_bytes: 5,
    };
    assert_eq!(
        inbox.desk.status().active.unwrap().files,
        std::slice::from_ref(&file)
    );

    inbox.desk.stop().await;
    let status = inbox.desk.status();
    assert!(status.active.is_none());
    let last = status.last.unwrap();
    assert_eq!((last.end, last.files), (ShareEnd::Stopped, vec![file]));
    assert!(send(&active.url, "b.txt", "late").await.is_err());
    assert_eq!(
        std::fs::read_dir(inbox.home.path().join("In"))
            .unwrap()
            .count(),
        1
    );
}

#[tokio::test]
async fn what_arrived_is_shown_in_finder_even_after_the_end() {
    let inbox = fixture("In", HERE, MINUTE);
    assert!(inbox.desk.reveal().is_err());
    let picked = inbox.desk.choose_folder().await.unwrap().unwrap();
    let active = inbox.desk.start(picked.id, 15).await.unwrap();
    send(&active.url, "a.txt", "x").await.unwrap();
    inbox.desk.reveal().unwrap();
    inbox.desk.stop().await;
    std::fs::remove_file(inbox.home.path().join("In/a.txt")).unwrap();
    inbox.desk.reveal().unwrap();
    let shown = inbox.shown.0.lock().unwrap();
    assert!(shown[0].ends_with("In/a.txt"));
    assert!(shown[1].ends_with("In"));
}

#[tokio::test]
async fn one_choice_starts_one_inbox_and_one_runs_at_a_time() {
    let inbox = fixture("In", HERE, MINUTE);
    assert!(inbox.desk.start(Uuid::new_v4(), 60).await.is_err());
    let first = inbox.desk.choose_folder().await.unwrap().unwrap();
    let second = inbox.desk.choose_folder().await.unwrap().unwrap();
    assert!(inbox.desk.start(first.id, 61).await.is_err());
    inbox.desk.start(first.id, 60).await.unwrap();
    assert!(inbox.desk.start(second.id, 60).await.is_err());
    inbox.desk.stop().await;
    assert!(inbox.desk.start(first.id, 60).await.is_err());
    inbox.desk.start(second.id, 60).await.unwrap();
    assert_eq!(inbox.transport.asked.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn an_inbox_ends_when_its_time_is_up() {
    let inbox = fixture("In", HERE, Duration::from_millis(4));
    let picked = inbox.desk.choose_folder().await.unwrap().unwrap();
    let active = inbox.desk.start(picked.id, 15).await.unwrap();
    for _ in 0..500 {
        if inbox.desk.status().active.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(inbox.desk.status().last.unwrap().end, ShareEnd::Expired);
    assert!(send(&active.url, "late", "x").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_closes_an_inbox_and_leaves_no_part() {
    let inbox = fixture("In", HERE, MINUTE);
    let picked = inbox.desk.choose_folder().await.unwrap().unwrap();
    let active = inbox.desk.start(picked.id, 15).await.unwrap();
    let (host, path) = active.url[7..].split_once('/').unwrap();
    let mut half = TcpStream::connect(host).await.unwrap();
    let request =
        format!("PUT /{path} HTTP/1.1\r\nContent-Length: 9\r\nX-File-Name: a\r\n\r\nhalf");
    half.write_all(request.as_bytes()).await.unwrap();
    while inbox.desk.status().active.unwrap().arriving == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    inbox.desk.shut_down();
    let folder = inbox.home.path().join("In");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    for _ in 0..500 {
        if send(&active.url, "late", "x").await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the inbox still takes files");
}

#[tokio::test]
async fn nothing_starts_without_a_network_or_in_a_protected_folder() {
    let inbox = fixture("In", None, MINUTE);
    let picked = inbox.desk.choose_folder().await.unwrap().unwrap();
    assert!(inbox.desk.start(picked.id, 60).await.is_err());
    assert!(inbox.transport.asked.lock().unwrap().is_empty());

    let hidden = fixture(".ssh", HERE, MINUTE);
    assert!(hidden.desk.choose_folder().await.is_err());
}
