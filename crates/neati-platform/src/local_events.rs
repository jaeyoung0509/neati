//! One-way messages from a short-lived neati command to the running app (#613).
//!
//! The channel is a Unix socket in neati's own folder: no port, no other
//! person, and no work while nobody writes. A message is one small write; the
//! app never answers.

use std::io;
use std::path::Path;

/// The largest message either side handles.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;

/// Calls `on_message` for every message, on a thread of its own, for as long
/// as this process runs. When another neati already listens it is left alone
/// and the answer is `AddrInUse`.
#[cfg(unix)]
pub fn listen(
    socket: &Path,
    on_message: impl Fn(Vec<u8>) + Send + 'static,
) -> io::Result<std::thread::JoinHandle<()>> {
    use std::io::Read;
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::Duration;

    if let Ok(found) = std::fs::symlink_metadata(socket) {
        // Only a socket is ours to replace, and only when nobody answers it.
        if !found.file_type().is_socket() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if UnixStream::connect(socket).is_ok() {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        std::fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    std::thread::Builder::new()
        .name("local-events".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    // Out of file handles, for example: do not spin on it.
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                };
                // SAFETY: geteuid has no failure modes.
                if peer_user(&stream) != Some(unsafe { libc::geteuid() }) {
                    continue;
                }
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut message = Vec::new();
                let read = stream
                    .take(MAX_MESSAGE_BYTES as u64 + 1)
                    .read_to_end(&mut message);
                if read.is_ok() && !message.is_empty() && message.len() <= MAX_MESSAGE_BYTES {
                    on_message(message);
                }
            }
        })
}

/// Hands one message to a listening neati. Fails when none listens.
#[cfg(unix)]
pub fn send(socket: &Path, message: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    if message.len() > MAX_MESSAGE_BYTES {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut stream = UnixStream::connect(socket)?;
    stream.set_write_timeout(Some(std::time::Duration::from_millis(500)))?;
    stream.write_all(message)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn peer_user(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let (mut user, mut group) = (0, 0);
    // SAFETY: the descriptor is open and both pointers are valid for writes.
    let answer = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut user, &mut group) };
    (answer == 0).then_some(user)
}

/// Elsewhere the socket's owner-only mode is the whole rule.
#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios"))))]
fn peer_user(_stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    // SAFETY: geteuid has no failure modes.
    Some(unsafe { libc::geteuid() })
}

#[cfg(not(unix))]
pub fn listen(
    _socket: &Path,
    _on_message: impl Fn(Vec<u8>) + Send + 'static,
) -> io::Result<std::thread::JoinHandle<()>> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(not(unix))]
pub fn send(_socket: &Path, _message: &[u8]) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;
    use std::time::Duration;

    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn a_message_arrives_whole_and_only_the_owner_may_send() {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("events.sock");
        let (heard, hears) = mpsc::channel();
        listen(&socket, move |message| heard.send(message).unwrap()).unwrap();

        send(&socket, b"one").unwrap();
        send(&socket, b"two").unwrap();

        assert_eq!(hears.recv_timeout(SOON).unwrap(), b"one");
        assert_eq!(hears.recv_timeout(SOON).unwrap(), b"two");
        let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_silent_or_oversized_sender_does_not_stop_the_next_one() {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("events.sock");
        let (heard, hears) = mpsc::channel();
        listen(&socket, move |message| heard.send(message).unwrap()).unwrap();

        let silent = std::os::unix::net::UnixStream::connect(&socket).unwrap();
        assert!(send(&socket, &vec![b'x'; MAX_MESSAGE_BYTES + 1]).is_err());
        send(&socket, b"after").unwrap();

        assert_eq!(hears.recv_timeout(SOON).unwrap(), b"after");
        drop(silent);
    }

    #[test]
    fn a_second_neati_leaves_the_first_one_listening() {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("events.sock");
        let (heard, hears) = mpsc::channel();
        listen(&socket, move |message| heard.send(message).unwrap()).unwrap();

        let second = listen(&socket, |_| {}).unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
        send(&socket, b"still here").unwrap();
        assert_eq!(hears.recv_timeout(SOON).unwrap(), b"still here");
    }

    #[test]
    fn a_leftover_socket_is_replaced_and_any_other_file_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let left = folder.path().join("left.sock");
        drop(std::os::unix::net::UnixListener::bind(&left).unwrap());
        listen(&left, |_| {}).unwrap();

        let file = folder.path().join("notes.txt");
        std::fs::write(&file, "mine").unwrap();
        assert!(listen(&file, |_| {}).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    }

    #[test]
    fn nobody_listening_is_an_error_at_once() {
        let folder = tempfile::tempdir().unwrap();
        assert!(send(&folder.path().join("none.sock"), b"x").is_err());
    }
}
