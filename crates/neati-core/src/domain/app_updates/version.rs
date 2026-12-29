//! Comparing the version an app states with the one a source offers.
//!
//! App versions follow no standard. Two rules keep a mismatch from reading as
//! an update: a build number, when both sides have one, decides; and versions
//! that count differently (`159.1.101.68` against `1.101.68.0`, or `2.3`
//! against `2026.1`) are unclear, never newer or current.

use super::Offer;
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The offer is newer than what is installed.
    Newer,
    Current,
    Unclear,
}

/// What an app's bundle says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstalledVersion {
    /// `CFBundleShortVersionString`
    pub short: Option<String>,
    /// `CFBundleVersion`
    pub build: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct Parsed {
    numbers: Vec<u64>,
    /// `beta`, `rc` and the like: earlier than the same version without it.
    prerelease: bool,
}

/// Every run of digits, in order: `0.2026.12.16.08.18.stable_00` and
/// `v1.2` count like `0.2026.12.16.08.18.00` and `1.2`.
fn parse(version: &str) -> Option<Parsed> {
    let version = version.trim();
    // Build metadata after `+` never orders a version.
    let version = version.split('+').next().unwrap_or(version);
    let numbers: Vec<u64> = version
        .split(|character: char| !character.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .map(|run| run.parse().ok())
        .collect::<Option<_>>()?;
    let lower = version.to_ascii_lowercase();
    let prerelease = ["alpha", "beta", "rc", "preview", "nightly", "dev", "canary"]
        .iter()
        .any(|word| {
            lower
                .split(|character: char| !character.is_ascii_alphabetic())
                .any(|run| run == *word)
        });
    (!numbers.is_empty()).then_some(Parsed {
        numbers,
        prerelease,
    })
}

impl Parsed {
    /// Missing places count as zero, so `1.2` is `1.2.0`.
    fn order(&self, other: &Self) -> Ordering {
        let places = self.numbers.len().max(other.numbers.len());
        let place = |numbers: &[u64], at: usize| numbers.get(at).copied().unwrap_or(0);
        (0..places)
            .map(|at| place(&self.numbers, at).cmp(&place(&other.numbers, at)))
            .find(|order| order.is_ne())
            // `true` is a prerelease and comes first.
            .unwrap_or_else(|| other.prerelease.cmp(&self.prerelease))
    }

    /// Whether the two first numbers can belong to one way of counting. A
    /// calendar year is never the next major version of a small number.
    fn counts_like(&self, other: &Self) -> bool {
        let is_year = |number: u64| (1990..2100).contains(&number);
        is_year(self.numbers[0]) == is_year(other.numbers[0])
    }
}

/// `true` only when both parse and `version` is certainly older.
pub fn is_older(version: &str, than: &str) -> bool {
    match (parse(version), parse(than)) {
        (Some(version), Some(than)) => version.order(&than).is_lt(),
        _ => false,
    }
}

/// `offered` against `installed`, both of the same kind.
fn compare_same_kind(installed: &str, offered: &str) -> Verdict {
    let (Some(installed), Some(offered)) = (parse(installed), parse(offered)) else {
        return Verdict::Unclear;
    };
    match offered.order(&installed) {
        Ordering::Equal => Verdict::Current,
        _ if !installed.counts_like(&offered) => Verdict::Unclear,
        Ordering::Greater => Verdict::Newer,
        // Installed ahead of the source is normal within one major version.
        // A whole major ahead means the two are not the same count.
        Ordering::Less if installed.numbers[0] == offered.numbers[0] => Verdict::Current,
        Ordering::Less => Verdict::Unclear,
    }
}

impl InstalledVersion {
    pub fn compare(&self, offer: &Offer) -> Verdict {
        let builds = match (&self.build, &offer.build) {
            (Some(installed), Some(offered)) => Some(compare_same_kind(installed, offered)),
            _ => None,
        };
        let shorts = self
            .short
            .as_ref()
            .map(|installed| compare_same_kind(installed, &offer.version));
        // Some sources put the build where the version goes, and the reverse.
        let same = |installed: &Option<String>, offered: &str| {
            installed
                .as_ref()
                .is_some_and(|installed| compare_same_kind(installed, offered) == Verdict::Current)
                && installed.as_deref().and_then(parse) == parse(offered)
        };
        if same(&self.build, &offer.version) {
            return Verdict::Current;
        }
        match (shorts, builds) {
            // An equal version with a newer build is a re-release people
            // cannot tell apart; only the source's own count may call it new.
            (_, Some(verdict)) if verdict != Verdict::Unclear => verdict,
            (Some(verdict), _) => verdict,
            (None, Some(verdict)) => verdict,
            (None, None) => Verdict::Unclear,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(short: &str, build: &str, offered: &str, offered_build: Option<&str>) -> Verdict {
        InstalledVersion {
            short: (!short.is_empty()).then(|| short.into()),
            build: (!build.is_empty()).then(|| build.into()),
        }
        .compare(&Offer {
            version: offered.into(),
            build: offered_build.map(str::to_string),
            minimum_macos: None,
        })
    }

    /// Version pairs read from real apps and Homebrew's catalogue on
    /// December 29, 2026.
    #[test]
    fn real_apps_are_compared_the_way_their_makers_count() {
        use Verdict::{Current, Newer};
        for (short, build, offered, offered_build, expected) in [
            ("1.39.2", "110", "1.40.3", None, Newer),
            (
                "2.22.0",
                "2.22.0",
                "2.43.1",
                Some("4643048328658944"),
                Newer,
            ),
            (
                "159.1.101.68",
                "201.68",
                "1.101.68.0",
                Some("201.68"),
                Current,
            ),
            ("158.1.90.10", "190.10", "1.101.68.0", Some("201.68"), Newer),
            ("26.1218.102019", "49173", "26.1218.102019", None, Current),
            ("24.0.2", "24.0.2", "26.3.1", None, Newer),
            (
                "2026.2.3",
                "IU-262.10968.63",
                "2026.3.2",
                Some("263.9005.84"),
                Newer,
            ),
            ("2.3.2", "25458", "2.3.2", Some("25458"), Current),
            ("0.79", "85", "2.0.7", None, Newer),
            ("", "6.1", "6.1", Some("1791918634"), Current),
            (
                "0.2026.12.16.08.18.00",
                "",
                "0.2026.12.16.08.18.stable_00",
                None,
                Current,
            ),
            ("1.33.0", "20261216.153535", "1.33.0", None, Current),
        ] {
            assert_eq!(
                verdict(short, build, offered, offered_build),
                expected,
                "{short} ({build}) against {offered} ({offered_build:?})"
            );
        }
    }

    #[test]
    fn a_different_way_of_counting_is_unclear_and_never_an_update() {
        assert_eq!(verdict("2.3", "", "2026.1", None), Verdict::Unclear);
        assert_eq!(verdict("2026.1", "", "3.0", None), Verdict::Unclear);
        assert_eq!(
            verdict("159.1.101.68", "", "1.101.68.0", None),
            Verdict::Unclear
        );
        assert_eq!(verdict("unknown", "", "1.0", None), Verdict::Unclear);
        assert_eq!(verdict("1.0", "", "latest", None), Verdict::Unclear);
        assert_eq!(verdict("", "", "1.0", Some("1")), Verdict::Unclear);
    }

    #[test]
    fn a_final_release_follows_its_own_beta() {
        assert_eq!(verdict("2.0-beta", "", "2.0", None), Verdict::Newer);
        assert_eq!(verdict("2.0", "", "2.0-beta", None), Verdict::Current);
        assert_eq!(verdict("1.2", "", "1.2.0+build7", None), Verdict::Current);
        assert_eq!(verdict("1.10", "", "1.9", None), Verdict::Current);
    }

    #[test]
    fn an_older_macos_is_recognised() {
        assert!(is_older("14.6.1", "15"));
        assert!(!is_older("27.0", "12"));
        assert!(!is_older("15.0", "15"));
        assert!(!is_older("", "15"));
    }
}
