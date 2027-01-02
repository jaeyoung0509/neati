//! Every test talks to a real listener on the loopback address and writes to a
//! temporary folder.

use super::*;
use neati_core::domain::share::http::page_path;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

const HOUR: Duration = Duration::from_secs(3_600);

struct Fixture {
    home: tempfile::TempDir,
    token: ShareToken,
    listener: InboxListener,
}

impl Fixture {
    async fn new(lifetime: Duration) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("In");
        std::fs::create_dir(&folder).unwrap();
        let token = ShareToken::generate();
        let listener = InboxListener::start(
            Ipv4Addr::LOCALHOST.into(),
            token.clone(),
            Arc::new(InboxFolder::open(&folder, home.path()).unwrap()),
            lifetime,
        )
        .await
        .unwrap();
        Self {
            home,
            token,
            listener,
        }
    }

    fn folder(&self) -> PathBuf {
        self.home.path().join("In")
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(self.folder())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    async fn open(&self, request: &str) -> TcpStream {
        let mut stream = TcpStream::connect(self.listener.address()).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        stream
    }

    async fn upload(&self, name: &str, content: &[u8]) -> String {
        let mut stream = self.begin(name, content.len()).await;
        stream.write_all(content).await.unwrap();
        answer(&mut stream).await
    }

    async fn begin(&self, name: &str, length: usize) -> TcpStream {
        self.open(&format!(
            "PUT {} HTTP/1.1\r\nHost: x\r\nContent-Length: {length}\r\nX-File-Name: {name}\r\n\r\n",
            page_path(&self.token)
        ))
        .await
    }

    /// Waits until nothing is arriving and the folder has settled.
    async fn settled(&self) {
        for _ in 0..500 {
            if self.listener.progress().arriving == 0
                && !self
                    .names()
                    .iter()
                    .any(|name| name.ends_with(".neati-part"))
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("an upload stayed behind: {:?}", self.names());
    }
}

async fn answer(stream: &mut TcpStream) -> String {
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer).await;
    String::from_utf8_lossy(&answer).into_owned()
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|index| (index % 251) as u8).collect()
}

#[tokio::test]
async fn a_sender_opens_the_page_and_the_exact_bytes_arrive() {
    let inbox = Fixture::new(HOUR).await;
    let mut page = inbox
        .open(&format!("GET {} HTTP/1.1\r\n\r\n", page_path(&inbox.token)))
        .await;
    let page = answer(&mut page).await;
    assert!(page.starts_with("HTTP/1.1 200 OK"));
    assert!(page.contains("script-src 'nonce-") && page.contains("Choose files"));
    // The page says nothing about where files go.
    assert!(!page.contains(inbox.folder().to_str().unwrap()));

    let content = bytes(PIECE_BYTES * 3 + 17);
    let answer = inbox.upload("%EC%82%AC%EC%A7%84.jpg", &content).await;
    assert!(answer.starts_with("HTTP/1.1 201 Created"), "{answer}");
    assert!(std::fs::read(inbox.folder().join("사진.jpg")).unwrap() == content);
    assert_eq!(
        inbox.listener.progress(),
        InboxProgress {
            received: vec![ReceivedFile {
                name: "사진.jpg".into(),
                size: content.len() as u64
            }],
            ..InboxProgress::default()
        }
    );
}

#[tokio::test]
async fn small_and_empty_files_that_come_with_the_head_arrive_whole() {
    let inbox = Fixture::new(HOUR).await;
    let mut stream = inbox
        .open(&format!(
            "PUT {} HTTP/1.1\r\nContent-Length: 5\r\nX-File-Name: a.txt\r\n\r\nhello and more",
            page_path(&inbox.token)
        ))
        .await;
    assert!(answer(&mut stream).await.contains("201 Created"));
    assert!(inbox.upload("empty", b"").await.contains("201 Created"));
    // No more than was declared is kept.
    assert_eq!(
        std::fs::read(inbox.folder().join("a.txt")).unwrap(),
        b"hello"
    );
    assert_eq!(std::fs::read(inbox.folder().join("empty")).unwrap(), b"");
}

#[tokio::test]
async fn names_stay_in_the_folder_and_replace_nothing() {
    let inbox = Fixture::new(HOUR).await;
    std::fs::write(inbox.folder().join("a.txt"), "mine").unwrap();
    for name in ["a.txt", "..%2F..%2Fa.txt", "%2F%2Ezshrc", ".zshrc"] {
        assert!(inbox.upload(name, b"sent").await.contains("201 Created"));
    }
    assert_eq!(
        inbox.names(),
        ["_.._a.txt", "_.zshrc", "a 2.txt", "a.txt", "zshrc"]
    );
    assert_eq!(
        std::fs::read_to_string(inbox.folder().join("a.txt")).unwrap(),
        "mine"
    );
    assert_eq!(std::fs::read_dir(inbox.home.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn only_the_link_opens_an_inbox() {
    let inbox = Fixture::new(HOUR).await;
    let page = page_path(&inbox.token);
    let other = page_path(&ShareToken::generate());
    for target in [
        other.as_str(),
        "/",
        &format!("{page}1"),
        &format!("{page}a.txt"),
    ] {
        let mut stream = inbox
            .open(&format!(
                "PUT {target} HTTP/1.1\r\nContent-Length: 1\r\nX-File-Name: a\r\n\r\nx"
            ))
            .await;
        assert!(
            answer(&mut stream).await.contains("404 Not Found"),
            "{target}"
        );
    }
    let mut stream = inbox
        .open(&format!(
            "POST {page} HTTP/1.1\r\nContent-Length: 1\r\n\r\nx"
        ))
        .await;
    assert!(answer(&mut stream).await.contains("405 Method Not Allowed"));
    assert!(inbox.names().is_empty());
}

#[tokio::test]
async fn an_upload_without_a_size_or_a_name_or_too_large_is_refused_unread() {
    let inbox = Fixture::new(HOUR).await;
    let page = page_path(&inbox.token);
    for (headers, status) in [
        ("X-File-Name: a\r\n", "411 Length Required"),
        (
            "X-File-Name: a\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n",
            "411 Length Required",
        ),
        ("Content-Length: 1\r\n", "400 Bad Request"),
        (
            "X-File-Name: a\r\nContent-Length: 99999999999999\r\n",
            "413 Content Too Large",
        ),
    ] {
        let mut stream = inbox
            .open(&format!("PUT {page} HTTP/1.1\r\n{headers}\r\n"))
            .await;
        let answer = answer(&mut stream).await;
        assert!(answer.contains(status), "{headers}: {answer}");
    }
    inbox.settled().await;
    assert!(inbox.names().is_empty());
}

#[tokio::test]
async fn an_upload_that_breaks_off_leaves_nothing() {
    let inbox = Fixture::new(HOUR).await;
    let mut stream = inbox.begin("half.bin", PIECE_BYTES * 2).await;
    stream.write_all(&bytes(PIECE_BYTES + 10)).await.unwrap();
    while inbox.listener.progress().arrived_bytes == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(inbox.listener.progress().arriving, 1);
    assert!(inbox.names()[0].ends_with(".neati-part"));
    drop(stream);
    inbox.settled().await;
    assert!(inbox.names().is_empty());
    assert!(inbox.listener.progress().received.is_empty());
}

#[tokio::test]
async fn stopping_cuts_an_upload_and_removes_its_part() {
    let inbox = Fixture::new(HOUR).await;
    let mut stream = inbox.begin("half.bin", PIECE_BYTES * 2).await;
    stream.write_all(&bytes(PIECE_BYTES + 10)).await.unwrap();
    while inbox.listener.progress().arrived_bytes == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    inbox.listener.stop();
    assert_eq!(inbox.listener.ended().await, ListenerEnd::Stopped);
    inbox.settled().await;
    assert!(inbox.names().is_empty());
}

#[tokio::test]
async fn an_inbox_ends_by_itself() {
    let inbox = Fixture::new(Duration::from_millis(80)).await;
    assert_eq!(inbox.listener.ended().await, ListenerEnd::Expired);
    assert!(inbox.listener.time_left().is_zero());
    assert!(inbox.names().is_empty());
}

#[tokio::test]
async fn a_client_that_asks_first_is_told_to_go_on() {
    let inbox = Fixture::new(HOUR).await;
    let mut stream = inbox
        .open(&format!(
            "PUT {} HTTP/1.1\r\nContent-Length: 2\r\nX-File-Name: a\r\nExpect: 100-continue\r\n\r\n",
            page_path(&inbox.token)
        ))
        .await;
    let mut go = [0; 25];
    stream.read_exact(&mut go).await.unwrap();
    assert_eq!(&go, b"HTTP/1.1 100 Continue\r\n\r\n");
    stream.write_all(b"ok").await.unwrap();
    assert!(answer(&mut stream).await.contains("201 Created"));
}

/// Holds the only disk thread of [`one_at_a_time`] until it is dropped.
struct Gate {
    reached: tokio::sync::oneshot::Receiver<()>,
    _hold: std::sync::mpsc::Sender<()>,
}

impl Gate {
    /// Takes its turn behind the disk work that is waiting now.
    fn queue() -> Self {
        let (reach, reached) = tokio::sync::oneshot::channel();
        let (hold, held) = std::sync::mpsc::channel::<()>();
        tokio::task::spawn_blocking(move || {
            let _ = reach.send(());
            let _ = held.recv();
        });
        Self {
            reached,
            _hold: hold,
        }
    }

    /// Waits until everything that was queued before it is done, and lets the
    /// connections go on with that.
    async fn reached(&mut self) {
        (&mut self.reached).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Runs `test` where the disk does one thing at a time, in order.
fn one_at_a_time(test: impl std::future::Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap()
        .block_on(test);
}

/// The last step of an upload goes on when its connection is cut. Whoever
/// stopped the inbox has to hear of that file, or it turns up in the folder and
/// in no list.
#[test]
fn a_file_that_gets_its_name_while_the_inbox_stops_is_in_the_final_list() {
    one_at_a_time(async {
        let inbox = Fixture::new(HOUR).await;
        let before_creating = Gate::queue();
        let _sender = inbox.begin("late.txt", 0).await;
        while inbox.listener.progress().arriving == 0 {
            tokio::task::yield_now().await;
        }
        let mut before_naming = Gate::queue();
        drop(before_creating);
        before_naming.reached().await;

        inbox.listener.stop();
        let ended = tokio::spawn(inbox.listener.ended());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!ended.is_finished(), "the file is still on its way");
        assert!(!inbox.listener.has_ended());

        drop(before_naming);
        assert_eq!(ended.await.unwrap(), ListenerEnd::Stopped);
        assert!(inbox.listener.has_ended());
        assert_eq!(inbox.names(), ["late.txt"]);
        let progress = inbox.listener.progress();
        assert_eq!(progress.arriving, 0);
        assert_eq!(
            progress.received,
            [ReceivedFile {
                name: "late.txt".into(),
                size: 0
            }]
        );
    });
}

/// A piece that is still being written keeps its file. An inbox that says it is
/// over has left no part behind.
#[test]
fn an_ended_inbox_has_cleared_away_what_was_being_written() {
    one_at_a_time(async {
        let inbox = Fixture::new(HOUR).await;
        let mut sender = inbox.begin("cut.bin", 2).await;
        while inbox.names().is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let mut before_writing = Gate::queue();
        before_writing.reached().await;
        sender.write_all(b"ab").await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;

        inbox.listener.stop();
        let ended = tokio::spawn(inbox.listener.ended());
        tokio::time::sleep(Duration::from_millis(50)).await;
        drop(before_writing);
        ended.await.unwrap();
        assert_eq!(inbox.names(), Vec::<String>::new());
        assert_eq!(inbox.listener.progress(), InboxProgress::default());
    });
}
