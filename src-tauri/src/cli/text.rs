//! Text that comes from the machine, made safe for a terminal.
//!
//! Folder and project names are data from the disk. A name can hold escape
//! sequences, or direction marks that make it read as another name, and the
//! confirmation depends on a person reading it correctly.

use unicode_normalization::UnicodeNormalization;

/// `text` on one line, composed, with nothing a terminal would interpret.
///
/// macOS stores Korean file names decomposed; composing them keeps a syllable
/// in one piece in terminals that do not.
pub fn clean(text: &str) -> String {
    text.nfc()
        .map(|character| {
            if character.is_control() || reorders_text(character) {
                '\u{fffd}'
            } else {
                character
            }
        })
        .collect()
}

/// Direction marks and invisible characters that change how a name reads.
fn reorders_text(character: char) -> bool {
    matches!(
        character,
        '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2028}' | '\u{2029}'
            | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    )
}

/// Text of several lines, each of them [`clean`]. A name inside it is cleaned
/// on its own first, or its line break would start a line that looks like
/// neati's.
pub fn clean_lines(text: &str) -> String {
    text.split('\n').map(clean).collect::<Vec<_>>().join("\n")
}

/// `println!` for the command line's text output. Nothing in it can drive the
/// terminal, whatever a caller put in the message.
macro_rules! say {
    () => { println!() };
    ($($message:tt)*) => {
        println!("{}", $crate::cli::text::clean_lines(&format!($($message)*)))
    };
}
pub(super) use say;

/// One line on standard error, after the program's name.
pub fn report(message: &str) {
    eprintln!("neati: {}", clean_lines(message));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_drive_the_terminal_or_read_as_another_name() {
        assert_eq!(clean("a\u{1b}[2Jb"), "a\u{fffd}[2Jb");
        assert_eq!(clean("one\ntwo"), "one\u{fffd}two");
        assert_eq!(clean("gnp\u{202e}app"), "gnp\u{fffd}app");
        // The decomposed form macOS stores becomes two syllables again.
        assert_eq!(
            clean("\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}"),
            "한글"
        );
    }

    #[test]
    fn a_message_keeps_its_own_lines_only() {
        let message = format!("Removed {}\nDone", clean("a\nb\u{1b}[1A"));
        assert_eq!(clean_lines(&message), "Removed a\u{fffd}b\u{fffd}[1A\nDone");
    }

    /// A new command cannot forget it.
    #[test]
    fn every_command_prints_through_say() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli");
        let mut checked = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            // The definition, and the JSON contract, whose encoder escapes.
            if !name.ends_with(".rs") || matches!(&*name, "text.rs" | "output.rs" | "tests.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let source = source.split("mod tests {").next().unwrap();
            assert!(!source.contains("println!("), "{name} prints directly");
            checked += 1;
        }
        assert!(checked >= 12, "only {checked} files were checked");
    }
}
