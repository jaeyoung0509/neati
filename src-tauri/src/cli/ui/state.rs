//! What the terminal interface knows, and what each key does to it.
//!
//! Pure: a [`Message`] goes in, the [`Effect`]s to start come out. Nothing here
//! draws, reads the machine or calls a port, so every rule about when a
//! removal may start is a plain function a test can drive. The one way to an
//! [`Effect::Remove`] is `y` in an open confirmation, and it carries the same
//! frozen preview the confirmation was drawn from.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use crate::models::{
    AiUsageSnapshot, CleanStatus, CleanupHistoryEntry, DevelopmentListener, ScanResult,
};
use crate::services::insights::MachineStatus;
use crate::services::one_button_clean::ports::{CleanOutcome, CleanPreview, OneButtonError};
use crate::services::one_button_clean::selection::{Candidate, Source};
use crate::services::one_button_clean::sessions::PREVIEW_TTL;
use crate::services::ports::Activity;

use super::crew;

/// The smallest window the interface can show a confirmation in.
pub const MIN_COLUMNS: u16 = 40;
pub const MIN_ROWS: u16 = 14;

/// The smallest window that also has the crew in it.
pub const CREW_COLUMNS: u16 = 60;
pub const CREW_ROWS: u16 = 22;

/// How long a confirmation is on screen before `y` counts, so a key typed
/// ahead cannot answer a question nobody has read.
pub const READING_TIME: Duration = Duration::from_millis(500);

/// The clocks a decision may need, read once by the caller.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub instant: Instant,
    pub unix: u64,
}

impl Now {
    pub fn read() -> Self {
        Self {
            instant: Instant::now(),
            unix: neati_platform::unix_timestamp(),
        }
    }
}

pub enum Message {
    Key(KeyEvent),
    Resized(u16, u16),
    /// The clock of a running scan or removal moved on.
    Tick,
    Activity(Activity),
    /// The scan or the removal reached this group.
    Entered(Source),
    Previewed(Result<Box<CleanPreview>, OneButtonError>),
    Removed(Result<CleanOutcome, OneButtonError>),
    Status(Result<MachineStatus, String>),
    Listeners(Result<Vec<DevelopmentListener>, String>),
    History(Result<Vec<CleanupHistoryEntry>, String>),
    Usage(Result<AiUsageSnapshot, String>),
    /// The process was asked to end; the value is its exit code.
    Terminated(i32),
}

/// Work for the caller to start. Each answers with one [`Message`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Preview,
    Remove(Arc<CleanPreview>),
    ReadStatus,
    ReadListeners,
    ReadHistory,
    ReadUsage { refresh: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Clean,
    Usage,
    System,
}

impl Pane {
    pub const ALL: [Pane; 3] = [Pane::Clean, Pane::Usage, Pane::System];

    fn step(self, by: usize) -> Pane {
        let at = Self::ALL.iter().position(|pane| *pane == self).unwrap_or(0);
        Self::ALL[(at + by) % Self::ALL.len()]
    }
}

/// One reading that is only made when someone looks at it.
#[derive(Debug, Clone)]
pub enum Reading<T> {
    NotAsked,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Reading<T> {
    fn answer(result: Result<T, String>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(message) => Self::Failed(message),
        }
    }
}

/// One line of the Clean list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Group(Source),
    /// An index into the preview's units.
    Unit(usize),
    /// A group with no unit; the view says why.
    Empty(Source),
}

pub const GROUPS: [Source; 3] = [Source::Cache, Source::Project, Source::Worktree];

/// A preview on screen, and which of its units stay in the run.
pub struct Listing {
    pub preview: CleanPreview,
    pub rows: Vec<Row>,
    pub list: ListState,
    arrived: Instant,
}

impl Listing {
    fn new(preview: CleanPreview, arrived: Instant, folded: &[Source]) -> Self {
        let mut listing = Self {
            preview,
            rows: Vec::new(),
            list: ListState::default().with_selected(Some(0)),
            arrived,
        };
        listing.lay_out(folded);
        listing
    }

    fn lay_out(&mut self, folded: &[Source]) {
        self.rows.clear();
        for source in GROUPS {
            self.rows.push(Row::Group(source));
            let units = largest_first(&self.preview.chosen, source);
            if units.is_empty() {
                self.rows.push(Row::Empty(source));
            } else if !folded.contains(&source) {
                self.rows.extend(units.into_iter().map(Row::Unit));
            }
        }
    }

    /// The group the current row belongs to.
    pub fn current_group(&self) -> Source {
        match self.current() {
            Some(Row::Group(source) | Row::Empty(source)) => source,
            Some(Row::Unit(index)) => self.preview.chosen[index].source,
            None => GROUPS[0],
        }
    }

    pub fn current(&self) -> Option<Row> {
        self.rows.get(self.list.selected()?).copied()
    }

    pub fn units(&self, source: Source) -> impl Iterator<Item = &Candidate> {
        self.preview
            .chosen
            .iter()
            .filter(move |unit| unit.source == source)
    }

    /// Whether the backend would refuse this list by age. The cache scan is
    /// the oldest part, so its own finish time counts, not only the moment
    /// the whole preview arrived.
    fn is_stale(&self, now: Now) -> bool {
        let cache_scan_expired = self.preview.caches.as_ref().is_some_and(|scan| {
            now.unix.saturating_sub(scan.finished_at) >= u64::from(ScanResult::VALID_FOR_SECONDS)
        });
        cache_scan_expired || now.instant.saturating_duration_since(self.arrived) >= PREVIEW_TTL
    }
}

/// How far a removal is. The use case reports the start of each unit, part by
/// part; every part counts from zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemovalProgress {
    pub name: Option<String>,
    /// Units whose turn has passed.
    pub passed: usize,
    part_total: usize,
    before_part: usize,
}

impl RemovalProgress {
    fn started(&mut self, name: String, index: usize, total: usize, all: usize) {
        if index == 0 && self.name.is_some() {
            self.before_part += self.part_total;
        }
        self.part_total = total;
        self.passed = (self.before_part + index).min(all.saturating_sub(1));
        self.name = Some(name);
    }
}

pub enum Stage {
    Scanning {
        since: Instant,
        doing: Option<Activity>,
        /// Whose part is being checked.
        group: Source,
    },
    Failed(String),
    Listing,
    /// Everything `frozen` holds, and nothing else, is what `y` removes.
    Confirming {
        frozen: Arc<CleanPreview>,
        first: usize,
        asked: Instant,
    },
    Removing {
        frozen: Arc<CleanPreview>,
        since: Instant,
        progress: RemovalProgress,
        /// Whose part is being removed.
        group: Source,
    },
    Finished {
        outcome: Result<CleanOutcome, String>,
    },
}

/// What this session removed, for the line printed after it closes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub removed: u64,
    pub partly: u64,
    pub bytes: u64,
    /// Units that are still there, whole or in part.
    pub left: u64,
    /// A run stopped with an error, so the counts may be incomplete.
    pub stopped: Option<String>,
    /// The person left while units were still being removed.
    pub abandoned: bool,
}

pub struct App {
    pub pane: Pane,
    pub stage: Stage,
    pub listing: Option<Listing>,
    /// References the person left out. Kept across a new scan, so checking
    /// again never puts back what someone chose to keep.
    pub left_out: HashSet<String>,
    /// Groups shown as their summary line only. They stay in the run.
    pub folded: Vec<Source>,
    pub status: Reading<MachineStatus>,
    pub listeners: Reading<Vec<DevelopmentListener>>,
    pub history: Reading<Vec<CleanupHistoryEntry>>,
    pub usage: Reading<AiUsageSnapshot>,
    pub help: bool,
    pub notice: Option<&'static str>,
    /// First visible line of the panes that are plain text.
    pub scroll: usize,
    /// Lines a page key moves by; the view sets both from what it drew.
    pub page: usize,
    pub last_scroll: usize,
    pub size: (u16, u16),
    /// Leave once the running removal ends.
    pub leaving: bool,
    pub exit: Option<i32>,
    pub totals: Totals,
    pub now: Now,
}

impl App {
    pub fn new(size: (u16, u16), now: Now) -> Self {
        Self {
            pane: Pane::Clean,
            stage: Stage::Scanning {
                since: now.instant,
                doing: None,
                group: GROUPS[0],
            },
            listing: None,
            left_out: HashSet::new(),
            folded: Vec::new(),
            status: Reading::NotAsked,
            listeners: Reading::NotAsked,
            history: Reading::NotAsked,
            usage: Reading::NotAsked,
            help: false,
            notice: None,
            scroll: 0,
            page: 1,
            last_scroll: 0,
            size,
            leaving: false,
            exit: None,
            totals: Totals::default(),
            now,
        }
    }

    pub fn start(&mut self) -> Vec<Effect> {
        self.status = Reading::Loading;
        vec![Effect::Preview, Effect::ReadStatus]
    }

    /// How often the screen changes by itself: with the crew's steps while
    /// they are on screen at work, with the seconds while something runs out
    /// of sight, and otherwise never.
    pub fn clock(&self) -> Option<Duration> {
        match self.stage {
            Stage::Scanning { .. } | Stage::Removing { .. } => {
                let watched = self.pane == Pane::Clean && !self.help && self.has_room_for_crew();
                Some(if watched {
                    crew::STEP
                } else {
                    Duration::from_secs(1)
                })
            }
            _ => None,
        }
    }

    /// Whether the crew fit without taking the space of what must be read.
    pub fn has_room_for_crew(&self) -> bool {
        self.size.0 >= CREW_COLUMNS && self.size.1 >= CREW_ROWS
    }

    pub fn fits(&self) -> bool {
        self.size.0 >= MIN_COLUMNS && self.size.1 >= MIN_ROWS
    }

    pub fn is_chosen(&self, unit: &Candidate) -> bool {
        !self.left_out.contains(&unit.reference)
    }

    /// Units and bytes still in the run.
    pub fn selected(&self) -> (usize, u64) {
        self.listing.as_ref().map_or((0, 0), |listing| {
            listing
                .preview
                .chosen
                .iter()
                .filter(|unit| self.is_chosen(unit))
                .fold((0, 0), |(count, bytes), unit| {
                    (count + 1, bytes + unit.bytes)
                })
        })
    }

    pub fn update(&mut self, message: Message, now: Now) -> Vec<Effect> {
        self.now = now;
        match message {
            Message::Key(key) => return self.key(key),
            Message::Resized(columns, rows) => self.size = (columns, rows),
            Message::Tick => {}
            Message::Activity(activity) => self.activity(activity),
            Message::Entered(source) => self.entered(source),
            Message::Previewed(result) => match result {
                Ok(preview) => {
                    // What was left out may lie inside a bigger unit by now.
                    // That one starts left out too, or it would take it along.
                    for inner in &preview.covered {
                        if self.left_out.contains(&inner.reference) {
                            self.left_out.insert(inner.within.clone());
                        }
                    }
                    self.listing = Some(Listing::new(*preview, now.instant, &self.folded));
                    self.stage = Stage::Listing;
                }
                Err(error) => self.stage = Stage::Failed(error.to_string()),
            },
            Message::Removed(result) => return self.removed(result),
            Message::Status(result) => self.status = Reading::answer(result),
            Message::Listeners(result) => self.listeners = Reading::answer(result),
            Message::History(result) => self.history = Reading::answer(result),
            Message::Usage(result) => self.usage = Reading::answer(result),
            Message::Terminated(code) => self.leave_now(code),
        }
        Vec::new()
    }

    fn activity(&mut self, activity: Activity) {
        match (&mut self.stage, activity) {
            (
                Stage::Removing {
                    frozen, progress, ..
                },
                Activity::Removing { name, index, total },
            ) => progress.started(name, index, total, frozen.chosen.len()),
            (Stage::Scanning { doing, .. }, activity) => *doing = Some(activity),
            _ => {}
        }
    }

    fn entered(&mut self, entered: Source) {
        if let Stage::Scanning { group, .. } | Stage::Removing { group, .. } = &mut self.stage {
            *group = entered;
        }
    }

    fn removed(&mut self, result: Result<CleanOutcome, OneButtonError>) -> Vec<Effect> {
        let outcome = result.map_err(|error| error.to_string());
        match &outcome {
            Ok(outcome) => {
                self.totals.removed += outcome.count(CleanStatus::Success);
                self.totals.partly += outcome.count(CleanStatus::Partial);
                self.totals.bytes += outcome.reclaimed_bytes;
                self.totals.left += outcome.left().count() as u64;
            }
            Err(message) => self.totals.stopped = Some(message.clone()),
        }
        self.stage = Stage::Finished { outcome };
        self.scroll = 0;
        // What was removed is no longer on the disk the list describes.
        self.listing = None;
        self.history = Reading::NotAsked;
        if self.leaving {
            self.exit = Some(self.exit_code());
            return Vec::new();
        }
        self.status = Reading::Loading;
        let mut effects = vec![Effect::ReadStatus];
        if self.pane == Pane::System {
            effects.extend(self.read(Pane::System, false));
        }
        effects
    }

    /// 1 when a run stopped, or something it was to remove is still there, as
    /// `neati clean` does.
    fn exit_code(&self) -> i32 {
        i32::from(self.totals.left > 0 || self.totals.stopped.is_some())
    }

    fn leave_now(&mut self, code: i32) {
        self.totals.abandoned = matches!(self.stage, Stage::Removing { .. });
        self.exit = Some(code);
    }

    /// `q` and the first Ctrl-C. A removal has no safe stopping point, so
    /// leaving waits for it; asking twice with Ctrl-C does not.
    fn leave(&mut self, forced: bool) {
        if matches!(self.stage, Stage::Removing { .. }) {
            if self.leaving && forced {
                self.leave_now(130);
            }
            self.leaving = true;
        } else {
            self.exit = Some(self.exit_code());
        }
    }

    fn key(&mut self, key: KeyEvent) -> Vec<Effect> {
        self.notice = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if key.code == KeyCode::Char('c') {
                self.leave(true);
            }
            return Vec::new();
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            return Vec::new();
        }
        if let KeyCode::Char(character) = key.code {
            if character.is_alphabetic() && !character.is_ascii() {
                self.notice = Some("Letter keys need the English keyboard. Esc and arrows work.");
                return Vec::new();
            }
        }
        if !self.fits() {
            // Nothing readable is on screen, so nothing but leaving works.
            if key.code == KeyCode::Char('q') {
                self.leave(false);
            }
            return Vec::new();
        }
        if self.help {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')
            ) {
                self.help = false;
                self.scroll = 0;
            } else {
                self.move_text(key.code);
            }
            return Vec::new();
        }
        // The confirmation is modal: it owns every key until it closes. While
        // it is open the Clean pane is always the one on screen.
        if matches!(self.stage, Stage::Confirming { .. }) {
            return self.confirming_key(key.code);
        }
        match key.code {
            KeyCode::Char('q') => {
                self.leave(false);
                return Vec::new();
            }
            KeyCode::Char('?') => {
                self.help = true;
                self.scroll = 0;
                return Vec::new();
            }
            KeyCode::Char('1') => return self.open(Pane::Clean),
            KeyCode::Char('2') => return self.open(Pane::Usage),
            KeyCode::Char('3') => return self.open(Pane::System),
            KeyCode::Tab | KeyCode::Right => return self.open(self.pane.step(1)),
            KeyCode::BackTab | KeyCode::Left => {
                return self.open(self.pane.step(Pane::ALL.len() - 1))
            }
            _ => {}
        }
        match self.pane {
            Pane::Clean => self.clean_key(key.code),
            pane if key.code == KeyCode::Char('r') => self.read(pane, true),
            _ => {
                self.move_text(key.code);
                Vec::new()
            }
        }
    }

    fn open(&mut self, pane: Pane) -> Vec<Effect> {
        if self.pane != pane {
            self.scroll = 0;
        }
        self.pane = pane;
        self.read(pane, false)
    }

    /// Reads a pane's data the first time it opens, and again when asked.
    fn read(&mut self, pane: Pane, again: bool) -> Vec<Effect> {
        fn start<T>(reading: &mut Reading<T>, again: bool, effect: Effect) -> Option<Effect> {
            let wanted = match reading {
                Reading::NotAsked => true,
                Reading::Loading => false,
                Reading::Ready(_) | Reading::Failed(_) => again,
            };
            wanted.then(|| {
                *reading = Reading::Loading;
                effect
            })
        }
        match pane {
            Pane::Clean => Vec::new(),
            Pane::Usage => start(&mut self.usage, again, Effect::ReadUsage { refresh: again })
                .into_iter()
                .collect(),
            Pane::System => [
                start(&mut self.status, again, Effect::ReadStatus),
                start(&mut self.listeners, again, Effect::ReadListeners),
                start(&mut self.history, again, Effect::ReadHistory),
            ]
            .into_iter()
            .flatten()
            .collect(),
        }
    }

    fn clean_key(&mut self, code: KeyCode) -> Vec<Effect> {
        match self.stage {
            Stage::Listing => self.listing_key(code),
            Stage::Failed(_) | Stage::Finished { .. } if code == KeyCode::Char('r') => self.scan(),
            Stage::Failed(_) | Stage::Finished { .. } => {
                self.move_text(code);
                Vec::new()
            }
            Stage::Scanning { .. } | Stage::Removing { .. } | Stage::Confirming { .. } => {
                Vec::new()
            }
        }
    }

    fn scan(&mut self) -> Vec<Effect> {
        self.stage = Stage::Scanning {
            since: self.now.instant,
            doing: None,
            group: GROUPS[0],
        };
        self.scroll = 0;
        vec![Effect::Preview]
    }

    fn listing_key(&mut self, code: KeyCode) -> Vec<Effect> {
        let page = self.page;
        let Some(listing) = &mut self.listing else {
            return Vec::new();
        };
        let last = listing.rows.len().saturating_sub(1);
        let at = listing.list.selected().unwrap_or(0);
        if let Some(to) = moved(code, at, last, page) {
            listing.list.select(Some(to));
            return Vec::new();
        }
        match code {
            KeyCode::Char(' ') => self.toggle_current(),
            KeyCode::Char('a') => {
                let all: Vec<String> = listing.preview.chosen.iter().map(reference).collect();
                self.toggle(&all);
            }
            KeyCode::Char('c') => self.confirm(),
            KeyCode::Char('r') => return self.scan(),
            KeyCode::Enter => self.fold_current(),
            _ => {}
        }
        Vec::new()
    }

    fn toggle_current(&mut self) {
        let Some(listing) = &self.listing else {
            return;
        };
        let references: Vec<String> = match listing.current() {
            Some(Row::Unit(index)) => vec![listing.preview.chosen[index].reference.clone()],
            Some(Row::Group(source)) => listing.units(source).map(reference).collect(),
            Some(Row::Empty(_)) | None => Vec::new(),
        };
        self.toggle(&references);
    }

    /// Folds the current group to its summary line, or opens it. That line
    /// becomes the current row, so the person stays where they acted.
    fn fold_current(&mut self) {
        let Some(listing) = &mut self.listing else {
            return;
        };
        let source = listing.current_group();
        if self.folded.contains(&source) {
            self.folded.retain(|folded| *folded != source);
        } else if listing.units(source).next().is_some() {
            self.folded.push(source);
        }
        listing.lay_out(&self.folded);
        let group = listing
            .rows
            .iter()
            .position(|row| *row == Row::Group(source));
        listing.list.select(group);
    }

    /// Leaves all of `references` out, or puts all back when none is in.
    fn toggle(&mut self, references: &[String]) {
        let any_chosen = references
            .iter()
            .any(|reference| !self.left_out.contains(reference));
        for reference in references {
            if any_chosen {
                self.left_out.insert(reference.clone());
            } else {
                self.left_out.remove(reference);
            }
        }
    }

    /// Freezes the current selection and asks about exactly that.
    fn confirm(&mut self) {
        let Some(listing) = &self.listing else {
            return;
        };
        if listing.is_stale(self.now) {
            self.notice = Some("This list is over five minutes old. Press r to check again.");
            return;
        }
        let kept: Vec<String> = listing
            .preview
            .chosen
            .iter()
            .filter(|unit| self.is_chosen(unit))
            .map(reference)
            .collect();
        if kept.is_empty() {
            self.notice = Some("Nothing is selected.");
            return;
        }
        match listing.preview.narrowed_to(&kept) {
            Ok(frozen) => {
                self.stage = Stage::Confirming {
                    frozen: Arc::new(frozen),
                    first: 0,
                    asked: self.now.instant,
                }
            }
            Err(error) => self.stage = Stage::Failed(error.to_string()),
        }
    }

    fn confirming_key(&mut self, code: KeyCode) -> Vec<Effect> {
        let Stage::Confirming {
            frozen,
            first,
            asked,
        } = &mut self.stage
        else {
            return Vec::new();
        };
        if let Some(to) = moved(code, *first, self.last_scroll, self.page) {
            *first = to;
            return Vec::new();
        }
        match code {
            KeyCode::Char('y' | 'Y') => {
                if self.now.instant.saturating_duration_since(*asked) < READING_TIME {
                    self.notice = Some("Read the list first, then press y.");
                    return Vec::new();
                }
                if self
                    .listing
                    .as_ref()
                    .is_none_or(|listing| listing.is_stale(self.now))
                {
                    self.stage = Stage::Listing;
                    self.notice =
                        Some("Nothing was removed: the list is over five minutes old. Press r.");
                    return Vec::new();
                }
                let frozen = frozen.clone();
                self.stage = Stage::Removing {
                    frozen: frozen.clone(),
                    since: self.now.instant,
                    progress: RemovalProgress::default(),
                    group: frozen.chosen.first().map_or(GROUPS[0], |unit| unit.source),
                };
                vec![Effect::Remove(frozen)]
            }
            KeyCode::Esc | KeyCode::Char('n' | 'N' | 'q') => {
                self.stage = Stage::Listing;
                self.notice = Some("Nothing was removed.");
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn move_text(&mut self, code: KeyCode) {
        if let Some(to) = moved(code, self.scroll, self.last_scroll, self.page) {
            self.scroll = to;
        }
    }

    pub fn elapsed(&self, since: Instant) -> Duration {
        self.now.instant.saturating_duration_since(since)
    }
}

/// Indexes of one group's units, largest first, as the list and the
/// confirmation both show them.
pub fn largest_first(units: &[Candidate], source: Source) -> Vec<usize> {
    let mut indexes: Vec<usize> = (0..units.len())
        .filter(|index| units[*index].source == source)
        .collect();
    indexes.sort_by_key(|index| std::cmp::Reverse(units[*index].bytes));
    indexes
}

fn reference(unit: &Candidate) -> String {
    unit.reference.clone()
}

/// Where a movement key goes from `at`, or `None` for any other key.
fn moved(code: KeyCode, at: usize, last: usize, page: usize) -> Option<usize> {
    let page = page.max(1);
    Some(match code {
        KeyCode::Up | KeyCode::Char('k') => at.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => (at + 1).min(last),
        KeyCode::PageUp => at.saturating_sub(page),
        KeyCode::PageDown => (at + page).min(last),
        KeyCode::Home | KeyCode::Char('g') => 0,
        KeyCode::End | KeyCode::Char('G') => last,
        _ => return None,
    })
}
