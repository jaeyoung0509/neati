//! Choosing from a Sparkle appcast. Reading its XML belongs to the desktop
//! crate; this module decides which of its entries is meant for this Mac.

use super::{version, Offer};
use std::cmp::Ordering;

/// One entry as the feed states it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppcastItem {
    /// `sparkle:version`, the build number Sparkle compares.
    pub build: Option<String>,
    /// `sparkle:shortVersionString`
    pub short: Option<String>,
    pub minimum_macos: Option<String>,
    pub maximum_macos: Option<String>,
    /// A named channel is one the person has to join in the app.
    pub channel: Option<String>,
    /// `macos` when absent.
    pub os: Option<String>,
}

/// The newest entry anyone gets. One this Mac cannot run is offered only when
/// it can run none, so the list can say why.
pub fn newest(items: Vec<AppcastItem>, macos: Option<&str>) -> Option<Offer> {
    let runs_here = |item: &AppcastItem| {
        macos.is_none_or(|macos| {
            let too_old = item.minimum_macos.as_deref();
            let too_new = item.maximum_macos.as_deref();
            !too_old.is_some_and(|minimum| version::is_older(macos, minimum))
                && !too_new.is_some_and(|maximum| version::is_older(maximum, macos))
        })
    };
    let public: Vec<AppcastItem> = items
        .into_iter()
        .filter(|item| item.channel.is_none())
        .filter(|item| item.os.as_deref().is_none_or(|os| os == "macos"))
        .filter(|item| item.build.is_some() || item.short.is_some())
        .collect();
    let here: Vec<AppcastItem> = public
        .iter()
        .filter(|item| runs_here(item))
        .cloned()
        .collect();
    let candidates = if here.is_empty() { public } else { here };
    // `max_by` keeps the last of equals; feeds list the newest first.
    let newest = candidates.into_iter().rev().max_by(order)?;
    Some(Offer {
        version: newest.short.clone().or_else(|| newest.build.clone())?,
        build: newest.build,
        minimum_macos: newest.minimum_macos,
    })
}

fn order(a: &AppcastItem, b: &AppcastItem) -> Ordering {
    fn by(a: &Option<String>, b: &Option<String>) -> Ordering {
        match (a, b) {
            (Some(a), Some(b)) if version::is_older(a, b) => Ordering::Less,
            (Some(a), Some(b)) if version::is_older(b, a) => Ordering::Greater,
            _ => Ordering::Equal,
        }
    }
    by(&a.build, &b.build).then_with(|| by(&a.short, &b.short))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(build: &str, short: &str, minimum: Option<&str>) -> AppcastItem {
        AppcastItem {
            build: Some(build.into()),
            short: Some(short.into()),
            minimum_macos: minimum.map(str::to_string),
            ..AppcastItem::default()
        }
    }

    #[test]
    fn the_newest_entry_this_mac_can_run_is_offered() {
        let items = vec![
            item("90", "2.0", Some("99")),
            item("80", "1.9", Some("14")),
            item("85", "1.10", Some("14")),
        ];
        let offer = newest(items, Some("27.0")).unwrap();
        assert_eq!(
            (offer.version.as_str(), offer.build.as_deref()),
            ("1.10", Some("85"))
        );
    }

    #[test]
    fn a_version_for_a_newer_macos_is_named_when_there_is_no_other() {
        let offer = newest(vec![item("90", "2.0", Some("99"))], Some("27.0")).unwrap();
        assert_eq!(offer.minimum_macos.as_deref(), Some("99"));
    }

    #[test]
    fn a_beta_channel_and_a_windows_build_are_not_offered() {
        let beta = AppcastItem {
            channel: Some("beta".into()),
            ..item("99", "3.0", None)
        };
        let windows = AppcastItem {
            os: Some("windows".into()),
            ..item("98", "2.9", None)
        };
        let offer = newest(vec![beta.clone(), windows, item("1", "1.0", None)], None).unwrap();
        assert_eq!(offer.version, "1.0");
        assert_eq!(newest(vec![beta], None), None);
    }
}
