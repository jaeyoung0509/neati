use super::decide::*;
use super::*;
use crate::ai_providers::AccountIdentity;
use crate::models::{
    AiAccountUsage, AiProviderUsage, LimitScope, NeatiSettings, ProviderId, ResetCredit,
    SubscriptionStatus, UsageCollectionStatus, UsageSummary, UsageSupport, UsageWindow,
};
use std::sync::atomic::{AtomicU32, Ordering};

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
const NOW: u64 = 2_000_000_000;

fn window(label: &str, used_percent: f64, resets_at: Option<u64>) -> UsageWindow {
    UsageWindow {
        label: label.into(),
        scope: LimitScope::Account,
        used_percent,
        resets_at,
    }
}

fn provider(id: ProviderId, windows: Vec<UsageWindow>) -> AiProviderUsage {
    AiProviderUsage {
        id,
        name: id.as_str().into(),
        installed: true,
        connected: true,
        auth_label: "CLI".into(),
        status_message: String::new(),
        collection_status: Some(UsageCollectionStatus::Fresh),
        support: UsageSupport::Live,
        windows,
        summary: UsageSummary::default(),
        action_url: None,
        model_vendor: None,
        model_identity: None,
        subscription: None,
        accounts: Vec::new(),
    }
}

fn snapshot(fetched_at: u64, providers: Vec<AiProviderUsage>) -> AiUsageSnapshot {
    AiUsageSnapshot {
        providers,
        fetched_at,
    }
}

fn codex_weekly(used: f64, resets_at: u64) -> AiUsageSnapshot {
    snapshot(
        NOW,
        vec![provider(
            ProviderId::Codex,
            vec![window("Weekly", used, Some(resets_at))],
        )],
    )
}

fn titles(decision: &Decision) -> Vec<&str> {
    decision
        .alerts
        .iter()
        .map(|alert| alert.title.as_str())
        .collect()
}

#[test]
fn a_nearly_used_window_is_announced_once_per_reset_time() {
    let resets_at = NOW + 2 * DAY + 4 * HOUR;
    let reading = codex_weekly(92.4, resets_at);
    let first = due(Some(&reading), &AlertState::default(), NOW);
    assert_eq!(
        first.alerts,
        vec![UsageAlert {
            kind: UsageAlertKind::NearLimit,
            title: "Codex · Weekly limit is 92% used".into(),
            body: "Resets in 2d 4h.".into(),
        }]
    );

    // Every later check of the same reading says nothing.
    let again = due(Some(&reading), &first.state, NOW + 300);
    assert!(again.alerts.is_empty());
    let later = due(
        Some(&codex_weekly(97.0, resets_at)),
        &again.state,
        NOW + 600,
    );
    assert!(later.alerts.is_empty(), "the same window and reset time");

    // The next window of the same name is a new alert.
    let next_week = snapshot(
        resets_at + HOUR,
        vec![provider(
            ProviderId::Codex,
            vec![window("Weekly", 91.0, Some(resets_at + 7 * DAY))],
        )],
    );
    let renewed = due(Some(&next_week), &later.state, resets_at + HOUR);
    assert!(titles(&renewed).contains(&"Codex · Weekly limit is 91% used"));
}

#[test]
fn below_the_line_nothing_is_said_or_watched() {
    let decision = due(
        Some(&codex_weekly(89.99, NOW + DAY)),
        &AlertState::default(),
        NOW,
    );
    assert!(decision.alerts.is_empty());
    assert!(decision.state.watched.is_empty());
    assert!(decision.state.sent.is_empty());
}

#[test]
fn a_spent_window_says_spent_and_whether_work_continues_on_credits() {
    let mut codex = provider(
        ProviderId::Codex,
        vec![
            window("Weekly", 100.0, Some(NOW + 3 * HOUR)),
            window("Credit limit", 99.7, Some(NOW + 45 * 60)),
        ],
    );
    codex.subscription = Some(SubscriptionStatus {
        plan_label: Some("Business".into()),
        continues_on_credits: true,
        reset_credits: Vec::new(),
    });
    let decision = due(
        Some(&snapshot(NOW, vec![codex])),
        &AlertState::default(),
        NOW,
    );
    assert_eq!(
        decision.alerts,
        vec![
            UsageAlert {
                kind: UsageAlertKind::NearLimit,
                title: "Codex · Weekly limit is spent".into(),
                body: "Work continues on credits. Resets in 3h.".into(),
            },
            UsageAlert {
                kind: UsageAlertKind::NearLimit,
                // Never rounded up to a spent-looking 100%, and never
                // "Credit limit limit".
                title: "Codex · Credit limit is 99% used".into(),
                body: "Resets in 45m.".into(),
            },
        ]
    );
}

#[test]
fn a_window_without_a_reset_time_says_so_and_is_not_watched() {
    let decision = due(
        Some(&snapshot(
            NOW,
            vec![provider(ProviderId::Claude, vec![window("5h", 95.0, None)])],
        )),
        &AlertState::default(),
        NOW,
    );
    assert_eq!(titles(&decision), ["Claude Code · 5h limit is 95% used"]);
    assert_eq!(
        decision.alerts[0].body,
        "The provider did not say when it resets."
    );
    assert!(
        decision.state.watched.is_empty(),
        "no stated reset to wait for"
    );
}

#[test]
fn a_reset_is_announced_from_the_stated_time_without_a_new_reading() {
    let resets_at = NOW + 2 * HOUR;
    let seen = due(
        Some(&snapshot(
            NOW,
            vec![provider(
                ProviderId::Claude,
                vec![window("5h", 96.0, Some(resets_at))],
            )],
        )),
        &AlertState::default(),
        NOW,
    );
    assert_eq!(seen.state.watched.len(), 1);

    // Before the reset time, and with the cache gone (a restart, or a
    // provider selection change): nothing yet.
    let waiting = due(None, &seen.state, resets_at - 1);
    assert!(waiting.alerts.is_empty());
    assert_eq!(waiting.state.watched.len(), 1);

    let reset = due(None, &waiting.state, resets_at + 60);
    assert_eq!(
        reset.alerts,
        vec![UsageAlert {
            kind: UsageAlertKind::LimitReset,
            title: "Claude Code · 5h limit has reset".into(),
            body: "It was 96% used when neati last saw it.".into(),
        }]
    );
    assert!(reset.state.watched.is_empty());
    assert!(due(None, &reset.state, resets_at + 600).alerts.is_empty());
}

#[test]
fn the_reset_of_a_spent_window_is_announced_too() {
    let resets_at = NOW + HOUR;
    let seen = due(
        Some(&codex_weekly(100.0, resets_at)),
        &AlertState::default(),
        NOW,
    );
    let reset = due(None, &seen.state, resets_at);
    assert_eq!(titles(&reset), ["Codex · Weekly limit has reset"]);
    assert_eq!(reset.alerts[0].body, "It was spent when neati last saw it.");
}

#[test]
fn a_reading_taken_after_the_reset_does_not_hide_it() {
    let resets_at = NOW + HOUR;
    let seen = due(
        Some(&codex_weekly(93.0, resets_at)),
        &AlertState::default(),
        NOW,
    );
    // The person looked right after the reset: the new window is nearly
    // empty, and the reset is still announced once.
    let after = snapshot(
        resets_at + 60,
        vec![provider(
            ProviderId::Codex,
            vec![window("Weekly", 2.0, Some(resets_at + 7 * DAY))],
        )],
    );
    let decision = due(Some(&after), &seen.state, resets_at + 120);
    assert_eq!(titles(&decision), ["Codex · Weekly limit has reset"]);
    assert!(decision.state.watched.is_empty());
}

#[test]
fn a_cached_reading_from_before_the_reset_announces_it_only_once() {
    // The cache still holds a reading from before the reset; each check sees
    // it again but the reset is said once.
    let resets_at = NOW + HOUR;
    let reading = codex_weekly(95.0, resets_at);
    let mut state = due(Some(&reading), &AlertState::default(), NOW).state;
    let mut announced = 0;
    for minute in (60..=300).step_by(5) {
        let decision = due(Some(&reading), &state, NOW + minute * 60);
        announced += decision.alerts.len();
        state = decision.state;
    }
    assert_eq!(announced, 1);
}

#[test]
fn a_window_that_dropped_or_moved_before_its_reset_is_no_longer_watched() {
    let resets_at = NOW + 3 * HOUR;
    let seen = due(
        Some(&codex_weekly(94.0, resets_at)),
        &AlertState::default(),
        NOW,
    );
    // A free reset was redeemed: the window starts over with a new time.
    let redeemed = due(
        Some(&snapshot(
            NOW + HOUR,
            vec![provider(
                ProviderId::Codex,
                vec![window("Weekly", 0.0, Some(NOW + 7 * DAY))],
            )],
        )),
        &seen.state,
        NOW + HOUR,
    );
    assert!(redeemed.state.watched.is_empty());
    assert!(due(None, &redeemed.state, resets_at + 60).alerts.is_empty());
}

#[test]
fn a_reset_noticed_long_after_the_fact_is_dropped_quietly() {
    let resets_at = NOW + HOUR;
    let seen = due(
        Some(&codex_weekly(95.0, resets_at)),
        &AlertState::default(),
        NOW,
    );
    let woke = due(None, &seen.state, resets_at + LATE_RESET_GRACE_SECS + 1);
    assert!(woke.alerts.is_empty());
    assert!(woke.state.watched.is_empty());
}

#[test]
fn a_free_reset_expiring_within_a_day_is_announced_once_per_expiry() {
    let mut codex = provider(
        ProviderId::Codex,
        vec![window("Weekly", 40.0, Some(NOW + 3 * DAY))],
    );
    let credit = |hours: u64| ResetCredit {
        title: "Limit reset".into(),
        expires_at: Some(NOW + hours * HOUR),
    };
    codex.subscription = Some(SubscriptionStatus {
        plan_label: None,
        continues_on_credits: false,
        reset_credits: vec![
            credit(5),
            credit(30),
            ResetCredit {
                title: "No expiry".into(),
                expires_at: None,
            },
            ResetCredit {
                title: "Expired".into(),
                expires_at: Some(NOW - 1),
            },
        ],
    });
    let reading = snapshot(NOW, vec![codex.clone()]);
    let first = due(Some(&reading), &AlertState::default(), NOW);
    assert_eq!(
        first.alerts,
        vec![UsageAlert {
            kind: UsageAlertKind::ResetCreditExpiring,
            title: "Codex · a free limit reset expires in 5h".into(),
            body: "Redeem it in Codex.".into(),
        }]
    );
    assert!(due(Some(&reading), &first.state, NOW + 300)
        .alerts
        .is_empty());

    // The 30-hour credit enters the notice period later, on its own.
    let later = snapshot(NOW + 7 * HOUR, vec![codex.clone()]);
    let second = due(Some(&later), &first.state, NOW + 7 * HOUR);
    assert_eq!(
        titles(&second),
        ["Codex · a free limit reset expires in 23h"]
    );

    // Two credits with one expiry are one notice.
    codex.subscription = Some(SubscriptionStatus {
        plan_label: None,
        continues_on_credits: false,
        reset_credits: vec![credit(2), credit(2)],
    });
    let pair = due(
        Some(&snapshot(NOW, vec![codex])),
        &AlertState::default(),
        NOW,
    );
    assert_eq!(
        pair.alerts,
        vec![UsageAlert {
            kind: UsageAlertKind::ResetCreditExpiring,
            title: "Codex · 2 free limit resets expire in 2h".into(),
            body: "Redeem them in Codex.".into(),
        }]
    );
}

#[test]
fn only_a_recent_live_reading_is_evidence() {
    // An old cached reading says nothing about now.
    let old = snapshot(
        NOW - MAX_OBSERVATION_AGE_SECS - 1,
        vec![provider(
            ProviderId::Codex,
            vec![window("Weekly", 95.0, Some(NOW + DAY))],
        )],
    );
    let decision = due(Some(&old), &AlertState::default(), NOW);
    assert!(decision.alerts.is_empty());
    assert!(decision.state.watched.is_empty());

    // A failed, signed-out or disconnected provider is no reading at all.
    let mut failed = provider(
        ProviderId::Codex,
        vec![window("Weekly", 95.0, Some(NOW + DAY))],
    );
    failed.collection_status = Some(UsageCollectionStatus::Timeout);
    let mut disconnected = provider(
        ProviderId::Claude,
        vec![window("5h", 99.0, Some(NOW + HOUR))],
    );
    disconnected.connected = false;
    let mut absent = provider(
        ProviderId::Antigravity,
        vec![window("Gemini · 5h", 99.0, Some(NOW + HOUR))],
    );
    absent.installed = false;
    let unreadable = provider(
        ProviderId::OpenCode,
        vec![
            window("Weekly", f64::NAN, Some(NOW + HOUR)),
            window("  ", 99.0, Some(NOW + HOUR)),
        ],
    );
    let decision = due(
        Some(&snapshot(
            NOW,
            vec![failed, disconnected, absent, unreadable],
        )),
        &AlertState::default(),
        NOW,
    );
    assert!(decision.alerts.is_empty(), "{:?}", decision.alerts);
    assert!(decision.state.watched.is_empty());
}

#[test]
fn a_provider_missing_from_a_newer_reading_keeps_its_watched_window() {
    let resets_at = NOW + 2 * HOUR;
    let seen = due(
        Some(&codex_weekly(95.0, resets_at)),
        &AlertState::default(),
        NOW,
    );
    let mut timed_out = provider(ProviderId::Codex, Vec::new());
    timed_out.collection_status = Some(UsageCollectionStatus::Timeout);
    let later = due(
        Some(&snapshot(NOW + HOUR, vec![timed_out])),
        &seen.state,
        NOW + HOUR,
    );
    assert_eq!(later.state.watched, seen.state.watched);
    assert_eq!(
        titles(&due(None, &later.state, resets_at)),
        ["Codex · Weekly limit has reset"]
    );
}

#[test]
fn the_state_forgets_what_cannot_recur_and_stays_bounded() {
    let resets_at = NOW + HOUR;
    let state = due(
        Some(&codex_weekly(95.0, resets_at)),
        &AlertState::default(),
        NOW,
    )
    .state;
    assert_eq!(state.sent.len(), 1);
    let kept = due(None, &state, resets_at + SENT_RETENTION_SECS - 1).state;
    assert_eq!(kept.sent.len(), 1);
    let forgotten = due(None, &kept, resets_at + SENT_RETENTION_SECS).state;
    assert!(forgotten.sent.is_empty());

    let crowded = AlertState {
        sent: (0..MAX_SENT as u64 + 40)
            .map(|index| SentAlert {
                key: AlertKey::ResetCreditExpiring {
                    provider: ProviderId::Codex,
                    account: None,
                    expires_at: NOW + index,
                },
                forget_at: NOW + DAY + index,
            })
            .collect(),
        watched: (0..MAX_WATCHED as u64 + 40)
            .map(|index| WatchedWindow {
                provider: ProviderId::Codex,
                account: None,
                label: format!("Window {index}"),
                resets_at: NOW + DAY + index,
                used_percent: 95.0,
            })
            .collect(),
    };
    let bounded = due(None, &crowded, NOW).state;
    assert_eq!(bounded.sent.len(), MAX_SENT);
    assert!(
        bounded
            .sent
            .iter()
            .all(|sent| sent.forget_at >= NOW + DAY + 40),
        "the longest-lived alerts are kept"
    );
    assert_eq!(bounded.watched.len(), MAX_WATCHED);
    assert!(
        bounded
            .watched
            .iter()
            .all(|window| window.resets_at < NOW + DAY + MAX_WATCHED as u64),
        "the soonest resets are kept"
    );
}

#[test]
fn an_invalid_saved_entry_is_dropped() {
    let state = AlertState {
        sent: vec![SentAlert {
            key: AlertKey::NearLimit {
                provider: ProviderId::Codex,
                account: None,
                label: "x".repeat(MAX_LABEL_CHARS + 1),
                resets_at: None,
            },
            forget_at: NOW + DAY,
        }],
        watched: vec![
            WatchedWindow {
                provider: ProviderId::Codex,
                account: None,
                label: "Weekly".into(),
                resets_at: NOW + HOUR,
                used_percent: f64::INFINITY,
            },
            WatchedWindow {
                provider: ProviderId::Codex,
                account: None,
                label: String::new(),
                resets_at: NOW + HOUR,
                used_percent: 95.0,
            },
        ],
    }
    .sanitize();
    assert_eq!(state, AlertState::default());
}

#[test]
fn remaining_time_uses_the_quick_panel_units() {
    assert_eq!(format_remaining(45), "45s");
    assert_eq!(format_remaining(61), "2m");
    assert_eq!(format_remaining(3 * HOUR), "3h");
    assert_eq!(format_remaining(3 * HOUR + 5 * 60 + 9), "3h 5m");
    assert_eq!(format_remaining(2 * DAY), "2d");
    assert_eq!(format_remaining(2 * DAY + 4 * HOUR + 59), "2d 4h");
}

// --- Extra accounts (#579) -------------------------------------------------

fn account(id: &str, label: &str, windows: Vec<UsageWindow>) -> AiAccountUsage {
    AiAccountUsage {
        id: id.into(),
        label: label.into(),
        connected: true,
        collection_status: None,
        status_message: String::new(),
        windows,
        subscription: None,
    }
}

fn identity(id: &str, label: &str) -> AccountIdentity {
    AccountIdentity {
        provider: ProviderId::Claude,
        id: id.into(),
        label: label.into(),
    }
}

/// Claude's default account and two extra ones, all nearly out of the same
/// window with the same reset time.
fn three_accounts(resets_at: u64) -> AiUsageSnapshot {
    let five_hours = || vec![window("5h", 95.0, Some(resets_at))];
    let mut claude = provider(ProviderId::Claude, five_hours());
    claude.accounts = vec![
        account("aaaa", "Work", five_hours()),
        account("bbbb", "Client", five_hours()),
    ];
    snapshot(NOW, vec![claude])
}

#[test]
fn every_account_is_announced_once_under_its_own_label() {
    let resets_at = NOW + 2 * HOUR;
    let reading = three_accounts(resets_at);
    let first = due(Some(&reading), &AlertState::default(), NOW);
    assert_eq!(
        titles(&first),
        [
            "Claude Code · 5h limit is 95% used",
            "Claude Code · Work · 5h limit is 95% used",
            "Claude Code · Client · 5h limit is 95% used",
        ]
    );
    assert!(due(Some(&reading), &first.state, NOW + 300)
        .alerts
        .is_empty());

    let reset = due(None, &first.state, resets_at);
    assert_eq!(
        titles(&reset),
        [
            "Claude Code · 5h limit has reset",
            "Claude Code · Work · 5h limit has reset",
            "Claude Code · Client · 5h limit has reset",
        ]
    );
}

#[test]
fn a_record_from_before_accounts_still_silences_the_default_account() {
    let resets_at = NOW + 2 * HOUR;
    let saved = format!(
        r#"{{"sent":[{{"key":{{"kind":"near_limit","provider":"claude","label":"5h","resets_at":{resets_at}}},"forget_at":{}}}],
            "watched":[{{"provider":"claude","label":"5h","resets_at":{resets_at},"used_percent":95.0}}]}}"#,
        resets_at + SENT_RETENTION_SECS
    );
    let state: AlertState = serde_json::from_str(&saved).unwrap();
    let decision = due(Some(&three_accounts(resets_at)), &state, NOW);
    assert_eq!(
        titles(&decision),
        [
            "Claude Code · Work · 5h limit is 95% used",
            "Claude Code · Client · 5h limit is 95% used",
        ]
    );
    // The default account's entries are still written the way they were.
    let written = serde_json::to_value(&decision.state).unwrap();
    assert!(written["sent"][0]["key"].get("account").is_none());
    assert_eq!(written["sent"][1]["key"]["account"], "aaaa");
}

#[test]
fn an_account_that_did_not_answer_is_no_evidence_and_hides_no_other() {
    let mut reading = three_accounts(NOW + HOUR);
    let claude = &mut reading.providers[0];
    claude.connected = false;
    claude.accounts[0].collection_status = Some(UsageCollectionStatus::Timeout);
    let decision = due(Some(&reading), &AlertState::default(), NOW);
    assert_eq!(
        titles(&decision),
        ["Claude Code · Client · 5h limit is 95% used"]
    );
}

#[test]
fn an_accounts_expiring_free_reset_names_the_account() {
    let mut reading = three_accounts(NOW + HOUR);
    let claude = &mut reading.providers[0];
    claude.windows.clear();
    claude.accounts.truncate(1);
    claude.accounts[0].windows.clear();
    claude.accounts[0].subscription = Some(SubscriptionStatus {
        reset_credits: vec![ResetCredit {
            title: "Limit reset".into(),
            expires_at: Some(NOW + 5 * HOUR),
        }],
        ..SubscriptionStatus::default()
    });
    let decision = due(Some(&reading), &AlertState::default(), NOW);
    assert_eq!(
        decision.alerts,
        vec![UsageAlert {
            kind: UsageAlertKind::ResetCreditExpiring,
            title: "Claude Code · Work · a free limit reset expires in 5h".into(),
            body: "Redeem it in Claude Code.".into(),
        }]
    );
}

#[test]
fn a_removed_accounts_reset_is_not_announced_and_a_renamed_one_uses_its_new_name() {
    let resets_at = NOW + HOUR;
    let seen = due(
        Some(&three_accounts(resets_at)),
        &AlertState::default(),
        NOW,
    )
    .state;
    let kept = seen.clone().for_accounts(&[identity("bbbb", "Acme")]);
    assert_eq!(kept.sent, seen.sent, "what was said stays remembered");
    assert_eq!(
        titles(&due(None, &kept, resets_at)),
        [
            "Claude Code · 5h limit has reset",
            "Claude Code · Acme · 5h limit has reset",
        ]
    );
}

#[test]
fn a_check_follows_the_saved_profiles() {
    let resets_at = NOW + HOUR;
    let cache = Cache::holding(Some(three_accounts(resets_at)));
    let (alerts_on, _) = alerts(true, cache.clone(), None);
    assert_eq!(alerts_on.tick(NOW).len(), 3);
    // No profile is saved, so at the next check no extra account is watched.
    *cache.snapshot.lock().unwrap() = None;
    let reset = alerts_on.tick(resets_at);
    assert_eq!(reset.len(), 1);
    assert_eq!(reset[0].title, "Claude Code · 5h limit has reset");
}

// --- The adapter ----------------------------------------------------------

struct Cache {
    snapshot: Mutex<Option<AiUsageSnapshot>>,
    reads: AtomicU32,
}

impl Cache {
    fn holding(snapshot: Option<AiUsageSnapshot>) -> Arc<Self> {
        Arc::new(Self {
            snapshot: Mutex::new(snapshot),
            reads: AtomicU32::new(0),
        })
    }
}

impl CachedUsage for Cache {
    fn cached_usage(&self) -> Option<AiUsageSnapshot> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.snapshot.lock().unwrap().clone()
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<(String, String)>>);

impl Notifier for Recorded {
    fn notify(&self, title: &str, body: &str) {
        self.0
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
    }
}

fn alerts(
    enabled: bool,
    cache: Arc<Cache>,
    state_file: Option<PathBuf>,
) -> (UsageAlerts, Arc<Recorded>) {
    let settings = Arc::new(SettingsAuthority::new(NeatiSettings {
        usage_alerts: enabled,
        ..NeatiSettings::default()
    }));
    let notes = Arc::new(Recorded::default());
    (
        UsageAlerts::new(cache, settings, notes.clone(), state_file),
        notes,
    )
}

#[test]
fn usage_alerts_are_off_by_default_and_read_nothing_while_off() {
    assert!(!NeatiSettings::default().usage_alerts);
    let parsed: NeatiSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(
        !parsed.usage_alerts,
        "older settings files load with alerts off"
    );

    let cache = Cache::holding(Some(codex_weekly(99.0, NOW + DAY)));
    let (off, notes) = alerts(false, cache.clone(), None);
    assert!(off.tick(NOW).is_empty());
    assert_eq!(cache.reads.load(Ordering::SeqCst), 0);
    assert!(notes.0.lock().unwrap().is_empty());
}

#[test]
fn a_check_announces_from_the_cache_and_remembers_across_a_restart() {
    let temp = tempfile::tempdir().unwrap();
    let state_file = temp.path().join(STATE_FILE_NAME);
    let resets_at = NOW + 2 * HOUR;
    let cache = Cache::holding(Some(codex_weekly(92.0, resets_at)));
    let (alerts_on, notes) = alerts(true, cache.clone(), Some(state_file.clone()));
    assert_eq!(alerts_on.tick(NOW).len(), 1);
    assert_eq!(
        notes.0.lock().unwrap()[0],
        (
            "Codex · Weekly limit is 92% used".to_string(),
            "Resets in 2h.".to_string()
        )
    );
    assert!(alerts_on.tick(NOW + 300).is_empty());
    assert_eq!(cache.reads.load(Ordering::SeqCst), 2);

    // After a restart the cache is empty, but what was said and the window
    // that was nearly used are still known.
    let (restarted, notes) = alerts(true, Cache::holding(None), Some(state_file.clone()));
    assert!(restarted.tick(NOW + 600).is_empty());
    let reset = restarted.tick(resets_at + 60);
    assert_eq!(reset.len(), 1);
    assert_eq!(
        notes.0.lock().unwrap()[0].0,
        "Codex · Weekly limit has reset"
    );

    let (again, _) = alerts(
        true,
        Cache::holding(Some(codex_weekly(92.0, resets_at))),
        Some(state_file),
    );
    assert!(
        again.tick(NOW + 900).is_empty(),
        "the nearly-used notice is not repeated after a restart"
    );
}

#[test]
fn an_unchanged_check_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let state_file = temp.path().join(STATE_FILE_NAME);
    let (quiet, _) = alerts(true, Cache::holding(None), Some(state_file.clone()));
    assert!(quiet.tick(NOW).is_empty());
    assert!(!state_file.exists(), "nothing to remember, nothing written");
}

#[test]
fn a_corrupt_oversized_or_linked_state_file_reads_as_empty() {
    let temp = tempfile::tempdir().unwrap();
    let corrupt = temp.path().join("corrupt.json");
    std::fs::write(&corrupt, b"{ not json").unwrap();
    assert_eq!(load_state(&corrupt), AlertState::default());

    let oversized = temp.path().join("oversized.json");
    std::fs::write(
        &oversized,
        vec![b' '; crate::state_file::MAX_BYTES as usize + 1],
    )
    .unwrap();
    assert_eq!(load_state(&oversized), AlertState::default());

    assert_eq!(
        load_state(&temp.path().join("missing.json")),
        AlertState::default()
    );

    let real = temp.path().join("real.json");
    let state = due(
        Some(&codex_weekly(95.0, NOW + HOUR)),
        &AlertState::default(),
        NOW,
    )
    .state;
    std::fs::write(&real, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(load_state(&real), state);
    #[cfg(unix)]
    {
        let link = temp.path().join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(load_state(&link), AlertState::default());
    }

    // A corrupt file does not stop alerts; it only forgets what was said.
    let (alerts_on, notes) = alerts(
        true,
        Cache::holding(Some(codex_weekly(95.0, NOW + HOUR))),
        Some(corrupt.clone()),
    );
    assert_eq!(alerts_on.tick(NOW).len(), 1);
    assert_eq!(notes.0.lock().unwrap().len(), 1);
    assert_ne!(load_state(&corrupt), AlertState::default(), "rewritten");
}
