# neati command line and agent skill (#498)

`neati` runs from a terminal, and coding agents such as Claude Code and Codex
can drive it through the bundled skill.

## Ports and adapters

The CLI is a driving adapter. It calls interface-agnostic use cases through
ports and never calls a service directly.

```text
 driving adapters          driving ports              application core                 driven ports              driven adapters
 ────────────────          ─────────────              ────────────────                 ────────────              ───────────────
 cli/ (terminal,     ──▶   CleanUseCase       ──▶   OneButtonClean                ──▶  CacheCleanup     ──▶  ServiceCacheCleanup → CleanupService
 agents via skill)         InsightQueries            (scan both, choose, narrow,       ProjectCleanup   ──▶  ServiceProjectCleanup → StorageService
 commands/ (window,        ActivityPort ◀────────    execute, merge)
 future)                                             selection.rs (pure)
                                                     MachineInsights ─────────────────────────────────▶  System/Cleanup/AI services
```

The pieces live in these places:

- `services/ports.rs` defines `PortFuture`, `Activity` and `ActivityPort`.
  These are shared by every use case. No port names Tauri, a terminal or stdout.
- `services/one_button_clean/` holds the use case.
  - `ports.rs` has the driving port (`CleanUseCase`) and the driven ports
    (`CacheCleanup`, `ProjectCleanup`), with plain request and outcome types.
  - `selection.rs` names and narrows the set. It is pure.
  - `mod.rs` orchestrates the run.
  - `adapters.rs` is the only file that names a concrete service.
- `services/insights.rs` holds the read-only driving port (`InsightQueries`)
  and `MachineInsights`.
- `composition/interfaces.rs` is the only place a driven port is bound to an
  adapter. `application_ports(&DesktopState)` returns `ApplicationPorts`.
- `cli/context.rs` is the CLI's composition root. It reads the stored
  settings, builds `DesktopState` and keeps only `ApplicationPorts`.
- `cli/*` holds the handlers. They own the grammar, approval (`--yes` or a
  person answering the prompt), terminal progress (an `ActivityPort`) and the
  `neati.cli/1` JSON shapes. The JSON types live here, not in the use case, so
  the wire format cannot change by accident.

`src-tauri/tests/port_boundary_tests.rs` turns this into a build invariant.
It fails if:

- a CLI handler names `DesktopState` or a service,
- the use case core (`mod.rs`, `ports.rs`, `selection.rs`) names a service,
  Tauri or stdout, or
- a driven port is bound outside `composition/`.

The Quick Panel already uses this use case (#500). Two narrow commands serve
it:

- `preview_one_button_clean` holds a `CleanPreview` in `OneButtonSessions`
  behind an opaque one-shot id, with a 5-minute TTL and a cap of 4. It
  reuses the scan the panel just published while that scan is valid for
  cleanup.
- `execute_one_button_clean` runs exactly that preview, once.

The panel no longer re-derives which caches are cleanable. The dashboard's
Clean keeps its explicit per-item selection, because reviewable items need a
person's choice.

## Where the command comes from

The CLI is the app's own `Neati` executable. `main.rs` hands the arguments to
`cli::run` before Tauri starts. Only a recognised command word (`status`,
`scan`, `projects`, `clean`, `ui`, `ports`, `ai`, `history`, `doctor`, `skill`,
`sessions`, `leftovers`, `help`, `version`) is the CLI's. Any other launch is
the app's, including no arguments, the login item's `--background` and `--doctor`.

- With Homebrew, the cask links the executable onto `PATH` as `neati`.
- Without Homebrew, call `/Applications/neati.app/Contents/MacOS/Neati <command>`,
  or link it yourself.

The CLI is macOS-first. Windows release builds use the GUI subsystem and have no
console, and Windows support is paused (#445).

## Commands

| Command | Effect |
| --- | --- |
| `status` | Disk, memory pressure, last cleanup. Read-only |
| `scan [--all]` | Cache inventory with eligibility. Read-only |
| `projects [--folder PATH] [--all]` | Build output in saved project folders. Read-only |
| `projects add PATH` / `projects remove PATH` | Saves or forgets a project folder in the app's settings. Refuses while the app is open |
| `large-files [--min-size SIZE] [--root NAME] [--installers]` | Large files under the app's roots. Read-only |
| `apps` | Installed apps by size. Read-only |
| `docker` | Docker engine status and data. Read-only |
| `worktrees [--folder PATH]` | Linked Git worktrees in the project folders and whether each is finished (#505). Read-only |
| `clean` | Preview of the one-button Clean set. Read-only. Prints the command that removes exactly that list |
| `clean --yes [--only REF,…] [--skip REF,…]` | Permanently removes the set as it is now, or the part of it that is named |
| `ui` | A full-screen interface for a person: choose, confirm and clean the same set, and read AI usage and system readings (#582). Needs a terminal; has no `--json` |
| `ports` | Development listeners. Read-only; stopping stays in the app |
| `ai [--refresh]` | AI tool usage by account, derived data only |
| `ai open claude\|codex [--account NAME] [-- ARGUMENTS…]` | Starts the tool in this terminal as one of the accounts saved in Settings (#590). Has no `--json` |
| `history` | Completed cleanups as counts |
| `doctor` | `Neati --doctor` |
| `skill print` / `skill install` | The agent skill |
| `sessions` | Claude Code and Codex sessions by project. Read-only |
| `sessions export --out FILE [--only KEY,…] [--allow-secrets] [--allow-partial]` | Writes one new bundle file. Never replaces FILE |
| `sessions import FILE [--remap OLD=NEW]` | Verifies a bundle and adds its sessions. Never replaces a file |
| `sessions keep KEY…` | Copies sessions into neati's own folder before the tool deletes them (#588) |
| `leftovers` | Processes that ended Claude Code sessions left running. Read-only |
| `leftovers stop [--only PID,…]` | Asks the person at the terminal about each one, then asks it to exit |

`--json` prints one object with `"schema": "neati.cli/1"`. Progress goes to
stderr, and only when stderr is a terminal and `--quiet` is absent. The `kind` of
an item is a fixed value for scripts, such as `c make build`. Text output says what
the app says: "CMake build".

The one-button set follows the person's cleanup rules in Settings (#504):
build output of recently worked-on projects can be kept, and dependency
folders of inactive projects can be included. `projects --json` items carry
`clean_inclusion` (why an item is in the set or left for review) and, when a
rule needed it, `project_last_activity`. Both fields are additive; the schema
stays `neati.cli/1`. The CLI reads the rules and never changes them. A build
folder that holds files no build wrote is `holds_other_files`: it is left for the
app, which names them.

When the worktree rule is on, `clean` also lists finished worktrees with
`"source": "worktree"` and a `worktree:` reference; `--only`/`--skip` accept
those references like any other. Removing one runs `git worktree remove`
after every fact is checked again; the branch stays.

`ai` lists each selected tool's default account, then the extra Claude Code
and Codex accounts whose profile folders are saved in Settings (#579), as
`Claude Code · Work`. In `ai --json` a provider's own fields stay the default
account, and `accounts` holds the extra ones in settings order: `id`, `label`,
`connected`, `collection_status`, `status_message`, `windows` and
`subscription`. An account that could not be read has a status and no
windows. Each window says in `scope` what its limit stops: `{"kind":"account"}`
for the plan's own limits, `{"kind":"model","name":"…"}` for one model, and
`{"kind":"credits"}` for paid credits. Both fields are additive; the schema stays
`neati.cli/1`.

| Exit code | Meaning |
| --- | --- |
| 0 | Success. A preview counts as success |
| 1 | Failure, or something that was approved is still there, whole or in part |
| 2 | Usage error |

## What `clean` may remove

`clean` removes only what the app's Clean button would remove.

- **Caches** are the units `select_quick_clean_safe_candidates` returns from a
  fresh scan: `AutoCleanable`, with cleanable bytes, in a category the person
  enabled. They run through `CleanupService::reviewed_quick_clean_safe`, which
  re-derives every unit from the current scan.
- **Build output** is the set `developer_artifacts::preselection` marks: idle,
  complete, verified compiler output in saved project folders (#494). It runs
  through a one-shot `RemovalPlanner::from_developer_artifacts` plan. The
  executor asks the person's rules again and repeats the ownership and open-file
  checks right before each removal. When one unit contains another, only the
  outer one is listed, and it is removed whole.

A dry run is the default.

- Without `--yes`, nothing is removed. The one exception is a person at a
  terminal, where stdin and stderr are TTYs, `--json` is off and they answer
  the prompt.
- An agent, a pipe or `--json` without `--yes` always gets the preview.

`--only` and `--skip` take references from the same run's scan.

- A cache reference is its stable scan item id. It keeps the name of the folder,
  while `name` is the app's: `Orca` for `com.stablyai.orca` (#643).
- A project reference is `project:` plus 12 hex characters of the SHA-256 of
  its path. Developer-artifact ids are per scan.
- References only narrow the backend's set. A reference that is not in the set
  refuses the whole run before anything is removed. That covers a path, a
  reviewable item and a typo in `--skip`.
- A unit that is left out is never removed with another one. When it lies inside
  a unit that would be removed whole, the run refuses, names both and says which
  reference to skip as well.

## What a run reports

Every approved unit ends in exactly one way. With `--json` they are in `result`.

| | `result` | In text |
| --- | --- | --- |
| Gone | counted in `removed` | `Removed 3 items` |
| Partly gone | `partial[]` | `Partly removed` |
| Left alone, because a check said so | `skipped_items[]`, counted in `skipped` | `Left alone` |
| Could not be removed | `failed[]` | `Not removed` |

Each entry of a list has `ref`, `name` and `message`. A unit that something else
removed in the meantime is done and is in none of them. `reclaimed_bytes` adds up
what was really removed, a part included.

The CLI never accepts a path to remove. Reviewable, recent, advisory and
protected items are reported and left alone. The same goes for Large Files,
App Uninstaller, Temporary Folders, home Trash, Docker, local models, and
memory and port actions. Those keep the app's confirmation flows.

## The terminal interface (#582)

`neati ui` opens a full-screen view for a person at a terminal. It is built on
[ratatui](https://ratatui.rs) with the crossterm backend, and it is one more
driving adapter: `cli/ui/` receives `CleanUseCase` and `InsightQueries` and
nothing else. Agents and scripts keep using the commands above.

| Pane | What it shows |
| --- | --- |
| Clean | The one-button Clean set, grouped as Dusty (caches), Bricks (projects) and Twig (worktrees), largest first. The current row shows its full path and reference; the friend who owns its group stands above the list |
| Usage | Tally's AI tool usage, read-only. Opening it does what `neati ai` does; `r` does what `neati ai --refresh` does |
| System | Disk, memory, development servers and past cleanups, read-only |

| Key | Effect |
| --- | --- |
| `↑` `↓` or `k` `j`, PgUp PgDn, Home End or `g` `G` | Move |
| `1` `2` `3`, Tab, Shift-Tab, `←` `→` | Change pane |
| Space | Leave the current unit or group out, or put it back |
| `a` | Select everything, or nothing |
| Enter | Fold the current group to its summary line, or open it. A folded group stays in the run |
| `c` | Open the confirmation |
| `y` | In the confirmation only: remove the listed units |
| Esc, `n`, `q` | In the confirmation: go back, nothing is removed |
| `r` | Check again |
| `?` | Help |
| `q`, Ctrl-C | Leave |

Removal follows the rules of `clean`, with a person choosing on screen:

- Everything in the set starts selected, as in the app. What a person leaves
  out stays out when they check again, until they leave.
- `c` freezes the selection with `CleanPreview::narrowed_to`. The confirmation
  names every unit with its size and path, and `y` executes exactly that frozen
  preview, once, without another scan. An empty selection removes nothing.
- Enter never removes, and pasted text is ignored. `y` counts only after the
  confirmation has been on screen for half a second, and not while the window
  is smaller than 40×14, where the list could not be read.
- A list older than the five-minute scan window must be checked again first.
- A removal cannot be stopped partway. `q` or Ctrl-C leaves when it ends. A
  second Ctrl-C leaves at once (exit code 130) and says that the item in
  progress may be partly removed.
- Names from the disk are composed (NFC), and control characters and direction
  marks are replaced, so a name cannot drive the terminal or read as another.

The crew (#607) are 12×8 pixel drawings in `cli/ui/crew.rs`, two pixels to a
character, in windows of at least 60×22. They move only while a scan or a
removal runs: the friend whose part it is steps, and during a removal they stand
where the progress bar is with what is left ahead of them. Every such fact is
also written. They use the 256-colour palette; with `NO_COLOR` they are drawn in
the terminal's own colour with open eyes. While work runs and they are on
screen, the clock is 250 ms; otherwise it is one second, and with nothing
running there is none, so an open list draws nothing until a key is pressed.

The interface needs a terminal for both input and output. In a pipe, in CI or
with `TERM=dumb` it exits 1 and names `neati clean`, `neati status` and
`neati ai`. It uses the terminal's own colours and background, drops colour with
`NO_COLOR`, and writes every state as text as well.

It reads each pane when it is first opened and on `r`, never on a timer. While
nothing is running the process waits for a key. A one-second clock runs only
during a scan or a removal, for the elapsed time.

The terminal is given back on a normal exit, an error, a panic, Ctrl-C,
SIGINT, SIGTERM and SIGHUP. SIGKILL cannot be handled; `reset` repairs the
terminal after one.

## Leftover agent processes

`leftovers` runs through its own driving port, `LeftoverProcesses`
(`services/agent_leftovers.rs`). `agent_leftovers/` finds the processes. The
rule in `rule.rs` is pure and the native table is read in `processes.rs`.

**Evidence.** Claude Code [documents](https://code.claude.com/docs/en/env-vars)
the variables it sets for what it starts. neati reads only these and drops the
rest of the environment at once.

| Variable | Set on | Used for |
| --- | --- | --- |
| `CLAUDECODE=1` and `CLAUDE_CODE_SESSION_ID` | Commands, hooks, stdio MCP servers | Both are required, because IDE terminals carry only the first |
| `CLAUDE_PID` | Commands and hooks | Whether that exact session ended. A process that started later than the leftover is a reused PID |
| `CLAUDE_PROJECT_DIR` | MCP servers, which have no `CLAUDE_PID` | Which open sessions could still own the server |

A process is listed only when launchd adopted it, or adopted the wrapper shell
or marked process above it. Being adopted by launchd is never evidence on its
own. A background command of a session that is still open is not listed.

**Held.** These are listed with `"stoppable": false` and `held_because`:

- `agent_session`: a coding agent runs inside it.
- `session_may_be_running`: an open Claude Code session that started earlier
  may own it. Unknown folders count as a match.
- `terminal`: a process in it has a terminal, or that is unknown.
- `application`: a process in it runs from an app bundle.
- `protected`: neati, another person's process, or only processes on the
  shared protected list.

**Stopping.** `leftovers stop` asks about each leftover by itself. No flag answers for the
person, so an agent, a pipe and `--json` never stop anything. The service hands
out one-shot ids for the processes it showed and accepts nothing else. Right
before signalling, it reads the process table again and applies the rule again.
Only processes that were shown, with the same PID, start time and executable,
get `SIGTERM`. Shells are not signalled; they end when what they wait for ends.
neati waits up to 5 seconds and reports what is still running. There is no
forced stop.

**Limits.** macOS only. Only Claude Code is covered; processes of other agents
are not listed. macOS hides the environment of its own programs, such as
`/bin/sleep`, so those are found only below a marked process. A leftover can be
something the person wanted to keep, such as a server started with `nohup`.

## Agent sessions (#508, #509)

`sessions` runs through its own driving port, `SessionLibrary`
(`services/agent_sessions/ports.rs`). `AgentSessionLibrary` serves it from
`agent_sessions/`, with the home folder from the injected
`PlatformEnvironment`. The window uses the same port through `SessionDesk`,
which holds one-shot previews and opens the system file dialogs; the window
never submits a path.

- **Inventory.** Claude Code `~/.claude/projects/<folder>/<id>.jsonl` (plus
  the `<id>/` side folder of subagents and tool results) and Codex
  `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` and
  `~/.codex/archived_sessions`. Links are never followed. At most 5,000
  sessions per tool are listed, newest first (100,000 for an export or a copy).
  What a listing leaves out is in `incomplete_reasons`. Each file gives 64 KiB of head,
  growing to 1 MiB until a typed prompt and a project folder are found, and
  64 KiB of tail, within a 512 MiB budget for the whole inventory. An export, a
  copy and a deletion open the named sessions only, have no shared budget, and
  let a head grow to 32 MiB for a first prompt with pictures in it. A whole
  transcript is never parsed. The title is the first typed prompt, capped at
  120 characters.
  It is shown locally and never logged. A project folder that is gone is
  flagged. A network location (`/net`, `/Network`) is never checked.
- **Export.** `--only` takes inventory keys or session ids. An unknown or
  ambiguous reference refuses the whole export. Without `--only`, every
  session is exported. Sessions that a bundle cannot hold whole are named
  (`left_out` with `--json`): a session or folder that could not be read, a
  link out of the tool's folder, a name or folder no import would accept. What
  is too much for one bundle is refused before anything is written. Nothing is
  written then
  without `--allow-partial`, and the command exits 1. Every byte is checked for
  likely secrets first: private key blocks, `sk-ant-`, `sk-`, `ghp_`,
  `github_pat_`, `AKIA`, `xoxb-`/`xoxp-`. Findings are counts per kind. With
  findings and no `--allow-secrets`, nothing is written and the command exits 1.
- **Bundle.** A zip (`.neati-sessions`) holding each file byte for byte under
  `<tool>/<path relative to the tool folder>`, plus `manifest.json`: schema
  `neati.sessions/1`, the neati version, and for each session the tool, id,
  original `cwd`, and each file's relative path, size and SHA-256. No machine
  name or account is recorded. The file is written beside the destination,
  read back the way an import reads it, and moved into place without replacing
  anything.
- **Keep.** `sessions keep` writes one bundle per session into neati's own
  private folder and leaves the original alone. Keeping a session again reads
  its copy and the session: when they hold the same, nothing is written, and
  otherwise the earlier copy stays and another one is added. A session with
  files neati cannot list gets no copy. Deleting a session stays in the app.
- **Import.** The manifest and every checksum are verified before anything is
  written. Absolute paths, `..`, links, encrypted or unlisted entries and paths
  outside the tool's session layout are refused. Files go to this machine's
  session folders with the original layout, never through a link and never
  over an existing file; a collision is kept and reported.
  `--remap OLD=NEW` applies only when OLD is missing here and NEW exists. It
  rewrites every `cwd` field that is OLD or inside it, and nothing else. When
  one OLD is inside another, a path goes with the nearest, in any order. A
  Claude Code session also moves to the folder named after NEW: every
  character other than an ASCII letter or digit becomes `-`. That rule was
  checked against real folder names. A path that would give a folder name
  over 200 characters is refused, because that rule is not verified.

## Settings

The CLI reads `settings.json` from Tauri's configuration directory
(`~/Library/Application Support/com.neati.desktop` on macOS).

- The one write is `projects add|remove`. It refuses while another neati
  process is running, because the app keeps its own copy and would overwrite
  the change.
- An added folder must be an existing directory and pass
  `validate_saved_project_folders`.
- Every other setting is written back exactly as it was read, atomically.

- A missing file means defaults, as on a fresh install.
- A file that does not parse refuses the run. Defaults would drop the person's
  exclusions, and the app's repair path rewrites a file the app owns.

`--folder` adds project folders for one run only. They are validated with
`validate_saved_project_folders` and then by workspace registration, as saved
folders are.

## The agent skill

`skills/neati/SKILL.md` is compiled into the binary by
`services::command_line`, which both interfaces use.

**Settings → Command line and agents** in the app:

- shows whether `neati` resolves to this app on the stated PATH;
- offers a link command to copy (the app never edits a PATH folder);
- installs or updates the skill for Claude Code and Codex. The window never
  replaces a file neati did not write.

- `neati skill install` writes it to `~/.claude/skills/neati/SKILL.md`.
- `--target codex` writes to `~/.codex/skills/neati/SKILL.md`, and `--dir PATH`
  writes to `PATH/neati/SKILL.md`.
- It replaces only a file carrying the `neati-skill:` marker unless `--force`
  is given.
- It refuses when the skill folder or the file is a link.

The skill teaches a preview-first workflow:

1. Run `clean --json`.
2. Show the user the list and say the items are permanently removed.
3. Wait for an explicit yes.
4. Run `clean --yes --only <approved refs> --json`.

It also tells agents never to remove neati's paths themselves.

## Verification

Each layer is tested at its own boundary.

- **Use case** (`services/one_button_clean/tests.rs`) runs against fake driven
  ports.
  - The preview is exactly the backend set, and the units left for review are
    only reported.
  - An unknown reference refuses before any port removal, and so does a unit
    that was left out inside one that would go.
  - Execution submits only the chosen ids, each with its own scan.
  - Failures come back named by reference.
  - A source left out is never scanned.
- **Adapter** (`cli/tests.rs`) runs against a fake `CleanUseCase`.
  - `--json` without `--yes` never executes or prompts.
  - Without a person or `--yes`, nothing executes. A "no" executes nothing,
    and a "yes" executes once.
  - `--dry-run` never asks. A unit that is still there, whole or in part, exits
    1 and is named once.
  - The printed command holds exactly the references of the preview.
- **Composed** (`tests/one_button_clean_tests.rs`) runs through
  `application_ports` and the real services in a fixture home.
  - A preview removes nothing.
  - `--only` removes exactly one unit; the neighbouring caches and the
    browser's cookies stay.
  - A path or an unknown reference refuses.
- **Terminal interface** (`cli/ui/tests.rs`) runs the real loop and screens
  against fake ports and ratatui's `TestBackend`.
  - A cancelled confirmation executes nothing. A confirmed one executes once,
    with exactly the units it named.
  - Every unit appears in the confirmation, however long it is.
  - Screens hold from 1×1 to 200×60, with Korean names and with `NO_COLOR`.
- **Boundary**: `tests/port_boundary_tests.rs`.
- **Unit**: `selection.rs`, `args.rs`, `context.rs` and `skill.rs` test
  narrowing, the grammar, settings reading and skill installation.
