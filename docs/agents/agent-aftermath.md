# Agent sessions, leftovers and tasks

Part of the [engineering guide](../../AGENTS.md). Read before changing sessions, leftover processes, finishing a task or the growth record.

## Agent sessions (#508, #509)

- The inventory (`agent_sessions/inventory.rs`) is read-only. It reads only
  bounded head and tail windows, never parses a whole transcript, never
  follows a link, and takes the home folder from the injected
  `PlatformEnvironment`. Only derived facts and the capped first-prompt title
  cross IPC. Titles and transcript text are never logged.
- No session file is ever edited in place, and one is deleted only through the
  rules under Keeping and deleting. Export
  writes one new bundle and never replaces a file. Import verifies the
  manifest and every SHA-256 first, writes through no link, and keeps an
  existing file rather than replacing it. A remap rewrites `cwd` fields only.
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
- Delete takes one named session at a time, after a confirmation that says it is
  permanent. `ApprovedSession` freezes the files with their identity, size and
  date and looks again right before removal: an added, changed or linked file,
  recent work, an agent in the folder or a use neati cannot rule out refuses the
  whole deletion. Nothing is preselected, and Clean never reaches it.
- `retention.rs` reads one number, Claude Code's documented
  `cleanupPeriodDays`, and drops the rest of the settings file at once. An
  unreadable setting gives no date. Codex documents none, so nothing is said.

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
- Unknown facts hold a unit; they never free it. A held unit is listed with a
  typed reason and gets no id.
- Stopping takes a person's answer for what is stopped: each one at the
  terminal, the listed ones in the window. Do not add a flag, a JSON
  path or a schedule that answers for them. Only shown processes are signalled,
  after the rule ran again on a fresh table, with `SIGTERM` and never by force.
