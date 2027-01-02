//! Drawing. Reads the state and decides nothing about removal.
//!
//! State is always written, never only coloured: a marker shows the current
//! row, `[x]`/`[ ]` the selection, brackets the open pane. Colours are the
//! terminal's own sixteen and sit on its own background, so light and dark
//! themes both hold; `NO_COLOR` drops them and keeps bold and reverse. Only the
//! crew have colours of their own (`crew`).

use std::path::Path;
use std::time::Duration;

use neati_core::byte_format::format_bytes;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use crate::cli::ai::{is_listed, state_label, used_percent};
use crate::cli::clean::plural;
use crate::cli::output::display_path;
use crate::cli::system::{ago, pressure_label};
use crate::models::{AiProviderUsage, CleanStatus, UsageWindow};
use crate::services::one_button_clean::ports::{CleanOutcome, CleanPreview};
use crate::services::one_button_clean::selection::{Candidate, Source};
use crate::services::one_button_clean::words;
use crate::services::ports::Activity;

use super::crew::{self, Crew};
use super::state::{
    largest_first, App, Listing, Pane, Reading, RemovalProgress, Row, Stage, GROUPS, MIN_COLUMNS,
    MIN_ROWS,
};
use super::text::{clean, column, fit, fit_middle, width};

/// What the view needs besides the state.
pub struct Look<'a> {
    pub home: Option<&'a Path>,
    pub color: bool,
}

impl Look<'_> {
    fn tint(&self, color: Color) -> Style {
        if self.color {
            Style::new().fg(color)
        } else {
            Style::new()
        }
    }

    fn accent(&self) -> Style {
        self.tint(Color::Cyan).add_modifier(Modifier::BOLD)
    }

    fn danger(&self) -> Style {
        self.tint(Color::Red).add_modifier(Modifier::BOLD)
    }

    fn path(&self, path: &str) -> String {
        clean(&display_path(path, self.home))
    }
}

const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const QUIET: Style = Style::new().add_modifier(Modifier::DIM);

/// The crew that owns a group in the app, and what the group is.
fn group_name(source: Source) -> &'static str {
    match source {
        Source::Cache => "Dusty · caches",
        Source::Project => "Bricks · projects",
        Source::Worktree => "Twig · worktrees",
    }
}

/// What removing a group costs the person, in one line.
fn group_note(source: Source) -> &'static str {
    match source {
        Source::Cache => "Idle caches. Tools fill them again when they need them.",
        Source::Project => "Idle project leftovers. The next build or install makes them again.",
        Source::Worktree => "Finished worktrees. Branches and commits stay.",
    }
}

pub fn draw(frame: &mut Frame, app: &mut App, look: &Look) {
    let area = frame.area();
    app.size = (area.width, area.height);
    if !app.fits() {
        let lines = vec![
            Line::styled("Window too small", BOLD),
            Line::raw(format!("neati ui needs {MIN_COLUMNS}×{MIN_ROWS}.")),
            Line::raw("Make it larger, or q to leave."),
        ];
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
        return;
    }
    let [header, tabs, _, body, notice, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header_line(app, header.width)), header);
    frame.render_widget(Paragraph::new(tab_line(app, look)), tabs);

    if app.help {
        text_pane(frame, app, body, help_lines());
    } else {
        match app.pane {
            Pane::Clean => clean_pane(frame, app, look, body),
            Pane::Usage => {
                let lines = usage_lines(app, look, usize::from(body.width));
                text_pane(frame, app, body, lines);
            }
            Pane::System => {
                let lines = system_lines(app, usize::from(body.width));
                text_pane(frame, app, body, lines);
            }
        }
    }
    let said = app.notice.or(app
        .leaving
        .then_some("Leaving when this finishes. Ctrl-C again leaves now."));
    if let Some(said) = said {
        let said = fit(said, usize::from(notice.width));
        frame.render_widget(Paragraph::new(Line::styled(said, look.accent())), notice);
    }
    frame.render_widget(Paragraph::new(key_line(app, usize::from(keys.width))), keys);
}

fn header_line(app: &App, columns: u16) -> Line<'static> {
    let name = concat!("neati ", env!("CARGO_PKG_VERSION"));
    let disk = match &app.status {
        Reading::Ready(status) => format!(
            "{} free of {}",
            format_bytes(status.disk.available_bytes),
            format_bytes(status.disk.total_bytes)
        ),
        Reading::Failed(_) => "disk unknown".to_string(),
        Reading::NotAsked | Reading::Loading => "reading disk…".to_string(),
    };
    let gap = usize::from(columns).saturating_sub(width(name) + width(&disk));
    Line::from(vec![
        Span::styled(name, BOLD),
        Span::raw(" ".repeat(gap.max(1))),
        Span::raw(disk),
    ])
}

fn tab_line(app: &App, look: &Look) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, pane) in Pane::ALL.into_iter().enumerate() {
        let name = match pane {
            Pane::Clean => "Clean",
            Pane::Usage => "Usage",
            Pane::System => "System",
        };
        let number = index + 1;
        spans.push(if pane == app.pane && !app.help {
            Span::styled(format!("[{number} {name}]"), look.accent())
        } else {
            Span::raw(format!(" {number} {name} "))
        });
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

/// The keys that do something right now, most needed first. A narrow window
/// drops whole hints from the end, so none is cut in half.
fn key_line(app: &App, columns: usize) -> Line<'static> {
    let (count, bytes) = app.selected();
    let clean_these = format!("c clean {}…", format_bytes(bytes));
    let hints: Vec<&str> = if app.help {
        vec!["Esc close", "↑↓ scroll"]
    } else if let Stage::Confirming { .. } = app.stage {
        vec!["y remove these", "Esc go back", "↑↓ scroll"]
    } else if app.pane == Pane::Clean {
        match app.stage {
            Stage::Listing if count == 0 => {
                vec!["Space select", "a all", "? help", "q quit", "r check again"]
            }
            Stage::Listing => vec![
                &clean_these,
                "Space select",
                "? help",
                "q quit",
                "r rescan",
                "Enter fold",
                "a all",
                "Tab pane",
            ],
            Stage::Failed(_) | Stage::Finished { .. } => {
                vec!["r check again", "q quit", "? help", "Tab pane"]
            }
            _ => vec!["q quit", "? help", "Tab pane"],
        }
    } else {
        vec!["r read again", "↑↓ scroll", "Tab pane", "? help", "q quit"]
    };
    let mut line = String::new();
    for hint in hints {
        let with_gap = if line.is_empty() { 0 } else { 3 } + width(hint);
        if width(&line) + with_gap > columns {
            break;
        }
        if !line.is_empty() {
            line.push_str("   ");
        }
        line.push_str(hint);
    }
    Line::styled(line, QUIET)
}

// --- Clean -----------------------------------------------------------------

fn clean_pane(frame: &mut Frame, app: &mut App, look: &Look, area: Rect) {
    let columns = usize::from(area.width);
    match &app.stage {
        Stage::Scanning {
            since,
            doing,
            group,
        } => {
            let elapsed = app.elapsed(*since);
            let doing = match doing {
                Some(Activity::Scanning { location }) => clean(location),
                Some(Activity::Measuring { project, kind }) => {
                    format!("{} · {kind}", clean(project))
                }
                _ => String::new(),
            };
            let mut lines = vec![
                Line::styled(
                    format!("Checking what is ready…  {} s", elapsed.as_secs()),
                    BOLD,
                ),
                Line::raw(fit(&doing, columns)),
                Line::raw(""),
            ];
            if app.has_room_for_crew() {
                lines.extend(checking_crew(*group, crew::is_stride(elapsed), look));
                lines.push(Line::raw(""));
            }
            lines.push(Line::styled("Nothing is removed while checking.", QUIET));
            frame.render_widget(Paragraph::new(lines), area);
        }
        Stage::Failed(message) => {
            let lines = vec![
                Line::styled("The check stopped. Nothing was removed.", look.danger()),
                Line::raw(shown(message)),
            ];
            text_pane(frame, app, area, lines);
        }
        Stage::Listing => listing(frame, app, look, area),
        Stage::Confirming { .. } => confirmation(frame, app, look, area),
        Stage::Removing {
            frozen,
            since,
            progress,
            group,
        } => {
            let friend = app.has_room_for_crew().then(|| Crew::from(*group));
            let lines =
                removing_lines(frozen, progress, app.elapsed(*since), friend, look, columns);
            frame.render_widget(Paragraph::new(lines), area);
        }
        Stage::Finished { outcome } => {
            let mut lines = finished_lines(outcome, look);
            let clean_run = matches!(outcome, Ok(outcome) if outcome.left().next().is_none());
            if clean_run && app.has_room_for_crew() {
                lines.push(Line::raw(""));
                let together = GROUPS.map(|source| Crew::from(source).draw(false, look.color));
                lines.extend(side_by_side(together, 2));
            }
            text_pane(frame, app, area, lines);
        }
    }
}

/// The three who clean, side by side. The one whose part is running steps.
fn checking_crew(group: Source, stride: bool, look: &Look) -> Vec<Line<'static>> {
    const APART: usize = 4;
    let at = GROUPS.iter().position(|source| *source == group);
    let friends = GROUPS.map(|source| {
        let walks = source == group && stride;
        Crew::from(source).draw(walks, look.color)
    });
    let mut lines = side_by_side(friends, APART);
    let wide = crew::COLUMNS + APART;
    let mut names = Line::default();
    let mut states = Line::default();
    for (index, source) in GROUPS.into_iter().enumerate() {
        let (who, what) = match source {
            Source::Cache => ("Dusty", "caches"),
            Source::Project => ("Bricks", "projects"),
            Source::Worktree => ("Twig", "worktrees"),
        };
        let (state, style) = match Some(index).cmp(&at) {
            std::cmp::Ordering::Less => ("checked", QUIET),
            std::cmp::Ordering::Equal => ("checking…", look.accent()),
            std::cmp::Ordering::Greater => (what, QUIET),
        };
        names.push_span(Span::styled(column(who, wide), style));
        states.push_span(Span::styled(column(state, wide), style));
    }
    lines.extend([names, states]);
    lines
}

fn side_by_side(
    friends: [[Line<'static>; crew::ROWS]; GROUPS.len()],
    apart: usize,
) -> Vec<Line<'static>> {
    let mut lines = vec![Line::default(); crew::ROWS];
    for friend in friends {
        for (line, part) in lines.iter_mut().zip(friend) {
            line.extend(part.spans);
            line.push_span(" ".repeat(apart));
        }
    }
    lines
}

fn listing(frame: &mut Frame, app: &mut App, look: &Look, area: Rect) {
    let (count, bytes) = app.selected();
    let with_crew = app.has_room_for_crew();
    let [summary, list_area, _, detail] = Layout::vertical([
        Constraint::Length(if with_crew { crew::ROWS as u16 + 1 } else { 1 }),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(2),
    ])
    .areas(area);
    app.page = usize::from(list_area.height);
    let columns = usize::from(area.width);
    let left_out = &app.left_out;
    let folded = &app.folded;
    let Some(shown_list) = &mut app.listing else {
        return;
    };
    let chosen = |unit: &Candidate| !left_out.contains(&unit.reference);

    let mut headline = format!(
        "{count} of {} selected · {}",
        shown_list.preview.chosen.len(),
        format_bytes(bytes)
    );
    let review = shown_list.preview.review;
    let more = (review.items > 0).then(|| {
        format!(
            "{} more ({}) to review in the app",
            review.items,
            format_bytes(review.bytes)
        )
    });
    let said = if with_crew {
        // The friend who owns the current group, and what their group is.
        let group = shown_list.current_group();
        let room = crew::room_beside(columns);
        crew::beside(
            Crew::from(group).draw(false, look.color),
            vec![
                Line::styled(fit(&headline, room), BOLD),
                Line::raw(fit(&more.unwrap_or_default(), room)),
                Line::raw(""),
                Line::styled(fit(group_note(group), room), QUIET),
            ],
        )
    } else {
        if let Some(more) = more {
            headline.push_str(&format!(" · {more}"));
        }
        vec![Line::styled(fit(&headline, columns), BOLD)]
    };
    frame.render_widget(Paragraph::new(said), summary);

    let items: Vec<ListItem> = shown_list
        .rows
        .iter()
        .map(|row| {
            // Two columns are the marker's.
            ListItem::new(row_line(
                *row,
                shown_list,
                &chosen,
                folded,
                look,
                columns.saturating_sub(2),
            ))
        })
        .collect();
    let detail_lines = detail_lines(shown_list, look, columns);
    let list = List::new(items)
        .highlight_symbol("> ")
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(list, list_area, &mut shown_list.list);
    frame.render_widget(Paragraph::new(detail_lines), detail);
}

fn row_line(
    row: Row,
    listing: &Listing,
    chosen: &dyn Fn(&Candidate) -> bool,
    folded: &[Source],
    look: &Look,
    columns: usize,
) -> Line<'static> {
    match row {
        Row::Group(source) => {
            let all = listing.units(source).count();
            let kept: Vec<&Candidate> = listing.units(source).filter(|unit| chosen(unit)).collect();
            let mark = match kept.len() {
                0 => "[ ]",
                some if some == all => "[x]",
                _ => "[-]",
            };
            let title = group_name(source);
            if all == 0 {
                return Line::styled(format!("    {title}"), look.accent());
            }
            let bytes = kept.iter().map(|unit| unit.bytes).sum();
            Line::styled(
                fit(
                    &format!(
                        "{mark} {title}  {} of {all} · {}{}",
                        kept.len(),
                        format_bytes(bytes),
                        if folded.contains(&source) {
                            " · folded, Enter opens"
                        } else {
                            ""
                        }
                    ),
                    columns,
                ),
                look.accent(),
            )
        }
        Row::Unit(index) => {
            let unit = &listing.preview.chosen[index];
            let mark = if chosen(unit) { "[x]" } else { "[ ]" };
            Line::raw(format!(
                "  {mark} {}",
                unit_line(unit, columns.saturating_sub(6))
            ))
        }
        Row::Empty(source) => Line::styled(
            fit(&format!("      {}", empty_reason(listing, source)), columns),
            QUIET,
        ),
    }
}

/// Size, name and kind in `columns`. The kind goes first when space is short.
fn unit_line(unit: &Candidate, columns: usize) -> String {
    let size = format!("{:>9}  ", format_bytes(unit.bytes));
    let rest = columns.saturating_sub(width(&size));
    let name = clean(&unit.name);
    if rest < 50 {
        return format!("{size}{}", column(&name, rest));
    }
    // Wide enough for most names of a kind, such as "Old Rust build units".
    const KIND: usize = 20;
    format!(
        "{size}{}  {}",
        column(&name, rest - KIND - 2),
        column(unit.kind.label(), KIND)
    )
}

fn empty_reason(listing: &Listing, source: Source) -> &'static str {
    match source {
        Source::Cache => "Nothing idle to remove right now.",
        Source::Project => match &listing.preview.projects {
            Some(projects) if projects.folders.is_empty() => {
                "No project folder is saved. See `neati projects add`."
            }
            _ => "No idle build output right now.",
        },
        Source::Worktree if listing.preview.worktrees.is_none() => {
            "Not included: the worktree rule is off in Settings."
        }
        Source::Worktree => "No finished worktree right now.",
    }
}

/// The current row in full: where it is, and the name `neati clean` uses.
fn detail_lines(listing: &Listing, look: &Look, columns: usize) -> Vec<Line<'static>> {
    match listing.current() {
        Some(Row::Unit(index)) => {
            let unit = &listing.preview.chosen[index];
            vec![
                Line::raw(fit_middle(&look.path(&unit.path), columns)),
                Line::styled(
                    fit(
                        &format!("{} · {}", unit.kind.label(), clean(&unit.reference)),
                        columns,
                    ),
                    QUIET,
                ),
            ]
        }
        Some(Row::Group(Source::Project) | Row::Empty(Source::Project)) => {
            let refused = listing
                .preview
                .projects
                .iter()
                .flat_map(|projects| &projects.refused);
            refused
                .take(2)
                .map(|refusal| {
                    Line::raw(fit(
                        &format!(
                            "Not scanned: {} ({})",
                            look.path(&refusal.path),
                            shown(&refusal.reason)
                        ),
                        columns,
                    ))
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// What `y` removes, in full: every frozen unit has its own entry.
fn confirmation(frame: &mut Frame, app: &mut App, look: &Look, area: Rect) {
    let Stage::Confirming { frozen, first, .. } = &mut app.stage else {
        return;
    };
    let count = frozen.chosen.len();
    let columns = usize::from(area.width);
    let [question, warning, _, list_area, more] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let asked = format!(
        "Remove {count} {} ({}) permanently?",
        plural(count as u64, "item", "items"),
        format_bytes(frozen.total_bytes)
    );
    frame.render_widget(
        Paragraph::new(Line::styled(fit(&asked, columns), look.danger())),
        question,
    );
    frame.render_widget(
        Paragraph::new(if columns < 48 {
            "This cannot be undone."
        } else {
            "This cannot be undone. Only these are removed."
        }),
        warning,
    );

    // Two lines a unit: what it is, and where.
    let visible = usize::from(list_area.height / 2).max(1);
    app.page = visible;
    app.last_scroll = count.saturating_sub(visible);
    *first = (*first).min(app.last_scroll);
    let order: Vec<&Candidate> = GROUPS
        .into_iter()
        .flat_map(|source| largest_first(&frozen.chosen, source))
        .map(|index| &frozen.chosen[index])
        .collect();
    let lines: Vec<Line> = order
        .iter()
        .skip(*first)
        .take(visible)
        .flat_map(|unit| {
            [
                Line::raw(unit_line(unit, columns)),
                Line::styled(
                    format!(
                        "           {}",
                        fit_middle(&look.path(&unit.path), columns.saturating_sub(11))
                    ),
                    QUIET,
                ),
            ]
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), list_area);
    let below = count.saturating_sub(*first + visible);
    if *first > 0 || below > 0 {
        let position = format!(
            "{}–{} of {count}{}",
            *first + 1,
            *first + (count - *first).min(visible),
            if below > 0 {
                format!(" · {below} more below, press ↓")
            } else {
                String::new()
            }
        );
        frame.render_widget(
            Paragraph::new(Line::styled(fit(&position, columns), BOLD)),
            more,
        );
    }
}

fn removing_lines(
    frozen: &CleanPreview,
    progress: &RemovalProgress,
    elapsed: Duration,
    friend: Option<Crew>,
    look: &Look,
    columns: usize,
) -> Vec<Line<'static>> {
    let all = frozen.chosen.len();
    let at = (progress.passed + 1).min(all);
    let long = columns.saturating_sub(24).min(40);
    let bar = bar(progress.passed, all, long);
    let mut lines = vec![Line::styled(
        format!(
            "Removing {all} {}…  {} s",
            plural(all as u64, "item", "items"),
            elapsed.as_secs()
        ),
        BOLD,
    )];
    if let Some(friend) = friend {
        // They stand where the bar is, and what is left lies ahead of them.
        let path = (long + 2).saturating_sub(crew::COLUMNS);
        let walked = (progress.passed * path).checked_div(all).unwrap_or(0);
        let left = (all - at).min((path - walked) / 2);
        let mut drawn = friend.draw(crew::is_stride(elapsed), look.color);
        for line in &mut drawn {
            line.spans.insert(0, Span::raw(" ".repeat(walked)));
        }
        drawn[crew::ROWS - 1].push_span(" ▪".repeat(left));
        lines.push(Line::raw(""));
        lines.extend(drawn);
    }
    lines.extend([
        Line::from(vec![
            Span::styled(bar, look.accent()),
            Span::raw(format!(" {at} of {all}")),
        ]),
        Line::raw(fit(
            &progress.name.as_deref().map(clean).unwrap_or_default(),
            columns,
        )),
        Line::raw(""),
        Line::styled(fit("A removal cannot be undone or paused.", columns), QUIET),
    ]);
    lines
}

fn finished_lines(outcome: &Result<CleanOutcome, String>, look: &Look) -> Vec<Line<'static>> {
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(message) => {
            return vec![
                Line::styled("The removal stopped before it finished.", look.danger()),
                Line::raw(shown(message)),
                Line::raw(""),
                Line::raw("Some items may already be gone. Press r to see what is left."),
            ]
        }
    };
    let taken = words::taken(
        outcome.count(CleanStatus::Success),
        outcome.count(CleanStatus::Partial),
    );
    let mut lines = vec![Line::styled(
        match taken {
            Some(taken) => format!(
                "Removed {taken} · {}",
                format_bytes(outcome.reclaimed_bytes)
            ),
            None => "Nothing was removed.".to_string(),
        },
        BOLD,
    )];
    for (status, ending) in words::LEFT {
        let count = outcome.count(status);
        if count == 0 {
            continue;
        }
        let style = match status {
            // Leaving something alone is the guard at work, not a fault.
            CleanStatus::Skipped => BOLD,
            _ => look.danger(),
        };
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!("{ending}: {count}"), style));
        for unit in outcome.with(status) {
            lines.push(Line::raw(format!("  {}", clean(&unit.name))));
            lines.push(Line::raw(format!("    {}", shown(&unit.message))));
        }
    }
    lines
}

// --- Usage and System ------------------------------------------------------

fn usage_lines(app: &App, look: &Look, columns: usize) -> Vec<Line<'static>> {
    let snapshot = match &app.usage {
        Reading::Ready(snapshot) => snapshot,
        Reading::Failed(message) => return failed_reading("AI usage", message),
        Reading::NotAsked | Reading::Loading => {
            return tally(app, look, Line::raw("Asking your AI tools…"))
        }
    };
    let mut lines = tally(
        app,
        look,
        Line::styled(format!("Read {}", ago(snapshot.fetched_at)), QUIET),
    );
    let mut any = false;
    for provider in snapshot
        .providers
        .iter()
        .filter(|provider| is_listed(provider))
    {
        any = true;
        lines.push(Line::raw(""));
        lines.extend(provider_lines(provider, app.now.unix, columns));
    }
    if !any {
        lines.push(Line::raw(""));
        lines.push(Line::raw("No supported AI tool was found on this Mac."));
    }
    lines
}

/// The pane's heading, with Tally beside it when there is room.
fn tally(app: &App, look: &Look, state: Line<'static>) -> Vec<Line<'static>> {
    let heading = Line::styled("Tally · AI usage", look.accent());
    if app.has_room_for_crew() {
        crew::beside(
            Crew::Tally.draw(false, look.color),
            vec![Line::raw(""), heading, state],
        )
    } else {
        vec![heading, state]
    }
}

fn provider_lines(provider: &AiProviderUsage, now: u64, columns: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(
        format!("{} · {}", clean(&provider.name), state_label(provider)),
        BOLD,
    )];
    lines.extend(limit_lines(
        &provider.windows,
        &provider.status_message,
        now,
        columns,
    ));
    if let Some(tokens) = provider.summary.last_7d_tokens {
        lines.push(Line::raw(format!(
            "  last 7 days: {} tokens",
            grouped(tokens)
        )));
    }
    if let Some(cost) = provider.summary.local_cost_usd {
        lines.push(Line::raw(format!("  spend: ${cost:.2} (local estimate)")));
    }
    for account in &provider.accounts {
        lines.push(Line::styled(
            format!("{} · {}", clean(&provider.name), clean(&account.label)),
            BOLD,
        ));
        lines.extend(limit_lines(
            &account.windows,
            &account.status_message,
            now,
            columns,
        ));
    }
    lines
}

/// The measured limits of one account, or why there are none.
fn limit_lines(
    windows: &[UsageWindow],
    status_message: &str,
    now: u64,
    columns: usize,
) -> Vec<Line<'static>> {
    if windows.is_empty() && !status_message.is_empty() {
        return vec![Line::raw(format!("  {}", shown(status_message)))];
    }
    windows
        .iter()
        .map(|window| Line::raw(window_line(window, now, columns)))
        .collect()
}

fn window_line(window: &UsageWindow, now: u64, columns: usize) -> String {
    let label = column(&clean(&window.label), 16);
    let used = used_percent(window, 99.0);
    // A spent limit that has reset since says nothing about now.
    if used >= 100.0 && window.resets_at.is_some_and(|at| at <= now) {
        return format!("  {label}  has reset, press r to read it again");
    }
    let mut line = format!("  {label} {used:>4.0}% used");
    if columns >= 64 {
        line.push_str(&format!("  {}", bar(used.round() as usize, 100, 20)));
    }
    if let Some(seconds) = window.resets_at.and_then(|at| at.checked_sub(now)) {
        let reset = format!("  resets in {}", span(seconds));
        if width(&line) + width(&reset) <= columns {
            line.push_str(&reset);
        }
    }
    line
}

fn system_lines(app: &App, columns: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled("This Mac", BOLD)];
    match &app.status {
        Reading::Ready(status) => {
            let (disk, memory) = (&status.disk, &status.memory);
            lines.push(Line::raw(format!(
                "  Disk    {} free of {} ({:.0}% used)",
                format_bytes(disk.available_bytes),
                format_bytes(disk.total_bytes),
                disk.percent_used
            )));
            lines.push(Line::raw(format!(
                "  Memory  {} available of {}",
                format_bytes(memory.available_bytes),
                format_bytes(memory.total_bytes)
            )));
            lines.push(Line::raw(format!(
                "          pressure {} · swap {}",
                pressure_label(memory.pressure),
                format_bytes(memory.swap_used_bytes)
            )));
        }
        Reading::Failed(message) => lines.push(Line::raw(format!("  {}", shown(message)))),
        Reading::NotAsked | Reading::Loading => lines.push(Line::raw("  Reading…")),
    }

    lines.push(Line::raw(""));
    lines.push(Line::styled("Development servers", BOLD));
    match &app.listeners {
        Reading::Ready(listeners) if listeners.is_empty() => {
            lines.push(Line::raw("  None is listening."));
        }
        Reading::Ready(listeners) => {
            let name = if columns >= 60 { 26 } else { 14 };
            for listener in listeners {
                let project = listener.project_name.as_deref().map(clean);
                lines.push(Line::raw(fit(
                    &format!(
                        "  :{:<6} {} {}",
                        listener.port,
                        column(&clean(&listener.server_name), name),
                        project.unwrap_or_default()
                    ),
                    columns,
                )));
            }
            lines.push(Line::styled("  Stop one in the app.", QUIET));
        }
        Reading::Failed(message) => lines.push(Line::raw(format!("  {}", shown(message)))),
        Reading::NotAsked | Reading::Loading => lines.push(Line::raw("  Reading…")),
    }

    lines.push(Line::raw(""));
    lines.push(Line::styled("Past cleanups", BOLD));
    match &app.history {
        Reading::Ready(runs) if runs.is_empty() => lines.push(Line::raw("  None yet.")),
        Reading::Ready(runs) => {
            for run in runs.iter().take(10) {
                let kept = match run.failed_count {
                    0 => String::new(),
                    failed => format!(" · {failed} not removed"),
                };
                lines.push(Line::raw(format!(
                    "  {} {:>9} in {} {}{kept}",
                    column(&ago(run.finished_at), 12),
                    format_bytes(run.removed_bytes),
                    run.item_count,
                    plural(run.item_count, "item", "items"),
                )));
            }
        }
        Reading::Failed(message) => lines.push(Line::raw(format!("  {}", shown(message)))),
        Reading::NotAsked | Reading::Loading => lines.push(Line::raw("  Reading…")),
    }
    lines
}

fn help_lines() -> Vec<Line<'static>> {
    const KEYS: [(&str, &str); 11] = [
        ("↑ ↓  k j", "move · PgUp PgDn Home End jump"),
        ("1 2 3  Tab", "Clean, Usage, System"),
        ("Space", "select this unit or group, or leave it out"),
        ("a", "select everything, or nothing"),
        ("Enter", "fold this group to one line, or open it"),
        ("c", "ask before cleaning"),
        ("y", "remove, only while asked"),
        ("Esc  n", "go back, nothing removed"),
        ("r", "check again"),
        ("?", "this help"),
        ("q  Ctrl-C", "leave"),
    ];
    let mut lines = vec![Line::styled("Keys", BOLD)];
    for (keys, effect) in KEYS {
        lines.push(Line::raw(format!("  {} {effect}", column(keys, 11))));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("What Clean removes", BOLD));
    lines.push(Line::raw(
        "Only what the app's Clean button would: idle caches and build output that can be rebuilt, and what your cleanup rules in Settings add.",
    ));
    lines.push(Line::raw(
        "Removal is permanent. Everything else stays in the app, with its own confirmation.",
    ));
    lines
}

// --- Shared ----------------------------------------------------------------

/// Text longer than its area, wrapped and scrolled by the movement keys.
fn text_pane(frame: &mut Frame, app: &mut App, area: Rect, lines: Vec<Line<'static>>) {
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let height = usize::from(area.height);
    app.page = height;
    app.last_scroll = paragraph.line_count(area.width).saturating_sub(height);
    app.scroll = app.scroll.min(app.last_scroll);
    let offset = u16::try_from(app.scroll).unwrap_or(u16::MAX);
    frame.render_widget(paragraph.scroll((offset, 0)), area);
}

fn failed_reading(what: &str, message: &str) -> Vec<Line<'static>> {
    vec![
        Line::styled(format!("{what} could not be read."), BOLD),
        Line::raw(shown(message)),
    ]
}

/// A backend message on this screen: nothing shaped like a secret, and
/// nothing the terminal would interpret.
fn shown(message: &str) -> String {
    clean(&crate::privacy::secrets::redact(message))
}

fn bar(done: usize, all: usize, columns: usize) -> String {
    let filled = (done * columns).checked_div(all).unwrap_or(0).min(columns);
    format!("[{}{}]", "#".repeat(filled), "-".repeat(columns - filled))
}

fn span(seconds: u64) -> String {
    match seconds {
        0..=3599 => format!("{} min", seconds / 60),
        3600..=86_399 => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
        _ => format!("{} d {} h", seconds / 86_400, seconds % 86_400 / 3600),
    }
}

fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}
