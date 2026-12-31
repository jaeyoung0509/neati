//! Text measured for the full-screen interface. Widths are terminal cells, so
//! Korean and emoji take the two columns they are drawn in. Everything shown
//! passes through [`clean`] first.

pub use crate::cli::text::clean;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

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
