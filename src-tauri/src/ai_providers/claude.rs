//! Claude Code subscription limits through Claude Code's own `/usage` (#531).
//!
//! neati runs the official CLI in print mode and reads the answer, exactly as
//! the Antigravity adapter reads `agy -p /usage`. Claude Code reads its own
//! sign-in; neati never opens Claude's Keychain item or credential files, and
//! no model request is made: `/usage` answers locally with zero turns.

use super::registry::ProviderRegistry;
use super::support::{base_provider, command_exists};
use super::{CollectionContext, ProviderAdapter, ProviderDescriptor, ProviderError};
use crate::models::{AiProviderUsage, LimitScope, ProviderId, UsageSupport, UsageWindow};
use crate::tooling;
use neati_platform::PlatformEnvironment;
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub const CLAUDE_USAGE_TIMEOUT: Duration = Duration::from_secs(20);

/// Print-mode `/usage` without tools, MCP servers, project or user settings,
/// hooks, or a saved session: the probe reads limits and leaves nothing behind
/// in the person's session history.
pub const CLAUDE_USAGE_ARGS: &[&str] = &[
    "-p",
    "/usage",
    "--output-format",
    "json",
    "--no-session-persistence",
    "--allowedTools",
    "",
    "--strict-mcp-config",
    "--setting-sources",
    "",
    "--settings",
    r#"{"disableAllHooks":true}"#,
];

const CLAUDE_AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// Asks Claude Code whether it is signed in. A signed-out CLI answers `/usage`
/// successfully with cost lines and no limit, so that answer cannot say it.
const CLAUDE_AUTH_ARGS: &[&str] = &[
    "--setting-sources",
    "",
    "--settings",
    r#"{"disableAllHooks":true}"#,
    "auth",
    "status",
];

#[derive(Default)]
pub struct ClaudeAdapter;

impl ProviderAdapter for ClaudeAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Claude
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderRegistry::find(ProviderId::Claude)
            .expect("Claude must exist in registry")
            .to_descriptor()
    }

    fn collect(&self, ctx: &CollectionContext<'_>) -> Result<AiProviderUsage, ProviderError> {
        collect_usage(None, ctx.environment)
    }

    fn collect_account(
        &self,
        ctx: &CollectionContext<'_>,
        profile: &Path,
    ) -> Result<AiProviderUsage, ProviderError> {
        collect_usage(Some(profile), ctx.environment)
    }
}

/// The folder Claude Code keeps one account in.
const CLAUDE_CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

/// Variables that sign Claude Code in ahead of the profile's own sign-in. One
/// inherited by neati would make every extra account report the same usage.
const CLAUDE_SIGN_IN_OVERRIDES: &[&str] = &[
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
];

/// Claude Code with fixed arguments, for the default account or for the
/// account in `profile`.
fn claude_command(
    args: &[&str],
    profile: Option<&Path>,
    environment: &PlatformEnvironment,
) -> Command {
    let mut command = tooling::command_with("claude", environment);
    command.args(args);
    // The probe never reads the configuration of the project neati started in.
    neati_platform::subprocess::leave_working_directory(&mut command);
    if let Some(profile) = profile {
        command.env(CLAUDE_CONFIG_DIR, profile);
        for name in CLAUDE_SIGN_IN_OVERRIDES {
            command.env_remove(name);
        }
    }
    command
}

fn collect_usage(
    profile: Option<&Path>,
    environment: &PlatformEnvironment,
) -> Result<AiProviderUsage, ProviderError> {
    if !command_exists("claude", environment) {
        return Err(ProviderError::CliNotInstalled(
            "Claude Code was not detected in PATH or known tool locations.".into(),
        ));
    }
    let mut provider = base_provider(ProviderId::Claude, "Claude Code", "Claude.ai sign-in");
    provider.installed = true;
    provider.action_url = Some("https://claude.ai/settings/usage".into());

    let command = claude_command(CLAUDE_USAGE_ARGS, profile, environment);
    let output = neati_platform::subprocess::run_with_timeout(command, CLAUDE_USAGE_TIMEOUT)
        .map_err(|error| match error {
            neati_platform::subprocess::SubprocessError::Timeout(..) => ProviderError::Timeout,
            other => ProviderError::CliFailed(other.to_string()),
        })?;
    let answer = serde_json::from_slice::<Value>(&output.stdout).ok();
    let text = answer
        .as_ref()
        .and_then(|value| value.get("result"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let reported_error = answer
        .as_ref()
        .and_then(|value| value.get("is_error"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !output.status.success() || reported_error || answer.is_none() {
        return Err(classify_failure(
            text,
            &String::from_utf8_lossy(&output.stderr),
            output.status.code(),
        ));
    }

    let windows = parse_claude_usage(text, jiff::Timestamp::now());
    if windows.is_empty() {
        return Err(if signed_out(profile, environment) {
            sign_in_needed()
        } else {
            classify_failure(text, "", output.status.code())
        });
    }
    provider.connected = true;
    provider.support = UsageSupport::Live;
    provider.status_message = "Live limits from Claude Code (/usage).".into();
    provider.windows = windows;
    Ok(provider)
}

fn sign_in_needed() -> ProviderError {
    ProviderError::AuthenticationFailed(
        "Claude Code is signed out. Run `claude auth login`, then refresh.".into(),
    )
}

/// Whether Claude Code itself says it is signed out. Every other outcome,
/// including no answer, leaves the usage failure as it was.
fn signed_out(profile: Option<&Path>, environment: &PlatformEnvironment) -> bool {
    let command = claude_command(CLAUDE_AUTH_ARGS, profile, environment);
    neati_platform::subprocess::run_with_timeout(command, CLAUDE_AUTH_TIMEOUT)
        .is_ok_and(|output| says_signed_out(&output.stdout))
}

/// Reads `loggedIn` and nothing else: the answer can also name the account,
/// which neati neither keeps nor shows.
fn says_signed_out(answer: &[u8]) -> bool {
    #[derive(serde::Deserialize)]
    struct AuthStatus {
        #[serde(rename = "loggedIn")]
        logged_in: bool,
    }
    serde_json::from_slice::<AuthStatus>(answer).is_ok_and(|status| !status.logged_in)
}

/// A failed or unreadable answer is a typed failure, never a percentage.
fn classify_failure(text: &str, stderr: &str, code: Option<i32>) -> ProviderError {
    let combined = format!("{text}\n{stderr}").to_ascii_lowercase();
    if combined.contains("/login")
        || combined.contains("not logged in")
        || combined.contains("log in")
        || combined.contains("sign in")
    {
        return sign_in_needed();
    }
    if combined.contains("api usage billing") || combined.contains("api key") {
        return ProviderError::InvalidResponse(
            "Claude Code is using an API key; subscription limits are not available.".into(),
        );
    }
    match code {
        Some(0) => ProviderError::InvalidResponse(
            "Claude Code /usage returned no session or weekly limit.".into(),
        ),
        Some(code) => {
            ProviderError::CliFailed(format!("Claude Code /usage exited with status {code}"))
        }
        None => ProviderError::CliFailed("Claude Code /usage was stopped by a signal".into()),
    }
}

/// Reads the limit lines of `/usage`, for example
/// `Current session: 36% used · resets Nov 29 at 9:30pm (Asia/Seoul)` and
/// `Current week (all models): 53% used · resets Dec 1 at 2pm (Asia/Seoul)`.
///
/// The session window comes first, then the all-model week, then per-model
/// weeks, so a compact view shows the session. A line whose percentage cannot
/// be read is skipped rather than shown as zero.
pub fn parse_claude_usage(text: &str, now: jiff::Timestamp) -> Vec<UsageWindow> {
    let mut windows: Vec<(u8, UsageWindow)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("Current ") else {
            continue;
        };
        let Some((name, value)) = rest.split_once(':') else {
            continue;
        };
        let (order, label, scope) = match name.trim() {
            "session" => (0, "5h".to_string(), LimitScope::Account),
            "week" | "week (all models)" => (1, "Weekly".to_string(), LimitScope::Account),
            other => match other
                .strip_prefix("week (")
                .and_then(|model| model.strip_suffix(')'))
            {
                Some(model) => (
                    2,
                    format!("Weekly · {model}"),
                    LimitScope::Model { name: model.into() },
                ),
                None => continue,
            },
        };
        // Claude states facts between `·`; only the first and the one that names
        // a reset are read, so `3h 5m of 5h` or `day 5 of 7` between them (#570)
        // changes nothing.
        let mut segments = value.split('·').map(str::trim);
        let amount = segments.next().unwrap_or_default();
        let Some(used_percent) = used_percent(amount) else {
            continue;
        };
        let resets_at = segments
            .find_map(|segment| segment.strip_prefix("resets "))
            .and_then(|reset| parse_reset(reset, now));
        windows.push((
            order,
            UsageWindow {
                label,
                scope,
                used_percent,
                resets_at,
            },
        ));
    }
    windows.sort_by_key(|(order, _)| *order);
    windows.into_iter().map(|(_, window)| window).collect()
}

/// `36% used` or `64% left`, bounded to 0..=100.
fn used_percent(amount: &str) -> Option<f64> {
    let (number, kind) = amount.split_once('%')?;
    let value: f64 = number.trim().parse().ok()?;
    if !value.is_finite() || !(0.0..=100.0).contains(&value) {
        return None;
    }
    match kind.trim() {
        "used" => Some(value),
        "left" | "remaining" => Some(100.0 - value),
        _ => None,
    }
}

/// `Nov 29 at 9:30pm (Asia/Seoul)`, `Dec 1 at 2pm (Asia/Seoul)` or
/// `9:30pm (Asia/Seoul)`, resolved in the zone Claude names to the next such
/// moment after `now`. Anything else is an unknown reset, not a guess.
fn parse_reset(text: &str, now: jiff::Timestamp) -> Option<u64> {
    let (when, zone) = text.trim().rsplit_once('(')?;
    let zone = jiff::tz::TimeZone::get(zone.trim().strip_suffix(')')?.trim()).ok()?;
    let when = when.trim();
    let (day, clock) = match when.split_once(" at ") {
        Some((day, clock)) => (Some(day.trim()), clock.trim()),
        None => (None, when),
    };
    let (hour, minute) = parse_clock(clock)?;
    let today = now.to_zoned_datetime(zone.clone()).date();
    let resolve = |date: jiff::civil::Date| -> Option<jiff::Timestamp> {
        date.at(hour, minute, 0, 0)
            .to_zoned_datetime(zone.clone())
            .ok()
            .map(|zoned| zoned.timestamp())
    };
    let moment = match day {
        Some(day) => {
            let (month, day) = day.split_once(' ')?;
            let month = month_number(month.trim())?;
            let day: i8 = day.trim().parse().ok()?;
            let this_year = jiff::civil::Date::new(today.year(), month, day).ok()?;
            let candidate = resolve(this_year)?;
            // A reset shortly behind `now` is still this year's; one far
            // behind it belongs to next year (a December answer read in
            // January never happens, a January answer read in December does).
            if candidate.as_second() + 86_400 < now.as_second() {
                resolve(jiff::civil::Date::new(today.year() + 1, month, day).ok()?)?
            } else {
                candidate
            }
        }
        None => {
            let candidate = resolve(today)?;
            if candidate < now {
                resolve(today.tomorrow().ok()?)?
            } else {
                candidate
            }
        }
    };
    u64::try_from(moment.as_second()).ok()
}

/// `9:30pm`, `2pm`, `12am`, `14:05`.
fn parse_clock(clock: &str) -> Option<(i8, i8)> {
    let clock = clock.trim().to_ascii_lowercase();
    let (digits, meridiem) = if let Some(digits) = clock.strip_suffix("am") {
        (digits, Some(false))
    } else if let Some(digits) = clock.strip_suffix("pm") {
        (digits, Some(true))
    } else {
        (clock.as_str(), None)
    };
    let (hour, minute) = match digits.trim().split_once(':') {
        Some((hour, minute)) => (hour.parse::<i8>().ok()?, minute.parse::<i8>().ok()?),
        None => (digits.trim().parse::<i8>().ok()?, 0),
    };
    if !(0..60).contains(&minute) {
        return None;
    }
    let hour = match meridiem {
        Some(pm) => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            (hour % 12) + if pm { 12 } else { 0 }
        }
        None if (0..24).contains(&hour) => hour,
        None => return None,
    };
    Some((hour, minute))
}

fn month_number(name: &str) -> Option<i8> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let name = name.to_ascii_lowercase();
    let prefix = name.get(..3)?;
    MONTHS
        .iter()
        .position(|month| *month == prefix)
        .and_then(|index| i8::try_from(index + 1).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    const ANSWER: &str =
        "You are currently using your subscription to power your Claude Code usage\n\n\
Current session: 36% used · resets Nov 29 at 9:30pm (Asia/Seoul)\n\
Current week (all models): 53% used · resets Dec 1 at 2pm (Asia/Seoul)\n\
Current week (Fable): 81% used · resets Dec 1 at 2pm (Asia/Seoul)\n\n\
What's contributing to your usage?\n\
Last 24h · 196 requests · 3 sessions\n  48%  Start fresh when you switch tasks · run /clear\n";

    fn at(text: &str) -> jiff::Timestamp {
        text.parse().expect("fixture timestamp")
    }

    #[test]
    fn reads_the_session_and_weekly_windows_in_order() {
        // 2026-11-29 17:40 in Seoul.
        let windows = parse_claude_usage(ANSWER, at("2026-11-29T08:40:00Z"));
        let labels: Vec<&str> = windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["5h", "Weekly", "Weekly · Fable"]);
        assert_eq!(windows[0].scope, LimitScope::Account);
        assert_eq!(windows[1].scope, LimitScope::Account);
        assert_eq!(
            windows[2].scope,
            LimitScope::Model {
                name: "Fable".into()
            }
        );
        assert_eq!(windows[0].used_percent, 36.0);
        assert_eq!(windows[1].used_percent, 53.0);
        assert_eq!(windows[2].used_percent, 81.0);
        // 21:30 KST is 12:30 UTC; 14:00 KST on Dec 1 is 05:00 UTC.
        assert_eq!(
            windows[0].resets_at,
            Some(at("2026-11-29T12:30:00Z").as_second() as u64)
        );
        assert_eq!(
            windows[1].resets_at,
            Some(at("2026-12-01T05:00:00Z").as_second() as u64)
        );
    }

    #[test]
    fn the_usage_tips_below_the_limits_are_not_windows() {
        let windows = parse_claude_usage(ANSWER, at("2026-11-29T08:40:00Z"));
        assert!(windows.iter().all(|w| w.used_percent != 48.0));
    }

    /// The answer Claude Code gives since December 2026 (#570).
    #[test]
    fn facts_between_the_percentage_and_the_reset_do_not_hide_the_reset() {
        let windows = parse_claude_usage(
            "Current session: 19% used · 3h 5m of 5h · resets Dec 26 at 4:10pm (Asia/Seoul)\n\
             Current week (all models): 21% used · day 5 of 7 · resets Dec 29 at 2pm (Asia/Seoul)\n\
             Current week (Fable): 0% used · day 5 of 7",
            at("2026-12-26T05:00:00Z"),
        );
        let resets: Vec<Option<u64>> = windows.iter().map(|w| w.resets_at).collect();
        assert_eq!(
            resets,
            [
                Some(at("2026-12-26T07:10:00Z").as_second() as u64),
                Some(at("2026-12-29T05:00:00Z").as_second() as u64),
                None,
            ]
        );
        assert_eq!(windows[0].used_percent, 19.0);
    }

    #[test]
    fn a_january_reset_read_in_december_is_next_year() {
        let windows = parse_claude_usage(
            "Current week (all models): 10% used · resets Jan 2 at 9am (UTC)",
            at("2026-12-30T10:00:00Z"),
        );
        assert_eq!(
            windows[0].resets_at,
            Some(at("2027-01-02T09:00:00Z").as_second() as u64)
        );
    }

    #[test]
    fn a_time_only_reset_is_the_next_such_moment() {
        let windows = parse_claude_usage(
            "Current session: 5% used · resets 1am (UTC)",
            at("2026-11-29T23:00:00Z"),
        );
        assert_eq!(
            windows[0].resets_at,
            Some(at("2026-11-30T01:00:00Z").as_second() as u64)
        );
    }

    #[test]
    fn left_is_converted_and_unreadable_values_are_omitted() {
        let windows = parse_claude_usage(
            "Current session: 70% left\nCurrent week (all models): ??% used\nCurrent week (Opus): 140% used",
            at("2026-11-29T08:40:00Z"),
        );
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].used_percent, 30.0);
        assert_eq!(windows[0].resets_at, None);
    }

    #[test]
    fn an_unknown_zone_or_clock_is_an_unknown_reset() {
        let now = at("2026-11-29T08:40:00Z");
        assert_eq!(parse_reset("Nov 29 at 9:30pm (Mars/Olympus)", now), None);
        assert_eq!(parse_reset("Nov 29 at 13pm (UTC)", now), None);
        assert_eq!(parse_reset("Smarch 29 at 9pm (UTC)", now), None);
    }

    #[test]
    fn a_signed_out_answer_asks_for_sign_in() {
        assert!(matches!(
            classify_failure("Invalid API key · Please run /login", "", Some(1)),
            ProviderError::AuthenticationFailed(_)
        ));
        assert!(matches!(
            classify_failure("", "", Some(0)),
            ProviderError::InvalidResponse(_)
        ));
    }

    /// A signed-out CLI answers `/usage` without an error (#577).
    #[test]
    fn only_a_stated_sign_out_asks_for_sign_in() {
        assert!(says_signed_out(
            br#"{"loggedIn": false, "authMethod": "none"}"#
        ));
        for answer in [
            br#"{"loggedIn": true, "email": "person@example.com"}"#.as_slice(),
            br#"{"authMethod": "none"}"#,
            b"error: unknown command 'auth'",
            b"",
        ] {
            assert!(!says_signed_out(answer));
        }
    }

    /// Both questions go to the same account, and only an extra account
    /// changes the environment (#579).
    #[test]
    fn an_extra_account_is_selected_by_its_config_folder() {
        let folder = Path::new("/Users/person/.claude-work");
        let environment = PlatformEnvironment::simulated(neati_platform::PathFlavor::Posix);
        for args in [CLAUDE_USAGE_ARGS, CLAUDE_AUTH_ARGS] {
            let command = claude_command(args, Some(folder), &environment);
            assert_eq!(command.get_args().collect::<Vec<_>>(), args);
            assert_eq!(command.get_current_dir(), Some(Path::new("/")));
            let env: std::collections::HashMap<_, _> = command.get_envs().collect();
            assert_eq!(
                env.get(OsStr::new("CLAUDE_CONFIG_DIR")),
                Some(&Some(folder.as_os_str()))
            );
            for name in CLAUDE_SIGN_IN_OVERRIDES {
                assert_eq!(env.get(OsStr::new(name)), Some(&None), "{name}");
            }

            let default = claude_command(args, None, &environment);
            assert_eq!(default.get_args().collect::<Vec<_>>(), args);
            assert_eq!(default.get_current_dir(), Some(Path::new("/")));
            assert!(default
                .get_envs()
                .all(|(name, _)| name != "CLAUDE_CONFIG_DIR"
                    && !CLAUDE_SIGN_IN_OVERRIDES.iter().any(|item| name == *item)));
        }
    }

    #[test]
    fn the_probe_never_runs_tools_or_saves_a_session() {
        for flag in [
            "--no-session-persistence",
            "--strict-mcp-config",
            "--setting-sources",
        ] {
            assert!(CLAUDE_USAGE_ARGS.contains(&flag), "{flag}");
        }
        let tools = CLAUDE_USAGE_ARGS
            .iter()
            .position(|arg| *arg == "--allowedTools")
            .expect("tools are pinned");
        assert_eq!(CLAUDE_USAGE_ARGS[tools + 1], "");
    }
}
