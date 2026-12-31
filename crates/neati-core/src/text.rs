//! Small text rules shared by code that reads names from the machine.

/// `text` without `suffix`, whose letter case does not matter.
///
/// Process and file names are any Unicode text, so the end is never cut by a
/// byte count: that panics inside a character such as `한`.
pub fn without_suffix<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let at = text.len().checked_sub(suffix.len())?;
    text.get(at..)
        .filter(|end| end.eq_ignore_ascii_case(suffix))
        .and_then(|_| text.get(..at))
}

#[cfg(test)]
mod tests {
    use super::without_suffix;

    #[test]
    fn a_suffix_is_found_in_any_name() {
        assert_eq!(without_suffix("Claude.EXE", ".exe"), Some("Claude"));
        assert_eq!(without_suffix("claude", ".exe"), None);
        assert_eq!(without_suffix("ab", ".exe"), None);
        // Four bytes from the end is inside a character.
        assert_eq!(without_suffix("카카오톡", ".exe"), None);
        assert_eq!(without_suffix("도구.js", ".js"), Some("도구"));
    }
}
