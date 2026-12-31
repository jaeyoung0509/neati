//! Every test talks to a real listener on the loopback address.

use super::*;
use neati_core::domain::share::http::{file_path, page_path};
use std::net::Ipv4Addr;
use std::path::PathBuf;

const HOUR: Duration = Duration::from_secs(3_600);

struct Fixture {
    folder: tempfile::TempDir,
    token: ShareToken,
    listener: ShareListener,
}

impl Fixture {
    async fn new(files: &[(&str, Vec<u8>)], max_downloads: u32, lifetime: Duration) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let token = ShareToken::generate();
        let files = files
            .iter()
            .map(|(name, content)| {
                let path = folder.path().join(name);
                std::fs::write(&path, content).unwrap();
                (name.to_string(), Arc::new(PickedFile::open(&path).unwrap()))
            })
            .collect();
        let listener = ShareListener::start(
            Ipv4Addr::LOCALHOST.into(),
            ShareOffer {
                token: token.clone(),
                files,
                max_downloads,
                lifetime,
            },
        )
        .await
        .unwrap();
        Self {
            folder,
            token,
            listener,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    async fn send(&self, request: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(self.listener.address()).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        read_answer(&mut stream).await
    }

    async fn get(&self, path: &str, headers: &str) -> (String, Vec<u8>) {
        self.send(&format!("GET {path} HTTP/1.1\r\nHost: x\r\n{headers}\r\n"))
            .await
    }

    async fn file(&self, index: usize, headers: &str) -> (String, Vec<u8>) {
        self.get(&file_path(&self.token, index), headers).await
    }
}

async fn read_answer(stream: &mut TcpStream) -> (String, Vec<u8>) {
    let mut answer = Vec::new();
    // A cut connection may end in a reset; what arrived is the answer.
    let _ = stream.read_to_end(&mut answer).await;
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(answer.len());
    let head = String::from_utf8_lossy(&answer[..split]).into_owned();
    let body = answer.get(split + 4..).unwrap_or_default().to_vec();
    (head, body)
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|index| (index % 251) as u8).collect()
}

#[tokio::test]
async fn a_recipient_opens_the_page_and_downloads_the_exact_bytes() {
    let content = bytes(PIECE_BYTES * 2 + 17);
    let share = Fixture::new(&[("보고서.pdf", content.clone())], 5, HOUR).await;
    let (head, page) = share.get(&page_path(&share.token), "").await;
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert!(String::from_utf8(page).unwrap().contains("보고서.pdf"));

    let (head, body) = share.file(0, "").await;
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert!(head.contains(&format!("Content-Length: {}", content.len())));
    assert!(head.contains("Content-Disposition: attachment;"));
    assert!(head.contains("Content-Type: application/octet-stream"));
    assert!(body == content);
}

#[tokio::test]
async fn every_answer_forbids_storing_sniffing_and_leaking_the_address() {
    let share = Fixture::new(&[("a.html", b"<script>1</script>".to_vec())], 5, HOUR).await;
    let page = page_path(&share.token);
    for path in [page.as_str(), &format!("{page}1"), "/nothing"] {
        let (head, _) = share.get(path, "").await;
        for header in [
            "Cache-Control: private, no-store, no-transform",
            "Referrer-Policy: no-referrer",
            "X-Content-Type-Options: nosniff",
            "X-Robots-Tag: noindex",
            "Content-Security-Policy: default-src 'none'",
            "Connection: close",
        ] {
            assert!(head.contains(header), "{header}");
        }
    }
}

#[tokio::test]
async fn nothing_but_the_shared_files_is_reachable() {
    let share = Fixture::new(&[("a.txt", b"shared".to_vec())], 5, HOUR).await;
    std::fs::write(share.path("private.txt"), b"private").unwrap();
    let page = page_path(&share.token);
    let other = page_path(&ShareToken::generate());
    let mut answers = std::collections::HashSet::new();
    for path in [
        "/".to_string(),
        "/private.txt".to_string(),
        format!("{page}private.txt"),
        format!("{page}../private.txt"),
        format!("{page}%2e%2e/private.txt"),
        format!("{page}{}", share.path("private.txt").display()),
        format!("{page}2"),
        format!("{page}0"),
        other.clone(),
        format!("{other}1"),
    ] {
        let (head, body) = share.get(&path, "").await;
        assert!(head.starts_with("HTTP/1.1 404"), "{path}");
        answers.insert((head, body));
    }
    assert_eq!(answers.len(), 1, "a probe cannot tell the reasons apart");
}

#[tokio::test]
async fn uploads_are_refused_and_change_nothing() {
    let share = Fixture::new(&[("a.txt", b"shared".to_vec())], 5, HOUR).await;
    let path = file_path(&share.token, 0);
    for method in ["PUT", "POST", "DELETE", "PATCH", "OPTIONS"] {
        let (head, _) = share
            .send(&format!(
                "{method} {path} HTTP/1.1\r\nContent-Length: 0\r\n\r\n"
            ))
            .await;
        assert!(head.starts_with("HTTP/1.1 405"), "{method}: {head}");
        // Without the token even the refusal says nothing.
        let (head, _) = share.send(&format!("{method} /x HTTP/1.1\r\n\r\n")).await;
        assert!(head.starts_with("HTTP/1.1 404"), "{method}: {head}");
    }
    assert_eq!(std::fs::read(share.path("a.txt")).unwrap(), b"shared");
}

#[tokio::test]
async fn previews_and_head_requests_do_not_use_a_download() {
    let share = Fixture::new(&[("a.txt", b"shared".to_vec())], 1, HOUR).await;
    for _ in 0..5 {
        share.get(&page_path(&share.token), "").await;
        let (head, body) = share
            .send(&format!(
                "HEAD {} HTTP/1.1\r\n\r\n",
                file_path(&share.token, 0)
            ))
            .await;
        assert!(head.starts_with("HTTP/1.1 200") && body.is_empty());
    }
    let (head, body) = share.file(0, "").await;
    assert!(head.starts_with("HTTP/1.1 200"));
    assert_eq!(body, b"shared");
}

#[tokio::test]
async fn the_download_cap_holds_against_repeats_and_ranges() {
    let share = Fixture::new(&[("a.txt", bytes(1_000)), ("b.txt", bytes(10))], 2, HOUR).await;
    for _ in 0..2 {
        assert!(share.file(0, "").await.0.starts_with("HTTP/1.1 200"));
    }
    assert!(share.file(0, "").await.0.starts_with("HTTP/1.1 403"));
    let mut extra = 0;
    while share
        .file(0, "Range: bytes=1-\r\n")
        .await
        .0
        .starts_with("HTTP/1.1 206")
    {
        extra += 1;
        assert!(extra <= 2, "ranges went around the cap");
    }
    let (_, page) = share.get(&page_path(&share.token), "").await;
    assert!(String::from_utf8(page)
        .unwrap()
        .contains("Download limit reached"));
    // The cap is per file.
    assert!(share.file(1, "").await.0.starts_with("HTTP/1.1 200"));
    let progress = share.listener.progress();
    assert_eq!((progress[0].started, progress[1].started), (2, 1));
}

#[tokio::test]
async fn an_interrupted_download_resumes_where_it_stopped() {
    let content = bytes(5_000);
    let share = Fixture::new(&[("a.bin", content.clone())], 1, HOUR).await;
    let (head, _) = share.file(0, "").await;
    let etag = head
        .lines()
        .find_map(|line| line.strip_prefix("ETag: "))
        .unwrap()
        .to_string();
    assert!(!etag.starts_with("W/"));
    let (head, body) = share
        .file(0, &format!("Range: bytes=1200-\r\nIf-Range: {etag}\r\n"))
        .await;
    assert!(head.starts_with("HTTP/1.1 206"));
    assert!(head.contains("Content-Range: bytes 1200-4999/5000"));
    assert_eq!(body, &content[1200..]);
    let (head, _) = share.file(0, "Range: bytes=5000-\r\n").await;
    assert!(head.starts_with("HTTP/1.1 416"));
}

#[tokio::test]
async fn a_file_edited_after_sharing_is_no_longer_handed_out() {
    let share = Fixture::new(&[("a.txt", b"first".to_vec())], 5, HOUR).await;
    std::fs::write(share.path("a.txt"), b"second version").unwrap();
    let (head, body) = share.file(0, "").await;
    assert!(head.starts_with("HTTP/1.1 410"));
    assert!(!String::from_utf8(body).unwrap().contains("second"));
    assert!(share.listener.progress()[0].changed);
}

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

/// Starts a download large enough that the socket buffers cannot hold it, and
/// leaves it unread.
async fn stalled_download(share: &Fixture) -> TcpStream {
    let mut stream = TcpStream::connect(share.listener.address()).await.unwrap();
    stream
        .write_all(format!("GET {} HTTP/1.1\r\n\r\n", file_path(&share.token, 0)).as_bytes())
        .await
        .unwrap();
    while share.listener.transfers() == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    stream
}

const LARGE: usize = 64 * 1024 * 1024;

#[tokio::test]
async fn stopping_closes_the_port_and_cuts_a_running_download() {
    let share = Fixture::new(&[("big", vec![7; LARGE])], 5, HOUR).await;
    let mut running = stalled_download(&share).await;
    let address = share.listener.address();
    let token = share.token.clone();
    assert!(serves(address, &token).await);
    share.listener.stop();
    assert_eq!(share.listener.ended().await, ListenerEnd::Stopped);
    assert!(!serves(address, &token).await);
    let (_, body) = read_answer(&mut running).await;
    assert!(body.len() < LARGE);
    assert_eq!(share.listener.transfers(), 0);
    assert_eq!(share.listener.progress()[0].completed, 0);
}

#[tokio::test]
async fn expiry_closes_the_port_and_cuts_a_running_download() {
    let share = Fixture::new(&[("big", vec![7; LARGE])], 5, Duration::from_millis(1_500)).await;
    let mut running = stalled_download(&share).await;
    let address = share.listener.address();
    let token = share.token.clone();
    assert_eq!(share.listener.ended().await, ListenerEnd::Expired);
    assert!(!serves(address, &token).await);
    let (_, body) = read_answer(&mut running).await;
    assert!(body.len() < LARGE);
}

#[tokio::test]
async fn dropping_the_listener_closes_the_port() {
    let share = Fixture::new(&[("a", b"x".to_vec())], 5, HOUR).await;
    let address = share.listener.address();
    let token = share.token.clone();
    assert!(serves(address, &token).await);
    let ended = share.listener.ended();
    drop(share);
    assert_eq!(ended.await, ListenerEnd::Stopped);
    assert!(!serves(address, &token).await);
}

#[tokio::test]
async fn connections_and_request_heads_are_bounded() {
    let share = Fixture::new(&[("a", b"x".to_vec())], 5, HOUR).await;
    let mut idle = Vec::new();
    for _ in 0..MAX_CONNECTIONS {
        idle.push(TcpStream::connect(share.listener.address()).await.unwrap());
    }
    let mut extra = TcpStream::connect(share.listener.address()).await.unwrap();
    let (head, _) = read_answer(&mut extra).await;
    assert!(head.starts_with("HTTP/1.1 503"), "{head}");

    drop(idle);
    // The freed slots are used again.
    let page = page_path(&share.token);
    let mut served = false;
    for _ in 0..100 {
        served = share.get(&page, "").await.0.starts_with("HTTP/1.1 200");
        if served {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(served);

    let long = format!("X: {}\r\n", "a".repeat(MAX_HEAD_BYTES));
    let (head, body) = share.get(&page, &long).await;
    assert!(
        head.is_empty() && body.is_empty(),
        "closed without an answer"
    );
}

#[tokio::test]
async fn debug_output_names_no_token() {
    let share = Fixture::new(&[("a", b"x".to_vec())], 5, HOUR).await;
    assert!(!format!("{:?}", share.listener).contains(share.token.expose()));
}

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
