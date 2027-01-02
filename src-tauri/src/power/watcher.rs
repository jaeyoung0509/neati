//! The Keep Awake domain: rules, manual sessions, power conditions, and the
//! native sleep assertions they drive.
//!
//! # Poison policy
//!
//! Every lock here guards disposable observation or derived state — the rule
//! list is a cache of the persisted settings, the evaluation outputs are
//! rebuilt by the next idempotent pass, and the assertion bookkeeping is
//! rewritten whenever the eligibility answer changes. A poisoned lock is
//! therefore recovered (`unwrap_or_else(|poisoned| poisoned.into_inner())`,
//! the same deliberate recovery `operation_gate` states and tests), never
//! aborted on, so one panic cannot turn every later `get_awake_state` into a
//! failure for the remaining life of the process. Transactional or
//! authorization state is not held under these locks; where it is held
//! elsewhere, that site states its own fail-closed reason.
//!
//! The background loop is driven through `KeepAwakeManager::
//! run_evaluation_cycle`, which captures a panicked iteration into
//! [`crate::runtime_health::BackgroundLoopHealth`] instead of letting it end
//! the thread silently.

mod matching;

use crate::models::{
    ApplicationIdentity, AwakeAgentId, AwakeBehavior, AwakeRule, AwakeRuleEvaluation,
    AwakeRuleStatus, AwakeState, AwakeTrigger, NeatiError, PowerCondition, PowerSourceType,
};
use crate::power::{
    NativeAssertionProvider, PowerAssertion, PowerAssertionProvider, PowerSourceProvider,
    SystemPowerSource,
};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Maximum number of Keep Awake rules the manager accepts.
///
/// Every rule's pattern is substring-matched against every running process
/// on each evaluation tick and the list is persisted into the settings file,
/// so this bound is what keeps that loop and file finite. This is the one
/// list-shaped input in the tree that was previously taken as given; the
/// stated-bounds convention (`MAX_PAYLOAD_BYTES`, `MAX_SESSION_ID_BYTES`,
/// ...) is set out in `agent_activity/events.rs`.
pub const MAX_AWAKE_RULES: usize = 64;
const MAX_AWAKE_PATTERN_BYTES: usize = 2048;
const MAX_AWAKE_PATTERN_ALTERNATIVES: usize = 64;

pub struct KeepAwakeManager {
    rules: Arc<Mutex<Vec<AwakeRule>>>,
    active_assertion: Arc<Mutex<Option<PowerAssertion>>>,
    manual_mode: Arc<Mutex<ManualMode>>,
    control_center_policy: Arc<Mutex<ControlCenterAwakePolicy>>,
    session_validator: Arc<Mutex<Option<SessionValidator>>>,
    last_trigger_app: Arc<Mutex<Option<String>>>,
    last_active_rule_id: Arc<Mutex<Option<String>>>,
    last_error: Arc<Mutex<Option<String>>>,
    rule_evaluations: Arc<Mutex<Vec<AwakeRuleEvaluation>>>,
    power_source_type: Arc<Mutex<PowerSourceType>>,
    /// Health of the evaluation loop the desktop shell drives; written by the
    /// guarded iteration, read by `get_state`.
    evaluation_health: Arc<Mutex<crate::runtime_health::BackgroundLoopHealth>>,
    power_source: Arc<dyn PowerSourceProvider>,
    assertion_provider: Arc<dyn PowerAssertionProvider>,
    wake_generation: AtomicU64,
    wake_signal: (Mutex<()>, Condvar),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlCenterAwakePolicy {
    pub enabled: bool,
    pub ac_only: bool,
}

impl Default for ControlCenterAwakePolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            ac_only: true,
        }
    }
}

type ManualMode = Option<(AwakeBehavior, Option<u64>)>;
type SessionValidator = Arc<dyn Fn() -> bool + Send + Sync>;

impl Default for KeepAwakeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl KeepAwakeManager {
    pub fn new() -> Self {
        Self::with_providers(
            Arc::new(SystemPowerSource::new()),
            Arc::new(NativeAssertionProvider::new()),
        )
    }

    pub fn with_providers(
        power_source: Arc<dyn PowerSourceProvider>,
        assertion_provider: Arc<dyn PowerAssertionProvider>,
    ) -> Self {
        Self {
            rules: Arc::new(Mutex::new(Vec::new())),
            active_assertion: Arc::new(Mutex::new(None)),
            manual_mode: Arc::new(Mutex::new(None)),
            control_center_policy: Arc::new(Mutex::new(ControlCenterAwakePolicy::default())),
            session_validator: Arc::new(Mutex::new(None)),
            last_trigger_app: Arc::new(Mutex::new(None)),
            last_active_rule_id: Arc::new(Mutex::new(None)),
            last_error: Arc::new(Mutex::new(None)),
            rule_evaluations: Arc::new(Mutex::new(Vec::new())),
            power_source_type: Arc::new(Mutex::new(PowerSourceType::Unknown)),
            evaluation_health: Arc::new(Mutex::new(
                crate::runtime_health::BackgroundLoopHealth::default(),
            )),
            power_source,
            assertion_provider,
            wake_generation: AtomicU64::new(0),
            wake_signal: (Mutex::new(()), Condvar::new()),
        }
    }

    /// Validates a rule list before the manager accepts it.
    ///
    /// Kept separate from `set_rules` so a caller that is about to persist
    /// the same list (a settings save) can refuse it *before* the file and
    /// the shared authority change, instead of persisting first and finding
    /// the runtime refuse the persisted value.
    pub fn validate_rules(rules: &[AwakeRule]) -> Result<(), String> {
        if rules.len() > MAX_AWAKE_RULES {
            return Err(format!(
                "Too many Keep Awake rules: {} exceeds the maximum of {MAX_AWAKE_RULES}.",
                rules.len()
            ));
        }
        // Every process is compared with every alternative of every rule.
        let too_long = |pattern: &str| {
            pattern.len() > MAX_AWAKE_PATTERN_BYTES
                || pattern.split('|').count() > MAX_AWAKE_PATTERN_ALTERNATIVES
        };
        if rules.iter().any(|rule| {
            too_long(&rule.executable_pattern)
                || rule
                    .requires_process_pattern
                    .as_deref()
                    .is_some_and(too_long)
                || rule.agent_ids.len() > MAX_AWAKE_PATTERN_ALTERNATIVES
        }) {
            return Err("A Keep Awake rule names too many programs.".to_string());
        }
        Ok(())
    }

    /// Sets the active rules to monitor.
    ///
    /// The manager is the authority for this input: the IPC command, the
    /// persisted settings applied at startup, and a settings save all pass
    /// through here, so [`MAX_AWAKE_RULES`] is enforced once. A list beyond
    /// the maximum is refused with its reason and the current rules are left
    /// untouched rather than silently truncated.
    pub fn set_rules(&self, rules: Vec<AwakeRule>) -> Result<(), String> {
        Self::validate_rules(&rules)?;
        let mut r = self
            .rules
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *r = rules;
        drop(r);
        self.notify_watcher();
        self.evaluate();
        Ok(())
    }

    /// Sets manual Keep Awake duration (in seconds, or None for indefinite until turned off).
    pub fn set_manual(
        &self,
        duration_secs: Option<u64>,
        behavior: AwakeBehavior,
    ) -> Result<(), NeatiError> {
        let expires_at = duration_secs.map(|s| neati_platform::unix_timestamp() + s);

        // Attempt assertion acquisition first
        match self.ensure_assertion(
            behavior,
            "neati Manual Keep Awake",
            Some("Manual".to_string()),
            None,
        ) {
            Ok(()) => {
                let mut manual = self
                    .manual_mode
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *manual = Some((behavior, expires_at));
                drop(manual);
                self.notify_watcher();
                Ok(())
            }
            Err(err) => {
                let mut manual = self
                    .manual_mode
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *manual = None;
                drop(manual);
                self.notify_watcher();
                self.evaluate();
                Err(err)
            }
        }
    }

    /// Disables manual Keep Awake mode.
    pub fn disable_manual(&self) {
        let mut manual = self
            .manual_mode
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *manual = None;
        drop(manual);

        self.notify_watcher();
        self.evaluate();
    }

    /// Sets the AI Control Center Keep Awake policy configuration.
    /// This sets whether automation is enabled and its power conditions.
    /// It does NOT clear when sessions end; rather, background evaluation
    /// asserts Keep Awake when a verified session is active, and releases it
    /// when the session exits, keeping the policy continuously enabled.
    pub fn set_control_center_awake_policy(&self, enabled: bool, ac_only: bool) {
        let mut policy = self
            .control_center_policy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        policy.enabled = enabled;
        policy.ac_only = ac_only;
        drop(policy);
        self.notify_watcher();
        self.evaluate();
    }

    #[inline]
    pub fn set_control_center_session_awake(&self, active: bool, ac_only: bool) {
        self.set_control_center_awake_policy(active, ac_only);
    }

    /// Sets a callback that dynamically revalidates whether verified agent sessions
    /// are still running. Invoked by the background watcher thread during evaluate().
    pub fn set_session_validator<F>(&self, validator: F)
    where
        F: Fn() -> bool + Send + Sync + 'static,
    {
        *self
            .session_validator
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(validator));
    }

    /// Whether a session or a rule keeps this Mac awake right now.
    pub fn is_active(&self) -> bool {
        self.active_assertion
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some()
    }

    /// Gets current Keep Awake state.
    pub fn get_state(&self) -> AwakeState {
        let assertion = self
            .active_assertion
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let is_active = assertion.is_some();
        let behavior = assertion.as_ref().map(|a| a.behavior);
        let trigger = self
            .last_trigger_app
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let active_rule_id = self
            .last_active_rule_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let manual = self
            .manual_mode
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let manual_expires_at = if is_active {
            manual.as_ref().and_then(|(_, exp)| *exp)
        } else {
            None
        };
        let rules = self
            .rules
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let rules_count = rules.iter().filter(|r| r.enabled).count();
        let power_source = *self
            .power_source_type
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let last_error = self
            .last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let rule_evaluations = self
            .rule_evaluations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let evaluation_health = self
            .evaluation_health
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        AwakeState {
            is_active,
            behavior,
            trigger: if manual.is_some() && is_active {
                Some(AwakeTrigger::Manual)
            } else {
                trigger.as_ref().map(|_| AwakeTrigger::Rule)
            },
            active_process_name: trigger,
            active_rule_id,
            manual_expires_at,
            active_rules_count: rules_count,
            power_source,
            last_error,
            lid_ready: false,
            rule_evaluations,
            evaluation_health,
        }
    }

    /// One guarded iteration of the evaluation loop the desktop shell drives.
    ///
    /// A panicked evaluation is recorded instead of ending the thread: the
    /// health record degrades with the sanitized failure and the next
    /// interval retries. The wait comes first so a wake-up that raced this
    /// call is not lost.
    pub fn run_evaluation_cycle(&self) {
        self.wait_for_next_evaluation();
        self.evaluate_guarded();
    }

    /// The guarded evaluation step, split from the wait so a test can drive
    /// exactly one iteration deterministically.
    pub(crate) fn evaluate_guarded(&self) {
        crate::runtime_health::run_iteration(
            "Keep Awake evaluation iteration panicked",
            &self.evaluation_health,
            || self.evaluate(),
        );
    }

    /// Evaluates current active processes against rules or manual timers to acquire/release assertions.
    pub fn evaluate(&self) {
        let power_source = self.power_source.current_power_source();
        *self
            .power_source_type
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = power_source;

        let now = neati_platform::unix_timestamp();

        // 1. Check manual mode expiration
        let manual_snapshot = {
            let mut manual = self
                .manual_mode
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match *manual {
                Some((_, Some(expires_at))) if now >= expires_at => {
                    *manual = None;
                    None
                }
                value => value,
            }
        };

        // 2. Evaluate rules (single process snapshot pass)
        let rules = self
            .rules
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let any_enabled = rules.iter().any(|r| r.enabled);

        let sys = if any_enabled {
            Some(crate::process_list::read(
                crate::process_list::Detail::CommandLine,
            ))
        } else {
            None
        };

        let mut evaluations = Vec::with_capacity(rules.len());
        let mut first_eligible_rule: Option<AwakeRule> = None;

        for rule in &rules {
            let is_power_eligible = match rule.power_condition {
                PowerCondition::Always => true,
                PowerCondition::AcPowerOnly => power_source.is_ac(),
            };

            if !rule.enabled {
                evaluations.push(AwakeRuleEvaluation {
                    rule_id: rule.id.clone(),
                    status: AwakeRuleStatus::Disabled,
                    is_process_running: false,
                    is_power_eligible,
                });
                continue;
            }

            // Typed rules use the native application identity and the
            // allowlisted agent adapter identities. Legacy rules retain their
            // raw matcher and are intentionally evaluated only in this branch.
            let (is_process_running, status) =
                if let Some(application) = rule.application.as_ref() {
                    let application_valid = Self::application_identity_is_available(application);
                    let app_running = application_valid
                        && sys.as_ref().is_some_and(|system| {
                            system.processes().values().any(|process| {
                                Self::process_matches_application(process, application)
                            })
                        });
                    let agent_required = !rule.agent_ids.is_empty();
                    let agent_running = !agent_required
                        || (app_running
                            && sys.as_ref().is_some_and(|system| {
                                rule.agent_ids.iter().any(|agent| {
                                    system
                                        .processes()
                                        .values()
                                        .any(|process| Self::process_matches_agent(process, *agent))
                                })
                            }));
                    Self::typed_rule_status(
                        application_valid,
                        app_running,
                        agent_required,
                        agent_running,
                        is_power_eligible,
                    )
                } else {
                    let patterns_lower: Vec<String> = rule
                        .executable_pattern
                        .split('|')
                        .map(|s| s.trim().to_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();

                    let requires_lower: Option<Vec<String>> = rule
                        .requires_process_pattern
                        .as_deref()
                        .map(|pat| {
                            pat.split('|')
                                .map(|s| s.trim().to_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .filter(|v| !v.is_empty());

                    let is_running = sys.as_ref().is_some_and(|s| {
                        let has_primary = s
                            .processes()
                            .values()
                            .any(|proc| Self::process_matches_patterns(proc, &patterns_lower));
                        if !has_primary {
                            return false;
                        }
                        if let Some(req) = &requires_lower {
                            // Require at least one (different or same) process matching the secondary pattern
                            s.processes()
                                .values()
                                .any(|proc| Self::process_matches_patterns(proc, req))
                        } else {
                            true
                        }
                    });

                    (
                        is_running,
                        if !is_running {
                            AwakeRuleStatus::WaitingProcess
                        } else if !is_power_eligible {
                            AwakeRuleStatus::WaitingPower
                        } else {
                            AwakeRuleStatus::Active
                        },
                    )
                };

            if status == AwakeRuleStatus::Active && first_eligible_rule.is_none() {
                first_eligible_rule = Some(rule.clone());
            }

            evaluations.push(AwakeRuleEvaluation {
                rule_id: rule.id.clone(),
                status,
                is_process_running,
                is_power_eligible,
            });
        }
        *self
            .rule_evaluations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = evaluations;

        // 3. Manual mode overrides process rules
        if let Some((behavior, _)) = manual_snapshot {
            if let Err(err) = self.ensure_assertion(
                behavior,
                "neati Manual Keep Awake",
                Some("Manual".to_string()),
                None,
            ) {
                let _ = err;
                let mut manual = self
                    .manual_mode
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *manual = None;
            }
            return;
        }

        // 4. Control Center automation is explicitly driven by configured policy.
        // When enabled, assertions are dynamically acquired when verified sessions run,
        // and released when sessions exit or power conditions fail, without erasing the policy.
        let policy = *self
            .control_center_policy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if policy.enabled {
            let power_ok = !policy.ac_only || power_source.is_ac();
            // Asked without holding the lock, and only when the answer matters.
            let validator = self
                .session_validator
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            if power_ok && validator.is_some_and(|session_alive| session_alive()) {
                let _ = self.ensure_assertion(
                    AwakeBehavior::PreventSystemSleep,
                    "neati AI Control Center verified agent session",
                    Some("AI Control Center".to_string()),
                    Some("ai-control.verified-session".to_string()),
                );
                return;
            } else {
                let is_our_assertion = {
                    let rule_id = self
                        .last_active_rule_id
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    rule_id.as_deref() == Some("ai-control.verified-session")
                };
                if is_our_assertion {
                    self.release_assertion();
                }
            }
        } else {
            let is_our_assertion = {
                let rule_id = self
                    .last_active_rule_id
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                rule_id.as_deref() == Some("ai-control.verified-session")
            };
            if is_our_assertion {
                self.release_assertion();
            }
        }

        // 5. Apply eligible process rule, or release assertion
        if let Some(rule) = first_eligible_rule {
            let _ = self.ensure_assertion(
                rule.behavior,
                &format!("neati Keep Awake triggered by {}", rule.app_name),
                Some(rule.app_name),
                Some(rule.id),
            );
        } else {
            self.release_assertion();
        }
    }

    pub fn wait_for_next_evaluation(&self) {
        let observed = self.wake_generation.load(Ordering::Acquire);
        let has_work = self
            .manual_mode
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some()
            || self
                .rules
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .iter()
                .any(|rule| rule.enabled);
        let has_work = has_work
            || self
                .control_center_policy
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .enabled;
        let guard = self
            .wake_signal
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.wake_generation.load(Ordering::Acquire) != observed {
            return;
        }
        if has_work {
            let _ = self
                .wake_signal
                .1
                .wait_timeout_while(guard, Duration::from_secs(5), |_| {
                    self.wake_generation.load(Ordering::Acquire) == observed
                });
        } else {
            let guard = self
                .wake_signal
                .1
                .wait_while(guard, |_| {
                    self.wake_generation.load(Ordering::Acquire) == observed
                })
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            drop(guard);
        }
    }

    fn notify_watcher(&self) {
        self.wake_generation.fetch_add(1, Ordering::Release);
        self.wake_signal.1.notify_one();
    }

    fn ensure_assertion(
        &self,
        behavior: AwakeBehavior,
        reason: &str,
        trigger_name: Option<String>,
        rule_id: Option<String>,
    ) -> Result<(), NeatiError> {
        let mut assertion = self
            .active_assertion
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut last_trig = self
            .last_trigger_app
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut last_rule = self
            .last_active_rule_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut last_err = self
            .last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if let Some(ref current) = *assertion {
            if current.behavior == behavior {
                *last_trig = trigger_name;
                *last_rule = rule_id;
                *last_err = None;
                return Ok(());
            }
        }

        match self.assertion_provider.acquire(behavior, reason) {
            Ok(new_assertion) => {
                *assertion = Some(new_assertion);
                *last_trig = trigger_name;
                *last_rule = rule_id;
                *last_err = None;
                Ok(())
            }
            Err(err) => {
                *assertion = None;
                *last_trig = None;
                *last_rule = None;
                let msg = err.to_string();
                *last_err = Some(msg);
                Err(err)
            }
        }
    }

    fn release_assertion(&self) {
        let mut assertion = self
            .active_assertion
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut last_trig = self
            .last_trigger_app
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut last_rule = self
            .last_active_rule_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *assertion = None;
        *last_trig = None;
        *last_rule = None;
    }

    pub(crate) fn typed_rule_status(
        application_valid: bool,
        application_running: bool,
        agent_required: bool,
        agent_running: bool,
        power_eligible: bool,
    ) -> (bool, AwakeRuleStatus) {
        if !application_valid {
            return (false, AwakeRuleStatus::InvalidApplication);
        }
        if !application_running {
            return (false, AwakeRuleStatus::WaitingApplication);
        }
        if agent_required && !agent_running {
            return (false, AwakeRuleStatus::WaitingAgent);
        }
        if !power_eligible {
            return (true, AwakeRuleStatus::WaitingPower);
        }
        (true, AwakeRuleStatus::Active)
    }
}

#[cfg(test)]
mod tests;
