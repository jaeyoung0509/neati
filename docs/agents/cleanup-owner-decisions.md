# Cleanup owner decisions and scan accounting

Part of the [engineering guide](../../AGENTS.md). Read with [Cleanup safety](cleanup-safety.md) before changing projects, worktrees, cleanup rules, Automatic Clean, AI tool profiles, the home Trash or how a scan counts bytes.

## Reviewed cleanup additions

- Owner direction #494 (November 22, 2026): one-button Clean includes verified
  compiler build outputs from saved project folders — Cargo `target`, Gradle
  `build` and project `.gradle`, Maven/sbt/Clojure `target`, CMake build,
  Swift `.build`, Zig cache, Stack/Cabal work, Elixir/Erlang `_build`, .NET
  `obj`. `developer_artifacts::preselection` preselects one only when its
  measurement is `Complete`, its ownership is `VerifiedGenerated`, a folder
  with an everyday name (`target`, `build`, `obj`) holds a trace of its build
  tool (`holds_build_output`), it holds nothing a build did not write, and an exact
  open-file check proves the folder idle; `RemovalExecutor` repeats that check
  immediately before removal and refuses `InUse` or `Unknown`.
  `developer_artifacts::by_hand` (#642) looks for what no build wrote: in doubt a
  file counts as the person's. Such a folder is `HoldsOtherFiles`, only the
  Projects page offers it, and its question names those files and wants its own
  yes for them. A file that turned up after the question stops the removal. Dependency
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
  running process whose working directory is inside the project. A folder
  that cannot be read, or more entries than the budget, makes the activity
  unknown. Unknown activity is never inactivity. Every artifact reports a typed
  `CleanInclusion` reason. Nobody reviews what the rules chose folder by folder,
  so the rules are asked again right before each removal (`preselection::Recheck`,
  #642): a rule that is off now, a lockfile that is gone or a project that is
  worked on again keeps the folder. Read when each project was last worked on
  before the first removal, because removing a folder looks like work in it. A
  new rule that adds a kind of removal defaults off, and changing a default to on
  is an owner decision.
- Clean in the window has two halves, caches and project folders (#642). Both
  plans are held before the person is asked and nothing is deleted until both
  are agreed. A project check that failed offers nothing, and a folder that was
  unticked is not ticked again by a later check while the window is open. A
  folder taken off the saved list takes its finds along, the last one too. A
  folder that changed since the scan stays and is named with its reason
  (`RemovalPlan.left_out`); the others still go. When all of them stay, nobody is
  asked and the page says why. Each folder that was ticked when Clean was pressed
  is in the question or named with its reason, also when a newer look no longer
  offers it. One that is gone is neither removed nor kept
  (`RemovalItemResult.already_gone`), but only while its project is still there:
  without it, a disk may just be disconnected. The question lists every file
  that no build wrote. `ProjectScans` keeps the last three scans, so
  a look at one folder does not take away the list another window is about to
  clean.

- Owner direction #505 (November 24, 2026): finished Git worktrees are a
  cleanup unit (`worktrees`, `WorktreeService`). Only linked worktrees of main
  checkouts found in saved project folders are reported, never the main
  worktree. A worktree is `Finished` only when it is present, inside the home
  folder, not protected, not locked, has no `.gitmodules`, `git status
  --porcelain --untracked-files=all` is empty (optional locks off), no file
  present is one Git was told to skip (`git::index_flags`), a detached
  commit is contained in another ref, no running process works inside it, its
  activity is older than the worktree rule's period, and an exact open-file
  check proves it idle. Every other state is reported and never removable.
  Removal re-derives all of it immediately before running fixed-argument
  `git worktree remove <path>` through the hardened `git_command`; `--force`,
  `rm -rf` and the generic deleter are never used for a checkout, and
  branches and commits are never touched. `git worktree remove` also deletes
  files Git ignores, so those that exist only in the checkout (not rebuilt by a
  tool, not identical in the main checkout) are named in the question, keep the
  worktree out of one-button Clean, and stop a removal agreed to before they
  existed or before they changed. The name of a folder proves nothing: a file no
  build wrote is named in `target` or `build` too (`developer_artifacts::by_hand`,
  #642), and so is a clone among installed packages, whose commits may be nowhere
  else. Only what Mix clones by itself, on no branch and without a commit of
  anybody here, is a package like the others. Only a folder that is not there any
  more was removed. Git refuses with exit code 128 before it deletes anything;
  after every other failure it stopped midway (`RemovalError::Stopped`), and such a
  checkout is never called unchanged. The worktree rule defaults **off**; with it
  off, finished worktrees are removed only through the Worktrees view's explicit
  selection and confirmation. Worktrees whose folders are gone are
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
  path. Home and Worktrees show the first suggestion while no folder is saved
  (#597); nothing is saved or scanned until the person presses Add.
- A link inside a dependency store or build output counts as itself, is never
  followed, and does not make the measurement incomplete (#596); removal takes
  the link and leaves its target. An artifact folder that is itself a link is
  refused.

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
- A project scan reads the use of every project with framework output in one
  batch (`ProjectUse`, #602) after discovery and before the first measurement,
  so neati's own reads cannot look like use. Every candidate is then measured
  in parallel on the shared scan pool (superseding the #540 groups). Do not
  start a measurement before that read ends. An unknown answer is never idle,
  and planning and execution keep their fresh single-project probe.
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
