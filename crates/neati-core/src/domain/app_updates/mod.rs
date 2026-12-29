//! Which installed apps have a newer version (#610).
//!
//! A wrong "update available" is worse than none, so every rule here can
//! answer that it does not know. Fetching a feed, reading a bundle and running
//! Homebrew belong to the desktop crate.

pub mod appcast;
pub mod cask;
pub mod electron;
pub mod version;

use serde::{Deserialize, Serialize};

pub use version::{InstalledVersion, Verdict};

/// Who publishes an app's updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UpdateSource {
    AppStore,
    /// Comes with macOS.
    Macos,
    /// neati itself, which has its own updater.
    Neati,
    /// The feed the app's own updater reads.
    Developer,
    /// Homebrew's public catalogue.
    Homebrew,
    None,
}

/// Why no answer can be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UpdateDoubt {
    /// No source names this app.
    NoSource,
    /// The source could not be reached or read.
    Unreachable,
    /// The two versions are not counted the same way.
    DifferentNumbers,
    /// The app states no version.
    NoVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateStatus {
    Available {
        version: String,
    },
    /// A newer version exists that this Mac's macOS cannot run.
    NeedsNewerMacos {
        version: String,
        macos: String,
    },
    Current,
    /// Another updater looks after it, so nothing was looked up.
    Elsewhere,
    Unclear {
        doubt: UpdateDoubt,
    },
}

/// The next step for an app that has an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateStep {
    /// neati runs `brew upgrade --cask` for it.
    Homebrew,
    /// The app updates itself once it is open.
    OpenApp,
    /// For the person to run: it needs an administrator or an installer.
    Command {
        command: String,
    },
    AppStore,
    Website,
    None,
}

/// What a source offers, before it is compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The version a person recognises.
    pub version: String,
    /// The build number, when the source counts builds.
    pub build: Option<String>,
    pub minimum_macos: Option<String>,
}

pub fn status_of(installed: &InstalledVersion, offer: &Offer, macos: Option<&str>) -> UpdateStatus {
    if installed.short.is_none() && installed.build.is_none() {
        return UpdateStatus::Unclear {
            doubt: UpdateDoubt::NoVersion,
        };
    }
    match installed.compare(offer) {
        Verdict::Current => UpdateStatus::Current,
        Verdict::Unclear => UpdateStatus::Unclear {
            doubt: UpdateDoubt::DifferentNumbers,
        },
        Verdict::Newer => match (&offer.minimum_macos, macos) {
            (Some(minimum), Some(macos)) if version::is_older(macos, minimum) => {
                UpdateStatus::NeedsNewerMacos {
                    version: offer.version.clone(),
                    macos: minimum.clone(),
                }
            }
            _ => UpdateStatus::Available {
                version: offer.version.clone(),
            },
        },
    }
}

/// What the app's own update feed answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeveloperAnswer {
    /// The app names no feed neati can read.
    NoFeed,
    Unreachable,
    Offer(Offer),
}

/// The catalogue entry that is certainly this app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaskFacts {
    pub token: String,
    pub offer: Option<Offer>,
    /// Homebrew installed the copy on this Mac.
    pub managed: bool,
    /// Homebrew can replace it without an administrator.
    pub plain: bool,
    pub self_updating: bool,
    pub has_homepage: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub source: UpdateSource,
    pub status: UpdateStatus,
    pub step: UpdateStep,
}

/// The answer for an app that is not the App Store's, macOS's or neati's.
///
/// The developer's own feed is asked first and Homebrew's catalogue fills in.
/// An update Homebrew can install is offered with Homebrew's version, even
/// when the developer already has a later one: that is the version the button
/// installs.
pub fn decide(
    installed: &InstalledVersion,
    developer: &DeveloperAnswer,
    cask: Option<&CaskFacts>,
    catalogue_read: bool,
    macos: Option<&str>,
) -> Decision {
    let from_cask = cask.and_then(|cask| {
        let status = status_of(installed, cask.offer.as_ref()?, macos);
        Some((cask, status))
    });
    if let Some((cask, status @ UpdateStatus::Available { .. })) = &from_cask {
        if cask.managed && cask.plain {
            return Decision {
                source: UpdateSource::Homebrew,
                status: status.clone(),
                step: UpdateStep::Homebrew,
            };
        }
    }
    // A feed that does not answer neati will not answer the app either.
    let has_own_updater = matches!(developer, DeveloperAnswer::Offer(_))
        || cask.is_some_and(|cask| cask.self_updating);
    let step = |status: &UpdateStatus| match (status, cask) {
        (UpdateStatus::Available { .. }, _) if has_own_updater => UpdateStep::OpenApp,
        (UpdateStatus::Available { .. }, Some(cask)) if cask.managed => UpdateStep::Command {
            command: format!("brew upgrade --cask {}", cask.token),
        },
        (UpdateStatus::Available { .. }, Some(cask)) if cask.has_homepage => UpdateStep::Website,
        _ => UpdateStep::None,
    };
    let answer = |source, status: UpdateStatus| Decision {
        source,
        step: step(&status),
        status,
    };
    let from_developer = match developer {
        DeveloperAnswer::Offer(offer) => Some(status_of(installed, offer, macos)),
        _ => None,
    };
    match (from_developer, from_cask) {
        (Some(status), None) => answer(UpdateSource::Developer, status),
        (Some(status), Some(_)) if !matches!(status, UpdateStatus::Unclear { .. }) => {
            answer(UpdateSource::Developer, status)
        }
        (_, Some((_, status))) => answer(UpdateSource::Homebrew, status),
        (None, None) => {
            let doubt = if *developer == DeveloperAnswer::Unreachable || !catalogue_read {
                UpdateDoubt::Unreachable
            } else {
                UpdateDoubt::NoSource
            };
            answer(UpdateSource::None, UpdateStatus::Unclear { doubt })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(version: &str) -> Offer {
        Offer {
            version: version.into(),
            build: None,
            minimum_macos: None,
        }
    }

    fn cask(version: &str, managed: bool, plain: bool) -> CaskFacts {
        CaskFacts {
            token: "tool".into(),
            offer: Some(offer(version)),
            managed,
            plain,
            self_updating: false,
            has_homepage: true,
        }
    }

    fn at(version: &str) -> InstalledVersion {
        InstalledVersion {
            short: Some(version.into()),
            build: None,
        }
    }

    fn available(version: &str) -> UpdateStatus {
        UpdateStatus::Available {
            version: version.into(),
        }
    }

    use DeveloperAnswer::{NoFeed, Offer as Feed, Unreachable};

    #[test]
    fn homebrew_offers_the_version_its_button_installs() {
        let decision = decide(
            &at("1.0"),
            &Feed(offer("1.2")),
            Some(&cask("1.1", true, true)),
            true,
            None,
        );
        assert_eq!(decision.status, available("1.1"));
        assert_eq!(decision.step, UpdateStep::Homebrew);
        // Once Homebrew has nothing newer, the app's own updater is the way.
        let decision = decide(
            &at("1.1"),
            &Feed(offer("1.2")),
            Some(&cask("1.1", true, true)),
            true,
            None,
        );
        assert_eq!(decision.status, available("1.2"));
        assert_eq!(decision.step, UpdateStep::OpenApp);
    }

    #[test]
    fn neati_never_runs_homebrew_for_an_app_it_did_not_install_or_cannot_swap() {
        let step = |cask: CaskFacts| decide(&at("1.0"), &NoFeed, Some(&cask), true, None).step;
        assert_eq!(step(cask("2.0", false, true)), UpdateStep::Website);
        assert_eq!(
            step(cask("2.0", true, false)),
            UpdateStep::Command {
                command: "brew upgrade --cask tool".into()
            }
        );
        assert_eq!(step(cask("1.0", true, true)), UpdateStep::None);
        let updates_itself = CaskFacts {
            self_updating: true,
            ..cask("2.0", false, true)
        };
        assert_eq!(step(updates_itself), UpdateStep::OpenApp);
    }

    #[test]
    fn an_app_nobody_answers_for_is_never_called_current() {
        let doubt = |developer: &DeveloperAnswer, read| match decide(
            &at("1.0"),
            developer,
            None,
            read,
            None,
        )
        .status
        {
            UpdateStatus::Unclear { doubt } => doubt,
            other => panic!("{other:?}"),
        };
        assert_eq!(doubt(&NoFeed, true), UpdateDoubt::NoSource);
        assert_eq!(doubt(&NoFeed, false), UpdateDoubt::Unreachable);
        assert_eq!(doubt(&Unreachable, true), UpdateDoubt::Unreachable);
    }

    #[test]
    fn the_catalogue_answers_when_the_developers_numbers_make_no_sense() {
        let decision = decide(
            &at("2.3"),
            &Feed(offer("2026.1")),
            Some(&cask("2.3", false, true)),
            true,
            None,
        );
        assert_eq!(decision.status, UpdateStatus::Current);
        assert_eq!(decision.source, UpdateSource::Homebrew);
    }

    #[test]
    fn a_version_this_mac_cannot_run_offers_no_step() {
        let mut newer = cask("2.0", true, true);
        newer.offer.as_mut().unwrap().minimum_macos = Some("99".into());
        let decision = decide(&at("1.0"), &NoFeed, Some(&newer), true, Some("27.0"));
        assert_eq!(
            decision.status,
            UpdateStatus::NeedsNewerMacos {
                version: "2.0".into(),
                macos: "99".into()
            }
        );
        assert_eq!(decision.step, UpdateStep::None);
    }
}
