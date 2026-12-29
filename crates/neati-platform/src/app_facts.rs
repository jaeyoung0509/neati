//! What macOS already keeps about an installed application: when it was last
//! opened and the icon it ships (#604). Both only read, and an answer that
//! cannot be read is `None`, never a guess.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Icon sizes worth sending to a 22–44 px row on a 2x display, best first.
const ICON_KINDS: [&[u8; 4]; 6] = [b"ic12", b"ic07", b"ic13", b"ic08", b"ic14", b"ic09"];
const MAX_ICON_BYTES: u64 = 512 * 1024;
const MAX_ICON_ENTRIES: usize = 64;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Unix seconds each application was last opened, as Spotlight recorded it.
#[cfg(target_os = "macos")]
pub fn last_opened(bundles: &[PathBuf]) -> Vec<Option<u64>> {
    bundles.chunks(200).flat_map(read_last_opened).collect()
}

#[cfg(not(target_os = "macos"))]
pub fn last_opened(bundles: &[PathBuf]) -> Vec<Option<u64>> {
    vec![None; bundles.len()]
}

#[cfg(target_os = "macos")]
fn read_last_opened(bundles: &[PathBuf]) -> Vec<Option<u64>> {
    let mut command = std::process::Command::new("/usr/bin/mdls");
    command
        .args(["-name", "kMDItemLastUsedDate", "-raw"])
        .args(bundles);
    let output = crate::subprocess::run_with_timeout(command, std::time::Duration::from_secs(5));
    match output {
        Ok(output) if output.status.success() => parse_last_opened(&output.stdout, bundles.len()),
        _ => vec![None; bundles.len()],
    }
}

/// `mdls -raw` answers in argument order, separated by NUL. Any other count
/// means an answer cannot be told apart from its neighbour, so none is used.
#[cfg(any(target_os = "macos", test))]
fn parse_last_opened(stdout: &[u8], expected: usize) -> Vec<Option<u64>> {
    let text = String::from_utf8_lossy(stdout);
    let answers: Vec<_> = text.trim_end_matches('\0').split('\0').collect();
    if answers.len() != expected {
        return vec![None; expected];
    }
    answers.into_iter().map(parse_utc).collect()
}

/// Reads `2026-09-29 17:15:51 +0000`.
#[cfg(any(target_os = "macos", test))]
fn parse_utc(text: &str) -> Option<u64> {
    let mut parts = text.trim().split(' ');
    let (date, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    if zone != "+0000" {
        return None;
    }
    let numbers = |value: &str, separator: char| -> Option<[i64; 3]> {
        let mut values = value.split(separator).map(|part| part.parse().ok());
        Some([values.next()??, values.next()??, values.next()??])
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time, ':')?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from the civil date, counting years from March.
    let shifted = year - i64::from(month <= 2);
    let era = shifted.div_euclid(400);
    let of_era = shifted.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u64::try_from(days * 86_400 + hour * 3_600 + minute * 60 + second).ok()
}

/// The PNG inside the icon a bundle names in `CFBundleIconFile`. The name must
/// be a plain file name, and only a real file in the bundle's own resources is
/// opened.
pub fn icon_png(bundle: &Path, icon_file: &str) -> Option<Vec<u8>> {
    if icon_file.is_empty() || icon_file.contains(['/', '\\']) || icon_file.starts_with('.') {
        return None;
    }
    let mut path = bundle.join("Contents/Resources").join(icon_file);
    if path.extension().is_none_or(|kind| kind != "icns") {
        path = bundle
            .join("Contents/Resources")
            .join(format!("{icon_file}.icns"));
    }
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    read_icns_png(&mut File::open(path).ok()?)
}

/// Picks one PNG from an `icns` container by walking its entry headers.
fn read_icns_png(source: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    let mut header = [0u8; 8];
    source.read_exact(&mut header).ok()?;
    if &header[..4] != b"icns" {
        return None;
    }
    let mut position = 8u64;
    let mut best: Option<(usize, u64, u64)> = None;
    for _ in 0..MAX_ICON_ENTRIES {
        if source.read_exact(&mut header).is_err() {
            break;
        }
        let length = u64::from(u32::from_be_bytes(header[4..].try_into().ok()?));
        let Some(size) = length.checked_sub(8) else {
            break;
        };
        let rank = ICON_KINDS.iter().position(|kind| header[..4] == kind[..]);
        if let Some(rank) = rank.filter(|_| size <= MAX_ICON_BYTES) {
            if best.is_none_or(|(known, ..)| rank < known) {
                best = Some((rank, position + 8, size));
            }
        }
        position += length;
        source.seek(SeekFrom::Start(position)).ok()?;
    }
    let (_, start, size) = best?;
    source.seek(SeekFrom::Start(start)).ok()?;
    let mut png = Vec::new();
    source.take(size).read_to_end(&mut png).ok()?;
    (png.len() as u64 == size && png.starts_with(PNG)).then_some(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icns(entries: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (kind, data) in entries {
            body.extend_from_slice(*kind);
            body.extend_from_slice(&(data.len() as u32 + 8).to_be_bytes());
            body.extend_from_slice(data);
        }
        let mut file = b"icns".to_vec();
        file.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
        file.extend(body);
        file
    }

    fn png(tail: &str) -> Vec<u8> {
        [PNG, tail.as_bytes()].concat()
    }

    #[test]
    fn dates_follow_the_order_asked_and_an_odd_count_answers_nothing() {
        let answer = b"1970-01-02 00:00:01 +0000\0(null)\x002026-02-28 13:49:05 +0000";
        assert_eq!(
            parse_last_opened(answer, 3),
            [Some(86_401), None, Some(1_772_286_545)]
        );
        assert_eq!(parse_last_opened(answer, 4), [None; 4]);
        assert_eq!(parse_last_opened(b"2026-13-01 00:00:00 +0000", 1), [None]);
    }

    #[test]
    fn the_icon_closest_to_a_row_is_chosen_and_broken_files_answer_nothing() {
        let (large, small) = (png("large"), png("small"));
        let file = icns(&[(b"ic09", &large), (b"ic04", b"raw"), (b"ic12", &small)]);
        assert_eq!(
            read_icns_png(&mut std::io::Cursor::new(&file)),
            Some(small.clone())
        );
        let truncated = &file[..file.len() - 2];
        assert_eq!(read_icns_png(&mut std::io::Cursor::new(truncated)), None);
        for broken in [
            b"icns".to_vec(),
            b"nope\0\0\0\x08".to_vec(),
            icns(&[(b"ic12", b"not a png")]),
        ] {
            assert_eq!(read_icns_png(&mut std::io::Cursor::new(broken)), None);
        }
    }

    #[test]
    fn an_icon_is_read_only_from_the_bundles_own_resources() {
        let root = tempfile::tempdir().unwrap();
        let resources = root.path().join("A.app/Contents/Resources");
        std::fs::create_dir_all(&resources).unwrap();
        let file = icns(&[(b"ic07", &png("mine"))]);
        std::fs::write(resources.join("App.icns"), &file).unwrap();
        std::fs::write(root.path().join("outside.icns"), &file).unwrap();
        let bundle = root.path().join("A.app");
        assert_eq!(icon_png(&bundle, "App"), Some(png("mine")));
        assert_eq!(icon_png(&bundle, "App.icns"), Some(png("mine")));
        assert_eq!(icon_png(&bundle, "../../../outside.icns"), None);
        assert_eq!(icon_png(&bundle, "Missing"), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                root.path().join("outside.icns"),
                resources.join("Linked.icns"),
            )
            .unwrap();
            assert_eq!(icon_png(&bundle, "Linked"), None);
        }
    }
}
