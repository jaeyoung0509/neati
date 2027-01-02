use super::registry::ProviderRegistry;
use super::support::{append_rate_windows, base_provider, u64_field};
use super::{CollectionContext, ProviderAdapter, ProviderDescriptor, ProviderError};
use crate::models::{
    AiProviderUsage, LimitScope, ProviderId, ResetCredit, SubscriptionStatus,
    UsageCollectionStatus, UsageWindow,
};
use crate::tooling;
use neati_platform::PlatformEnvironment;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(12);
const MAX_LINE_BYTES: u64 = 256 * 1024;
const MAX_MESSAGES: usize = 128;

#[derive(Default)]
pub struct CodexAdapter;

impl ProviderAdapter for CodexAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Codex
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderRegistry::find(self.id())
            .expect("registered Codex")
            .to_descriptor()
    }
    fn collect(&self, ctx: &CollectionContext<'_>) -> Result<AiProviderUsage, ProviderError> {
        self.collect_with_progress(ctx, &|_| {})
    }
    fn collect_with_progress(
        &self,
        ctx: &CollectionContext<'_>,
        on_progress: &dyn Fn(AiProviderUsage),
    ) -> Result<AiProviderUsage, ProviderError> {
        let mut transport = ProcessTransport::start(None, ctx.environment)?;
        collect_protocol_with_progress(&mut transport, Instant::now() + DEADLINE, on_progress)
    }
    fn collect_account(
        &self,
        ctx: &CollectionContext<'_>,
        profile: &Path,
    ) -> Result<AiProviderUsage, ProviderError> {
        let mut transport = ProcessTransport::start(Some(profile), ctx.environment)?;
        // Limits only: an extra account shows no token history.
        collect_limits(&mut transport, Instant::now() + DEADLINE)
    }
}

/// The folder Codex keeps one account in.
const CODEX_HOME: &str = "CODEX_HOME";

/// Variables that can sign Codex in ahead of the profile's own sign-in. One
/// inherited by neati would make every extra account report the same usage.
const CODEX_SIGN_IN_OVERRIDES: &[&str] = &["CODEX_API_KEY", "CODEX_ACCESS_TOKEN", "OPENAI_API_KEY"];

/// The Codex app server, for the default account or for the one in `profile`.
fn codex_command(profile: Option<&Path>, environment: &PlatformEnvironment) -> Command {
    let mut command = tooling::command_with("codex", environment);
    // stdio is the documented default, including older supported CLIs.
    command.arg("app-server");
    neati_platform::subprocess::leave_working_directory(&mut command);
    if let Some(profile) = profile {
        command.env(CODEX_HOME, profile);
        for name in CODEX_SIGN_IN_OVERRIDES {
            command.env_remove(name);
        }
    }
    command
}

trait Transport {
    fn send(&mut self, message: Value) -> Result<(), ProviderError>;
    fn receive(&mut self, deadline: Instant) -> Result<Value, ProviderError>;
}

struct ProcessTransport {
    child: Child,
    input: Option<ChildStdin>,
    receiver: Receiver<Result<Value, ProviderError>>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl ProcessTransport {
    fn start(
        profile: Option<&Path>,
        environment: &PlatformEnvironment,
    ) -> Result<Self, ProviderError> {
        let mut child = codex_command(profile, environment)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    ProviderError::CliNotInstalled(
                        "Install Codex CLI to read account usage.".into(),
                    )
                } else {
                    ProviderError::CliFailed("Could not start Codex app-server.".into())
                }
            })?;
        let stdout = child.stdout.take().expect("piped stdout");
        let input = child.stdin.take();
        let (tx, receiver) = mpsc::sync_channel(32);
        let reader = std::thread::spawn(move || {
            let mut stream = BufReader::new(stdout);
            loop {
                let message = read_message(&mut stream);
                let failed = message.is_err();
                // Bounded queue, nonblocking teardown. Overflow fails closed.
                if tx.try_send(message).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            receiver,
            reader: Some(reader),
        })
    }
}

fn read_message(reader: &mut impl BufRead) -> Result<Value, ProviderError> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_LINE_BYTES + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| ProviderError::CliFailed("Codex response could not be read.".into()))?;
    if bytes.is_empty() {
        return Err(ProviderError::CliFailed(
            "Codex exited before completing usage collection.".into(),
        ));
    }
    if bytes.len() as u64 > MAX_LINE_BYTES {
        return Err(protocol_error("Codex response exceeded the size limit."));
    }
    serde_json::from_slice(&bytes).map_err(|_| protocol_error("Codex returned malformed JSON."))
}

impl Transport for ProcessTransport {
    fn send(&mut self, message: Value) -> Result<(), ProviderError> {
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| protocol_error("Codex input closed."))?;
        writeln!(input, "{message}")
            .and_then(|()| input.flush())
            .map_err(|_| ProviderError::CliFailed("Could not send a Codex usage request.".into()))
    }
    fn receive(&mut self, deadline: Instant) -> Result<Value, ProviderError> {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(ProviderError::Timeout)?;
        self.receiver
            .recv_timeout(remaining)
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => ProviderError::Timeout,
                mpsc::RecvTimeoutError::Disconnected => {
                    ProviderError::CliFailed("Codex response stream closed.".into())
                }
            })?
    }
}

impl Drop for ProcessTransport {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn protocol_error(message: &str) -> ProviderError {
    ProviderError::InvalidResponse(message.into())
}

fn response(
    transport: &mut impl Transport,
    id: u64,
    deadline: Instant,
) -> Result<Value, ProviderError> {
    for _ in 0..MAX_MESSAGES {
        if Instant::now() >= deadline {
            return Err(ProviderError::Timeout);
        }
        let message = transport.receive(deadline)?;
        if message.get("id").and_then(Value::as_u64) != Some(id) {
            continue;
        }
        if message.get("error").is_some() {
            // Raw RPC errors may contain private account data.
            return Err(protocol_error(
                "Codex rejected the usage request. Retry or update Codex CLI.",
            ));
        }
        return message
            .get("result")
            .filter(|value| value.is_object())
            .cloned()
            .ok_or_else(|| protocol_error("Codex response is missing its result."));
    }
    Err(protocol_error("Codex sent too many unrelated messages."))
}

#[cfg(test)]
fn collect_protocol(
    transport: &mut impl Transport,
    deadline: Instant,
) -> Result<AiProviderUsage, ProviderError> {
    collect_protocol_with_progress(transport, deadline, &|_| {})
}

fn collect_protocol_with_progress(
    transport: &mut impl Transport,
    deadline: Instant,
    on_progress: &dyn Fn(AiProviderUsage),
) -> Result<AiProviderUsage, ProviderError> {
    let mut provider = collect_limits(transport, deadline)?;
    if !provider.connected {
        return Ok(provider);
    }
    on_progress(provider.clone());

    // Token activity is optional and is not a quota/authentication prerequisite.
    // Older servers may reject this method. Keep the successful rate limits.
    if transport
        .send(json!({"id":4,"method":"account/usage/read"}))
        .is_err()
    {
        return Ok(provider);
    }
    let optional_deadline = deadline.min(Instant::now() + Duration::from_secs(2));
    if let Ok(usage) = response(transport, 4, optional_deadline) {
        let summary = usage.get("summary").unwrap_or(&Value::Null);
        provider.summary.lifetime_tokens = u64_field(summary, "lifetimeTokens");
        provider.summary.peak_daily_tokens = u64_field(summary, "peakDailyTokens");
        provider.summary.current_streak_days = u64_field(summary, "currentStreakDays");
        provider.summary.last_7d_tokens = usage
            .get("dailyUsageBuckets")
            .and_then(Value::as_array)
            .and_then(|days| {
                days.iter()
                    .rev()
                    .take(7)
                    .filter_map(|day| u64_field(day, "tokens"))
                    .try_fold(0u64, |sum, value| sum.checked_add(value))
            });
    }
    Ok(provider)
}

/// The verified subscription limits, or a disconnected row that says why the
/// account has none.
fn collect_limits(
    transport: &mut impl Transport,
    deadline: Instant,
) -> Result<AiProviderUsage, ProviderError> {
    transport.send(json!({"id":0,"method":"initialize","params":{"clientInfo":{"name":"neati","title":"neati","version":env!("CARGO_PKG_VERSION")}}}))?;
    response(transport, 0, deadline)?;
    transport.send(json!({"method":"initialized"}))?;
    transport.send(json!({"id":1,"method":"account/read","params":{"refreshToken":false}}))?;
    let account_result = response(transport, 1, deadline)?;
    let account = account_result
        .get("account")
        .ok_or_else(|| protocol_error("Codex account response is incomplete."))?;
    let mut provider = base_provider(ProviderId::Codex, "Codex", "ChatGPT OAuth");
    provider.installed = true;
    provider.action_url = Some("https://chatgpt.com/codex/settings/usage".into());
    if account.is_null() {
        provider.collection_status = Some(UsageCollectionStatus::SignedOut);
        provider.status_message = "Sign in with ChatGPT using codex login.".into();
        return Ok(provider);
    }
    match account.get("type").and_then(Value::as_str) {
        Some("chatgpt") => {}
        Some("apiKey" | "amazonBedrock") => {
            provider.collection_status = Some(UsageCollectionStatus::UnsupportedAccount);
            provider.status_message =
                "ChatGPT subscription usage requires a ChatGPT login, not API billing.".into();
            return Ok(provider);
        }
        _ => return Err(protocol_error("Codex returned an unknown account type.")),
    }
    transport.send(json!({"id":2,"method":"account/rateLimits/read"}))?;
    let limits = response(transport, 2, deadline)?;
    // Never choose an unrelated model bucket by map iteration order.
    let bucket = limits
        .pointer("/rateLimitsByLimitId/codex")
        .filter(|value| value.is_object())
        .or_else(|| limits.get("rateLimits").filter(|value| value.is_object()))
        .ok_or_else(|| protocol_error("Codex subscription limits are unavailable."))?;
    append_rate_windows(&mut provider.windows, bucket);
    if provider.windows.is_empty() {
        return Err(protocol_error("Codex returned no measured quota windows."));
    }
    provider.subscription = apply_plan_facts(&mut provider.windows, &limits, bucket);
    // Verify before publishing, without waiting for optional token history.
    // No stable account/workspace identity exists for cross-refresh reuse.
    transport.send(json!({"id":3,"method":"account/read","params":{"refreshToken":false}}))?;
    let verified = response(transport, 3, deadline)?;
    if verified.get("account") != Some(account) {
        return Err(protocol_error(
            "Codex account changed during collection. Refresh usage.",
        ));
    }
    provider.connected = true;
    provider.collection_status = Some(UsageCollectionStatus::Fresh);
    provider.status_message = "Live ChatGPT subscription limits from Codex.".into();
    Ok(provider)
}

/// Label of the per-person credit limit a Business-style plan reports.
pub const CREDIT_LIMIT_LABEL: &str = "Credit limit";

/// Plan facts Codex reports beside its windows (#533): the per-person credit
/// limit, whether a spent window still allows work on credits, and free limit
/// resets. Every value is the server's; nothing is derived from a percentage.
///
/// When a window is spent and ordinary use continues, the credit limit is the
/// one that binds, so it moves to the front and compact views lead with it.
fn apply_plan_facts(
    windows: &mut Vec<UsageWindow>,
    limits: &Value,
    bucket: &Value,
) -> Option<SubscriptionStatus> {
    let spent = windows.iter().any(|window| window.used_percent >= 100.0);
    let allowed = limits.get("ordinaryUsageAllowed").and_then(Value::as_bool) == Some(true);
    let credits = bucket.get("credits").unwrap_or(&Value::Null);
    let has_credits = credits.get("hasCredits").and_then(Value::as_bool) == Some(true)
        || credits.get("unlimited").and_then(Value::as_bool) == Some(true);
    let continues_on_credits = spent && allowed && has_credits;

    if let Some(limit) = bucket
        .get("individualLimit")
        .filter(|value| value.is_object())
    {
        let used_percent = limit
            .get("remainingPercent")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
            .map(|remaining| 100.0 - remaining);
        if let Some(used_percent) = used_percent {
            let window = UsageWindow {
                label: CREDIT_LIMIT_LABEL.into(),
                scope: LimitScope::Credits,
                used_percent,
                resets_at: u64_field(limit, "resetsAt"),
            };
            if continues_on_credits {
                windows.insert(0, window);
            } else {
                windows.push(window);
            }
        }
    }

    let reset_credits: Vec<ResetCredit> = limits
        .pointer("/rateLimitResetCredits/credits")
        .and_then(Value::as_array)
        .map(|credits| {
            credits
                .iter()
                .filter(|credit| credit.get("status").and_then(Value::as_str) == Some("available"))
                .map(|credit| ResetCredit {
                    title: credit
                        .get("title")
                        .and_then(Value::as_str)
                        .filter(|title| !title.trim().is_empty())
                        .unwrap_or("Limit reset")
                        .chars()
                        .take(40)
                        .collect(),
                    expires_at: u64_field(credit, "expiresAt"),
                })
                .take(20)
                .collect()
        })
        .unwrap_or_default();

    let plan_label = bucket
        .get("planType")
        .and_then(Value::as_str)
        .and_then(plan_label);
    let status = SubscriptionStatus {
        plan_label,
        continues_on_credits,
        reset_credits,
    };
    (status != SubscriptionStatus::default()).then_some(status)
}

/// A readable plan family for Codex's `planType`; an unknown value is omitted
/// rather than shown raw.
fn plan_label(plan_type: &str) -> Option<String> {
    let plan = plan_type.to_ascii_lowercase();
    let label = if plan.contains("enterprise") {
        "Enterprise"
    } else if plan.contains("business") || plan.contains("team") {
        "Business"
    } else if plan.contains("edu") {
        "Edu"
    } else if plan.contains("plus") {
        "Plus"
    } else if plan.contains("pro") {
        "Pro"
    } else if plan.contains("free") {
        "Free"
    } else {
        return None;
    };
    Some(label.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn business_limits(used_percent: u64, allowed: bool) -> Value {
        json!({
            "ordinaryUsageAllowed": allowed,
            "rateLimitsByLimitId": {"codex": {
                "limitId": "codex",
                "primary": {"usedPercent": used_percent, "windowDurationMins": 10080, "resetsAt": 1796029195u64},
                "credits": {"hasCredits": true, "unlimited": false, "balance": null},
                "individualLimit": {"limit": "7000", "used": "6118.07", "remainingPercent": 13, "resetsAt": 1796083200u64},
                "planType": "self_serve_business_prolite"
            }},
            "rateLimitResetCredits": {"availableCount": 1, "credits": [
                {"id": "a", "status": "available", "title": "Full reset", "expiresAt": 1796229772u64},
                {"id": "b", "status": "redeemed", "title": "Full reset", "expiresAt": 1798264377u64}
            ]}
        })
    }

    fn plan_facts(limits: &Value) -> (Vec<UsageWindow>, Option<SubscriptionStatus>) {
        let bucket = limits.pointer("/rateLimitsByLimitId/codex").unwrap();
        let mut windows = Vec::new();
        append_rate_windows(&mut windows, bucket);
        let status = apply_plan_facts(&mut windows, limits, bucket);
        (windows, status)
    }

    #[test]
    fn a_spent_week_that_continues_on_credits_leads_with_the_credit_limit() {
        let (windows, status) = plan_facts(&business_limits(100, true));
        let labels: Vec<&str> = windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, [CREDIT_LIMIT_LABEL, "Weekly"]);
        assert_eq!(windows[0].scope, LimitScope::Credits);
        assert_eq!(windows[1].scope, LimitScope::Account);
        assert_eq!(windows[0].used_percent, 87.0);
        assert_eq!(windows[0].resets_at, Some(1796083200));
        let status = status.unwrap();
        assert!(status.continues_on_credits);
        assert_eq!(status.plan_label.as_deref(), Some("Business"));
        // Only resets that can still be redeemed are reported.
        assert_eq!(status.reset_credits.len(), 1);
        assert_eq!(status.reset_credits[0].expires_at, Some(1796229772));
    }

    #[test]
    fn an_unspent_week_keeps_its_place_and_claims_no_credit_continuation() {
        let (windows, status) = plan_facts(&business_limits(40, true));
        assert_eq!(windows[0].label, "Weekly");
        assert!(!status.unwrap().continues_on_credits);
    }

    #[test]
    fn a_spent_week_that_is_not_allowed_to_continue_is_not_called_credits() {
        let (windows, status) = plan_facts(&business_limits(100, false));
        assert_eq!(windows[0].label, "Weekly");
        assert!(!status.unwrap().continues_on_credits);
    }

    #[test]
    fn a_plain_plan_reports_no_subscription_facts() {
        let limits = json!({"rateLimitsByLimitId": {"codex": {"primary": {"usedPercent": 24, "windowDurationMins": 300}}}});
        let (windows, status) = plan_facts(&limits);
        assert_eq!(windows.len(), 1);
        assert_eq!(status, None);
        assert_eq!(plan_label("something_new"), None);
    }
    struct Fake {
        messages: VecDeque<Result<Value, ProviderError>>,
        sent: Vec<Value>,
        fail_write: bool,
    }
    impl Transport for Fake {
        fn send(&mut self, value: Value) -> Result<(), ProviderError> {
            if self.fail_write {
                return Err(ProviderError::CliFailed("write failed".into()));
            }
            self.sent.push(value);
            Ok(())
        }
        fn receive(&mut self, _: Instant) -> Result<Value, ProviderError> {
            self.messages
                .pop_front()
                .unwrap_or(Err(ProviderError::Timeout))
        }
    }
    fn fixture() -> Fake {
        Fake { sent: vec![], fail_write: false, messages: [
            json!({"id":0,"result":{}}),
            json!({"id":1,"result":{"account":{"type":"chatgpt","email":null,"planType":"plus"}}}),
            json!({"id":2,"result":{"rateLimitsByLimitId":{"other":{"primary":{"usedPercent":99}},"codex":{"primary":{"usedPercent":24,"windowDurationMins":300}}}}}),
            json!({"id":3,"result":{"account":{"type":"chatgpt","email":null,"planType":"plus"}}}),
            json!({"id":4,"error":{"code":-32601,"message":"unsupported optional method"}}),
        ].into_iter().map(Ok).collect() }
    }
    #[test]
    fn initialization_is_acknowledged_before_account_and_codex_bucket_is_selected() {
        let mut transport = fixture();
        let result = collect_protocol(&mut transport, Instant::now() + DEADLINE).unwrap();
        assert!(result.connected);
        assert_eq!(result.windows[0].used_percent, 24.0);
        let methods: Vec<_> = transport
            .sent
            .iter()
            .map(|m| m["method"].as_str().unwrap())
            .collect();
        assert_eq!(
            methods,
            [
                "initialize",
                "initialized",
                "account/read",
                "account/rateLimits/read",
                "account/read",
                "account/usage/read"
            ]
        );
    }
    #[test]
    fn an_extra_account_is_selected_by_its_home_folder() {
        use std::ffi::OsStr;
        let folder = Path::new("/Users/person/.codex-work");
        let environment = PlatformEnvironment::simulated(neati_platform::PathFlavor::Posix);
        let command = codex_command(Some(folder), &environment);
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["app-server"]);
        let env: std::collections::HashMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env.get(OsStr::new("CODEX_HOME")),
            Some(&Some(folder.as_os_str()))
        );
        for name in CODEX_SIGN_IN_OVERRIDES {
            assert_eq!(env.get(OsStr::new(name)), Some(&None), "{name}");
        }

        let default = codex_command(None, &environment);
        assert_eq!(default.get_args().collect::<Vec<_>>(), ["app-server"]);
        assert!(default.get_envs().all(|(name, _)| name != "CODEX_HOME"
            && !CODEX_SIGN_IN_OVERRIDES.iter().any(|item| name == *item)));
    }

    #[test]
    fn an_extra_account_asks_for_limits_and_no_token_history() {
        let mut transport = fixture();
        let result = collect_limits(&mut transport, Instant::now() + DEADLINE).unwrap();
        assert!(result.connected);
        assert_eq!(result.windows[0].used_percent, 24.0);
        assert!(transport
            .sent
            .iter()
            .all(|message| message["method"] != "account/usage/read"));
    }

    #[test]
    fn quota_is_published_even_when_optional_history_times_out() {
        use std::cell::Cell;
        let published = Cell::new(false);
        let mut transport = fixture();
        transport.messages[4] = Err(ProviderError::Timeout);
        let result =
            collect_protocol_with_progress(&mut transport, Instant::now() + DEADLINE, &|usage| {
                assert!(usage.connected);
                assert_eq!(usage.windows[0].used_percent, 24.0);
                published.set(true);
            })
            .unwrap();
        assert!(published.get());
        assert_eq!(result.windows[0].used_percent, 24.0);
    }

    #[test]
    fn missing_account_reply_is_timeout_not_signed_out() {
        let mut transport = fixture();
        transport.messages.truncate(1);
        assert_eq!(
            collect_protocol(&mut transport, Instant::now() + DEADLINE).unwrap_err(),
            ProviderError::Timeout
        );
    }
    #[test]
    fn initialization_error_never_sends_account_requests_or_echoes_payload() {
        let mut transport = fixture();
        transport.messages[0] = Ok(json!({"id":0,"error":{"message":"private account payload"}}));
        let error = collect_protocol(&mut transport, Instant::now() + DEADLINE).unwrap_err();
        assert!(!error.to_string().contains("private account payload"));
        assert_eq!(transport.sent.len(), 1);
    }
    #[test]
    fn signed_out_response_has_no_quota_and_needs_no_limits_request() {
        let mut transport = fixture();
        transport.messages[1] = Ok(json!({"id":1,"result":{"account":null}}));
        let result = collect_protocol(&mut transport, Instant::now() + DEADLINE).unwrap();
        assert!(matches!(
            result.collection_status,
            Some(UsageCollectionStatus::SignedOut)
        ));
        assert!(result.windows.is_empty());
        assert_eq!(transport.sent.len(), 3);
    }
    #[test]
    fn account_switch_discards_collected_quota() {
        let mut transport = fixture();
        transport.messages[3] = Ok(json!({"id":3,"result":{"account":null}}));
        assert!(collect_protocol(&mut transport, Instant::now() + DEADLINE).is_err());
    }
    #[test]
    fn unknown_percentage_is_not_zero() {
        let mut windows = vec![];
        append_rate_windows(
            &mut windows,
            &json!({"primary":{},"secondary":{"usedPercent":"invalid"}}),
        );
        assert!(windows.is_empty());
    }
    #[test]
    fn malformed_oversized_and_closed_streams_fail() {
        for data in [
            b"bad json\n".to_vec(),
            vec![b'x'; MAX_LINE_BYTES as usize + 1],
            vec![],
        ] {
            assert!(read_message(&mut std::io::Cursor::new(data)).is_err());
        }
    }
    #[test]
    fn write_failure_and_deadline_fail_closed() {
        let mut transport = fixture();
        transport.fail_write = true;
        assert!(collect_protocol(&mut transport, Instant::now() + DEADLINE).is_err());
        let mut transport = fixture();
        assert_eq!(
            collect_protocol(&mut transport, Instant::now()).unwrap_err(),
            ProviderError::Timeout
        );
    }
    #[test]
    fn duplicate_ids_cannot_complete_a_different_request_and_notifications_are_bounded() {
        let mut transport = fixture();
        transport.messages =
            std::iter::repeat_n(Ok(json!({"id":0,"result":{}})), MAX_MESSAGES + 2).collect();
        assert!(collect_protocol(&mut transport, Instant::now() + DEADLINE).is_err());
    }
}
