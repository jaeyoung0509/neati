//! Reads property lists that other programs wrote.

use plist::{stream::Event, Value};
use std::io::Cursor;
use std::path::Path;

/// The largest real `Info.plist` is far below this.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_VALUES: usize = 200_000;

pub(crate) fn read(path: &Path) -> Result<Value, String> {
    let bytes = neati_platform::file_ops::read_regular(path, MAX_BYTES)
        .map_err(|error| error.to_string())?;
    parse(&bytes)
}

/// Reads a list whose depth and number of values are bounded.
///
/// A few bytes can describe very many values, because a binary list may name
/// one object many times, and deep nesting would overflow the stack.
pub(crate) fn parse(bytes: &[u8]) -> Result<Value, String> {
    let (mut depth, mut values) = (0usize, 0usize);
    for event in plist::stream::Reader::new(Cursor::new(bytes)) {
        values += 1;
        match event.map_err(|error| error.to_string())? {
            Event::StartArray(_) | Event::StartDictionary(_) => depth += 1,
            Event::EndCollection => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > MAX_DEPTH || values > MAX_VALUES {
            return Err("it holds more than a property list should".into());
        }
    }
    Value::from_reader(Cursor::new(bytes)).map_err(|error| error.to_string())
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

    #[test]
    fn a_list_that_nests_or_repeats_without_end_is_refused() {
        let nested = |depth: usize| {
            format!(
                "<plist version=\"1.0\">{}{}</plist>",
                "<array>".repeat(depth),
                "</array>".repeat(depth)
            )
        };
        assert!(parse(nested(60).as_bytes()).is_ok());
        assert!(parse(nested(100_000).as_bytes()).is_err());

        // Thirty arrays, each naming the next one twice: a billion values.
        let mut list = b"bplist00".to_vec();
        let mut offsets = Vec::new();
        for object in 0..30u8 {
            offsets.push(list.len() as u8);
            list.extend([0xa2, object + 1, object + 1]);
        }
        offsets.push(list.len() as u8);
        list.push(0x09);
        let table = list.len() as u64;
        list.extend(&offsets);
        list.extend([0, 0, 0, 0, 0, 0, 1, 1]);
        for number in [offsets.len() as u64, 0, table] {
            list.extend(number.to_be_bytes());
        }
        assert!(parse(&list).unwrap_err().contains("more than"));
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
