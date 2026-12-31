# Architecture rules

Part of the [engineering guide](../../AGENTS.md). Read before adding or moving Rust code, a command or a dependency. The long form is [Architecture](../ARCHITECTURE.md).

## Crate boundary

- neati is a Cargo workspace. `crates/neati-core` owns product semantics,
  `crates/neati-platform` owns the platform layer behind narrow ports
  (environment probing, path resolution, process control, bounded child
  execution, system actions, atomic file replacement, system dialogs, Trash emptying), and the
  `src-tauri` package (`neati-desktop`, library `neati_lib`, private binary `Neati`)
  owns the Tauri adapter. The version, edition, and MSRV are stated once in the
  root `Cargo.toml` `[workspace.package]` table and all members inherit them;
  `just check-version` and `just bump-patch` maintain that one copy.
- A service with more than seven dependencies takes one `…Deps` struct, so the
  composition root names each of them. State that must change together is one
  type (`ai_snapshots::SharedSnapshot`), not three handles passed side by side.
- `tests/port_boundary_tests.rs` keeps the Tauri API in `commands`, `events` and
  the shell files, and `PlatformEnvironment::native()` at the roots. Pass the
  environment on instead of adding a file to its list.
- Time and size have one definition each: `neati_platform::clock` for seconds
  since the epoch, `scanner::allocated_bytes` for what a file occupies. Do not
  write the arithmetic again.
- Native code that belongs to another bounded context stays with its owner:
  keychain credentials in `ai_providers::credentials`, handle-level deletion
  safety in `safety`, allocated-size measurement in `scanner::size`, and
  process/machine introspection in `metrics`, `power`, `dev_ports`,
  `process_owner`, and `diagnostics`. Moving one of those into
  `neati-platform` is its own change, not a boundary cleanup.
- A check that asks which programs run reads `process_list` and states the
  detail it needs. `sysinfo`'s plain refresh leaves command lines out, and one
  reading never tells CPU use: a rate needs two (`AgentActivityStore::cpu_percents`).
- Heat is `neati_platform::heat` for the system's verdict and
  `metrics::HeatSampler` for the chip's temperature (#624). Keep the whole
  `sysinfo::Components` list alive while reading from it: a sensor taken out of
  it ends the process when it is read again. Busy apps come from the memory
  pass; do not add a second pass over the processes.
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
- Call a command through the generated `commands` in `src/lib/api/native.ts`, with its wrapper in `src/lib/utils/tauri.ts`; never by its name in a string. Dedicated storage-management workflows (Large Files Inspector and App Uninstaller) are the sanctioned exception: their native/browser-preview split lives in `src/lib/api/storage.ts` with selection via the shared `isTauri()` from `src/lib/api/index.ts`. Every other browser-previewed feature must have a deterministic mock guarded by `isTauri()`. See `docs/ARCHITECTURE.md` for the exact extension path.
- Register every application command in `src-tauri/build.rs` and grant it only to the windows that need it through `src-tauri/capabilities`. General destructive adapters belong to the main-window capability. The Quick Panel exposes direct cache cleanup through a narrow backend-owned command that derives eligible Safe and Rebuild targets from the current trusted scan. A partial scan may authorize its fully measured items; unknown locations never grant authority.
- A child process never starts in the folder neati happens to run in: a
  project there could carry configuration that the tool runs.
  `neati_platform::subprocess` starts it in a neutral folder unless the caller
  names one; a child spawned elsewhere calls `leave_working_directory`.
- The Cargo default feature must include `custom-protocol`; otherwise a binary
  built outside `tauri dev` opens a blank webview because the frontend is not
  embedded.
- Declare a platform capability `available` only when that platform has an
  implementing adapter and a test on that platform exercises it. A feature
  without an adapter must report `unavailable` with a reason instead of a
  successful empty result, and a value that cannot be derived on a platform
  must never be synthesized from an adjacent one. Do not leave an unreferenced
  capability snapshot in the tree as a record of intent; either route
  `current()` through it or delete it. Signatures whose paths resolve under a
  platform-specific root must declare `platforms`.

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
