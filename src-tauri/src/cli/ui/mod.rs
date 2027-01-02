//! `neati ui`: the full-screen terminal interface (#582).
//!
//! A driving adapter like the other commands, for a person instead of a
//! script. It is given the ports and calls two of them: `CleanUseCase` for the
//! preview and the removal, `InsightQueries` for what it only shows.
//!
//! Layout: `state` (what a key does; pure) → `view` (drawing) → this module
//! (the loop and the threads that call the ports) → `terminal` (raw mode and
//! giving it back).
//!
//! Everything that can happen arrives on one channel, and the loop sleeps
//! until something does. With nothing running there is no timer and no poll.

mod crew;
mod state;
mod terminal;
#[cfg(test)]
mod tests;
mod text;
mod view;

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use neati_core::byte_format::format_bytes;
use ratatui::backend::Backend;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::Terminal;

use crate::services::insights::InsightQueries;
use crate::services::one_button_clean::ports::{CleanRequest, CleanUseCase};
use crate::services::one_button_clean::selection::Source;
use crate::services::one_button_clean::words;
use crate::services::ports::{Activity, ActivityPort, Silent};

use state::{App, Effect, Message, Now, Totals};
use view::Look;

/// Runs the interface until the person leaves. Returns the exit code.
pub fn run(
    clean: Arc<dyn CleanUseCase>,
    insights: Arc<dyn InsightQueries>,
    home: Option<&Path>,
) -> Result<i32, String> {
    if let Some(refusal) = terminal::refusal() {
        return Err(refusal);
    }
    let look = Look {
        home,
        color: !terminal::no_color(),
    };
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut screen = terminal::Screen::open()?;
    listen_for_signals(sender.clone());
    read_input(sender.clone())?;
    let jobs = Jobs {
        clean,
        insights,
        sender,
    };
    let finished = drive(&mut screen.terminal, &look, &jobs, &receiver);
    drop(screen);
    let (code, totals) = finished?;
    for line in farewell(&totals) {
        println!("{line}");
    }
    Ok(code)
}

/// Draws, waits for one message, applies it, starts what it asks for.
fn drive<B: Backend>(
    terminal: &mut Terminal<B>,
    look: &Look,
    jobs: &Jobs,
    messages: &Receiver<Message>,
) -> Result<(i32, Totals), String>
where
    B::Error: std::fmt::Display,
{
    let unreadable = |error: B::Error| format!("The terminal could not be drawn: {error}");
    let size = terminal.size().map_err(unreadable)?;
    let mut app = App::new((size.width, size.height), Now::read());
    for effect in app.start() {
        jobs.start(effect);
    }
    loop {
        terminal
            .draw(|frame| view::draw(frame, &mut app, look))
            .map_err(unreadable)?;
        let mut next = Some(wait(messages, app.clock())?);
        while let Some(message) = next {
            // A key is judged against what is on screen, so what it changed is
            // drawn before the next one.
            let was_key = matches!(message, Message::Key(_));
            for effect in app.update(message, Now::read()) {
                jobs.start(effect);
            }
            if let Some(code) = app.exit {
                return Ok((code, app.totals));
            }
            next = (!was_key).then(|| messages.try_recv().ok()).flatten();
        }
    }
}

/// The next message. A clock runs only while a scan or a removal does.
fn wait(messages: &Receiver<Message>, clock: Option<Duration>) -> Result<Message, String> {
    let closed = || "The terminal input closed.".to_string();
    let Some(clock) = clock else {
        return messages.recv().map_err(|_| closed());
    };
    match messages.recv_timeout(clock) {
        Ok(message) => Ok(message),
        Err(RecvTimeoutError::Timeout) => Ok(Message::Tick),
        Err(RecvTimeoutError::Disconnected) => Err(closed()),
    }
}

/// Runs each effect on its own thread and answers on the channel.
struct Jobs {
    clean: Arc<dyn CleanUseCase>,
    insights: Arc<dyn InsightQueries>,
    sender: Sender<Message>,
}

impl Jobs {
    fn start(&self, effect: Effect) {
        let clean = self.clean.clone();
        let insights = self.insights.clone();
        let sender = self.sender.clone();
        let activity: Arc<dyn ActivityPort> = Arc::new(Reports::new(sender.clone()));
        let waiting = effect.clone();
        std::thread::spawn(move || {
            let message = std::panic::catch_unwind(AssertUnwindSafe(|| {
                answer(&effect, clean.as_ref(), insights.as_ref(), activity)
            }))
            .unwrap_or_else(|_| {
                failure(
                    &waiting,
                    "It stopped unexpectedly. See neati's log.".to_string(),
                )
            });
            let _ = sender.send(message);
        });
    }
}

fn answer(
    effect: &Effect,
    clean: &dyn CleanUseCase,
    insights: &dyn InsightQueries,
    activity: Arc<dyn ActivityPort>,
) -> Message {
    use tauri::async_runtime::block_on;
    match effect {
        Effect::Preview => Message::Previewed(
            block_on(clean.preview(CleanRequest::default(), activity)).map(Box::new),
        ),
        Effect::Remove(frozen) => Message::Removed(block_on(clean.execute(frozen, activity))),
        Effect::ReadStatus => Message::Status(block_on(insights.status())),
        Effect::ReadListeners => Message::Listeners(block_on(insights.listeners())),
        Effect::ReadHistory => Message::History(block_on(insights.history())),
        Effect::ReadUsage { refresh } => {
            Message::Usage(block_on(insights.ai_usage(*refresh, Arc::new(Silent))))
        }
    }
}

/// `message` as the failed answer to `effect`, so no reading waits forever.
fn failure(effect: &Effect, message: String) -> Message {
    match effect {
        Effect::Preview => Message::Previewed(Err(message.into())),
        Effect::Remove(_) => Message::Removed(Err(message.into())),
        Effect::ReadStatus => Message::Status(Err(message)),
        Effect::ReadListeners => Message::Listeners(Err(message)),
        Effect::ReadHistory => Message::History(Err(message)),
        Effect::ReadUsage { .. } => Message::Usage(Err(message)),
    }
}

/// Activity on its way to the loop. A scan names thousands of places, so those
/// are thinned to what a person can read; every removed unit is reported,
/// because progress counts them.
struct Reports {
    sender: Sender<Message>,
    last: Mutex<Option<Instant>>,
}

impl Reports {
    const INTERVAL: Duration = Duration::from_millis(100);

    fn new(sender: Sender<Message>) -> Self {
        Self {
            sender,
            last: Mutex::new(None),
        }
    }
}

impl ActivityPort for Reports {
    fn report(&self, activity: Activity) {
        if !matches!(activity, Activity::Removing { .. }) {
            let mut last = self
                .last
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if last.is_some_and(|at| at.elapsed() < Self::INTERVAL) {
                return;
            }
            *last = Some(Instant::now());
        }
        let _ = self.sender.send(Message::Activity(activity));
    }

    fn entered(&self, group: Source) {
        let _ = self.sender.send(Message::Entered(group));
    }
}

/// Blocks on the terminal, not on a timer. The thread ends with the process.
fn read_input(sender: Sender<Message>) -> Result<(), String> {
    std::thread::Builder::new()
        .name("neati-ui-input".to_string())
        .spawn(move || loop {
            let message = match event::read() {
                Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => Message::Key(key),
                Ok(Event::Resize(columns, rows)) => Message::Resized(columns, rows),
                // Pastes land here: pasted text never acts as keys.
                Ok(_) => continue,
                // The terminal is gone.
                Err(_) => Message::Terminated(1),
            };
            let gone = matches!(message, Message::Terminated(_));
            if sender.send(message).is_err() || gone {
                return;
            }
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// `kill`, a closed window and an outside interrupt end the loop like a key
/// would, so the terminal is given back first.
#[cfg(unix)]
fn listen_for_signals(sender: Sender<Message>) {
    use tokio::signal::unix::{signal, SignalKind};
    tauri::async_runtime::spawn(async move {
        let (Ok(mut hangup), Ok(mut interrupt), Ok(mut terminate)) = (
            signal(SignalKind::hangup()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::terminate()),
        ) else {
            return;
        };
        let code = tokio::select! {
            _ = hangup.recv() => 129,
            _ = interrupt.recv() => 130,
            _ = terminate.recv() => 143,
        };
        let _ = sender.send(Message::Terminated(code));
    });
}

#[cfg(not(unix))]
fn listen_for_signals(_: Sender<Message>) {}

/// What stays in the terminal's history once the screen is gone.
fn farewell(totals: &Totals) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(taken) = words::taken(totals.removed, totals.partly) {
        lines.push(format!(
            "neati removed {taken} ({}).",
            format_bytes(totals.bytes)
        ));
    }
    if totals.left > 0 {
        lines.push(format!(
            "{} stayed, whole or in part. Run `neati clean` to see what is left.",
            totals.left
        ));
    }
    if let Some(reason) = &totals.stopped {
        lines.push(format!(
            "A removal stopped before it finished: {}",
            text::clean(&crate::privacy::secrets::redact(reason))
        ));
    }
    if totals.abandoned {
        lines.push(
            "Left during a removal: the item in progress may be partly removed. Run `neati clean` to see what is left."
                .to_string(),
        );
    }
    lines
}
