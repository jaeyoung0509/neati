use super::notifications::NotificationFilter;
use super::termination::StopLeaseStore;
use crate::models::{AgentActivitySnapshot, AgentActivityStatus, AgentSession};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const EXITED_SESSION_RETENTION_SECS: u64 = 60;

#[derive(Debug, Clone)]
pub struct ProcessActivityObservation {
    pub last_observed_activity_at: u64,
}

/// Less than this is a waiting agent redrawing its prompt.
const ACTIVE_CPU_PERCENT: f32 = 0.5;
/// Two readings closer than this say too little about a rate.
const SHORTEST_CPU_INTERVAL: Duration = Duration::from_millis(500);

/// One process, told apart from a later one with the same number.
type ProcessKey = (u32, u64);

#[derive(Debug, Clone, Copy)]
struct CpuReading {
    total: Duration,
    at: Instant,
    percent: f32,
}

#[derive(Debug, Default)]
pub struct AgentActivityStore {
    cpu: HashMap<ProcessKey, CpuReading>,
    pub exited_sessions: HashMap<String, (AgentSession, u64)>, // session_id -> (session, exited_at)
    pub process_activity: HashMap<String, ProcessActivityObservation>,
    pub stop_leases: StopLeaseStore,
    pub notification_filter: NotificationFilter,
    pub last_successful_snapshot: Option<AgentActivitySnapshot>,
}

impl AgentActivityStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// How busy each process was since it was last read, from the CPU time it
    /// has used in total. A single process list cannot tell: it has nothing to
    /// compare with, and reports every process as idle.
    pub fn cpu_percents(
        &mut self,
        readings: impl IntoIterator<Item = (ProcessKey, Duration)>,
        at: Instant,
    ) -> HashMap<ProcessKey, f32> {
        let previous = std::mem::take(&mut self.cpu);
        for (process, total) in readings {
            let reading = match previous.get(&process) {
                Some(last) if at.duration_since(last.at) < SHORTEST_CPU_INTERVAL => *last,
                Some(last) => CpuReading {
                    total,
                    at,
                    percent: total.saturating_sub(last.total).as_secs_f32()
                        / at.duration_since(last.at).as_secs_f32()
                        * 100.0,
                },
                None => CpuReading {
                    total,
                    at,
                    percent: 0.0,
                },
            };
            self.cpu.insert(process, reading);
        }
        self.cpu
            .iter()
            .map(|(process, reading)| (*process, reading.percent))
            .collect()
    }

    pub fn observe_process_activity(
        &mut self,
        session_id: &str,
        cpu_percent: f32,
        now: u64,
    ) -> u64 {
        let observation = self
            .process_activity
            .entry(session_id.to_string())
            .or_insert(ProcessActivityObservation {
                last_observed_activity_at: now,
            });
        if cpu_percent >= ACTIVE_CPU_PERCENT {
            observation.last_observed_activity_at = now;
        }
        observation.last_observed_activity_at
    }

    pub fn retain_observed_processes(
        &mut self,
        observed_session_ids: &std::collections::HashSet<String>,
    ) {
        self.process_activity
            .retain(|session_id, _| observed_session_ids.contains(session_id));
    }

    pub fn record_exited_session(&mut self, mut session: AgentSession, now: u64) {
        session.status = AgentActivityStatus::Exited;
        session.detail = "Session exited.".to_string();
        session.can_stop = false;
        session.stop_lease_id = None;
        self.exited_sessions
            .entry(session.id.clone())
            .or_insert((session, now));
    }

    pub fn prune_expired(&mut self, now: u64) {
        self.exited_sessions.retain(|_, (_, exited_at)| {
            now.saturating_sub(*exited_at) < EXITED_SESSION_RETENTION_SECS
        });
    }

    pub fn get_exited_sessions(&self, now: u64) -> Vec<AgentSession> {
        self.exited_sessions
            .iter()
            .filter(|(_, (_, exited_at))| {
                now.saturating_sub(*exited_at) < EXITED_SESSION_RETENTION_SECS
            })
            .map(|(_, (session, _))| session.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AgentEvidence;

    #[test]
    fn retains_exited_sessions_until_ttl_expires() {
        let mut store = AgentActivityStore::new();
        let session = AgentSession {
            id: "s1".into(),
            tool_id: "antigravity".into(),
            tool_name: "Antigravity".into(),
            status: AgentActivityStatus::Working,
            attention_reason: None,
            evidence: AgentEvidence::ProcessObserved,
            observed_at: 100,
            started_at: 10,
            elapsed_seconds: 90,
            cpu_percent: 1.0,
            memory_bytes: 1024,
            project_id: Some("p1".into()),
            worktree_id: None,
            detail: "Working".into(),
            can_stop: true,
            stop_lease_id: None,
        };

        store.record_exited_session(session, 100);
        assert_eq!(store.get_exited_sessions(120).len(), 1);
        assert_eq!(
            store.get_exited_sessions(120)[0].status,
            AgentActivityStatus::Exited
        );

        // After TTL expires
        store.prune_expired(100 + EXITED_SESSION_RETENTION_SECS + 5);
        assert!(store
            .get_exited_sessions(100 + EXITED_SESSION_RETENTION_SECS + 5)
            .is_empty());
    }
}
