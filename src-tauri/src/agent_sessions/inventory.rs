//! The read-only session inventory (#508).
//!
//! Discovery lists session files under each tool's folder without following
//! links, caps how many it reads, and reads a bounded head and tail of each:
//! enough for the session id, the project folder, the dates and a short
//! title. A whole transcript is never parsed. Nothing is written or removed.
//!
//! What a listing leaves out is part of it: [`Discovery::missing`] says why
//! sessions are not in it, and [`DiscoveredSession::whole`] whether a session's
//! files are all there. A copy is made of whole sessions only.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::models::{
    AgentSessionInventory, AgentSessionIssue, AgentSessionProject, AgentSessionSummary,
    AgentSessionTool, AgentSessionToolTotal, KeptCopyState, KeptSession, ProjectFolderState,
    SessionRetention,
};

use super::bundle::ExportSession;
use super::records::{last_timestamp, read_head, HeadFacts};
use super::retention::deleted_after;
use super::{open_no_follow, relative_slash_path, SessionCancel, SessionRoots};

/// How much the inventory may read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryLimits {
    /// Session files read per tool; the most recently changed are kept.
    pub max_sessions_per_tool: usize,
    /// Files listed in one Claude session's side folder: as many as a bundle
    /// can list, so a list and a copy say the same about a session.
    pub max_companion_files: usize,
    /// First read of each file.
    pub head_bytes: u64,
    /// The head read grows to this while no prompt or no folder was found.
    pub extended_head_bytes: u64,
    pub tail_bytes: u64,
    /// Head and tail bytes read in one inventory, over every file.
    pub read_budget: u64,
}

impl Default for InventoryLimits {
    fn default() -> Self {
        Self {
            max_sessions_per_tool: 5_000,
            max_companion_files: 100_000,
            head_bytes: 64 * 1024,
            extended_head_bytes: 1024 * 1024,
            tail_bytes: 64 * 1024,
            read_budget: 512 * 1024 * 1024,
        }
    }
}

/// As deep as Claude Code's side folders go in a bundle.
const SIDE_DEPTH: usize = 4;

impl InventoryLimits {
    /// For copying, exporting and deleting. These go by what is there: every
    /// session is listed and read on its own, so none goes without its project
    /// folder because of what was read before it. A first prompt with pasted
    /// pictures is one line of many megabytes.
    pub fn for_copies() -> Self {
        Self {
            max_sessions_per_tool: 100_000,
            extended_head_bytes: 32 * 1024 * 1024,
            read_budget: u64::MAX,
            ..Self::default()
        }
    }
}

/// A file that belongs to a session, with its path relative to the tool root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionFile {
    pub path: PathBuf,
    pub relative: String,
    pub size: u64,
}

/// One session as the backend holds it. Paths never cross IPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredSession {
    pub tool: AgentSessionTool,
    pub key: String,
    pub session_id: String,
    /// The `.jsonl` file first; Claude's side-folder files follow.
    pub files: Vec<SessionFile>,
    /// Every file of the session is in `files`.
    pub whole: bool,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub started_at: Option<u64>,
    pub last_activity_at: Option<u64>,
    pub dates_from_records: bool,
    /// When the session's own file last changed, as the file system states it.
    pub modified: Option<u64>,
    pub archived: bool,
    pub issue: Option<AgentSessionIssue>,
    /// Claude's session folder name, the grouping fallback without a `cwd`.
    pub claude_folder: Option<String>,
}

impl DiscoveredSession {
    pub fn size_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    pub fn to_export(&self) -> ExportSession {
        ExportSession {
            tool: self.tool,
            session_id: self.session_id.clone(),
            original_cwd: self.cwd.clone(),
            files: self.files.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Discovery {
    pub sessions: Vec<DiscoveredSession>,
    /// Which tools' folders exist.
    pub present: Vec<AgentSessionTool>,
    pub truncated: bool,
    pub cancelled: bool,
    /// Every way in which the listing is less than what is there.
    pub reasons: Vec<String>,
    /// The reasons why sessions are there and not in `sessions`.
    pub missing: Vec<String>,
}

impl Discovery {
    fn misses(&mut self, tool: AgentSessionTool, what: String) {
        let reason = format!("{}: {what}", tool.label());
        self.truncated = true;
        self.missing.push(reason.clone());
        self.reasons.push(reason);
    }
}

/// What a tool's folder holds and the listing does not.
#[derive(Default)]
struct Skipped {
    unread: usize,
    links: usize,
}

impl Skipped {
    fn report(self, tool: AgentSessionTool, discovery: &mut Discovery) {
        if self.unread > 0 {
            let what = plural(self.unread, "file or folder", "files or folders");
            discovery.misses(tool, format!("{what} could not be read."));
        }
        if self.links > 0 {
            let what = plural(self.links, "link", "links");
            discovery.misses(tool, format!("{what} to files elsewhere not followed."));
        }
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The opaque reference for a session file.
pub fn session_key(tool: AgentSessionTool, relative: &str) -> String {
    crate::hash::sha256_hex(format!("{}\0{relative}", tool.slug()).as_bytes())[..16].to_string()
}

/// Where `tool` may keep the session file it has at `relative`. Codex moves one
/// that is archived to `archived_sessions`, and back to the folder of the day
/// in its name.
pub(super) fn places(tool: AgentSessionTool, relative: &str) -> Vec<String> {
    let mut places = vec![relative.to_string()];
    if tool == AgentSessionTool::Codex {
        let name = lasting_name(tool, relative);
        places.push(format!("archived_sessions/{name}"));
        let day = name
            .strip_prefix("rollout-")
            .and_then(|rest| rest.get(..10))
            .filter(|day| {
                day.bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'-')
            });
        if let Some(day) = day {
            places.push(format!("sessions/{}/{name}", day.replace('-', "/")));
        }
    }
    places
}

/// The part of a session file's path that stays when it moves. Claude Code has
/// a folder per project around it, and Codex one per day.
pub(super) fn lasting_name(tool: AgentSessionTool, relative: &str) -> &str {
    let name = match tool {
        AgentSessionTool::Claude => relative.split_once('/'),
        AgentSessionTool::Codex => relative.rsplit_once('/'),
    };
    name.map_or(relative, |(_, name)| name)
}

struct Budget {
    remaining: u64,
    exhausted: usize,
}

/// Lists every session the roots hold, within `limits`.
pub fn discover(
    roots: &SessionRoots,
    limits: &InventoryLimits,
    cancel: &SessionCancel,
) -> Discovery {
    discover_where(roots, limits, &|_, _| true, cancel)
}

/// Lists the sessions that `references`, keys or session ids, may name. No
/// other session is opened.
pub fn discover_named(
    roots: &SessionRoots,
    references: &[String],
    limits: &InventoryLimits,
    cancel: &SessionCancel,
) -> Discovery {
    let named: BTreeSet<&str> = references.iter().map(String::as_str).collect();
    let may_be_named = |tool, candidate: &Candidate| {
        let id = id_from_name(tool, &candidate.main);
        // A file with a name of its own has its id inside.
        !valid_session_id(&id)
            || named.contains(id.as_str())
            || named.contains(session_key(tool, &candidate.relative).as_str())
    };
    discover_where(roots, limits, &may_be_named, cancel)
}

fn discover_where(
    roots: &SessionRoots,
    limits: &InventoryLimits,
    wanted: &dyn Fn(AgentSessionTool, &Candidate) -> bool,
    cancel: &SessionCancel,
) -> Discovery {
    let mut discovery = Discovery::default();
    let mut budget = Budget {
        remaining: limits.read_budget,
        exhausted: 0,
    };
    for tool in AgentSessionTool::ALL {
        if cancel.is_cancelled() {
            discovery.cancelled = true;
            break;
        }
        let mut candidates = match tool {
            AgentSessionTool::Claude => claude_candidates(roots, &mut discovery),
            AgentSessionTool::Codex => codex_candidates(roots, &mut discovery),
        };
        candidates.retain(|candidate| wanted(tool, candidate));
        if candidates.len() > limits.max_sessions_per_tool {
            // Keep the most recently changed.
            candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.modified));
            let dropped = candidates.len() - limits.max_sessions_per_tool;
            candidates.truncate(limits.max_sessions_per_tool);
            discovery.misses(
                tool,
                format!(
                    "{} not read (limit {}).",
                    plural(dropped, "older session was", "older sessions were"),
                    limits.max_sessions_per_tool
                ),
            );
        }
        candidates.sort_by(|left, right| left.relative.cmp(&right.relative));
        for candidate in candidates {
            if cancel.is_cancelled() {
                discovery.cancelled = true;
                break;
            }
            let session = read_session(roots, tool, candidate, limits, &mut budget);
            discovery.sessions.push(session);
        }
    }
    let partial = discovery.sessions.iter().filter(|session| !session.whole);
    let partial = partial.count();
    if partial > 0 {
        discovery.truncated = true;
        discovery.reasons.push(format!(
            "{} files neati could not list, so no copy of {} would be whole.",
            plural(partial, "session has", "sessions have"),
            if partial == 1 { "it" } else { "them" }
        ));
    }
    if budget.exhausted > 0 {
        discovery.truncated = true;
        discovery.reasons.push(format!(
            "{} sessions show file dates only: the read limit was reached.",
            budget.exhausted
        ));
    }
    if discovery.cancelled {
        discovery
            .reasons
            .push("The inventory was stopped.".to_string());
    }
    discovery
}

struct Candidate {
    main: PathBuf,
    relative: String,
    size: u64,
    modified: Option<u64>,
    created: Option<u64>,
    archived: bool,
    claude_folder: Option<String>,
}

fn seconds(time: std::io::Result<std::time::SystemTime>) -> Option<u64> {
    time.ok().and_then(neati_platform::unix_seconds)
}

fn is_jsonl(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()) == Some("jsonl")
}

/// A regular, unlinked `.jsonl` file at `path`, measured without following it.
fn jsonl_candidate(root: &Path, path: &Path) -> Option<Candidate> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() {
        return None;
    }
    Some(Candidate {
        main: path.to_path_buf(),
        relative: relative_slash_path(root, path)?,
        size: metadata.len(),
        modified: seconds(metadata.modified()),
        created: seconds(metadata.created()),
        archived: false,
        claude_folder: None,
    })
}

/// Whether `link` leads to something the listing has no other way to. A link
/// to a neighbour in the tool's own folder does not: that one is listed by its
/// own name. Only the text of the link is read.
fn leads_elsewhere(root: &Path, link: &Path) -> bool {
    let (Ok(target), Some(folder)) = (std::fs::read_link(link), link.parent()) else {
        return true;
    };
    let mut target_path = PathBuf::new();
    for part in folder.join(target).components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                target_path.pop();
            }
            part => target_path.push(part),
        }
    }
    let depth = link.components().count() - root.components().count();
    let listed_under = |root: &Path| {
        target_path
            .strip_prefix(root)
            .is_ok_and(|rest| rest.components().count() == depth)
    };
    !listed_under(root) && !root.canonicalize().is_ok_and(|root| listed_under(&root))
}

/// Whether `path` is a real folder. What is there and is not one is counted.
fn real_directory(path: &Path, skipped: &mut Skipped) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => return true,
        Ok(metadata) if metadata.file_type().is_symlink() => skipped.links += 1,
        Ok(_) => skipped.unread += 1,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => skipped.unread += 1,
    }
    false
}

fn sorted_entries(directory: &Path, skipped: &mut Skipped) -> Vec<std::fs::DirEntry> {
    let Ok(listing) = std::fs::read_dir(directory) else {
        skipped.unread += 1;
        return Vec::new();
    };
    let mut entries = Vec::new();
    for entry in listing {
        match entry {
            Ok(entry) => entries.push(entry),
            Err(_) => skipped.unread += 1,
        }
    }
    entries.sort_by_key(|entry| entry.file_name());
    entries
}

fn claude_candidates(roots: &SessionRoots, discovery: &mut Discovery) -> Vec<Candidate> {
    let root = &roots.claude_projects;
    let mut skipped = Skipped::default();
    let mut candidates = Vec::new();
    if real_directory(root, &mut skipped) {
        discovery.present.push(AgentSessionTool::Claude);
        for project in sorted_entries(root, &mut skipped) {
            // `DirEntry::file_type` does not follow links.
            match project.file_type() {
                Ok(kind) if kind.is_dir() => {}
                Ok(kind) => {
                    let missed = kind.is_symlink() && leads_elsewhere(root, &project.path());
                    skipped.links += usize::from(missed);
                    continue;
                }
                Err(_) => {
                    skipped.unread += 1;
                    continue;
                }
            }
            let folder = project.file_name().to_string_lossy().into_owned();
            for entry in sorted_entries(&project.path(), &mut skipped) {
                if !is_jsonl(&entry.path()) {
                    continue;
                }
                if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                    skipped.links += usize::from(leads_elsewhere(root, &entry.path()));
                    continue;
                }
                match jsonl_candidate(root, &entry.path()) {
                    Some(mut candidate) => {
                        candidate.claude_folder = Some(folder.clone());
                        candidates.push(candidate);
                    }
                    None => skipped.unread += 1,
                }
            }
        }
    }
    skipped.report(AgentSessionTool::Claude, discovery);
    candidates
}

fn codex_candidates(roots: &SessionRoots, discovery: &mut Discovery) -> Vec<Candidate> {
    let root = &roots.codex_home;
    let mut skipped = Skipped::default();
    let mut candidates = Vec::new();
    let mut any = false;
    for (folder, archived) in [("sessions", false), ("archived_sessions", true)] {
        let directory = root.join(folder);
        if !real_directory(&directory, &mut skipped) {
            continue;
        }
        any = true;
        for entry in walkdir::WalkDir::new(&directory)
            .follow_links(false)
            .min_depth(1)
            .max_depth(4)
            .sort_by_file_name()
        {
            let Ok(entry) = entry else {
                skipped.unread += 1;
                continue;
            };
            if entry.file_type().is_symlink() {
                skipped.links += usize::from(leads_elsewhere(root, entry.path()));
                continue;
            }
            if entry.file_type().is_dir() || !is_jsonl(entry.path()) {
                continue;
            }
            match jsonl_candidate(root, entry.path()) {
                Some(mut candidate) => {
                    candidate.archived = archived;
                    candidates.push(candidate);
                }
                None => skipped.unread += 1,
            }
        }
    }
    if any {
        discovery.present.push(AgentSessionTool::Codex);
    }
    skipped.report(AgentSessionTool::Codex, discovery);
    candidates
}

/// Claude's side folder `<folder>/<session>/` (subagents, tool results), and
/// whether all of it is listed: a link, a file too deep for a bundle or one
/// that cannot be read makes the listing partial.
fn claude_companions(
    root: &Path,
    main: &Path,
    limits: &InventoryLimits,
) -> (Vec<SessionFile>, bool) {
    // Claude names both after the session's UUID. Any other name, such as
    // `memory`, is a folder of the project's own.
    let Some(id) = main
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|id| uuid::Uuid::parse_str(id).is_ok())
    else {
        return (Vec::new(), true);
    };
    let side = main.with_file_name(id);
    let mut skipped = Skipped::default();
    if !real_directory(&side, &mut skipped) {
        return (Vec::new(), skipped.unread + skipped.links == 0);
    }
    let mut files = Vec::new();
    let mut whole = true;
    for entry in walkdir::WalkDir::new(&side)
        .follow_links(false)
        .min_depth(1)
        .max_depth(SIDE_DEPTH + 1)
        .sort_by_file_name()
    {
        let Ok(entry) = entry else {
            whole = false;
            continue;
        };
        let within = entry.depth() <= SIDE_DEPTH;
        if within && entry.file_type().is_dir() {
            continue;
        }
        if files.len() >= limits.max_companion_files {
            return (files, false);
        }
        let file = (within && entry.file_type().is_file())
            .then(|| side_file(root, &entry))
            .flatten();
        match file {
            Some(file) => files.push(file),
            None => whole = false,
        }
    }
    (files, whole)
}

fn side_file(root: &Path, entry: &walkdir::DirEntry) -> Option<SessionFile> {
    Some(SessionFile {
        path: entry.path().to_path_buf(),
        relative: relative_slash_path(root, entry.path())?,
        size: entry.metadata().ok()?.len(),
    })
}

/// The session id a file name states: Claude's `<id>.jsonl`, Codex's
/// `rollout-<time>-<id>.jsonl`.
fn id_from_name(tool: AgentSessionTool, main: &Path) -> String {
    let stem = main
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    match tool {
        AgentSessionTool::Claude => stem,
        AgentSessionTool::Codex => {
            if stem.len() >= 36 && stem.is_char_boundary(stem.len() - 36) {
                let tail = &stem[stem.len() - 36..];
                if tail.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                    return tail.to_string();
                }
            }
            stem
        }
    }
}

/// A session id may only be a plain token.
pub fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn read_session(
    roots: &SessionRoots,
    tool: AgentSessionTool,
    candidate: Candidate,
    limits: &InventoryLimits,
    budget: &mut Budget,
) -> DiscoveredSession {
    let root = roots.tool_root(tool);
    let mut files = vec![SessionFile {
        path: candidate.main.clone(),
        relative: candidate.relative.clone(),
        size: candidate.size,
    }];
    let mut whole = true;
    if tool == AgentSessionTool::Claude {
        let (side, all) = claude_companions(root, &candidate.main, limits);
        files.extend(side);
        whole = all;
    }
    let (facts, tail, issue) = if budget.remaining == 0 {
        budget.exhausted += 1;
        (HeadFacts::default(), None, Some(AgentSessionIssue::NotRead))
    } else {
        match read_windows(tool, &candidate.main, limits, budget) {
            Ok((facts, tail)) => {
                let issue = (facts.records == 0).then_some(AgentSessionIssue::NoRecords);
                (facts, tail, issue)
            }
            Err(_) => (
                HeadFacts::default(),
                None,
                Some(AgentSessionIssue::Unreadable),
            ),
        }
    };
    let name_id = id_from_name(tool, &candidate.main);
    // The file name is what a bundle and the tool itself address; a record
    // naming something else (a forked session) does not replace it.
    let session_id = if valid_session_id(&name_id) {
        name_id
    } else {
        facts
            .session_id
            .clone()
            .filter(|id| valid_session_id(id))
            .unwrap_or(name_id)
    };
    let dates_from_records = facts.started_at.is_some() || tail.is_some();
    let started_at = facts
        .started_at
        .or(candidate.created)
        .or(candidate.modified);
    let last_activity_at = tail.or(candidate.modified).or(started_at);
    DiscoveredSession {
        tool,
        key: session_key(tool, &candidate.relative),
        session_id,
        files,
        whole,
        cwd: facts
            .cwd
            .filter(|cwd| cwd.starts_with('/') || cwd.contains(":\\")),
        title: facts.title,
        started_at,
        last_activity_at,
        dates_from_records,
        modified: candidate.modified,
        archived: candidate.archived,
        issue,
        claude_folder: candidate.claude_folder,
    }
}

/// Head facts and the last record timestamp.
fn read_windows(
    tool: AgentSessionTool,
    path: &Path,
    limits: &InventoryLimits,
    budget: &mut Budget,
) -> std::io::Result<(HeadFacts, Option<u64>)> {
    let mut file = open_no_follow(path)?;
    let length = file.metadata()?.len();
    let first = limits.head_bytes.min(budget.remaining).min(length);
    let mut head = Vec::with_capacity(first as usize);
    (&mut file).take(first).read_to_end(&mut head)?;
    let mut facts = read_head(tool, &head, head.len() as u64 >= length);
    let extended = limits.extended_head_bytes.min(length);
    let incomplete = facts.title.is_none() || facts.cwd.is_none();
    if incomplete && (head.len() as u64) < extended {
        let more = (extended - head.len() as u64).min(budget.remaining.saturating_sub(first));
        (&mut file).take(more).read_to_end(&mut head)?;
        facts = read_head(tool, &head, head.len() as u64 >= length);
    }
    budget.remaining = budget.remaining.saturating_sub(head.len() as u64);
    let tail = if head.len() as u64 >= length {
        last_timestamp(&head, false)
    } else {
        let size = limits.tail_bytes.min(budget.remaining).min(length);
        let start = length - size;
        file.seek(SeekFrom::Start(start))?;
        let mut window = Vec::with_capacity(size as usize);
        (&mut file).take(size).read_to_end(&mut window)?;
        budget.remaining = budget.remaining.saturating_sub(window.len() as u64);
        last_timestamp(&window, start > 0)
    };
    Ok((facts, tail))
}

/// The display name for a project folder: its last component.
fn display_name(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(cwd)
        .to_string()
}

/// What the inventory adds from outside the session files: how long a tool
/// keeps them, and which ones neati holds a copy of (#588).
pub struct SessionCare<'a> {
    pub retention: &'a dyn Fn(AgentSessionTool) -> SessionRetention,
    pub kept: &'a dyn Fn(&DiscoveredSession) -> Option<KeptCopyState>,
    pub copies: Vec<KeptSession>,
}

/// The inventory the window and the CLI show: sessions grouped by project,
/// newest first, with totals per tool.
pub fn project_inventory(
    discovery: &Discovery,
    observed_at: u64,
    folder_state: &dyn Fn(&str) -> ProjectFolderState,
    care: &SessionCare<'_>,
) -> AgentSessionInventory {
    let mut groups: BTreeMap<String, AgentSessionProject> = BTreeMap::new();
    let mut states: BTreeMap<String, ProjectFolderState> = BTreeMap::new();
    for session in &discovery.sessions {
        let (group, cwd, name) = match (&session.cwd, &session.claude_folder) {
            (Some(cwd), _) => (format!("cwd:{cwd}"), Some(cwd.clone()), display_name(cwd)),
            (None, Some(folder)) => (format!("claude:{folder}"), None, folder.clone()),
            (None, None) => ("unknown".to_string(), None, "Unknown project".to_string()),
        };
        let folder = match &cwd {
            Some(cwd) => *states
                .entry(cwd.clone())
                .or_insert_with(|| folder_state(cwd)),
            None => ProjectFolderState::Unknown,
        };
        let project = groups
            .entry(group.clone())
            .or_insert_with(|| AgentSessionProject {
                key: crate::hash::sha256_hex(group.as_bytes())[..16].to_string(),
                cwd,
                display_name: name,
                folder,
                total_bytes: 0,
                last_activity_at: None,
                sessions: Vec::new(),
            });
        project.total_bytes = project.total_bytes.saturating_add(session.size_bytes());
        project.last_activity_at = project.last_activity_at.max(session.last_activity_at);
        project.sessions.push(AgentSessionSummary {
            key: session.key.clone(),
            tool: session.tool,
            session_id: session.session_id.clone(),
            cwd: session.cwd.clone(),
            title: session.title.clone(),
            started_at: session.started_at,
            last_activity_at: session.last_activity_at,
            dates_from_records: session.dates_from_records,
            size_bytes: session.size_bytes(),
            file_count: u32::try_from(session.files.len()).unwrap_or(u32::MAX),
            archived: session.archived,
            issue: session.issue,
            deleted_after: deleted_after(&(care.retention)(session.tool), session.modified),
            kept: (care.kept)(session),
        });
    }
    let mut projects: Vec<_> = groups.into_values().collect();
    for project in &mut projects {
        project.sessions.sort_by(|left, right| {
            right
                .last_activity_at
                .cmp(&left.last_activity_at)
                .then_with(|| left.session_id.cmp(&right.session_id))
        });
    }
    projects.sort_by(|left, right| {
        right
            .last_activity_at
            .cmp(&left.last_activity_at)
            .then_with(|| left.display_name.cmp(&right.display_name))
    });
    let tools = AgentSessionTool::ALL
        .into_iter()
        .map(|tool| {
            let sessions: Vec<_> = discovery
                .sessions
                .iter()
                .filter(|session| session.tool == tool)
                .collect();
            AgentSessionToolTotal {
                tool,
                present: discovery.present.contains(&tool),
                sessions: u32::try_from(sessions.len()).unwrap_or(u32::MAX),
                files: u32::try_from(
                    sessions
                        .iter()
                        .map(|session| session.files.len())
                        .sum::<usize>(),
                )
                .unwrap_or(u32::MAX),
                bytes: sessions
                    .iter()
                    .map(|session| session.size_bytes())
                    .fold(0u64, u64::saturating_add),
                retention: (care.retention)(tool),
            }
        })
        .collect();
    let mut reasons = discovery.reasons.clone();
    for tool in AgentSessionTool::ALL {
        let unreadable = discovery
            .sessions
            .iter()
            .filter(|session| {
                session.tool == tool
                    && matches!(
                        session.issue,
                        Some(AgentSessionIssue::Unreadable | AgentSessionIssue::NoRecords)
                    )
            })
            .count();
        if unreadable > 0 {
            reasons.push(format!(
                "{}: {unreadable} {} could not be read.",
                tool.label(),
                if unreadable == 1 {
                    "session"
                } else {
                    "sessions"
                }
            ));
        }
    }
    AgentSessionInventory {
        observed_at,
        projects,
        tools,
        kept_copies: care.copies.clone(),
        truncated: discovery.truncated,
        cancelled: discovery.cancelled,
        incomplete_reasons: reasons,
    }
}

/// Whether a recorded folder exists on this machine. A network location is
/// never checked.
pub fn native_folder_state(cwd: &str) -> ProjectFolderState {
    if !super::folder_may_be_checked(cwd) {
        return ProjectFolderState::Unknown;
    }
    if Path::new(cwd).is_dir() {
        ProjectFolderState::Present
    } else {
        ProjectFolderState::Missing
    }
}
