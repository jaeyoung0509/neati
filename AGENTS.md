# neati Engineering Guide

These instructions apply to the entire repository. Preserve the product and
safety conventions below when changing neati.

## Stack and commands

- Desktop shell: Tauri 2 on macOS, with Rust commands in `src-tauri/src`.
- UI: Svelte 5, TypeScript, Vite, and Tailwind CSS in `src`.
- Package manager: pnpm. Task runner: `just`.
- Use `pnpm install` for dependencies, `just dev` for the desktop dev loop, and
  `just dev-web` for browser-only UI work with mocked IPC.
- macOS `just release` and `just distribute` check the project-local Tauri CLI
  before stopping neati or removing build artifacts. Preserve that prerequisite
  ordering; missing dependencies require `pnpm install --frozen-lockfile`, never
  an automatic install or a global CLI fallback.
- `just build-fast` creates a debug `.app` bundle and `just run-fast` opens that
  bundle. Do not switch it back to launching the bare Mach-O binary; macOS only
  applies the configured Dock/Finder icon reliably to the application bundle.
- Before handing off a change, run `cargo check`, `cargo test`, `pnpm check`,
  `pnpm test -- --run`, and `pnpm build`. Use `just build-fast` to verify that
  the standalone debug binary embeds the current frontend.

## Issue, PR, and version workflow

- Read this root `AGENTS.md` and `DESIGN.md` before implementation. Preserve and
  update these tracked files when an approved workflow or design changes; do not
  replace them with session notes or create a competing lowercase `agents.md`.
- Start from the current `develop` on an issue-scoped `feature/<issue>-<slug>`
  branch. Implement, verify, push, then open a PR targeting `develop`. Never
  commit directly to `main` or `develop`, and merge only after explicit user
  approval. Keep related requests in one PR when the user asks for one review unit.
- Batch related issues into one PR to avoid a full CI run per issue. Link every
  included issue, keep changes reviewable, and finish local verification before
  pushing the batch. When the user explicitly authorizes a merge-after-CI
  workflow, merge only after all checks, including packaging, have passed.
- Keep at most three or four issue worktrees active at once. Store working Git
  repositories and recovery records outside disposable temporary directories,
  and do not copy large Cargo targets between worktrees. Preserve the PR,
  verification evidence and remote feature commit or recovery bundle before
  removing only completed worktrees and build outputs owned by the current task.
- Every PR that changes shipped behavior or assets (including UI, logos, icons,
  and packaging) includes one patch bump by default. Documentation-only changes
  may retain the version; record that decision in the PR. An explicit user
  version instruction takes precedence. Do not silently omit the version step.
- Read the starting version with `just version`. Run `just bump-patch` once per
  PR, after its scope is settled and before final build verification. Use
  `just bump-minor`, `just bump-major`, or `just set-version <version>` only when
  that version change is requested. Never edit individual version fields by hand.
- Include all synchronized outputs in the same PR: `package.json`, root
  `Cargo.toml` `[workspace.package]`, the three workspace entries in `Cargo.lock`,
  and `src-tauri/tauri.conf.json`. Member manifests continue to inherit the
  workspace version. Run `just check-version` before committing and handing off.
- Follow-up commits on the same PR do not each get another bump. Compare against
  the latest target branch before handoff; if another merged PR consumed the
  proposed version, synchronize with that target and choose its next patch using
  the same recipes. Preserve unrelated work and resolve version conflicts together.
- Rebuild after the final version or asset change. Run the checks in Stack and
  commands above and inspect the `.app` bundle's version and packaged icon.
  A build is not an installation: state whether the running/installed app was
  actually replaced. Do not publish a release or tag as part of a version bump.
- Screenshots in PRs are required only when the change actually affects the UI
  or visible assets. PRs with no UI changes do not need screenshots; backend,
  test, documentation, and workflow changes can use relevant checks as evidence.
- The PR description and final handoff must identify linked issues, the version
  transition (or documented no-bump reason), checks run and their results, visual
  evidence for UI/asset changes, and any unverified platform behavior. Report CI
  status separately from local checks; do not call a pending check successful.
- Brand changes start at `src-tauri/icons/neati-mark.svg` (silhouette) and
  `design/crew` (`node design/crew/bake.mjs logo` renders `neati-clay.png`). Run
  `pnpm icons:generate` and `pnpm icons:check`, inspect app/compact/template
  variants at real display sizes, and update the branding contract in
  `DESIGN.md`. Do not redesign protected native glass as part of a logo change.

## Crate boundary

- neati is a Cargo workspace. `crates/neati-core` owns product semantics,
  `crates/neati-platform` owns the platform layer behind narrow ports
  (environment probing, path resolution, process control, bounded child
  execution, system actions, atomic file replacement, Trash), and the
  `src-tauri` package (`neati-desktop`, library `neati_lib`, private binary `Neati`)
  owns the Tauri adapter. The version, edition, and MSRV are stated once in the
  root `Cargo.toml` `[workspace.package]` table and all members inherit them;
  `just check-version` and `just bump-patch` maintain that one copy.
- Native code that belongs to another bounded context stays with its owner:
  keychain credentials in `ai_providers::credentials`, handle-level deletion
  safety in `safety`, allocated-size measurement in `scanner::size`, and
  process/machine introspection in `metrics`, `power`, `dev_ports`,
  `process_owner`, and `diagnostics`. Moving one of those into
  `neati-platform` is its own change, not a boundary cleanup.
- `neati-core` must not depend on `tauri`, `tauri-build`, `tauri-plugin-*`,
  `windows-sys`, `security-framework`, or `rfd`, directly or transitively, and
  `neati-platform` must never reach `tauri`. Neither crate may depend on
  `neati-desktop`: dependencies point into the domain, never back out of it.
  `scripts/check_core_boundaries.cjs` enforces these boundaries from
  `cargo metadata`; run `just check-architecture` after adding or moving a
  dependency.
- Ask of every Rust file: would this still make sense if neati had a CLI
  instead of a Tauri window? Domain semantics say yes and belong in
  `neati-core`; native OS probing and OS API calls say yes and belong in
  `neati-platform`. A file that owns WebView IPC, tray or window lifecycle,
  capability grants, or desktop composition is the only one that stays in
  `src-tauri`.
- Domain authorization state is not a frontend contract. `DeletePlan` and
  `DeleteTarget` carry no `serde` or `specta` derives; an interface-facing
  shape is a separate projection under `neati_core::application::dto`.
- Do not restate a domain type in the desktop crate. `src-tauri/src/models`
  re-exports the core types by name so command modules keep one import root,
  and adds only the DTOs the desktop adapter produces itself.

## Tauri architecture

- Keep Tauri commands thin. Put scanning, cleanup, metrics, power management,
  and provider integrations in dedicated Rust modules and expose typed results.
- Keep `src-tauri/src/commands/mod.rs` as composition only. Add handlers to the
  closest domain module (`ai.rs`, `cleanup.rs`, or `system.rs`); dedicated
  storage workflows remain in `storage_commands.rs` as thin adapters over
  `services::StorageService`. `DesktopState` belongs in `state.rs`; the
  composition root (`src-tauri/src/composition`) builds it, `blocking.rs` owns
  worker execution and panic reporting, and `events/` owns every Tauri
  transport adapter. A command decodes IPC, calls one application service, and
  maps the typed result.
- Application services own the invariants their workflows depend on: the
  operation gate, the execution budgets, plan/inventory lifetimes, and the
  permanent-removal executor. A command adapts transport (a `Channel`, an opaque ID) and
  never acquires the gate, stores a plan, or edits backend state itself.
- Run blocking filesystem, process, and HTTP work through
  `tauri::async_runtime::spawn_blocking`. Use Tauri channels for operations that
  report progress over time.
- Every serialized `u64` or `Option<u64>` that crosses IPC must use the shared
  `ipc_numeric` serde adapter (`neati_core::ipc_numeric`, re-exported as
  `crate::ipc_numeric` in the desktop crate) plus a matching explicit Specta
  type annotation. Add a real model serialization regression test; never
  justify an unguarded integer with an assumed workstation-size bound.
- Lifecycle-owned registries such as cancellation handles must have a TTL and
  hard entry cap, recover poisoned locks where their state is disposable, and
  remove entries on success, cancellation, and error paths.
- Keep all `invoke` calls in `src/lib/utils/tauri.ts`. Dedicated storage-management workflows (Large Files Inspector and App Uninstaller) are the sanctioned exception: their native/browser-preview split lives in `src/lib/api/storage.ts` with selection via the shared `isTauri()` from `src/lib/api/index.ts`. Every other browser-previewed feature must have a deterministic mock guarded by `isTauri()`. See `docs/ARCHITECTURE.md` for the exact extension path.
- Register every application command in `src-tauri/build.rs` and grant it only to the windows that need it through `src-tauri/capabilities`. General destructive adapters belong to the main-window capability. The Quick Panel exposes direct cache cleanup through a narrow backend-owned command that derives eligible Safe and Rebuild targets from the current trusted scan. A partial scan may authorize its fully measured items; unknown locations never grant authority.
- Never read or expose OAuth credential files directly. Prefer an official CLI
  or API flow. Keep provider secrets in Rust, return only derived usage data,
  and use the OS keychain if persistence is introduced. Never log tokens.
- Claude Code usage (#531, owner direction November 29, 2026) comes only from
  the official CLI: `claude -p /usage --output-format json` with no session
  persistence, tools, MCP servers, setting sources or hooks, run from `/`
  under a timeout. neati never reads Claude's Keychain item or credential
  files, and an unreadable answer is a typed failure, never a percentage.
  Only when `/usage` states no limit, `claude auth status` is asked whether the
  CLI is signed out (#577); neati reads `loggedIn` and nothing else from it.
  Per account (#579, owner direction December 28, 2026): every extra Claude
  and Codex profile folder the person confirmed (`ai_tool_profiles`) is asked
  through the same official CLI and arguments with `CLAUDE_CONFIG_DIR` or
  `CODEX_HOME` set to that folder and inherited sign-in variables removed.
  The folder is validated again right before use and neati opens nothing in
  it. At most three accounts run at once, in the same collection, cache and
  single flight as the default account; there is no timer of their own. The
  provider's own fields stay the default account and extra ones are
  `AiProviderUsage.accounts`. One account's failure is its own typed status,
  its label comes from the person or the folder name, never from the account,
  and a profile change drops the cached usage. Other tools report none.
- Usage alerts (#536, owner direction November 29, 2026) are opt-in
  notifications (`NeatiSettings.usage_alerts`, off by default) from the
  cached usage snapshot only: a window at or above 90% (once per provider,
  window and reset time), the stated reset of a window last seen there
  (known from that time, never from a new reading), and a free limit reset
  expiring within a day. Only the desktop app checks, every 5 minutes,
  through `AiService::cached_usage_snapshot`; a check never starts a
  collection or a provider CLI, and the CLI never schedules. The rule is the
  pure `usage_alerts::decide::due`; sent keys and last-seen windows live in a
  bounded `usage-alerts.json`, and a missing or corrupt file reads as empty.
  Extra accounts (#579, owner direction December 28, 2026) follow the same
  rule with the account id in the key and its label in the text; a key without
  an account is the default account, and a removed account is not watched.
  Turning alerts on asks for notification permission; a refusal only
  silences them.
- The Cargo default feature must include `custom-protocol`; otherwise a binary
  built outside `tauri dev` opens a blank webview because the frontend is not
  embedded.
- Self-update is macOS-only and person-initiated: **Check now**, or once per
  launch when the opt-in `check_updates_on_launch` setting is on; never a
  timer. The WebView receives only an `UpdateCheck` and sends back the version
  it showed; URLs and signatures stay in `UpdateService`. Keep
  `requireSignedVersion` on and keep the release job failing without the
  updater key. See `docs/UPDATER.md`.
- Launch at login is one LaunchAgent neati owns
  (`~/Library/LaunchAgents/com.neati.desktop.login.plist`), written by
  `neati_platform::login_item`. The plist is the source of truth: the interface
  reads `get_launch_at_login`, never the legacy `launch_at_login` setting. Only
  an installed `.app` copy may register; build-tree and translocated copies
  report `unavailable`. The agent passes `--background`, and a start with that
  argument does not open the main window. Never follow or replace a link at the
  agent path.
- The first-run guide shows once (`onboarding_completed`), can be reopened from
  Settings, and must keep stating that cleaning is permanent removal.
- Create the tray icon once in Rust. The tray menu must include Open neati,
  Toggle Quick Panel, and Quit neati.
- Position the quick panel from the tray click coordinates, clamp it to the
  active display, and align its right edge beneath the menu-bar icon.
- Window labels are `main` and `quick`. Closing the quick panel hides it; it
  must not terminate the background app. Every frameless window needs an
  obvious keyboard-accessible close control.
- Persist user preferences as validated JSON in Tauri's app configuration
  directory. Missing fields must deserialize to safe defaults so upgrades do
  not discard existing settings. Reload preferences when the persistent quick
  window is activated because each webview owns a separate frontend store.
- Hidden quick panels must not poll metrics or invoke provider CLIs. Disk data
  refreshes once per activation, memory may poll only while visible, and AI
  provider snapshots use a bounded backend cache with manual refresh support.
- Quick Panel bounds follow saved layout and display changes, not streamed
  readings. Reserve configured provider/gauge slots, measure the shell's border
  box, serialize size calls and discard measurements from obsolete activations.
  `attachQuickPanel` owns every window listener and releases them all (#564);
  the cleanup and AI sections are their own components.
- Never expose arbitrary PID kill commands. Memory actions must resolve a fresh
  process snapshot from an allowlisted user-app group (including executables in
  installed `.app` bundles), protect system/terminal/neati processes, and
  offer graceful termination before force termination.
- Native app selection for Keep Awake starts in `/Applications`, reads
  `CFBundleExecutable`, and returns only the display name, executable name, and
  bundle path. Cancellation is a normal empty result, not an error.
- Windows native pickers must use static, non-interpolated PowerShell/COM
  scripts, explicitly decode UTF-8 output, and treat user cancellation as an
  empty result rather than an error.
- Declare a platform capability `available` only when that platform has an
  implementing adapter and a test on that platform exercises it. A feature
  without an adapter must report `unavailable` with a reason instead of a
  successful empty result, and a value that cannot be derived on a platform
  must never be synthesized from an adjacent one. Do not leave an unreferenced
  capability snapshot in the tree as a record of intent; either route
  `current()` through it or delete it. Signatures whose paths resolve under a
  platform-specific root must declare `platforms`.

## Command line and agent skill (#498)

- Ports and adapters: `src-tauri/src/cli` is a driving adapter that receives
  only `composition::ApplicationPorts` (`CleanUseCase`, `InsightQueries`). The
  one-button use case lives in `services/one_button_clean`, and its core
  (`mod.rs`, `ports.rs`, `selection.rs`) names no service, no Tauri and no
  stdout. Driven ports (`CacheCleanup`, `ProjectCleanup`) are adapted to
  services only in `adapters.rs` and bound only in `composition/interfaces.rs`.
  `tests/port_boundary_tests.rs` enforces this. A new interface gets a new
  driving adapter, and a new workflow gets a use case with its own ports; do
  not let a handler call a service. Keep one module per command family and do
  not grow `cli/mod.rs` beyond dispatch. See `docs/CLI.md`.
- `main.rs` hands arguments to `cli::run` first. Only a recognised command
  word is the CLI's; any other launch, including none and `--background`,
  starts the app unchanged.
- `CleanUseCase` removes only the one-button set: caches from
  `select_quick_clean_safe_candidates` through `reviewed_quick_clean_safe`,
  and the `developer_artifacts::preselection` set (build output, plus
  dependency stores when the person's rule is on) through a one-shot
  developer-artifact plan, and finished worktrees the person's worktree rule
  includes through `WorktreeService`. It never accepts a path. `--only`/`--skip`
  references narrow that set, and an unknown reference refuses the whole run.
  Without `--yes` it is a preview unless a person answers the terminal prompt;
  `--json` without `--yes` never removes.
- `neati ui` (#582) is the full-screen interface in `cli/ui`, built on ratatui.
  It receives `CleanUseCase` and `InsightQueries` only, takes no path, and
  removes nothing outside the one-button set. The confirmation is drawn from a
  frozen `CleanPreview` and `y` executes that same value, once; `state.rs` is
  pure and holds every rule about when that may happen. It refuses without a
  terminal on stdin and stdout. Nothing polls: the loop sleeps on one channel,
  and a one-second clock runs only during a scan or a removal. Every way out,
  including a panic and a signal, restores the terminal through `terminal.rs`.
  Show every state as text as well as colour, and pass every name from the disk
  through `text::clean`.
- Removal in reviewed workflows (Large Files, App Uninstaller, Temporary
  Folders, home Trash, Docker, local models, memory and port actions, Keep
  Awake) stays app-only until each gets its own CLI confirmation design in
  its own change. The CLI may list them read-only through `InsightQueries`.
- The CLI reads the app's settings. Its only write is `projects add|remove`,
  which refuses while another neati process runs and writes every other
  setting back unchanged. Unparsable settings refuse the run instead of
  falling back to defaults.
- The Quick Panel's Clean goes through `CleanUseCase` (#500):
  `preview_one_button_clean` holds the preview in `OneButtonSessions` (one-shot
  id, TTL, cap) and `execute_one_button_clean` runs exactly that preview.
  Both are granted to the quick window only. The panel must not re-derive
  eligibility in the frontend.
- Settings → Command line and agents reports where `neati` resolves and offers
  a link command to copy; the app never writes a PATH folder. Skill installs go
  through `services::command_line` and never replace a file neati did not
  write.
- `skills/neati/SKILL.md` is compiled into the binary and must keep teaching
  preview → explicit user approval → `clean --yes --only <refs>`, and that an
  agent never deletes neati's paths itself. `skill install` replaces only its
  own marked copy and never writes through a link.
- The `--json` contract is `neati.cli/1`, and its types belong to the CLI
  adapter, never to a use case. A breaking field change bumps the schema name
  and the skill in the same change.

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
- Stopping takes a person's answer for each leftover. Do not add a flag, a JSON
  path or a schedule that answers for them. Only shown processes are signalled,
  after the rule ran again on a fresh table, with `SIGTERM` and never by force.

## Agent sessions (#508, #509)

- The inventory (`agent_sessions/inventory.rs`) is read-only. It reads only
  bounded head and tail windows, never parses a whole transcript, never
  follows a link, and takes the home folder from the injected
  `PlatformEnvironment`. Only derived facts and the capped first-prompt title
  cross IPC. Titles and transcript text are never logged.
- Nothing in this context deletes or edits a session file in place. Export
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

## Sending files (#580)

- Off by default: nothing listens until a person starts a confirmed share. One
  share runs at a time, and stopping, expiry, a lost tunnel and quitting each
  end the listener and the tunnel. Keep the idle cost at zero.
- `services/file_share/desk.rs` (`ShareDesk`) owns the workflow and reaches the
  dialog, the network and the tunnel only through the ports in
  `src/file_share`. Rules live in `neati_core::domain::share`, sockets and the
  child process in `neati_platform::file_share`.
- The window submits one-shot ids and answers, never a path. Files are opened
  once, when picked; a request can only name an index into that list. No
  directory listing, uploads or link following.
- A public share binds loopback and goes through the `cloudflared` the person
  installed. neati never installs it, never reads a Cloudflare credential and
  offers only `brew install cloudflared` to copy and a link to Cloudflare's
  download page. Reaching the local network is
  a separate choice that binds this Mac's private address, never `0.0.0.0`.
- Both choices are confirmed with the file names, the audience and the expiry.
  A likely credential needs its own yes; report a kind and a count, never a
  value.
- Never log a token, file name, path or address of a share. Tests use loopback
  and a script named `cloudflared`; never open a real tunnel in a test.

## Platform environment and verification

- Platform facts have one source: `neati_platform::PlatformEnvironment` (built in
  `crates/neati-platform`). It is built
  once at the composition root (`src-tauri/src/composition`), handed to the
  application services through `DesktopState`, and passed to scanning, cleanup,
  metrics, container, and storage code as an argument.
  Modules must not read `std::env` for paths, drives, or tool locations, and
  must not construct `PlatformEnvironment::native()` themselves.
- Windows path semantics live in `neati_platform::path_algebra` as pure functions
  parameterized by `PathFlavor`. Add coverage there, not in a `#[cfg(windows)]`
  branch: a rule that only compiles on one platform is a rule only one runner
  checks. Ambiguous input (an 8.3 alias, a trailing dot or space, an
  alternate-data-stream colon) fails closed.
- `get_platform_context` is the interface's source for platform vocabulary
  (reveal label, recoverable-delete name, quick-panel surface, shortcut
  accelerator, log directory). Do not hardcode another platform's noun.
- Capability snapshots are exported as `src/lib/bindings/platform-capabilities.golden.json`
  by the ignored `tests::export_platform_capability_golden` test; frontend
  tests consume that file instead of a hand-written literal.
- Only `main.rs` sends the diagnostics log to the person's log folder
  (`diagnostics::use_person_log`); any other process that links the library
  writes to a temporary folder (#571). A scan logs one line per category and
  kind of gap, never one per location.
- `Neati --doctor` prints a de-identified environment fingerprint and a
  self-check table sharing its assertions with CI, and exits 1 when a check
  fails. Committed fixtures in `src-tauri/tests/fixtures/environments` are
  picked up automatically by `tests/environment_fixture_tests.rs`; a pasted
  report becomes a permanent case for the cost of a commit.
- A test must not be gated on an environment variable, must not return early in
  place of asserting, and must not accept every variant of the value it is
  handed. `src-tauri/tests/test_hygiene.rs` fails new instances and keeps
  documented exceptions in `tests/hygiene_allowlist.txt`.
- A test states the processes and tools it runs against (#563): integration
  tests use `tests/support/machine.rs` with `ScanEngine::scan_observing` and the
  `*_with_process_probe` entry points, and a fixture environment that names no
  tools uses `PlatformEnvironment::with_only_stated_tools`. A result must not
  depend on what the machine running the tests has open or installed.

## Svelte conventions

- Use Svelte 5 runes (`$state`, `$derived`) and typed component props. Avoid a
  local identifier named `state`, which is easy to confuse with the `$state`
  rune.
- Keep route views focused on composition. Shared controls belong in
  `src/lib/components`, stateful domain logic in `src/lib/stores`, and IPC types
  in `src/lib/models/types.ts`.
- An `onMount` callback must return cleanup synchronously. Start async work from
  inside it rather than making the callback itself async.
- Motion uses the shared `enter-*` utilities and duration tokens in
  `src/app.css`; see the Motion specification in `DESIGN.md` (#568). Leaving is
  immediate, a live reading changes in place, and no `animate-ping`/`pulse`.
- Icon-only buttons require an accessible label and tooltip. Preserve visible
  loading, empty, error, disabled, hover, and focus states.
- Do not duplicate backend business rules in the UI. Browser mocks should match
  the real command response shape, not become a second implementation.
- Name domain states and user-facing actions once at their owning boundary.
  Avoid message-substring branching and repeated magic strings or numeric
  thresholds when they express the same rule. Use typed reasons for decisions;
  keep copy in a presentation helper where several views share it. Extract a
  shared helper only after confirming the callers have the same semantics, and
  keep deliberately different limits or platform contracts separate.
- Turn a thrown value into text only with `describeError`
  (`src/lib/utils/errors.ts`, #553); it returns the bare message. Every wrapper
  in `src/lib/utils/tauri.ts` and every command needs a caller, or it is
  deleted together with its permission and mock (`ipcCallers.test.ts`, #551).
- A plan freezes the items it was made from when it is requested, and the
  confirmation lists those, never the live selection (#547, #556). Whether an
  item may be selected at all is the backend's answer (`reviewable`), not a
  status rule restated in a view.
- Keep browser-preview fixtures in domain files under `src/lib/api/mocks` and
  preserve exact top-level key parity with the native API via contract tests.
  Fixtures load on first use (`lazyPreviewApi`); never import one statically
  from code the packaged app runs.
- Main-window views other than Caches and Home load on
  first use (#540): list a new view in `src/routes/dashboard/dashboardViews.ts`,
  render it through `LazyView`, and never import it statically. `pnpm build`
  fails when a listed view has no chunk of its own or a chunk passes 500 KiB.
- Recurring store work must be owned by explicit subscribers. Use reference
  counting so one consumer cannot stop another, start no timer in constructors,
  and cover start/stop/idempotency with fake-timer tests.
- Text that shows for a while uses `TimedValue`, disposed with its component;
  a component does not call `setTimeout` itself (#566).

## CI boundaries

- Windows is paused by the owner (November 22, 2026, #445). The Windows Rust,
  Windows-target MSRV and Windows packaging jobs, and the Windows release
  build, run only when the repository variable `WINDOWS_SUPPORT` is `enabled`.
  Keep the job definitions and Windows source intact, do not treat a skipped
  Windows job as evidence, and do not claim Windows behaviour is verified while
  the pause is in effect. The rules below about Windows apply once re-enabled.
- Keep frontend typecheck, Vitest, binding drift, and Vite build in the shared
  frontend job. macOS and Windows Rust jobs run in parallel; packaging jobs may
  consume the verified frontend artifact only after their platform Rust job
  succeeds. Do not duplicate the frontend test suite in each platform job.
- Each platform Rust job runs `just check-architecture` alongside the format,
  lint, test, and check recipes. The crate boundary is a build invariant, not a
  review convention; do not move it behind a scheduled or advisory job.
- Packaging jobs use `.github/tauri.package-ci.json` to disable Tauri's frontend
  rebuild. Pass the file path to `--config`; do not inline JSON in workflow
  commands because PowerShell command forwarding strips nested quotes. The
  machine-wide NSIS variant is built from `.github/tauri.nsis-permachine.json`,
  which also disables the frontend rebuild.
- Release jobs fan out from one verified frontend artifact and fan in to one
  GitHub Release publisher. Only that publisher receives `contents: write`.
  Keep public artifact names stable and compute WinGet hashes from the final
  installer bytes. Generate and combine checksum manifests through
  `scripts/release_checksums.cjs` so every published file uses portable LF
  endings, then verify the combined manifest against the downloaded artifacts
  before publication. Never claim an unsigned build is signed; after SignPath
  approval, follow `CODE_SIGNING_POLICY.md` and verify Authenticode before
  checksum generation or publication.
- Documentation may not claim platform parity beyond what CI executes. A manual
  validation matrix must record each run's application version, OS build, and
  date, or be removed; an unexecuted matrix is a plan, not evidence.

## Permanent-removal policy — owner-approved #416 (October 9, 2026)

- All current deletion workflows permanently remove the exact authorized units:
  ordinary cleanup, owner caches, Large Files, App Uninstaller, Developer
  Artifacts, and explicit Temporary Folders review. Rebuild cost never selects
  Trash. Preview, observation-only entries and protected state remain unchanged.
- Permanent removal is irreversible; reviewed workflows name that consequence
  before execution. Preserve their explicit selection/confirmation boundaries.
- A confirmation names every unit it deletes and executes exactly those
  (#547): freeze the approved ids when the person is asked, never read the
  live selection afterwards, and never add a unit to a dialog that authorized
  something else, such as quitting apps. One result reports every part of a
  run with the backend's reasons for what it kept. Reviewed workflows keep the
  planned items in their store and list them with `PlanScopeList` (#561).
- An owner-provider item id is `<signature id>.<unit key>`. The rule is checked
  for every provider in `owner_providers::prepare` (#562); a provider does not
  repeat or relax it.
- Use the existing validated generic deleter or the identity-bound
  `neati_platform::RemovalBackend`, never an interpolated shell `rm -rf`.
  Tool/runtime operations retain their typed owner adapters and fixed arguments.
- Retain no-follow traversal, scope/identity/provenance checks, fresh owner/use
  checks after native inspection, bounded execution and one-shot plans.
  Partial removal cannot be rolled back; report the failure and preserve the
  remaining entries. Removed bytes are not a measured free-space delta.
- Trash vocabulary remains for the explicit home-Trash emptying action and
  historical results. New catalog entries cannot request Trash disposition.

## Cleanup safety invariants

- Follow `docs/CACHE_POLICY.md`: Apple user-cache payloads use the ordinary
  zero-day pipeline, with explicit owner routing and compiled-model protection.
  Scan estimates must exclude descendants of protected directories. Ordinary
  pruned user-cache/log payloads use exact macOS open-file checks at scan,
  planning and execution; explicit executable guards and inferred owners for
  other stores remain enforced.

- Container cache payloads and ordinary application logs also use zero-day
  retention, with bounded macOS open-file checks at scan, planning and execution.
  Unknown open-file state cannot authorize deletion. Chromium offline units are
  depth-two cache directories; origin metadata stays advisory and units are permanently removed after exact macOS unit-use checks; Windows retains the stopped-browser
  requirement until it has an open-file adapter. Owner command previews must cover their
  complete mutation scope, bind executable/candidate identity, and recheck it.

- Extended (formerly intensive) cache scanning is standard on supported platforms,
  not a user toggle. Legacy settings are normalized to enabled. The broader
  scope remains subject to age, process, structured-state, signature-scope and explicit
  cleanup authorization checks remain mandatory. Ready Homebrew downloads and
  Cargo registry archives use ordinary cleanup through their owner adapters;
  stateful provider operations retain review.

- Cleanup targets originate from registered TOML signatures. The planner must
  reject paths outside a signature's resolved scope.
- Delete plans remain private Rust values in the bounded plan store. The
  frontend submits only the current scan ID, selected item IDs, and then the
  opaque one-shot plan ID; it never supplies paths, strategies, or identities.
- Each Docker resource is its own cleanup unit, named by its own location
  (#569). Build cache and dangling images follow their `safe` catalog tier;
  unused tagged images and stopped containers always require confirmation, so
  one-button Clean never prunes them, and volumes stay manual.
- `Manual` is never a generic filesystem strategy. Stateful resources such as
  local models and Docker volumes require a typed adapter and explicit UX.
- Never delete a temporary root. Automatic temporary cleanup remains limited
  to known direct-child prefixes and minimum whole-tree inactivity. The separate
  Temporary Folders review may inventory bounded direct units of the stated
  user/shared roots without prefix-based permission. Nothing is preselected;
  its private one-shot plan binds exact scope, explicit source-loss and unknown-use
  consent, current-user ownership, no-follow identity checks and fresh usage.
  Positive use always blocks. This usage exception never extends to ordinary
  cleanup or generated-only Developer Artifacts.
- Do not follow symlinks. Apply blacklist, signature-scope, and TOCTOU checks
  before deletion and at every recursive entry. Fully measured, idle `Safe`
  and `Rebuild` caches are selected by default. Cleaning is an explicit user
  action without a mandatory cache review dialog; `Manual` is never selected
  for generic cleanup. Stateful provider operations retain their confirmation.
- `src-tauri/tests/accuracy_corpus_tests.rs` is the labelled accuracy corpus
  (#431): a fixture home whose files are `MustKeep` or `Regenerable`, run
  through the real scan, plan and execution. Preselected cleanup must remove
  no `MustKeep` file. The false-negative bytes and the "offered but refused"
  bytes are pinned in `baseline()`; a catalog or policy change that moves them
  updates the baseline and says why in the same commit. Add a row when a real
  layout is found that neati gets wrong in either direction.
- A unit that is already gone is done, not failed (#574): the planner leaves it
  out with `NotFound` and plans the rest, and execution counts it as neither
  failed nor skipped. `safety::is_already_absent` alone decides absence. A
  per-entry policy promises nothing about folders, so one that keeps a file is
  not an error; a folder authorized as a whole that remains still is.
- Add a regression test for every safety boundary change. Tests must use
  temporary fixtures and must never clean real user directories.
- Do not include nonexistent or zero-byte signature paths in scan results.
  Order cleanup candidates by reclaimable bytes unless the user chooses another
  explicit sort. `Rebuild` means deletable but re-downloadable/rebuildable;
  communicate the rebuild consequence without requiring a separate review.
- Tool-owned shared caches must use a backend-owned fixed-argument provider or
  remain advisory. `external_command` is never a filesystem-delete fallback;
  rediscover and validate the provider path immediately before mutation.
- A catalog root may select (`paths` with `*` or `{a,b}`); nothing else may.
  Selector syntax in an exclusion or a prefix is a load error, because a pattern
  that matches no name protects nothing. Expansion is bounded, sorted, and never
  descends through a link, and the planner re-derives a path's authorizing roots
  from the pattern instead of trusting the scan.
- An observation-only entry (`strategy = "manual"`) may name an OS-owned root,
  because it reports bytes and never removes them; a deletable entry may not.
- Discovery never implies deletion permission. A discovered unit is reported
  with its observed bytes and an eligibility state even when it is recent,
  policy-gated, advisory, or blocked; never drop it to keep a total tidy. Only
  `AutoCleanable` is pre-selected, and `selected_bytes <= cleanable_bytes <=
  observed_bytes` holds for every total the interface shows.
- A cleanup unit is the object a plan authorizes: the configured path, an
  enumerated child, or a selected subtree. A unit's `cleanable_bytes` is what
  removing it reclaims: either the whole unit or — for a
  `delete_stale_contents` unit — exactly the entries whose own age was
  evaluated and will be re-evaluated at execution. Never report an estimate
  whose entries another rule would then refuse. Evaluate a whole-tree policy
  through `AgeObservation::evaluate` and a per-entry one through
  `StaleEntryPolicy::allows`, so the scan and the guard cannot drift.
- Structured-state classification, process guards, and the running-owner fact
  are re-derived at execution: a database, a lock, a credential, a
  configuration file, a bundle, or an executable inside a pruned tree stays.
  A cache blocked by its owner-use policy is `reviewable` rather than automatic;
  exact-use policies do not infer busy payloads from app presence alone.
- Owner decision #350 (November 22, 2026): Xcode DerivedData and Xcode iOS
  DeviceSupport symbol sets are removable as build-output units.
  `OWNER_GUARDED_BUILD_OUTPUT` lists the reviewed signature ids; a listed
  signature gets `StructuredStatePolicy::OwnerGuardedBuildOutput` only while it
  is a `build_artifact` removed by `delete_contents` or `delete_directory` and
  names the processes that write it. That policy permits object files, libraries, built bundles, index
  databases and generated configuration inside the unit; a credential or a
  compiled Apple model still refuses the whole unit. The scan measures bundles
  as content only under the same policy, so the scan and the planner agree. Do
  not add an id without the same evidence, and do not relax the default
  policy to gain coverage. #480 lists the watchOS, tvOS, visionOS and macOS
  DeviceSupport folders on that evidence (the same Xcode layout and guard), and
  `RETAIN_NEWEST_VERSION` keeps the newest symbol set per platform folder: the
  scan reports it as `recent`, and the planner and the execution guard list the
  folder again through `scanner::retention::retention_of` before any removal.
- Generic cleanup never removes structured state: databases, their WAL/SHM
  companions, locks, credentials, configuration, bundles, and executables are
  refused by the planner and skipped by the execution guard. A provider that
  owns a disposable store needs its own adapter.

## Product and design

- Treat `DESIGN.md` as the visual contract. Reuse existing tokens and shared
  components before adding new one-off styles.
- Cleanup leads with ready bytes and a visible partial-scan qualification.
  Keep inspection reasons and access instructions in closed accessible details;
  category selection precedes the complete grouped item inventory. Compact guidance must
  not expand every diagnostic or imply that unknown estimates are zero.
- Keep copy concise and operational. For partial provider integrations, state
  precisely whether data is live, local, or manual instead of implying a quota
  is available.
- Keep unrelated user changes intact and avoid destructive Git commands.
- Navigation is Home, one section per crew member, and Settings (owner
  direction #579, December 27, 2026, superseding #519): Dusty/Caches,
  Bricks/Projects, Twig/Worktrees, Tally/Usage. The model lives in `SECTIONS`
  (`src/lib/utils/dashboardNavigation.ts`); a feature is a route in the section
  of the member whose job it is, shown as a tab, never in a More menu or as its
  own sidebar entry. Settings is one subject per page from
  `stores/settingsPage.svelte.ts`; add a setting to the page it belongs to and
  its search words to that page. Keep route ids stable so tray, Quick Panel and
  deep links keep working, and do not reintroduce sidebar order or visibility
  customization. Beta is presentation only (`dashboardStage`): it must not hide
  a view or gate a capability.
- The clay crew are baked strips (`design/crew`), never rendered in 3D at
  runtime, and move only for real work or under the pointer. Clay is for the
  crew only: other icons are line icons. A state is ink with one small mark,
  never a tinted box, and lists sit on the page without cards.
- The Quick Panel shows one line per item (name, ticks, number). Details belong
  in the hover card or the main window.
- Tool marks come from the bundled `toolLogos.json` through `ToolLogo`; record a
  new source and its licence in `docs/design/tool-logos.md`.

## Reviewed cleanup additions

- Owner direction #494 (November 22, 2026): one-button Clean includes verified
  compiler build outputs from saved project folders — Cargo `target`, Gradle
  `build` and project `.gradle`, Maven/sbt/Clojure `target`, CMake build,
  Swift `.build`, Zig cache, Stack/Cabal work, Elixir/Erlang `_build`, .NET
  `obj`. `developer_artifacts::preselection` preselects one only when its
  measurement is `Complete`, its ownership is `VerifiedGenerated`, and an exact
  open-file check proves the folder idle; `RemovalExecutor` repeats that check
  immediately before removal and refuses `InUse` or `Unknown`. Dependency
  stores (`node_modules`, Python environments, `vendor`, bundles, deps) are
  preselected only through the person's dependency rule below; Go module
  cache, Flutter tooling, framework outputs, Terraform and .NET `bin` are never
  preselected and stay reviewable. Do not widen `is_build_output` or
  `is_dependency_store` without the same evidence. The project-local caches kondo and npkill find
  (#479: Python tool caches, tox/nox, Turborepo, Angular, Nx, Unity, Unreal
  `Intermediate`/`DerivedDataCache`, Godot, Elm, `.cpcache`, Bloop, Metals) live
  in `developer_artifacts::project_caches`, need a direct marker (or, for the
  Python tool caches, a valid `CACHEDIR.TAG` inside), and are never
  preselected. `.ipynb_checkpoints` and Unreal `Saved` stay unrecognized.

- Owner direction #504 (November 24, 2026): cleanup rules in Settings
  (`NeatiSettings.cleanup_rules`) decide project leftovers in one-button
  Clean. `build_output_min_idle_days` (default `0`, the #494 behavior) keeps
  the build output of recently worked-on projects. The dependency-store rule
  defaults **off**; when the person turns it on, a dependency store joins the
  set only if its project has been inactive for the rule's period (7–365
  days), one of the ecosystem's lockfiles (`preselection::lockfiles`) sits in
  the project folder, its measurement is `Complete` and ownership
  `VerifiedGenerated`, and an exact open-file check proves it idle; the
  executor repeats that check for every build output and dependency store.
  Project activity (`developer_artifacts::activity`) is the newest of cheap
  metadata — the project folder, its direct children, their direct children
  outside artifact folders, Git's `index`/`HEAD` times and the time written
  in the last `logs/HEAD` entry (never the reflog's mtime, which `git gc`
  rewrites) — plus a
  running process whose working directory is inside the project. Unknown
  activity is never inactivity. Every artifact reports a typed
  `CleanInclusion` reason. A new rule that adds a kind of removal defaults off,
  and changing a default to on is an owner decision.

- Owner direction #505 (November 24, 2026): finished Git worktrees are a
  cleanup unit (`worktrees`, `WorktreeService`). Only linked worktrees of main
  checkouts found in saved project folders are reported, never the main
  worktree. A worktree is `Finished` only when it is present, inside the home
  folder, not protected, not locked, has no `.gitmodules`, `git status
  --porcelain --untracked-files=all` is empty (optional locks off), a detached
  commit is contained in another ref, no running process works inside it, its
  activity is older than the worktree rule's period, and an exact open-file
  check proves it idle. Every other state is reported and never removable.
  Removal re-derives all of it immediately before running fixed-argument
  `git worktree remove <path>` through the hardened `git_command`; `--force`,
  `rm -rf` and the generic deleter are never used for a checkout, and
  branches and commits are never touched. The worktree rule defaults **off**;
  with it off, finished worktrees are removed only through the Worktrees view's
  explicit selection and confirmation. Worktrees whose folders are gone are
  `Missing`; only the person's explicit "Forget N gone" action runs
  fixed-argument `git worktree prune` for the repositories that have them
  (#523), which removes Git's own records and keeps locked entries and branches.

- Owner direction #507 (November 24, 2026): Automatic Clean
  (`automatic_clean`) is a driving adapter that runs the one-button
  `CleanUseCase` (preview, then exactly that preview) on a schedule. It is off
  by default (`NeatiSettings.automatic_clean`), and turning it on asks for a
  confirmation that names permanent removal without a click. A run starts
  only when it is on, its interval (daily or weekly) has passed since the last
  run, the Mac is on AC power and the person has not used keyboard or mouse
  for 10 minutes (`neati_platform::input_idle`); unknown power or idleness
  waits. A run that removes nothing or fails still counts as the interval's
  run, so nothing retries in a loop; the conditions are checked again between
  the preview and removal, and a person who came back stops the run without
  counting it. Turning it on asks for notification permission so a run is
  always announced. Only the desktop app schedules checks (a
  15-minute timer that reads the setting); the CLI never does. It adds no
  selection rule of its own, and changing its default to on is an owner
  decision.

- Owner direction #537 (November 29, 2026): superseded Cargo build units are
  a reviewable trim of a kept `target` (`CargoStaleUnits`,
  `developer_artifacts::cargo_units`). Only the per-unit layout
  (`<profile>/build/<package>/<16-hex>`, `<profile>/incremental/<crate>-<hash>`)
  is recognized. A unit's last use is the newest access or modification time
  of its fingerprint files (incremental: of its direct entries); a unit is
  superseded when that trails the newest use in its profile by the rule's
  period, and unreadable use keeps it. The plan freezes each unit's relative
  path, identity and cutoff; execution re-derives the `target` scope,
  ownership and an exact open-file check of the whole `target`, then removes
  each unit through the identity-bound backend only while it is unlinked, the
  same folder and still unused since the cutoff. The `target` folder itself is
  never removed by a trim, and a whole `target` in the same plan or in Clean
  covers it. `cleanup_rules.stale_build_units` defaults **off**; changing that
  default is an owner decision.

- Project folder suggestions (#486, #506) are hints, never scan scope. Besides
  common home-relative names, the folders recent coding-agent sessions worked
  in are suggested (`agent_sessions::recent_working_directories`: the newest
  300 sessions per tool, a small head per file, only `cwd` kept). A session's
  directory maps to the parent of its nearest project root (the project
  itself when that parent is home); hidden folders, linked worktrees, gone or
  non-project folders and folders a saved folder covers are skipped. Adding a
  suggestion re-derives the suggestions, so the window cannot submit another
  path.

- Extra AI tool profiles (#451) are directories the person confirmed in
  Settings for Claude, Codex, Gemini/Antigravity, OpenCode or Cursor. They
  widen measurement only: `signatures::profiles` projects the ids listed in
  `PROFILE_SIGNATURES`, each of which must be observation-only (`manual` risk
  and strategy), onto the profile under an unregistered `@profile:` id, so no
  plan can name it. A profile must be a real, unlinked directory inside the
  home folder and not the default profile; at most eight are kept. Lookalike
  folder names are suggestions and never add a profile. Do not project a
  deletable entry, and do not add partial-name selectors to the catalog for
  this.

- Preserve the owner-operation scopes and compatibility limits in
  `docs/CLEANUP_362_SCOPE.md`. Mail Downloads and incomplete downloads are typed
  reviewed targets, never generic blacklist exceptions.
- CocoaPods 1.16.2's owner command removes `~/Library/Caches/CocoaPods/Pods`,
  including its internal Specs and VERSION, rather than the parent cache root.
  Standard user RubyGems repositories are derived from the reviewed absolute
  launcher and matched Ruby ABI; never inherit arbitrary gem/Bundler paths.
- Codex staging may carry internal relative links when the entire verified
  staging directory is permanently removed without dereferencing them. Absolute or
  escaping links are refused; activated runtimes stay observation-only.
- Home Trash emptying uses its separate private one-shot snapshot and bounded
  descriptor-based native adapter. Never add Trash bytes to cache candidates,
  preselect permanent removal, or extend this action to volume Trash.
- Paid macOS signing and privileged-helper cleanup are deferred by the owner
  (September 30, 2026). User-level cleanup and permission guidance proceed
  independently. Full Disk Access never implies administrator authority or
  deletion eligibility. Privileged system cleanup remains unavailable until the
  signed-helper prerequisites in `docs/PRIVILEGED_CLEANUP_ADR.md` are satisfied.

## Scan accounting and coverage

- Developer Artifact ownership is independently re-derived during discovery,
  planning and immediately before the whole-unit permanent removal. Git-tracked
  descendants, nested `.git` entries and deployment `*-keypair.json` names
  revoke authority; key contents are never inspected. An unfinished ownership
  probe cannot be treated as an incomplete byte measurement. Read-only index
  inspection uses the bounded platform adapter, sanitized routing, disabled
  hooks/fsmonitor and denied network/lazy-fetch protocols. Git queries receive
  private checksum-verified SHA-1 index copies and bounded configuration copies;
  live repository metadata is rebound rather than passed to the child.
  Split-index and non-SHA-1 layouts, unsupported file identities,
  ambiguous Unicode path equivalence and unverified metadata remain blocked.
  Default SvelteKit/Next outputs with direct bounded dependency evidence remain
  observation-only until their owner-use and mutation contracts are verified;
  unverified wrappers remain traversable and custom configuration never grants
  path authority.

- Excluded namespaces may be measured through the bounded coverage observer.
  Its synthetic IDs are unregistered and must never grant cleanup authority.
  Route a fully covered exact namespace to its dedicated owner; retain partial
  or unresolved overlap as an explicit range without suppressing owner actions.
- A batched open-file check (`open_files::observe_open_files_batch`, #581) may
  say idle only when every open file `lsof` names lies in one of its units;
  otherwise each unit is asked alone. `lsof` always runs with a UTF-8 character
  type, and a path it would escape is never batched.
- Applications move their caches between versions. `just catalog-drift` (#581)
  is the read-only check for it: cache folders no entry covers, entries whose
  folder is gone, helper processes a guard does not name. Its output names
  private folders and is never permission to add or remove anything.
- A physical overlap audit is observation only. Separate hard-link entries retain
  separate operations; uncertain physical contributions qualify the observed
  range and never become permission to mutate another path.
- Browser unit observations may use the shared scan pool, capped at four workers.
  Every unit still gets its own use verdict; planning and execution obtain fresh
  observations, including the final pre-mutation check.
- Developer-artifact measurement groups candidates by outermost project root
  (#540). Within a group, a candidate whose measurement ends in an exact
  project-use probe (framework output) runs alone and in order, before the
  rest; the others never probe use and are measured in parallel on the shared
  scan pool. Do not let anything else of a group run beside such a probe.
- A scan runs at most `SCAN_LANES` (4) of its steps at once (#575). Lanes are
  the scan's own threads and only coordinate; tree walks stay on the shared
  pool, and a lane is never a pool worker. Accumulate outcomes in catalog order
  and send events through `ScanEvents`; nothing reported may depend on timing.
- Owner-provider inventories run by a scan (#493) read the scan's process
  snapshot and batched open-file verdicts through `OwnerScanContext`, and run at
  most four at a time on the shared scan pool. Results keep catalog order and
  the serial cancellation rule. `prepare` and `execute` never receive the
  context and keep their live, fresh checks.
- Reviewed providers whose `prepare` matches a selection against a fresh store
  use `owner_providers::prepare` (#557). The helper owns only the order of the
  checks and how a refusal is recorded; each provider keeps its own store read,
  full predicate, root and wording. A provider whose units share one path must
  compare the unit key in the item id.

- Developer temporary observations cover allowlisted direct children of the
  platform-stated user and shared temporary roots. The exact default
  `node-compile-cache` namespace routes to its dedicated owner, without counting
  it again in the prefix observer. Only the recorded Node 26.7.0 arm64/V8-tag
  format under the current user's version group is actionable: bounded flat
  regular files, positive headers/checksums, ownership, permissions, three-day
  whole-unit inactivity and fresh owner/handle checks. Unknown versions/layouts,
  worktrees, upload/recovery artifacts and other temporary folders remain
  advisory or protected in automatic cleanup. Their separate explicit temporary
  review does not imply arbitrary `neati-*` or `codex-*` cleanup authority.

- Google Updater downloads authorize only the current-user `crx_cache` unit:
  its complete bounded index and matching non-executable CRX3/SHA-256 payloads,
  with ownership, no-link and fresh owner/handle checks, are permanently removed together.
  Unknown formats retain observed bytes without authority. OpenCode's actual
  XDG cache and the two registered code-signature clone namespaces remain
  observation-only; executable/offline dependencies are not generic cache.
