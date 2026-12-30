//! Reports on long work from beside it.

use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// Calls `report` every so often until `work` is done.
pub fn while_running<T>(every: Duration, report: impl Fn() + Send, work: impl FnOnce() -> T) -> T {
    let (done, finished) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            while finished.recv_timeout(every) == Err(RecvTimeoutError::Timeout) {
                report();
            }
        });
        // Dropped also when `work` panics, which ends the thread above.
        let _done = done;
        work()
    })
}
