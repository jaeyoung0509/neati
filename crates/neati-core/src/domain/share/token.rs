//! The secret in a share's link.

use std::hint::black_box;

/// 244 random bits as 64 lowercase hexadecimal characters.
///
/// Two version 4 UUIDs supply 122 random bits each from the operating system's
/// generator; their fixed version and variant bits are not counted. `Debug`
/// never prints the value, so a token cannot reach a log through a derived
/// format.
#[derive(Clone)]
pub struct ShareToken(String);

impl ShareToken {
    pub fn generate() -> Self {
        Self(format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        ))
    }

    /// The value, for the link shown to the person and the links in the page.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Compares in time that depends only on the token's own length, so a
    /// response time never says how much of a guess was right.
    pub fn matches(&self, candidate: &str) -> bool {
        let expected = self.0.as_bytes();
        let candidate = candidate.as_bytes();
        let mut difference = u8::from(expected.len() != candidate.len());
        for (index, byte) in expected.iter().enumerate() {
            let other = candidate.get(index).copied().unwrap_or(0);
            difference = black_box(difference | (byte ^ other));
        }
        black_box(difference) == 0
    }
}

impl std::fmt::Debug for ShareToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ShareToken(hidden)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_has_well_over_128_random_bits_and_never_repeats() {
        let tokens: std::collections::HashSet<String> = (0..500)
            .map(|_| ShareToken::generate().expose().to_string())
            .collect();
        assert_eq!(tokens.len(), 500);
        for token in &tokens {
            assert_eq!(token.len(), 64);
            assert!(token
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        }
        // Every position outside the two UUIDs' version and variant digits
        // varies, so the length is not padded with constants.
        let fixed = [12, 16, 44, 48];
        for position in (0..64).filter(|position| !fixed.contains(position)) {
            let seen: std::collections::HashSet<u8> = tokens
                .iter()
                .map(|token| token.as_bytes()[position])
                .collect();
            assert_eq!(seen.len(), 16, "position {position}");
        }
    }

    #[test]
    fn only_the_exact_token_matches() {
        let token = ShareToken::generate();
        let value = token.expose().to_string();
        assert!(token.matches(&value));
        assert!(!token.matches(""));
        assert!(!token.matches(&value[..63]));
        assert!(!token.matches(&format!("{value}0")));
        assert!(!token.matches(&value.to_uppercase()) || value.bytes().all(|b| b.is_ascii_digit()));
        for position in [0, 31, 63] {
            let mut wrong = value.clone().into_bytes();
            wrong[position] = if wrong[position] == b'0' { b'1' } else { b'0' };
            assert!(!token.matches(std::str::from_utf8(&wrong).unwrap()));
        }
    }

    #[test]
    fn debug_output_hides_the_value() {
        let token = ShareToken::generate();
        assert!(!format!("{token:?}").contains(token.expose()));
    }
}
