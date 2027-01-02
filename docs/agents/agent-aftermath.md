# Agent sessions, leftovers and tasks

Part of the [engineering guide](../../AGENTS.md). Read before changing sessions, leftover processes, finishing a task or the growth record.

## Agent sessions (#508, #509)

- The inventory (`agent_sessions/inventory.rs`) is read-only. It reads only
  bounded head and tail windows, never parses a whole transcript, never
  follows a link, and takes the home folder from the injected
  `PlatformEnvironment`. Only derived facts and the capped first-prompt title
  cross IPC. Titles and transcript text are never logged.
- What a listing leaves out is part of it. `Discovery::missing` names sessions
  over the cap, folders that could not be read and links that lead out of the
  tool's folder; `DiscoveredSession::whole` is false when one file of a session
  is not listed. Never drop a read error: an unread folder is not an empty one.
- No session file is ever edited in place, and one is deleted only through the
  rules under Keeping and deleting. Export
  writes one new bundle and never replaces a file. Import verifies the
  manifest and every SHA-256 first, writes through no link, and keeps an
  existing file rather than replacing it. A remap rewrites `cwd` fields only.
  Of several moved folders the one nearest to a path decides, so the order they
  were given in never matters.
- Export and import go by one rule for names, depths and sizes
  (`bundle::unfit`, `check_export_shape`), asked before anything is written, and
  a bundle gets its name only after it was read back as an import reads it.
- The inventory has one read budget for the whole list; an export, a copy and a
  deletion have none. `discover_named` opens the named sessions only, so what
  was read before a session never decides whether its project folder is known. A
  session that could not be read is not exported without it. Bundles of neati
  0.3.175 and earlier can lack the folder: `fill_folders` takes it from the
  session's own records, and one that stays unknown is imported unchanged.
- "Every session" means every one. What a bundle cannot hold is named, and
  nothing is written without `--allow-partial`. A session somebody named is
  never left out: it refuses the export.
- A bundle is somebody else's text that agents will read as the person's own.
  A Claude session in it is named by a UUID, or is one `agent-<id>.jsonl` file
  that older versions wrote, so it can never land in a project's `memory`. Its
  version, its total size and the length of a line are
  bounded. The review lists every project that gets sessions and names a
  Claude folder that is not the recorded project's; a checksum says nothing
  about the sender. A recorded folder on a network place is never looked at.
- Secrets are reported as counts per kind, never values. A bundle with
  findings needs explicit confirmation in the window or `--allow-secrets` in
  the CLI.
- No network. Moving a bundle is the person's choice.
- The CLI and the window reach the context only through the `SessionLibrary`
  port. The window's `SessionDesk` holds one-shot previews and opens the system
  dialogs, so the window never submits a path. `NativeBundlePicker` and
  `AgentSessionLibrary` are bound only in `composition/interfaces.rs`.

## Keeping and deleting a conversation (#588)

- `keep` copies a session into neati's own private folder as an ordinary
  verified bundle. The tool's file is not touched. The CLI may keep and only
  the window may delete.
- What is called restorable can be restored in full. A copy is current only when
  it holds every file of the session as it is now, side files too: the session's
  own file does not change when they do. A list goes by names, sizes and dates
  (`KeptCopies::states`). Keeping and the delete question read the copy and the
  session and compare checksums (`KeptCopies::proven`). A copy that cannot be
  read counts as none, and a session that is not listed whole gets no copy.
- Only a missing file says that an original is gone. A list leaves out sessions
  that are there. Codex moves a session it archives, so its file is looked for in
  both places (`inventory::places`).
- A copy belongs to a session by the tool and the session's id, never by the path:
  an archived session, or one in another project's folder, is still the one it was
  made of. Files are compared by the part of their path that stays
  (`inventory::lasting_name`), and keeping asks every copy of the session before
  it writes another one.
- Restoring asks about the one session it brings back. The warning about files
  from somebody else belongs to an import. The view asks one question at a time,
  also while a bundle is still being checked, and whatever is read in full before
  a question can be stopped.
- The copy a delete question names is frozen with the files. When it changed or
  is gone, nothing is deleted.
- Delete takes one named session at a time, after a confirmation that says it is
  permanent. `ApprovedSession` freezes the files with their identity, size and
  date and looks again right before removal: an added, changed or linked file,
  recent work, an agent in the folder or a use neati cannot rule out refuses the
  whole deletion. Nothing is preselected, and Clean never reaches it.
- `retention.rs` reads one number, Claude Code's documented
  `cleanupPeriodDays`, and drops the rest of the settings file at once. An
  unreadable setting gives no date. Codex documents none, so nothing is said.

## Agents that wait for the person (#613)

- Only an agent's own hook says that it waits. neati never infers it from CPU
  use, a transcript or a window, and it reads no message.
- `agent_activity::hooks` adds the hook, and only after the person confirmed a
  dialog that names the file. It writes to `~/.claude/settings.json` and
  `~/.codex/hooks.json` (and those of added accounts), keeps every other key,
  its order and the permissions, and takes out exactly what it added. A file
  that is not plain JSON is left alone and never quoted in an error.
- Only an installed app registers its path (`login_item::is_installed_app`).
- The hook starts `Neati agent-event <tool> <pid>`. That command prints nothing
  and always exits 0: output would join the prompt, and a failure can block the
  agent. Of the hook's JSON it reads the event, session id, folder, transcript
  path and notification type. Prompt, answer and message text never leave it;
  `the_prompt_and_the_answer_never_leave_the_command` keeps that so.
- It reaches the app through one Unix socket in neati's own folder (owner only,
  no port). Anything the app reads there is checked again: another program of
  this person may write to it.
- `neati_core::domain::agent_waits` decides who waits. The list lives in memory
  only. A question ends with the next prompt, later activity in the transcript
  (its modification time, never its content) or the end of the process.
- Hook only the events the list needs. `PreToolUse` and `PostToolUse` would
  start a process for every tool call.
- **Open** brings forward the app the agent runs in, found from its parents.

## Finishing a task (#591)

- `TaskFinish` only composes the leftover, session and worktree ports, each with
  its own fresh checks. The order is stop, keep, remove, and a failed step ends
  the run, so the folder never goes after something was not saved.
- One review names exact units and one answer uses it once. The branch and the
  conversations are never deleted here.
- Finish keeps the worktree rules of #505, including the inactive period.
  Relaxing it for an explicit Finish is an owner decision.

## What filled the disk (#589)

- `disk_growth` adds one record per day to `disk-growth.json`, only from a
  complete scan that ran anyway: free space and sizes by catalog id, never a
  path or a file name. It starts no scan and has no timer.
- A location that was not measured in full is left out, so it can never become a
  growth claim. Growth is information and never makes anything removable.

## Leftover agent processes

- `agent_leftovers` finds processes an ended Claude Code session left running.
  `rule.rs` is pure and decides everything; `processes.rs` reads the native
  table and reduces environments and command lines to the documented session
  marks and a package or script name. Neither is ever returned or logged.
- Evidence is `CLAUDECODE` with `CLAUDE_CODE_SESSION_ID`, plus an ended
  `CLAUDE_PID` or, for MCP servers, no open session that could own it. A name,
  an age or launchd as parent is never evidence. Add another agent only with
  documented or verified marks of its own.
- A unit is each marked process with everything below it, and the shells around
  them. Another job of the same shell is not part of it: it has no marks, or
  macOS hides them, so neati cannot say whose it is. It is never signalled or
  counted, it still holds the unit when it is an agent or has a terminal, and it
  keeps the folder when a task is finished. The shells stay for it.
- Unknown facts hold a unit; they never free it. A held unit is listed with a
  typed reason and gets no id.
- Stopping takes a person's answer for what is stopped: each one at the
  terminal, the listed ones in the window. Do not add a flag, a JSON
  path or a schedule that answers for them. Only shown processes are signalled,
  after the rule ran again on a fresh table, with `SIGTERM` and never by force.
