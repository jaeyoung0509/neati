//! Text that comes from the machine, made safe and measured for a terminal.
//!
//! Folder and project names are data from the disk. A name can hold escape
//! sequences, or direction marks that make it read as another name, and the
//! confirmation depends on a person reading it correctly. Everything shown
//! passes through [`clean`] first. Widths are terminal cells, so Korean and
//! emoji take the two columns they are drawn in.

use unicode_normalization::UnicodeNormalization;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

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

/// Terminal columns `text` takes.
pub fn width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// `text` in at most `columns`, cut at the end with an ellipsis.
pub fn fit(text: &str, columns: usize) -> String {
    if width(text) <= columns {
        return text.to_string();
    }
    if columns == 0 {
        return String::new();
    }
    format!("{}…", head(text, columns - 1))
}

/// `text` in at most `columns`, cut in the middle: both ends of a path say
/// which folder it is.
pub fn fit_middle(text: &str, columns: usize) -> String {
    if width(text) <= columns {
        return text.to_string();
    }
    if columns < 5 {
        return fit(text, columns);
    }
    let front = (columns - 1) / 3;
    let back = columns - 1 - front;
    format!("{}…{}", head(text, front), tail(text, back))
}

/// `text` in exactly `columns`, padded on the right.
pub fn column(text: &str, columns: usize) -> String {
    let mut fitted = fit(text, columns);
    let missing = columns.saturating_sub(width(&fitted));
    fitted.extend(std::iter::repeat_n(' ', missing));
    fitted
}

fn head(text: &str, columns: usize) -> String {
    let mut used = 0;
    text.chars()
        .take_while(|character| {
            used += character.width().unwrap_or(0);
            used <= columns
        })
        .collect()
}

fn tail(text: &str, columns: usize) -> String {
    let mut used = 0;
    let kept: Vec<char> = text
        .chars()
        .rev()
        .take_while(|character| {
            used += character.width().unwrap_or(0);
            used <= columns
        })
        .collect();
    kept.into_iter().rev().collect()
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
    fn cutting_counts_columns_not_characters() {
        assert_eq!(width("한글"), 4);
        assert_eq!(fit("한글이름", 5), "한글…");
        // Half a syllable does not fit, so the column is one short.
        assert_eq!(fit("한글이름", 4), "한…");
        assert_eq!(column("한글", 6), "한글  ");
        assert_eq!(width(&column("프로젝트 이름", 8)), 8);
        assert_eq!(fit("abc", 0), "");
    }

    #[test]
    fn a_cut_path_keeps_both_ends() {
        let shown = fit_middle("~/code/한글-프로젝트/crates/app/target", 24);
        assert!(shown.starts_with("~/code"));
        assert!(shown.ends_with("app/target"));
        assert!(width(&shown) <= 24);
    }
}
