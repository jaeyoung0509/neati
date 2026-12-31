//! Reads property lists that other programs wrote.

use plist::Value;
use std::path::Path;

/// The largest real `Info.plist` is far below this.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub(crate) fn read(path: &Path) -> Result<Value, String> {
    let bytes = neati_platform::file_ops::read_regular(path, MAX_BYTES)
        .map_err(|error| error.to_string())?;
    Value::from_reader(std::io::Cursor::new(bytes)).map_err(|error| error.to_string())
}

/// A bundle's `Info.plist`.
#[cfg(not(target_os = "windows"))]
pub(crate) fn bundle_info(bundle: &Path) -> Result<Value, String> {
    read(&bundle.join("Contents/Info.plist"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_read_up_to_its_size_limit() {
        let folder = tempfile::tempdir().unwrap();
        let info = folder.path().join("Info.plist");
        Value::Dictionary(plist::Dictionary::new())
            .to_file_xml(&info)
            .unwrap();
        assert!(read(&info).is_ok());
        let file = std::fs::File::create(&info).unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert!(read(&info).unwrap_err().contains("larger"));
    }

    /// A bundle is someone else's folder: its manifest may be anything.
    #[cfg(unix)]
    #[test]
    fn a_device_or_a_pipe_is_refused_without_waiting() {
        let folder = tempfile::tempdir().unwrap();
        let info = folder.path().join("Info.plist");
        std::os::unix::fs::symlink("/dev/zero", &info).unwrap();
        assert!(read(&info).unwrap_err().contains("regular"));
        std::fs::remove_file(&info).unwrap();

        let name = std::ffi::CString::new(info.to_str().unwrap()).unwrap();
        // SAFETY: the name is a valid C string for the whole call.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(read(&info).unwrap_err().contains("regular"));
    }
}
