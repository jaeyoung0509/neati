//! Removal through a Windows handle that still names the entry it verified.

use super::*;

#[derive(Debug)]
pub(super) struct WindowsDeleteHandle {
    pub(super) handle: windows_sys::Win32::Foundation::HANDLE,
    pub(super) device: u64,
    pub(super) inode: u64,
    pub(super) is_dir: bool,
    pub(super) is_reparse_point: bool,
    pub(super) attributes: u32,
    pub(super) was_readonly: bool,
}

impl Drop for WindowsDeleteHandle {
    fn drop(&mut self) {
        if !self.handle.is_null()
            && self.handle != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE
        {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

pub(super) fn retry_on_sharing_violation<T, F>(mut f: F) -> io::Result<T>
where
    F: FnMut() -> io::Result<T>,
{
    const MAX_RETRIES: usize = 4;
    const INITIAL_BACKOFF_MS: u64 = 10;

    let mut attempt = 0;
    loop {
        match f() {
            Ok(val) => return Ok(val),
            Err(err) => {
                let is_sharing = err.raw_os_error()
                    == Some(windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION as i32);
                if is_sharing && attempt < MAX_RETRIES {
                    let delay =
                        std::time::Duration::from_millis(INITIAL_BACKOFF_MS * (1 << attempt));
                    std::thread::sleep(delay);
                    attempt += 1;
                    continue;
                }
                return Err(err);
            }
        }
    }
}

pub(super) fn format_io_error(path: &Path, err: &io::Error) -> String {
    if err.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION as i32) {
        return format!(
            "{}: Sharing violation (file in use by another process): {}",
            path.display(),
            err
        );
    }
    if err.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED as i32) {
        return format!(
            "{}: Access denied (permission denied): {}",
            path.display(),
            err
        );
    }
    format!("{}: {}", path.display(), err)
}

/// Records a Windows deletion failure with its raw OS error code so callers
/// can classify it without parsing localized message text.
pub(super) fn push_windows_io_error(report: &mut TreeDeleteReport, path: &Path, error: &io::Error) {
    if let Some(code) = error.raw_os_error() {
        report.os_error_codes.push(code);
    }
    report.errors.push(format_io_error(path, error));
}

impl WindowsDeleteHandle {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, DELETE,
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING,
        };

        let wide = neati_platform::NativePlatformPaths::to_verbatim_wide(path);

        let handle = retry_on_sharing_violation(|| {
            let h = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    DELETE | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                    std::ptr::null_mut(),
                )
            };
            if h == INVALID_HANDLE_VALUE || h.is_null() {
                Err(io::Error::last_os_error())
            } else {
                Ok(h)
            }
        })?;

        let mut result = Self {
            handle,
            device: 0,
            inode: 0,
            is_dir: false,
            is_reparse_point: false,
            attributes: 0,
            was_readonly: false,
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(result.handle, &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let (dev, ino) = crate::safety::toctou::windows_identity_from_handle(result.handle)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "filesystem returned an unverifiable zero file identity",
                )
            })?;
        result.device = dev;
        result.inode = ino;
        result.is_dir = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        result.is_reparse_point = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        result.attributes = info.dwFileAttributes;
        result.was_readonly = info.dwFileAttributes & FILE_ATTRIBUTE_READONLY != 0;
        Ok(result)
    }

    pub(super) fn clear_readonly(&mut self) -> io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::{
            FileBasicInfo, SetFileInformationByHandle, FILE_ATTRIBUTE_NORMAL,
            FILE_ATTRIBUTE_READONLY, FILE_BASIC_INFO,
        };

        if self.attributes & FILE_ATTRIBUTE_READONLY == 0 {
            return Ok(());
        }

        let new_attrs = self.attributes & !FILE_ATTRIBUTE_READONLY;
        let mut basic_info: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
        basic_info.FileAttributes = if new_attrs == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            new_attrs
        };

        retry_on_sharing_violation(|| {
            let ok = unsafe {
                SetFileInformationByHandle(
                    self.handle,
                    FileBasicInfo,
                    &basic_info as *const FILE_BASIC_INFO as *const std::ffi::c_void,
                    std::mem::size_of::<FILE_BASIC_INFO>() as u32,
                )
            };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        })?;

        self.attributes = new_attrs;
        Ok(())
    }

    pub(super) fn restore_readonly(&self) -> io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::{
            FileBasicInfo, SetFileInformationByHandle, FILE_ATTRIBUTE_READONLY, FILE_BASIC_INFO,
        };

        let mut basic_info: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
        basic_info.FileAttributes = self.attributes | FILE_ATTRIBUTE_READONLY;

        retry_on_sharing_violation(|| {
            let ok = unsafe {
                SetFileInformationByHandle(
                    self.handle,
                    FileBasicInfo,
                    &basic_info as *const FILE_BASIC_INFO as *const std::ffi::c_void,
                    std::mem::size_of::<FILE_BASIC_INFO>() as u32,
                )
            };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        })
    }

    pub(super) fn delete(mut self) -> io::Result<()> {
        self.clear_readonly()?;

        let result = self.mark_for_deletion();

        if result.is_err() && self.was_readonly {
            if let Err(restore_error) = self.restore_readonly() {
                eprintln!(
                    "Failed to restore readonly attribute after deletion failure: {}",
                    restore_error
                );
            }
        }

        result
    }

    pub(super) fn mark_for_deletion(&self) -> io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::{
            FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
        };

        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        retry_on_sharing_violation(|| {
            let ok = unsafe {
                SetFileInformationByHandle(
                    self.handle,
                    FileDispositionInfo,
                    &disposition as *const FILE_DISPOSITION_INFO as *const std::ffi::c_void,
                    std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
                )
            };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        })
    }
}

impl SafeTreeDeleter {
    pub(super) fn delete_windows_entry(path: &Path, expected: &fs::Metadata) -> io::Result<()> {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

        let expected_identity = ToctouGuard::capture(path).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "could not capture filesystem identity before deletion",
            )
        })?;
        let handle = WindowsDeleteHandle::open(path)?;
        let expected_is_reparse = expected.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        if handle.device != expected_identity.entity().device()
            || handle.inode != expected_identity.entity().inode()
            || handle.is_reparse_point != expected_is_reparse
            || (!expected_is_reparse && handle.is_dir != expected.is_dir())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "entry changed between verification and deletion",
            ));
        }
        handle.delete()
    }
}
