//! No-follow observation and removal through held descriptors.
use super::*;
use sha1::{Digest, Sha1};
use std::ffi::{CStr, CString};
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;

mod enumerate;
mod framework;
#[cfg(target_os = "macos")]
mod removal;
mod snapshot;
mod tree;

pub(super) use enumerate::enumerate;
pub(super) use framework::verify_framework;
#[cfg(all(test, target_os = "macos"))]
pub(super) use removal::remove_permanently_with_probe;
#[cfg(target_os = "macos")]
pub(super) use removal::{remove_permanently, remove_permanently_with_final_check};
pub(super) use snapshot::snapshot;
use tree::Tree;

fn identity(meta: &std::fs::Metadata) -> FileIdentity {
    FileIdentity::new(meta.dev(), meta.ino())
}
fn open_child(parent: &File, name: &std::ffi::OsStr, directory: bool) -> Result<File, String> {
    let name = CString::new(name.as_bytes()).map_err(|_| "Invalid temporary-unit name")?;
    let flags = libc::O_RDONLY
        | libc::O_NOFOLLOW
        | libc::O_NONBLOCK
        | libc::O_CLOEXEC
        | if directory { libc::O_DIRECTORY } else { 0 };
    let fd = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) };
    if fd < 0 {
        return Err("neati could not open everything in this folder.".into());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// The entry itself, never what a link points to.
fn entry_status(parent: &File, name: &std::ffi::OsStr) -> Result<libc::stat, String> {
    let name = CString::new(name.as_bytes()).map_err(|_| "Invalid temporary-unit name")?;
    let mut status = std::mem::MaybeUninit::<libc::stat>::uninit();
    let found = unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            name.as_ptr(),
            status.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if found != 0 {
        return Err("Entry metadata could not be verified.".into());
    }
    Ok(unsafe { status.assume_init() })
}

fn link_target(parent: &File, name: &std::ffi::OsStr) -> Result<Vec<u8>, String> {
    let name = CString::new(name.as_bytes()).map_err(|_| "Invalid temporary-unit name")?;
    let mut target = vec![0u8; libc::PATH_MAX as usize];
    let length = unsafe {
        libc::readlinkat(
            parent.as_raw_fd(),
            name.as_ptr(),
            target.as_mut_ptr().cast(),
            target.len(),
        )
    };
    let length = usize::try_from(length).map_err(|_| "A link could not be read.")?;
    target.truncate(length);
    Ok(target)
}

fn open_root(path: &Path) -> Result<File, String> {
    if !path.is_absolute() {
        return Err("The stated temporary root is not absolute.".into());
    }
    let mut file = File::open("/").map_err(|_| "The temporary root cannot be inspected")?;
    for component in path.components().skip(1) {
        let std::path::Component::Normal(name) = component else {
            return Err("Ambiguous temporary root components are refused.".into());
        };
        file = open_child(&file, name, true)?;
    }
    Ok(file)
}

fn names(directory: &File, cap: usize) -> Result<(Vec<std::ffi::OsString>, bool), String> {
    // An independent open-file description resets the directory cursor;
    // dup would share the cursor with an earlier fingerprint traversal.
    let duplicate = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            c".".as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    if duplicate < 0 {
        return Err("Could not inspect the temporary directory.".into());
    }
    let stream = unsafe { libc::fdopendir(duplicate) };
    if stream.is_null() {
        unsafe {
            libc::close(duplicate);
        }
        return Err("The temporary directory cannot be read.".into());
    }
    let mut found = Vec::new();
    let mut truncated = false;
    loop {
        #[cfg(target_os = "macos")]
        unsafe {
            *libc::__error() = 0;
        }
        #[cfg(target_os = "linux")]
        unsafe {
            *libc::__errno_location() = 0;
        }
        let entry = unsafe { libc::readdir(stream) };
        if entry.is_null() {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error().unwrap_or(0) != 0 {
                unsafe {
                    libc::closedir(stream);
                }
                return Err("The temporary directory could not be read completely.".into());
            }
            break;
        }
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        if found.len() == cap {
            truncated = true;
            break;
        }
        found.push(std::ffi::OsStr::from_bytes(name).to_os_string());
    }
    unsafe {
        libc::closedir(stream);
    }
    found.sort();
    Ok((found, truncated))
}
