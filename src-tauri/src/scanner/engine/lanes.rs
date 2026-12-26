//! Running a scan's own steps side by side (#575).
//!
//! Most of a scan's time is spent waiting: for `brew cleanup --dry-run`, for
//! `lsof`, for macOS to refuse a protected folder. One rule waiting used to hold
//! every rule behind it. A scan now runs at most [`SCAN_LANES`] steps at once.
//!
//! A lane only waits and coordinates. Every parallel tree walk still runs on
//! the one shared scan pool, so lanes add no walking capacity. They are the
//! scan's own short-lived threads and never pool workers, because a step hands
//! work to that pool and waits for it.
//!
//! Outcomes are returned in step order. What a scan reports therefore does not
//! depend on which step finished first.

use super::super::observation::RootProgressSink;
use crate::models::{CancellationProbe, ScanEvent, Signature};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The most steps one scan runs at once: enough for the slow waits to overlap,
/// and no more than the shared pool has workers.
pub(super) const SCAN_LANES: usize = 4;

/// Runs `steps` on at most `lanes` threads and returns their outcomes in step
/// order. `start_order` names the steps in the order they should begin.
///
/// A step the stopped scan never started has no outcome. A single step, or a
/// single lane, runs on the calling thread.
pub(super) fn run_steps<S: Sync, R: Send>(
    steps: &[S],
    start_order: &[usize],
    lanes: usize,
    cancellation: &dyn CancellationProbe,
    run: &(dyn Fn(usize, &S) -> R + Sync),
) -> Vec<Option<R>> {
    let outcomes: Vec<Mutex<Option<R>>> = steps.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let lane = || {
        while let Some(&index) = start_order.get(next.fetch_add(1, Ordering::SeqCst)) {
            if cancellation.is_cancelled() {
                break;
            }
            let outcome = run(index, &steps[index]);
            *outcomes[index]
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(outcome);
        }
    };
    let lanes = lanes.min(start_order.len());
    if lanes <= 1 {
        lane();
    } else {
        // A panic in a lane reaches the caller when the scope ends, exactly as
        // it did when the step ran on the scan's own thread.
        std::thread::scope(|scope| {
            for _ in 0..lanes {
                scope.spawn(lane);
            }
        });
    }
    outcomes
        .into_iter()
        .map(|outcome| {
            outcome
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        })
        .collect()
}

/// The scan's single event channel.
///
/// Every lane writes through one lock, so events never interleave, and an
/// event has been delivered before the step that sent it goes on.
pub(super) struct ScanEvents<'a> {
    channel: Mutex<Channel<'a>>,
}

struct Channel<'a> {
    emit: &'a mut (dyn FnMut(ScanEvent) + Send),
    /// The latest location of each running step, in the order they began.
    reading: Vec<(usize, ScanEvent)>,
    announced: Option<usize>,
}

impl<'a> ScanEvents<'a> {
    pub(super) fn new(emit: &'a mut (dyn FnMut(ScanEvent) + Send)) -> Self {
        Self {
            channel: Mutex::new(Channel {
                emit,
                reading: Vec::new(),
                announced: None,
            }),
        }
    }

    pub(super) fn send(&self, event: ScanEvent) {
        (self.lock().emit)(event);
    }

    /// The step `index` ended. When its location was the last one named and
    /// another step is still reading, that one is named again, so the interface
    /// never sits on a location nothing is reading.
    pub(super) fn step_finished(&self, index: usize) {
        let mut channel = self.lock();
        channel.reading.retain(|(step, _)| *step != index);
        if channel.announced != Some(index) {
            return;
        }
        let Some((step, event)) = channel.reading.first().cloned() else {
            channel.announced = None;
            return;
        };
        channel.announced = Some(step);
        (channel.emit)(event);
    }

    fn reading(&self, index: usize, event: ScanEvent) {
        let mut channel = self.lock();
        match channel.reading.iter_mut().find(|(step, _)| *step == index) {
            Some((_, latest)) => *latest = event.clone(),
            None => channel.reading.push((index, event.clone())),
        }
        channel.announced = Some(index);
        (channel.emit)(event);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Channel<'a>> {
        self.channel
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The progress of one step, named by its index.
pub(super) struct StepProgress<'a, 'e> {
    pub(super) index: usize,
    pub(super) events: &'a ScanEvents<'e>,
}

impl RootProgressSink for StepProgress<'_, '_> {
    fn root_started(&self, signature: &Signature, root: &Path) {
        self.events.reading(
            self.index,
            ScanEvent::RootStarted {
                category: signature.category,
                signature_id: signature.id.clone(),
                name: signature.name.clone(),
                root: root.to_string_lossy().into_owned(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Category, NeverCancelled};
    use std::sync::atomic::AtomicBool;
    use std::sync::Barrier;

    /// Two steps that each wait for the other finish only when both run.
    #[test]
    fn steps_overlap_and_their_outcomes_keep_step_order() {
        let meeting = Barrier::new(2);
        let outcomes = run_steps(
            &["first", "second", "third"],
            &[1, 0, 2],
            2,
            &NeverCancelled,
            &|index, step| {
                if index < 2 {
                    meeting.wait();
                }
                step.to_string()
            },
        );
        assert_eq!(
            outcomes,
            [Some("first"), Some("second"), Some("third")].map(|step| step.map(String::from))
        );
    }

    #[test]
    fn never_more_than_the_stated_lanes_run_at_once() {
        let running = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let steps = [(); 24];
        let order: Vec<usize> = (0..steps.len()).collect();
        run_steps(&steps, &order, 3, &NeverCancelled, &|_, _| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::yield_now();
            running.fetch_sub(1, Ordering::SeqCst);
        });
        assert!((1..=3).contains(&peak.load(Ordering::SeqCst)));
    }

    #[test]
    fn a_stopped_scan_starts_no_further_step() {
        struct Stop(AtomicBool);
        impl CancellationProbe for Stop {
            fn is_cancelled(&self) -> bool {
                self.0.load(Ordering::SeqCst)
            }
        }
        let stop = Stop(AtomicBool::new(false));
        let outcomes = run_steps(&[0, 1, 2], &[0, 1, 2], 1, &stop, &|index, _| {
            stop.0.store(true, Ordering::SeqCst);
            index
        });
        assert_eq!(outcomes, [Some(0), None, None]);
    }

    #[test]
    fn the_interface_is_told_what_is_still_being_read() {
        let root = |name: &str| ScanEvent::RootStarted {
            category: Category::System,
            signature_id: name.into(),
            name: name.into(),
            root: format!("/{name}"),
        };
        let mut heard = Vec::new();
        let mut listen = |event: ScanEvent| {
            if let ScanEvent::RootStarted { name, .. } = event {
                heard.push(name);
            }
        };
        let events = ScanEvents::new(&mut listen);
        events.reading(0, root("slow"));
        events.reading(1, root("quick"));
        events.step_finished(1);
        events.step_finished(0);
        drop(events);
        assert_eq!(heard, ["slow", "quick", "slow"]);
    }
}
