use super::registry::ProviderRegistry;
use super::support::{base_provider, command_exists, parse_rfc3339_to_unix_secs};
use super::{CollectionContext, ProviderAdapter, ProviderDescriptor, ProviderError};
use crate::models::{AiProviderUsage, LimitScope, ProviderId, UsageSupport, UsageWindow};
use crate::tooling;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub const ANTIGRAVITY_USAGE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct AntigravityAdapter;

impl ProviderAdapter for AntigravityAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Antigravity
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderRegistry::find(ProviderId::Antigravity)
            .expect("Antigravity must exist in registry")
            .to_descriptor()
    }

    fn collect(&self, ctx: &CollectionContext<'_>) -> Result<AiProviderUsage, ProviderError> {
        let has_cli = command_exists("agy", ctx.environment)
            || command_exists("antigravity", ctx.environment);
        let installed = has_cli || Path::new("/Applications/Antigravity.app").exists();
        let mut provider = base_provider(ProviderId::Antigravity, "Antigravity", "Google OAuth");
        provider.installed = installed;
        provider.action_url = None;

        if !installed {
            return Err(ProviderError::CliNotInstalled(
                "Antigravity was not detected in PATH or known tool locations.".into(),
            ));
        }

        if !has_cli {
            return Err(ProviderError::CliNotInstalled(
                "Antigravity CLI (agy) is not available in PATH.".into(),
            ));
        }

        let bin = if command_exists("agy", ctx.environment) {
            "agy"
        } else {
            "antigravity"
        };
        let mut cmd = tooling::command_with(bin, ctx.environment);
        cmd.args(["-p", "/usage", "--output-format", "json"]);
        let output = neati_platform::subprocess::run_with_timeout(cmd, ANTIGRAVITY_USAGE_TIMEOUT)
            .map_err(|err| match err {
            neati_platform::subprocess::SubprocessError::Timeout(..) => ProviderError::Timeout,
            other => ProviderError::CliFailed(other.to_string()),
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("login") || stderr.contains("auth") {
                return Err(ProviderError::AuthenticationFailed(
                    "Sign in to Antigravity using `agy`.".into(),
                ));
            } else {
                return Err(ProviderError::CliFailed(format!(
                    "Antigravity /usage exited with status {}",
                    output.status
                )));
            }
        }

        let json_value = serde_json::from_slice::<Value>(&output.stdout)
            .map_err(|e| ProviderError::InvalidResponse(e.to_string()))?;

        provider.windows = usage_windows(&json_value)?;
        provider.connected = true;
        provider.support = UsageSupport::Live;
        provider.status_message = "Live limits from Antigravity CLI (/usage).".into();
        Ok(provider)
    }
}

/// The limits in an answer to `/usage`. One without any is not read: it says
/// nothing about what is left.
fn usage_windows(value: &Value) -> Result<Vec<UsageWindow>, ProviderError> {
    let groups = value
        .pointer("/command/data/groups")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            ProviderError::InvalidResponse("Antigravity changed how it states usage.".into())
        })?;

    let mut windows = Vec::new();
    for group in groups {
        let group_name = group.get("name").and_then(Value::as_str).unwrap_or("");
        let group_prefix = if group_name.contains("Gemini") {
            "Gemini"
        } else if group_name.contains("Claude") || group_name.contains("GPT") {
            "Claude/GPT"
        } else if !group_name.is_empty() {
            group_name
        } else {
            "Models"
        };

        if let Some(buckets) = group.get("buckets").and_then(Value::as_array) {
            for bucket in buckets {
                let window_type = bucket.get("window").and_then(Value::as_str).unwrap_or("");
                let window_label = match window_type {
                    "weekly" => "Weekly",
                    "5h" => "5h",
                    _ => bucket
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Limit"),
                };
                let label = format!("{group_prefix} · {window_label}");
                let Some(remaining) = bucket.get("remaining_fraction").and_then(Value::as_f64)
                else {
                    continue;
                };
                let used_percent = ((1.0 - remaining) * 100.0).clamp(0.0, 100.0);
                let resets_at = bucket
                    .get("reset_time")
                    .and_then(Value::as_str)
                    .and_then(parse_rfc3339_to_unix_secs);

                windows.push(UsageWindow {
                    label,
                    scope: LimitScope::Model {
                        name: group_prefix.into(),
                    },
                    used_percent,
                    resets_at,
                });
            }
        }
    }

    windows.sort_by_key(|w| {
        let is_gemini = w.label.contains("Gemini");
        let group_order = if is_gemini { 0 } else { 1 };
        let window_order = if w.label.contains("5h") { 0 } else { 1 };
        (group_order, window_order)
    });

    if windows.is_empty() {
        return Err(ProviderError::InvalidResponse(
            "Antigravity stated no limits.".into(),
        ));
    }
    Ok(windows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_model_group_has_its_own_limits_in_a_fixed_order() {
        let bucket = |window: &str, left: f64| json!({"window": window, "remaining_fraction": left, "reset_time": "2026-12-31T00:00:00Z"});
        let answer = json!({"command": {"data": {"groups": [
            {"name": "Claude and GPT models", "buckets": [bucket("5h", 0.25)]},
            {"name": "Gemini models", "buckets": [bucket("weekly", 0.0), bucket("5h", 1.0), {"window": "5h"}]},
        ]}}});
        let windows = usage_windows(&answer).unwrap();
        let read: Vec<_> = windows
            .iter()
            .map(|window| (window.label.as_str(), window.used_percent))
            .collect();
        assert_eq!(
            read,
            [
                ("Gemini · 5h", 0.0),
                ("Gemini · Weekly", 100.0),
                ("Claude/GPT · 5h", 75.0)
            ]
        );
        assert!(windows.iter().all(|window| window.resets_at.is_some()));
    }

    #[test]
    fn an_answer_without_a_limit_was_not_read() {
        for answer in [
            json!({}),
            json!({"command": {"data": {"groups": "soon"}}}),
            json!({"command": {"data": {"groups": []}}}),
            json!({"command": {"data": {"groups": [{"name": "Gemini", "buckets": [{"window": "5h"}]}]}}}),
        ] {
            assert!(
                matches!(
                    usage_windows(&answer),
                    Err(ProviderError::InvalidResponse(_))
                ),
                "{answer}"
            );
        }
    }
}
