use super::decide::{check, DiskAlertState};
use super::*;
use crate::models::DiskAlertSettings;
use std::sync::atomic::{AtomicU64, Ordering};

const LIMIT: u64 = 20 * BYTES_PER_GB;

fn said() -> DiskAlertState {
    DiskAlertState {
        said_below: Some(LIMIT),
    }
}

#[test]
fn a_shortage_is_said_once_until_room_comes_back() {
    let (alert, state) = check(8 * BYTES_PER_GB, LIMIT, None, DiskAlertState::default());
    assert_eq!(alert.expect("an alert").title, "8 GB free on this Mac");
    assert_eq!(state, said());

    for free in [7, 19, 20, 24] {
        let (again, kept) = check(free * BYTES_PER_GB, LIMIT, None, state);
        assert_eq!(again, None, "{free} GB is the same shortage");
        assert_eq!(kept, state);
    }

    let (none, recovered) = check(25 * BYTES_PER_GB, LIMIT, None, state);
    assert_eq!(none, None);
    assert_eq!(recovered, DiskAlertState::default());
    assert!(check(LIMIT - 1, LIMIT, None, recovered).0.is_some());
}

#[test]
fn enough_room_says_nothing() {
    for free in [LIMIT, LIMIT + 1, 500 * BYTES_PER_GB] {
        assert_eq!(
            check(free, LIMIT, Some(1), DiskAlertState::default()).0,
            None
        );
    }
}

#[test]
fn only_a_lowered_limit_asks_again_in_one_shortage() {
    let free = 8 * BYTES_PER_GB;
    assert!(check(free, 10 * BYTES_PER_GB, None, said()).0.is_some());
    assert!(check(free, 50 * BYTES_PER_GB, None, said()).0.is_none());
}

#[test]
fn what_is_ready_is_named_only_when_known() {
    let body = |ready| {
        check(1, LIMIT, ready, DiskAlertState::default())
            .0
            .expect("an alert")
            .body
    };
    assert_eq!(
        body(Some(12 * BYTES_PER_GB)),
        "12 GB was ready to clean at the last scan. Open neati to clean it."
    );
    assert_eq!(body(None), "Open neati to see what can go.");
    assert_eq!(body(Some(0)), body(None));
}

/// Free space a test sets; `u64::MAX` is a reading that failed.
struct Disk {
    free: AtomicU64,
    reads: AtomicU64,
}

impl DiskReading for Disk {
    fn free_bytes(&self) -> Option<u64> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Some(self.free.load(Ordering::SeqCst)).filter(|free| *free != u64::MAX)
    }

    fn ready_bytes(&self, _settings: &NeatiSettings) -> Option<u64> {
        None
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<String>>);

impl Notifier for Recorded {
    fn notify(&self, title: &str, _body: &str) {
        self.0.lock().unwrap().push(title.to_string());
    }
}

fn alerts(
    enabled: bool,
    free: u64,
    state_file: Option<PathBuf>,
) -> (DiskAlerts, Arc<Disk>, Arc<Recorded>) {
    let disk = Arc::new(Disk {
        free: AtomicU64::new(free),
        reads: AtomicU64::new(0),
    });
    let heard = Arc::new(Recorded::default());
    let settings = NeatiSettings {
        disk_alerts: DiskAlertSettings {
            enabled,
            below_gb: 20,
        },
        ..NeatiSettings::default()
    };
    let alerts = DiskAlerts::new(
        disk.clone(),
        Arc::new(SettingsAuthority::new(settings)),
        heard.clone(),
        state_file,
    );
    (alerts, disk, heard)
}

#[test]
fn nothing_is_read_while_alerts_are_off() {
    let (alerts, disk, heard) = alerts(false, 0, None);
    assert_eq!(alerts.tick(), None);
    assert_eq!(disk.reads.load(Ordering::SeqCst), 0);
    assert!(heard.0.lock().unwrap().is_empty());
}

#[test]
fn an_unknown_reading_is_not_a_full_disk() {
    let (alerts, disk, _) = alerts(true, u64::MAX, None);
    assert_eq!(alerts.tick(), None);
    disk.free.store(1, Ordering::SeqCst);
    assert!(alerts.tick().is_some());
}

#[test]
fn a_restart_does_not_repeat_a_shortage() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join(STATE_FILE_NAME);
    let (first, _, heard) = alerts(true, 5 * BYTES_PER_GB, Some(file.clone()));
    assert!(first.tick().is_some());
    assert!(first.tick().is_none());
    assert_eq!(
        heard.0.lock().unwrap().as_slice(),
        ["5 GB free on this Mac"]
    );

    let (restarted, disk, _) = alerts(true, 5 * BYTES_PER_GB, Some(file));
    assert!(restarted.tick().is_none());
    disk.free.store(100 * BYTES_PER_GB, Ordering::SeqCst);
    assert!(restarted.tick().is_none());
    disk.free.store(5 * BYTES_PER_GB, Ordering::SeqCst);
    assert!(restarted.tick().is_some(), "a new shortage");
}
