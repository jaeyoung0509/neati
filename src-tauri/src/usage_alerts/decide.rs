//! Which usage alerts are due (#536). Pure: the cached snapshot, what was
//! already said and the clock are arguments, so every rule is tested without
//! a provider, a notification or a wait.
//!
//! Three alerts, each said once:
//! - a usage window at or above [`NEAR_LIMIT_PERCENT`], once per provider,
//!   window and reset time;
//! - a window last seen at or above that line has passed the reset time the
//!   provider stated. The reset is known from that time alone; nothing asks
//!   the provider again to learn it;
//! - a free limit reset expires within [`CREDIT_EXPIRY_NOTICE_SECS`], once
//!   per expiry.
//!
//! The persisted state is a private file, never an IPC payload, and it is
//! bounded: delivered alerts are forgotten after [`SENT_RETENTION_SECS`] past
//! the moment that made them moot, and both lists are capped.

use serde::{Deserialize, Serialize};

use crate::ai_providers::ProviderRegistry;
use crate::models::{AiProviderUsage, AiUsageSnapshot, ProviderId, UsageCollectionStatus};

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

/// A window at or above this share is nearly used.
pub const NEAR_LIMIT_PERCENT: f64 = 90.0;
/// A free limit reset that expires within this long is worth a notice.
pub const CREDIT_EXPIRY_NOTICE_SECS: u64 = DAY;
/// A cached snapshot older than this is no longer evidence of current usage.
pub const MAX_OBSERVATION_AGE_SECS: u64 = 6 * HOUR;
/// A reset noticed later than this (the Mac slept through it) is dropped
/// without a notice rather than announced long after the fact.
pub const LATE_RESET_GRACE_SECS: u64 = 12 * HOUR;
/// How long a delivered alert is remembered after its reset or expiry time.
/// Longer than [`MAX_OBSERVATION_AGE_SECS`], so a snapshot that could repeat
/// an alert has aged out before the alert is forgotten.
pub const SENT_RETENTION_SECS: u64 = 7 * DAY;
pub const MAX_SENT: usize = 128;
pub const MAX_WATCHED: usize = 64;
pub const MAX_LABEL_CHARS: usize = 80;

/// What makes an alert the same alert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertKey {
    NearLimit {
        provider: ProviderId,
        label: String,
        resets_at: Option<u64>,
    },
    LimitReset {
        provider: ProviderId,
        label: String,
        resets_at: u64,
    },
    ResetCreditExpiring {
        provider: ProviderId,
        expires_at: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentAlert {
    pub key: AlertKey,
    /// After this time the alert cannot recur, so it is forgotten.
    pub forget_at: u64,
}

/// A window last seen at or above [`NEAR_LIMIT_PERCENT`] whose stated reset
/// has not been announced yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchedWindow {
    pub provider: ProviderId,
    pub label: String,
    pub resets_at: u64,
    pub used_percent: f64,
}

/// Sent-alert keys and last-seen windows. Missing fields read as empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertState {
    pub sent: Vec<SentAlert>,
    pub watched: Vec<WatchedWindow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageAlertKind {
    NearLimit,
    LimitReset,
    ResetCreditExpiring,
}

/// One notification to deliver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageAlert {
    pub kind: UsageAlertKind,
    pub title: String,
    pub body: String,
}

/// The alerts due now and the state to keep afterwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub alerts: Vec<UsageAlert>,
    pub state: AlertState,
}

impl AlertState {
    /// Drops what a valid state cannot hold and applies the caps. Applied to
    /// whatever was read from disk before it is trusted.
    pub fn sanitize(mut self) -> Self {
        self.watched.retain(|window| {
            window.used_percent.is_finite()
                && !window.label.is_empty()
                && window.label.chars().count() <= MAX_LABEL_CHARS
        });
        self.sent.retain(|sent| match &sent.key {
            AlertKey::NearLimit { label, .. } | AlertKey::LimitReset { label, .. } => {
                !label.is_empty() && label.chars().count() <= MAX_LABEL_CHARS
            }
            AlertKey::ResetCreditExpiring { .. } => true,
        });
        self.bounded()
    }

    fn bounded(mut self) -> Self {
        if self.sent.len() > MAX_SENT {
            // Keep the alerts that stay relevant longest.
            self.sent
                .sort_by_key(|sent| std::cmp::Reverse(sent.forget_at));
            self.sent.truncate(MAX_SENT);
        }
        if self.watched.len() > MAX_WATCHED {
            // Keep the resets that come first.
            self.watched.sort_by_key(|window| window.resets_at);
            self.watched.truncate(MAX_WATCHED);
        }
        self
    }

    /// Records `key` as delivered. `false` when it already was.
    fn remember(&mut self, key: AlertKey, anchor: u64, now: u64) -> bool {
        if self.sent.iter().any(|sent| sent.key == key) {
            return false;
        }
        self.sent.push(SentAlert {
            key,
            forget_at: anchor.max(now).saturating_add(SENT_RETENTION_SECS),
        });
        true
    }

    /// Takes a newer reading of one window into the watched list. A window
    /// whose reset time has passed is left for the reset check, so a reading
    /// taken after the reset cannot hide that it happened.
    fn observe(
        &mut self,
        provider: ProviderId,
        label: &str,
        used: f64,
        resets_at: Option<u64>,
        fetched_at: u64,
        now: u64,
    ) {
        self.watched.retain(|window| {
            !(window.provider == provider && window.label == label && window.resets_at > now)
        });
        if used < NEAR_LIMIT_PERCENT {
            return;
        }
        // Only a reset still ahead of the reading says the window was nearly
        // used before it reset.
        let Some(resets_at) = resets_at.filter(|resets_at| *resets_at > fetched_at) else {
            return;
        };
        let known = self.watched.iter().any(|window| {
            window.provider == provider && window.label == label && window.resets_at == resets_at
        });
        if !known {
            self.watched.push(WatchedWindow {
                provider,
                label: label.to_string(),
                resets_at,
                used_percent: used,
            });
        }
    }
}

/// The alerts due at `now`, given the cached snapshot (if any) and what was
/// already said. Reads nothing else and asks no provider anything.
pub fn due(snapshot: Option<&AiUsageSnapshot>, state: &AlertState, now: u64) -> Decision {
    let mut next = state.clone().sanitize();
    next.sent.retain(|sent| sent.forget_at > now);
    let mut alerts = Vec::new();

    let fresh = snapshot
        .filter(|snapshot| now.saturating_sub(snapshot.fetched_at) <= MAX_OBSERVATION_AGE_SECS);
    if let Some(snapshot) = fresh {
        for provider in snapshot
            .providers
            .iter()
            .filter(|provider| reports_usage(provider))
        {
            for window in &provider.windows {
                if !window.used_percent.is_finite() {
                    continue;
                }
                let Some(label) = bounded_label(&window.label) else {
                    continue;
                };
                next.observe(
                    provider.id,
                    &label,
                    window.used_percent,
                    window.resets_at,
                    snapshot.fetched_at,
                    now,
                );
                let not_reset = window.resets_at.is_none_or(|resets_at| resets_at > now);
                if window.used_percent >= NEAR_LIMIT_PERCENT && not_reset {
                    let key = AlertKey::NearLimit {
                        provider: provider.id,
                        label: label.clone(),
                        resets_at: window.resets_at,
                    };
                    if next.remember(key, window.resets_at.unwrap_or(now), now) {
                        alerts.push(near_limit_alert(
                            provider,
                            &label,
                            window.used_percent,
                            window.resets_at,
                            now,
                        ));
                    }
                }
            }
            for (expires_at, count) in expiring_credits(provider, now) {
                let key = AlertKey::ResetCreditExpiring {
                    provider: provider.id,
                    expires_at,
                };
                if next.remember(key, expires_at, now) {
                    alerts.push(credit_alert(provider.id, count, expires_at, now));
                }
            }
        }
    }

    let (reset, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut next.watched)
        .into_iter()
        .partition(|window| window.resets_at <= now);
    next.watched = waiting;
    for window in reset {
        if now - window.resets_at > LATE_RESET_GRACE_SECS {
            continue;
        }
        let key = AlertKey::LimitReset {
            provider: window.provider,
            label: window.label.clone(),
            resets_at: window.resets_at,
        };
        if next.remember(key, window.resets_at, now) {
            alerts.push(reset_alert(&window));
        }
    }

    Decision {
        alerts,
        state: next.bounded(),
    }
}

/// Only a live, connected reading is evidence; the Quick Panel applies the
/// same test before it draws a gauge.
fn reports_usage(provider: &AiProviderUsage) -> bool {
    provider.installed
        && provider.connected
        && matches!(
            provider.collection_status,
            None | Some(UsageCollectionStatus::Fresh)
        )
}

fn bounded_label(label: &str) -> Option<String> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    Some(label.chars().take(MAX_LABEL_CHARS).collect())
}

/// Free limit resets expiring within the notice period, counted per expiry.
fn expiring_credits(provider: &AiProviderUsage, now: u64) -> Vec<(u64, usize)> {
    let Some(subscription) = &provider.subscription else {
        return Vec::new();
    };
    let mut expiries: Vec<u64> = subscription
        .reset_credits
        .iter()
        .filter_map(|credit| credit.expires_at)
        .filter(|expires_at| *expires_at > now && expires_at - now <= CREDIT_EXPIRY_NOTICE_SECS)
        .collect();
    expiries.sort_unstable();
    let mut grouped: Vec<(u64, usize)> = Vec::new();
    for expires_at in expiries {
        match grouped.last_mut() {
            Some((last, count)) if *last == expires_at => *count += 1,
            _ => grouped.push((expires_at, 1)),
        }
    }
    grouped
}

fn provider_name(provider: ProviderId) -> &'static str {
    ProviderRegistry::find(provider)
        .map(|descriptor| descriptor.display_name)
        .unwrap_or_else(|| provider.as_str())
}

/// "Weekly limit", but "Credit limit" rather than "Credit limit limit".
fn window_phrase(label: &str) -> String {
    if label.to_ascii_lowercase().ends_with("limit") {
        label.to_string()
    } else {
        format!("{label} limit")
    }
}

/// A whole percentage that never rounds a nearly used window up to spent.
fn whole_percent(used: f64) -> u64 {
    used.clamp(0.0, 99.0).floor() as u64
}

fn near_limit_alert(
    provider: &AiProviderUsage,
    label: &str,
    used: f64,
    resets_at: Option<u64>,
    now: u64,
) -> UsageAlert {
    let name = provider_name(provider.id);
    let phrase = window_phrase(label);
    let reset = match resets_at {
        Some(resets_at) => format!("Resets in {}.", format_remaining(resets_at - now)),
        None => "The provider did not say when it resets.".to_string(),
    };
    let spent = used >= 100.0;
    let title = if spent {
        format!("{name} · {phrase} is spent")
    } else {
        format!("{name} · {phrase} is {}% used", whole_percent(used))
    };
    let continues = spent
        && provider
            .subscription
            .as_ref()
            .is_some_and(|subscription| subscription.continues_on_credits);
    let body = if continues {
        format!("Work continues on credits. {reset}")
    } else {
        reset
    };
    UsageAlert {
        kind: UsageAlertKind::NearLimit,
        title,
        body,
    }
}

fn reset_alert(window: &WatchedWindow) -> UsageAlert {
    let seen = if window.used_percent >= 100.0 {
        "It was spent when neati last saw it.".to_string()
    } else {
        format!(
            "It was {}% used when neati last saw it.",
            whole_percent(window.used_percent)
        )
    };
    UsageAlert {
        kind: UsageAlertKind::LimitReset,
        title: format!(
            "{} · {} has reset",
            provider_name(window.provider),
            window_phrase(&window.label)
        ),
        body: seen,
    }
}

fn credit_alert(provider: ProviderId, count: usize, expires_at: u64, now: u64) -> UsageAlert {
    let name = provider_name(provider);
    let remaining = format_remaining(expires_at - now);
    let (title, body) = if count == 1 {
        (
            format!("{name} · a free limit reset expires in {remaining}"),
            format!("Redeem it in {name}."),
        )
    } else {
        (
            format!("{name} · {count} free limit resets expire in {remaining}"),
            format!("Redeem them in {name}."),
        )
    };
    UsageAlert {
        kind: UsageAlertKind::ResetCreditExpiring,
        title,
        body,
    }
}

/// The same units as the Quick Panel's reset text: `45s`, `12m`, `3h 5m`,
/// `2d 4h`.
pub fn format_remaining(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    if seconds < HOUR {
        return format!("{}m", seconds.div_ceil(60));
    }
    if seconds < DAY {
        let hours = seconds / HOUR;
        let minutes = (seconds % HOUR) / 60;
        return if minutes == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h {minutes}m")
        };
    }
    let days = seconds / DAY;
    let hours = (seconds % DAY) / HOUR;
    if hours == 0 {
        format!("{days}d")
    } else {
        format!("{days}d {hours}h")
    }
}
