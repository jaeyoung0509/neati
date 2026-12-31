//! Backend-owned leases for memory process-group termination.
//!
//! The frontend never supplies display names or PIDs for termination. It only
//! presents the opaque lease issued alongside `get_memory_metrics` and asks
//! the backend to consume that lease with an explicit graceful/force mode.

use super::memory::MemoryInspector;
use crate::models::{MemoryTerminationMode, MemoryTerminationOutcome, MemoryTerminationResult};
use crate::process_owner::ProcessOwner;
use neati_core::domain::LeaseStore;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, Signal, System};

pub const LEASE_TTL: Duration = Duration::from_secs(30);
pub const STORE_CAPACITY: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryLeaseMember {
    pub pid: u32,
    pub owner: ProcessOwner,
    pub start_time: u64,
    pub exe: Option<PathBuf>,
    pub group: String,
}

#[derive(Debug, Clone)]
pub struct MemoryTerminationLease {
    pub id: String,
    pub group: String,
    pub members: Vec<MemoryLeaseMember>,
    pub can_terminate: bool,
    pub force_authorized: bool,
}

pub struct MemoryTerminationStore(LeaseStore<MemoryTerminationLease, Instant, Duration>);

impl Default for MemoryTerminationStore {
    fn default() -> Self {
        Self::new(STORE_CAPACITY)
    }
}

pub struct CreateMemoryLeaseParams {
    pub group: String,
    pub members: Vec<MemoryLeaseMember>,
    pub can_terminate: bool,
    pub force_authorized: bool,
    pub now: Instant,
}

impl MemoryTerminationStore {
    pub fn new(capacity: usize) -> Self {
        Self(LeaseStore::new(capacity, LEASE_TTL))
    }

    pub fn create_lease(&mut self, params: CreateMemoryLeaseParams) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let lease = MemoryTerminationLease {
            id: id.clone(),
            group: params.group,
            members: params.members,
            can_terminate: params.can_terminate,
            force_authorized: params.force_authorized,
        };
        self.0.insert(id.clone(), lease, params.now);
        id
    }

    /// One-shot consumption. Expired or missing leases return `None` and are
    /// removed so storage never grows without bound.
    pub fn take_lease(&mut self, id: &str, now: Instant) -> Option<MemoryTerminationLease> {
        self.0.take(id, now)
    }

    pub fn peek_lease(&self, id: &str, now: Instant) -> Option<&MemoryTerminationLease> {
        self.0.peek(id, now)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Abstraction over the OS process table so termination can be tested
/// deterministically without signaling real processes.
pub trait MemoryTerminationSystem: Send + Sync {
    fn current_owner(&self) -> ProcessOwner;
    fn own_pid(&self) -> u32;
    fn group_members(&self, group: &str) -> Vec<MemoryLeaseMember>;
    fn lookup(&self, pid: u32) -> Option<MemoryLeaseMember>;
    fn signal(&self, pid: u32, mode: MemoryTerminationMode) -> Result<(), String>;
    fn sleep(&self, duration: Duration);
}

pub struct RealMemorySystem {
    sys: Mutex<Option<System>>,
}

impl Default for RealMemorySystem {
    fn default() -> Self {
        Self::new()
    }
}

impl RealMemorySystem {
    pub fn new() -> Self {
        Self {
            sys: Mutex::new(None),
        }
    }

    fn with_system<T>(&self, f: impl FnOnce(&mut System) -> T) -> T {
        let mut guard = self
            .sys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let sys = guard.get_or_insert_with(System::new);
        f(sys)
    }
}

impl MemoryTerminationSystem for RealMemorySystem {
    fn current_owner(&self) -> ProcessOwner {
        ProcessOwner::current()
    }

    fn own_pid(&self) -> u32 {
        std::process::id()
    }

    fn group_members(&self, group: &str) -> Vec<MemoryLeaseMember> {
        self.with_system(|sys| {
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let own_pid = std::process::id();
            let own_uid = sys
                .process(sysinfo::Pid::from_u32(own_pid))
                .and_then(|process| process.effective_user_id().or_else(|| process.user_id()));
            let current_owner = ProcessOwner::current();
            let mut members = Vec::new();
            for (pid, process) in sys.processes() {
                let pid_u32 = pid.as_u32();
                let raw_name = process.name().to_string_lossy();
                let norm_name = MemoryInspector::normalize_process_name(&raw_name, process.exe());
                if norm_name != group {
                    continue;
                }
                if let Some(member) = MemoryInspector::termination_member(
                    pid_u32,
                    own_pid,
                    &raw_name,
                    &norm_name,
                    process,
                    own_uid,
                    &current_owner,
                ) {
                    members.push(member);
                }
            }
            members.sort_by_key(|member| member.pid);
            members
        })
    }

    fn lookup(&self, pid: u32) -> Option<MemoryLeaseMember> {
        self.with_system(|sys| {
            let sys_pid = sysinfo::Pid::from_u32(pid);
            let own_pid = sysinfo::Pid::from_u32(std::process::id());
            sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&[sys_pid, own_pid]),
                true,
                sysinfo::ProcessRefreshKind::everything(),
            );
            let own_uid = sys
                .process(own_pid)
                .and_then(|process| process.effective_user_id().or_else(|| process.user_id()))
                .cloned();
            let own_uid_ref = own_uid.as_ref();
            let process = sys.process(sys_pid)?;
            let raw_name = process.name().to_string_lossy();
            let group = MemoryInspector::normalize_process_name(&raw_name, process.exe());
            let owner = ProcessOwner::verified(
                process.effective_user_id().or_else(|| process.user_id()),
                own_uid_ref,
            )?;
            Some(MemoryLeaseMember {
                pid,
                owner,
                start_time: process.start_time(),
                exe: process.exe().map(PathBuf::from),
                group,
            })
        })
    }

    fn signal(&self, pid: u32, mode: MemoryTerminationMode) -> Result<(), String> {
        if pid <= 1 || pid == std::process::id() {
            return Err("Cannot terminate system or neati process.".to_string());
        }
        match mode {
            MemoryTerminationMode::Graceful => {
                #[cfg(unix)]
                {
                    let delivered = self.with_system(|sys| {
                        let sys_pid = sysinfo::Pid::from_u32(pid);
                        sys.refresh_processes_specifics(
                            ProcessesToUpdate::Some(&[sys_pid]),
                            true,
                            sysinfo::ProcessRefreshKind::everything(),
                        );
                        sys.process(sys_pid)
                            .and_then(|process| process.kill_with(Signal::Term))
                            .unwrap_or(false)
                    });
                    if delivered {
                        Ok(())
                    } else {
                        Err(
                            "The operating system did not allow neati to terminate the process"
                                .to_string(),
                        )
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = pid;
                    Err("Graceful termination is unavailable on Windows. Use force termination after an unsuccessful graceful attempt on a supported platform.".to_string())
                }
            }
            MemoryTerminationMode::Force => {
                let delivered = self.with_system(|sys| {
                    let sys_pid = sysinfo::Pid::from_u32(pid);
                    sys.refresh_processes_specifics(
                        ProcessesToUpdate::Some(&[sys_pid]),
                        true,
                        sysinfo::ProcessRefreshKind::everything(),
                    );
                    sys.process(sys_pid)
                        .and_then(|process| process.kill_with(Signal::Kill))
                        .unwrap_or(false)
                });
                if delivered {
                    Ok(())
                } else {
                    Err(
                        "The operating system did not allow neati to terminate the process"
                            .to_string(),
                    )
                }
            }
        }
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

impl MemoryInspector {
    /// Consumes a backend-owned lease and terminates its members after a fresh
    /// snapshot revalidates PID, owner, start time, executable, eligibility,
    /// and protected status. Sends no signal when any member drifts.
    pub fn execute_termination(
        lease_id: &str,
        mode: MemoryTerminationMode,
        store: &Mutex<MemoryTerminationStore>,
        system: &dyn MemoryTerminationSystem,
    ) -> Result<MemoryTerminationResult, String> {
        // Windows never labels TerminateProcess as graceful.
        #[cfg(target_os = "windows")]
        if mode == MemoryTerminationMode::Graceful {
            return Err(
                "Graceful termination is unavailable on Windows for this process type.".to_string(),
            );
        }
        #[cfg(not(unix))]
        #[cfg(not(target_os = "windows"))]
        if mode == MemoryTerminationMode::Graceful {
            return Err("Graceful termination is only supported on Unix systems.".to_string());
        }

        let now = Instant::now();
        let lease = {
            let mut guard = store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard
                .take_lease(lease_id, now)
                .ok_or_else(|| "Termination snapshot expired; refresh and try again.".to_string())?
        };

        if !lease.can_terminate {
            return Err("This process group is protected and cannot be terminated.".to_string());
        }
        if mode == MemoryTerminationMode::Force && !lease.force_authorized {
            return Err("Force termination requires a fresh failed graceful attempt.".to_string());
        }
        if lease.members.is_empty() {
            return Ok(MemoryTerminationResult {
                terminated_count: 0,
                outcome: MemoryTerminationOutcome::Released,
                fresh_lease_id: None,
            });
        }

        // Fresh revalidation of every member before signaling.
        let current_owner = system.current_owner();
        let own_pid = system.own_pid();
        for member in &lease.members {
            if member.pid <= 1 || member.pid == own_pid {
                return Err("Cannot terminate system or neati process.".to_string());
            }
            let Some(current) = system.lookup(member.pid) else {
                // Process already exited; treat as released only when every
                // member is gone (checked after the loop).
                continue;
            };
            if current.owner != member.owner || current.owner != current_owner {
                return Ok(MemoryTerminationResult {
                    terminated_count: 0,
                    outcome: MemoryTerminationOutcome::OwnershipChanged,
                    fresh_lease_id: None,
                });
            }
            if current.start_time != member.start_time {
                return Ok(MemoryTerminationResult {
                    terminated_count: 0,
                    outcome: MemoryTerminationOutcome::OwnershipChanged,
                    fresh_lease_id: None,
                });
            }
            if current.exe != member.exe {
                return Ok(MemoryTerminationResult {
                    terminated_count: 0,
                    outcome: MemoryTerminationOutcome::OwnershipChanged,
                    fresh_lease_id: None,
                });
            }
            if current.group != member.group || current.group != lease.group {
                return Ok(MemoryTerminationResult {
                    terminated_count: 0,
                    outcome: MemoryTerminationOutcome::OwnershipChanged,
                    fresh_lease_id: None,
                });
            }
            if !Self::can_terminate_process(&current.group, current.exe.as_deref()) {
                return Err("This process group is protected and cannot be terminated.".to_string());
            }
            if crate::process_protection::is_protected_process(
                &current.group,
                None,
                current.exe.as_deref(),
            ) {
                return Err("This process group is protected and cannot be terminated.".to_string());
            }
        }

        // Filter to members that still exist; missing members already exited.
        let mut live = Vec::new();
        for member in &lease.members {
            let Some(current) = system.lookup(member.pid) else {
                continue;
            };
            if current.owner != member.owner
                || current.owner != current_owner
                || current.start_time != member.start_time
                || current.exe != member.exe
                || current.group != member.group
                || current.group != lease.group
            {
                return Ok(MemoryTerminationResult {
                    terminated_count: 0,
                    outcome: MemoryTerminationOutcome::OwnershipChanged,
                    fresh_lease_id: None,
                });
            }
            live.push(member);
        }
        if live.is_empty() {
            return Ok(MemoryTerminationResult {
                terminated_count: 0,
                outcome: MemoryTerminationOutcome::Released,
                fresh_lease_id: None,
            });
        }

        let mut signaled = 0usize;
        let mut asked = HashSet::new();
        for member in &live {
            // Revalidate each member again immediately before its signal. Group
            // validation cannot be atomic, so never rely on the earlier pass
            // after another member has taken time to terminate.
            let Some(current) = system.lookup(member.pid) else {
                continue;
            };
            if current.owner != member.owner
                || current.owner != current_owner
                || current.start_time != member.start_time
                || current.exe != member.exe
                || current.group != member.group
                || current.group != lease.group
            {
                return Ok(MemoryTerminationResult {
                    terminated_count: signaled,
                    outcome: MemoryTerminationOutcome::OwnershipChanged,
                    fresh_lease_id: None,
                });
            }
            match system.signal(member.pid, mode) {
                Ok(()) => {
                    signaled += 1;
                    asked.insert(member.pid);
                }
                Err(error) => {
                    if mode == MemoryTerminationMode::Graceful {
                        break;
                    }
                    return Err(error);
                }
            }
        }
        if signaled == 0 && mode == MemoryTerminationMode::Force {
            return Err(
                "The operating system did not allow neati to terminate the process group"
                    .to_string(),
            );
        }

        // Poll briefly so a graceful attempt that made no progress can mint a
        // fresh force-authorized lease with the same verified identities.
        let poll_interval = Duration::from_millis(100);
        for _ in 0..15 {
            system.sleep(poll_interval);
            let remaining: Vec<&MemoryLeaseMember> = lease
                .members
                .iter()
                .filter(|member| {
                    system.lookup(member.pid).is_some_and(|current| {
                        current.owner == member.owner
                            && current.start_time == member.start_time
                            && current.exe == member.exe
                            && current.group == member.group
                    })
                })
                .collect();
            if remaining.is_empty() {
                // Either every member exited or at least one identity drifted.
                // Distinguish genuine exits from PID reuse by checking whether
                // any PID still resolves to a different identity.
                let reused = lease
                    .members
                    .iter()
                    .any(|member| system.lookup(member.pid).is_some());
                if reused {
                    return Ok(MemoryTerminationResult {
                        terminated_count: signaled,
                        outcome: MemoryTerminationOutcome::OwnershipChanged,
                        fresh_lease_id: None,
                    });
                }
                return Ok(MemoryTerminationResult {
                    terminated_count: signaled,
                    outcome: MemoryTerminationOutcome::Released,
                    fresh_lease_id: None,
                });
            }
        }

        // Same verified members are still listening after graceful signaling.
        let mut still_verified = Vec::new();
        let mut identity_drifted = false;
        for member in &lease.members {
            let Some(current) = system.lookup(member.pid) else {
                continue;
            };
            if current.owner == member.owner
                && current.start_time == member.start_time
                && current.exe == member.exe
                && current.group == member.group
            {
                still_verified.push(member.clone());
            } else {
                identity_drifted = true;
            }
        }
        if identity_drifted {
            return Ok(MemoryTerminationResult {
                terminated_count: signaled,
                outcome: MemoryTerminationOutcome::OwnershipChanged,
                fresh_lease_id: None,
            });
        }
        if still_verified.is_empty() {
            return Ok(MemoryTerminationResult {
                terminated_count: signaled,
                outcome: MemoryTerminationOutcome::Released,
                fresh_lease_id: None,
            });
        }
        // Force quit is offered only for what was asked to quit first.
        still_verified.retain(|member| asked.contains(&member.pid));
        if mode == MemoryTerminationMode::Graceful && !still_verified.is_empty() {
            let mut guard = store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let fresh_now = Instant::now();
            let fresh_id = guard.create_lease(CreateMemoryLeaseParams {
                group: lease.group.clone(),
                members: still_verified,
                can_terminate: true,
                force_authorized: true,
                now: fresh_now,
            });
            return Ok(MemoryTerminationResult {
                terminated_count: signaled,
                outcome: MemoryTerminationOutcome::StillListening,
                fresh_lease_id: Some(fresh_id),
            });
        }

        // A force signal was delivered but at least one verified member is
        // still running. Do not mint another force-authorized lease.
        Ok(MemoryTerminationResult {
            terminated_count: signaled,
            outcome: MemoryTerminationOutcome::StillListening,
            fresh_lease_id: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(pid: u32) -> MemoryLeaseMember {
        MemoryLeaseMember {
            pid,
            owner: ProcessOwner::Unix(501),
            start_time: 1000,
            exe: Some(PathBuf::from(
                "/Applications/Cursor.app/Contents/MacOS/Cursor",
            )),
            group: "Cursor".to_string(),
        }
    }

    #[test]
    fn lease_expires_at_ttl_boundary() {
        let mut store = MemoryTerminationStore::new(8);
        let t0 = Instant::now();
        let id = store.create_lease(CreateMemoryLeaseParams {
            group: "Cursor".to_string(),
            members: vec![member(100)],
            can_terminate: true,
            force_authorized: false,
            now: t0,
        });
        assert!(store
            .peek_lease(&id, t0 + Duration::from_millis(29_999))
            .is_some());
        assert!(store
            .peek_lease(&id, t0 + Duration::from_secs(30))
            .is_none());
        assert!(store
            .take_lease(&id, t0 + Duration::from_secs(31))
            .is_none());
    }

    #[test]
    fn lease_consumption_is_one_shot() {
        let mut store = MemoryTerminationStore::new(8);
        let now = Instant::now();
        let id = store.create_lease(CreateMemoryLeaseParams {
            group: "Cursor".to_string(),
            members: vec![member(100)],
            can_terminate: true,
            force_authorized: false,
            now,
        });
        assert!(store.take_lease(&id, now).is_some());
        assert!(store.take_lease(&id, now).is_none());
        assert!(store.peek_lease(&id, now).is_none());
    }

    #[test]
    fn store_enforces_hard_entry_cap() {
        let mut store = MemoryTerminationStore::new(2);
        let now = Instant::now();
        let first = store.create_lease(CreateMemoryLeaseParams {
            group: "A".to_string(),
            members: vec![member(1)],
            can_terminate: true,
            force_authorized: false,
            now,
        });
        let _second = store.create_lease(CreateMemoryLeaseParams {
            group: "B".to_string(),
            members: vec![member(2)],
            can_terminate: true,
            force_authorized: false,
            now,
        });
        let _third = store.create_lease(CreateMemoryLeaseParams {
            group: "C".to_string(),
            members: vec![member(3)],
            can_terminate: true,
            force_authorized: false,
            now,
        });
        assert_eq!(store.len(), 2);
        assert!(store.peek_lease(&first, now).is_none());
    }
}

#[cfg(test)]
mod execution_tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;

    struct FakeMemorySystem {
        owner: ProcessOwner,
        own_pid: u32,
        members: Mutex<HashMap<u32, MemoryLeaseMember>>,
        signaled: Mutex<Vec<(u32, MemoryTerminationMode)>>,
        auto_exit_on_signal: std::sync::atomic::AtomicBool,
        surviving_pids: Mutex<HashSet<u32>>,
        refuse_signals: std::sync::atomic::AtomicBool,
    }

    impl FakeMemorySystem {
        fn new() -> Self {
            Self {
                owner: ProcessOwner::Unix(501),
                own_pid: 1_000,
                members: Mutex::new(HashMap::new()),
                signaled: Mutex::new(Vec::new()),
                auto_exit_on_signal: std::sync::atomic::AtomicBool::new(true),
                surviving_pids: Mutex::new(HashSet::new()),
                refuse_signals: std::sync::atomic::AtomicBool::new(false),
            }
        }

        fn add_member(&self, pid: u32, group: &str, start_time: u64, exe: &str) {
            self.members.lock().unwrap().insert(
                pid,
                MemoryLeaseMember {
                    pid,
                    owner: self.owner.clone(),
                    start_time,
                    exe: Some(PathBuf::from(exe)),
                    group: group.to_string(),
                },
            );
        }
    }

    impl MemoryTerminationSystem for FakeMemorySystem {
        fn current_owner(&self) -> ProcessOwner {
            self.owner.clone()
        }

        fn own_pid(&self) -> u32 {
            self.own_pid
        }

        fn group_members(&self, group: &str) -> Vec<MemoryLeaseMember> {
            let mut members: Vec<MemoryLeaseMember> = self
                .members
                .lock()
                .unwrap()
                .values()
                .filter(|member| member.group == group)
                .cloned()
                .collect();
            members.sort_by_key(|member| member.pid);
            members
        }

        fn lookup(&self, pid: u32) -> Option<MemoryLeaseMember> {
            self.members.lock().unwrap().get(&pid).cloned()
        }

        fn signal(&self, pid: u32, mode: MemoryTerminationMode) -> Result<(), String> {
            if pid <= 1 || pid == self.own_pid {
                return Err("Cannot terminate system or neati process.".to_string());
            }
            if self.refuse_signals.load(Ordering::SeqCst) {
                return Err("not permitted".to_string());
            }
            self.signaled.lock().unwrap().push((pid, mode));
            if self
                .auto_exit_on_signal
                .load(std::sync::atomic::Ordering::SeqCst)
                && !self.surviving_pids.lock().unwrap().contains(&pid)
            {
                self.members.lock().unwrap().remove(&pid);
            }
            Ok(())
        }

        fn sleep(&self, _duration: std::time::Duration) {}
    }

    fn lease_for(
        store: &Mutex<MemoryTerminationStore>,
        system: &FakeMemorySystem,
        group: &str,
    ) -> String {
        lease_for_with_force_authorization(store, system, group, cfg!(target_os = "windows"))
    }

    fn lease_for_with_force_authorization(
        store: &Mutex<MemoryTerminationStore>,
        system: &FakeMemorySystem,
        group: &str,
        force_authorized: bool,
    ) -> String {
        let members = system.group_members(group);
        assert!(!members.is_empty());
        store.lock().unwrap().create_lease(CreateMemoryLeaseParams {
            group: group.to_string(),
            members,
            can_terminate: true,
            force_authorized,
            now: Instant::now(),
        })
    }

    #[cfg(target_os = "windows")]
    fn initial_termination_mode() -> MemoryTerminationMode {
        MemoryTerminationMode::Force
    }

    #[cfg(not(target_os = "windows"))]
    fn initial_termination_mode() -> MemoryTerminationMode {
        MemoryTerminationMode::Graceful
    }

    #[test]
    fn stale_lease_is_rejected_without_signaling() {
        let system = FakeMemorySystem::new();
        system.add_member(
            200,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let result = MemoryInspector::execute_termination(
            "missing-lease",
            initial_termination_mode(),
            &store,
            &system,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("expired"));
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[test]
    fn lease_consumption_is_one_shot() {
        let system = FakeMemorySystem::new();
        system.add_member(
            201,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");
        let first = MemoryInspector::execute_termination(
            &lease,
            initial_termination_mode(),
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(first.outcome, MemoryTerminationOutcome::Released);
        let second = MemoryInspector::execute_termination(
            &lease,
            initial_termination_mode(),
            &store,
            &system,
        );
        assert!(second.is_err());
    }

    #[test]
    fn pid_reuse_with_changed_start_time_sends_no_signal() {
        let system = FakeMemorySystem::new();
        system.add_member(
            202,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");
        // Simulate PID reuse with a new start time.
        system.members.lock().unwrap().insert(
            202,
            MemoryLeaseMember {
                pid: 202,
                owner: ProcessOwner::Unix(501),
                start_time: 2000,
                exe: Some(PathBuf::from(
                    "/Applications/Cursor.app/Contents/MacOS/Cursor",
                )),
                group: "Cursor".to_string(),
            },
        );
        let result = MemoryInspector::execute_termination(
            &lease,
            initial_termination_mode(),
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(result.outcome, MemoryTerminationOutcome::OwnershipChanged);
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[test]
    fn owner_change_sends_no_signal() {
        let system = FakeMemorySystem::new();
        system.add_member(
            203,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");
        system.members.lock().unwrap().insert(
            203,
            MemoryLeaseMember {
                pid: 203,
                owner: ProcessOwner::Unix(502),
                start_time: 1000,
                exe: Some(PathBuf::from(
                    "/Applications/Cursor.app/Contents/MacOS/Cursor",
                )),
                group: "Cursor".to_string(),
            },
        );
        let result = MemoryInspector::execute_termination(
            &lease,
            initial_termination_mode(),
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(result.outcome, MemoryTerminationOutcome::OwnershipChanged);
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[test]
    fn executable_change_sends_no_signal() {
        let system = FakeMemorySystem::new();
        system.add_member(
            204,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");
        system.members.lock().unwrap().insert(
            204,
            MemoryLeaseMember {
                pid: 204,
                owner: ProcessOwner::Unix(501),
                start_time: 1000,
                exe: Some(PathBuf::from("/tmp/evil")),
                group: "Cursor".to_string(),
            },
        );
        let result = MemoryInspector::execute_termination(
            &lease,
            initial_termination_mode(),
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(result.outcome, MemoryTerminationOutcome::OwnershipChanged);
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[test]
    fn self_and_system_targets_are_rejected() {
        let system = FakeMemorySystem::new();
        let store = Mutex::new(MemoryTerminationStore::default());
        for pid in [0, 1, 1_000] {
            let lease = store.lock().unwrap().create_lease(CreateMemoryLeaseParams {
                group: "Cursor".to_string(),
                members: vec![MemoryLeaseMember {
                    pid,
                    owner: ProcessOwner::Unix(501),
                    start_time: 1000,
                    exe: Some(PathBuf::from(
                        "/Applications/Cursor.app/Contents/MacOS/Cursor",
                    )),
                    group: "Cursor".to_string(),
                }],
                can_terminate: true,
                force_authorized: cfg!(target_os = "windows"),
                now: Instant::now(),
            });
            let result = MemoryInspector::execute_termination(
                &lease,
                initial_termination_mode(),
                &store,
                &system,
            );
            assert!(result.is_err(), "pid {pid} must be rejected");
        }
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn graceful_failure_mints_force_authorized_lease() {
        let system = FakeMemorySystem::new();
        system
            .auto_exit_on_signal
            .store(false, std::sync::atomic::Ordering::SeqCst);
        system.add_member(
            205,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for_with_force_authorization(&store, &system, "Cursor", false);
        let graceful = MemoryInspector::execute_termination(
            &lease,
            MemoryTerminationMode::Graceful,
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(graceful.outcome, MemoryTerminationOutcome::StillListening);
        let fresh = graceful.fresh_lease_id.expect("fresh lease");
        assert_ne!(fresh, lease);
        // Force without the fresh lease must fail.
        system.add_member(
            206,
            "Cursor",
            1001,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let stale_force_lease = store.lock().unwrap().create_lease(CreateMemoryLeaseParams {
            group: "Cursor".to_string(),
            members: system.group_members("Cursor"),
            can_terminate: true,
            force_authorized: false,
            now: Instant::now(),
        });
        // Remove the extra member so the stale lease points at a consistent
        // snapshot but still lacks force authorization.
        system.members.lock().unwrap().remove(&206);
        let force_without_auth = MemoryInspector::execute_termination(
            &stale_force_lease,
            MemoryTerminationMode::Force,
            &store,
            &system,
        );
        assert!(force_without_auth.is_err());
        assert!(force_without_auth
            .unwrap_err()
            .contains("fresh failed graceful"));
        // The fresh force-authorized lease succeeds.
        system
            .auto_exit_on_signal
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let forced = MemoryInspector::execute_termination(
            &fresh,
            MemoryTerminationMode::Force,
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(forced.outcome, MemoryTerminationOutcome::Released);
        let signaled = system.signaled.lock().unwrap();
        assert!(signaled
            .iter()
            .any(|(pid, mode)| *pid == 205 && *mode == MemoryTerminationMode::Graceful));
        assert!(signaled
            .iter()
            .any(|(pid, mode)| *pid == 205 && *mode == MemoryTerminationMode::Force));
    }

    #[cfg(unix)]
    #[test]
    fn partial_graceful_exit_authorizes_only_verified_survivors() {
        let system = FakeMemorySystem::new();
        system.add_member(
            209,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        system.add_member(
            210,
            "Cursor",
            1001,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        system.surviving_pids.lock().unwrap().insert(210);
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");

        let graceful = MemoryInspector::execute_termination(
            &lease,
            MemoryTerminationMode::Graceful,
            &store,
            &system,
        )
        .unwrap();

        assert_eq!(graceful.outcome, MemoryTerminationOutcome::StillListening);
        let fresh = graceful.fresh_lease_id.expect("force lease for survivor");
        let guard = store.lock().unwrap();
        let fresh_lease = guard.peek_lease(&fresh, Instant::now()).unwrap();
        assert!(fresh_lease.force_authorized);
        assert_eq!(fresh_lease.members.len(), 1);
        assert_eq!(fresh_lease.members[0].pid, 210);
    }

    /// No process here ever received the request to quit.
    #[cfg(unix)]
    #[test]
    fn force_is_not_offered_for_a_process_that_was_never_asked() {
        let system = FakeMemorySystem::new();
        for pid in [210, 211] {
            system.add_member(
                pid,
                "Cursor",
                1000,
                "/Applications/Cursor.app/Contents/MacOS/Cursor",
            );
        }
        system.refuse_signals.store(true, Ordering::SeqCst);
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");
        let result = MemoryInspector::execute_termination(
            &lease,
            MemoryTerminationMode::Graceful,
            &store,
            &system,
        )
        .unwrap();
        assert_eq!(result.outcome, MemoryTerminationOutcome::StillListening);
        assert!(result.fresh_lease_id.is_none());
    }

    #[test]
    fn force_requires_prior_graceful_attempt() {
        let system = FakeMemorySystem::new();
        system.add_member(
            207,
            "Cursor",
            1000,
            "/Applications/Cursor.app/Contents/MacOS/Cursor",
        );
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for_with_force_authorization(&store, &system, "Cursor", false);
        let result = MemoryInspector::execute_termination(
            &lease,
            MemoryTerminationMode::Force,
            &store,
            &system,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("fresh failed graceful"));
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_graceful_is_unavailable() {
        let system = FakeMemorySystem::new();
        system.add_member(208, "Cursor", 1000, "C:\\Program Files\\Cursor\\Cursor.exe");
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = lease_for(&store, &system, "Cursor");
        let result = MemoryInspector::execute_termination(
            &lease,
            MemoryTerminationMode::Graceful,
            &store,
            &system,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("unavailable on Windows"));
        assert!(system.signaled.lock().unwrap().is_empty());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_explicit_force_uses_a_force_authorized_verified_lease() {
        let system = FakeMemorySystem::new();
        system.add_member(211, "Cursor", 1000, "C:\\Program Files\\Cursor\\Cursor.exe");
        let store = Mutex::new(MemoryTerminationStore::default());
        let lease = store.lock().unwrap().create_lease(CreateMemoryLeaseParams {
            group: "Cursor".to_string(),
            members: system.group_members("Cursor"),
            can_terminate: true,
            force_authorized: true,
            now: Instant::now(),
        });

        let result = MemoryInspector::execute_termination(
            &lease,
            MemoryTerminationMode::Force,
            &store,
            &system,
        )
        .unwrap();

        assert_eq!(result.outcome, MemoryTerminationOutcome::Released);
        assert_eq!(
            system.signaled.lock().unwrap().as_slice(),
            &[(211, MemoryTerminationMode::Force)]
        );
    }

    #[test]
    fn real_system_reports_platform_owner() {
        let system = RealMemorySystem::default();
        let owner = system.current_owner();
        #[cfg(unix)]
        assert!(matches!(owner, ProcessOwner::Unix(_)));
        #[cfg(not(unix))]
        // An empty SID is the fail-closed sentinel: every ownership comparison
        // would fail, so the memory termination surface would silently lose
        // every affordance on Windows.
        assert!(
            matches!(&owner, ProcessOwner::Windows(sid) if !sid.is_empty()),
            "expected a real Windows SID, got {owner:?}"
        );
    }
}
