<p align="center">
  <img src="src-tauri/icons/neati-clay.png" width="128" height="128" alt="neati logo: a clay letter n with two eyes" />
</p>

<h1 align="center">neati</h1>

<p align="center"><b>Your coding agents finished. neati cleans up after them.</b><br />
Caches, build output, forgotten worktrees and running-out limits, handled by a crew of four on your Mac.</p>

<p align="center">
  <img src="docs/media/neati-intro.webp" width="800" alt="Animation: a messy room full of cache dust, crates of build output, stray branches and scattered counters. Four small clay characters vacuum, carry, prune and count until the room is tidy and the word neati remains." />
</p>

```bash
brew install --cask jaeyoung0509/neati/neati
```

| | Who | What they look after |
| --- | --- | --- |
| **Dusty** | Caches | What tools can download again: caches, containers, local models, temporary folders |
| **Bricks** | Apps & projects | Uninstalling and updating apps, what opens at login, build output and dependencies, large files |
| **Twig** | Worktrees | Finished Git worktrees, agent sessions |
| **Tally** | Usage | Limits of every AI account side by side, this Mac, disks, ports |
| **Hoot** | Keep awake | A timer, the apps you pick, and work that goes on with the lid closed |

neati helps identify reclaimable caches created by AI tools, compilers, package
managers, containers, and local model runtimes. Cleanup candidates are classified
before deletion, and credentials, configuration, source code, and user documents
remain outside the cleanup boundary.

## Features

**Home** shows your free space, what the crew found and one button that cleans
it all after you review it. The five sections above hold everything else, and
**Settings** is searchable.

Containers, Models, Ports and the AI views are labelled **Beta**: they work, but
their data depends on tools neati only observes and may be incomplete.

### After the coding agents

Developing with coding agents leaves things behind: build output and
dependencies in projects nobody opens any more, a Git worktree per task, and
session records spread over each tool's folder. neati reclaims what can be
recreated and keeps what cannot:

- **Cleanup rules** (Settings): keep build output of projects you worked on
  recently, and, if you turn it on, include `node_modules`, Python
  environments and other dependency folders of projects you have not touched
  for a while, only when a lockfile can reinstall them. Every project item says
  why it is in Clean or not.
- **Finished worktrees** (Worktrees): worktrees whose work is committed
  and on a branch, that nothing uses, are removed through `git worktree
  remove`. Branches and commits stay. Worktrees with uncommitted or untracked
  files are never touched.
- **Automatic Clean** (Settings, off by default): the same Clean, daily or
  weekly, only on AC power while you are away from the Mac.
- **Agent sessions** (Worktrees → Sessions): Claude Code and Codex sessions by
  project. Export them to one bundle with checksums and a secret check, and
  import them on another Mac; nothing is ever overwritten or deleted.
- **Project folders** are suggested from where your agents actually worked.

New removal rules start off; you turn each on.

What those sections cover:

- Storage cleanup for Claude Code, Cursor, Antigravity (and legacy Gemini CLI caches), Codex,
  OpenCode, Cargo, Go, Node.js, Python, Xcode, Docker, and related tools.
- Home with free space, CPU, memory and disk readings, and Keep Awake.
- Explicit `Safe`, `Rebuild`, and `Manual` cleanup tiers. Fully measured, idle
  `Safe` and `Rebuild` items are selected by default; `Manual` items never are.
  Cleanup permanently removes the selected units; it does not move them to the
  Trash.
- Extended cache scanning for third-party application caches and logs is
  standard on supported platforms, not a toggle. It keeps Apple/system
  namespaces, in-use and recent data, settings, credentials, and user files
  outside the cleanup boundary.
- Developer Artifacts scans selected workspaces for generated build output and
  dependencies. Partial measurements remain explicit and cleanup requires review.
- A bounded Large Files inspector for approved user-content folders and an
  installed-application inspector with reviewed permanent deletion.
- App updates in one place: which installed apps have a newer version, and the
  one step that updates each. Homebrew apps update from neati after you confirm.
- What opens at login, with who made it and a switch to turn it off. Turning an
  item off deletes nothing.
- Disk and local-model views with size, location, and modification details.
- A Performance page with local CPU, memory and battery details. CPU is the
  system-wide share of all logical cores busy over the sampling window, and
  warm-up, stale, unavailable and failed readings are named rather than drawn as
  zero. The heat state macOS reports and the chip's temperature stand beside it,
  with the apps that keep the processor busy; Home names the first app under
  each gauge and lists the rest when you point at it. Memory pressure leads and stays distinct from the used ratio. Battery
  shows a proportional 2D outline with the actual charge state, and the row
  disappears on a Mac without a battery.
- Memory pressure, compression, swap, and per-application usage. Installed user
  apps can be quit normally or force quit after confirmation; system processes,
  terminals, and neati remain protected.
- A dedicated Ports page that identifies current-user TCP listeners
  such as Vite, Next.js, agent-browser, and Chrome for Testing, shows their
  project and network exposure, and can release one exact verified listener
  without terminating unrelated browsers, Node.js, or runtime processes.
- A local Projects cockpit that groups supported AI CLI processes by canonical
  repository/worktree identity. Process-only evidence is labelled honestly,
  inaccessible contexts stay Unassigned, and PID, argv, prompts, transcripts,
  and credentials never cross into the WebView. Identity paths are masked to
  `~/…` or a basename; features whose purpose is to display a location (Storage,
  Developer Artifacts, Large Files, and App Uninstaller) are explicit exceptions
  that may show an absolute path the user selected or already owns.
- AI usage for Claude Code, Codex, Antigravity, OpenCode and OpenRouter, with
  every limit and reset time, and several accounts of one tool shown together.
  Providers without an external usage API are clearly marked as manual.
- AI Control Center: provenance-aware usage tracking, local budget alerts,
  advisory resource policy, and bounded project safety inspection. Provider
  availability and live, local, or manual data are identified in the interface.
- A configurable menu-bar panel. Cleanup, CPU, memory, battery, disk, storage
  categories, AI &amp; agents, and Keep Awake sections can be shown, hidden, and
  reordered; the panel keeps one fixed header and footer with a single scrolling
  region. The panel is 400 px wide and adapts its height to content, from
  300 to 740 px within the current display’s work area. Cleanup uses one compact
  status and one contextual action; detailed explanations stay in Storage.
- Native Liquid Glass on macOS 26 and later, with vibrancy on older macOS.
  Light, Dark, and System preferences also control the native material. Reduced
  transparency uses opaque chrome; Windows keeps its own opaque adapter.
- Real marks for the tools neati names, bundled with the app and never fetched
  at runtime. Sources and licences are in
  [docs/design/tool-logos.md](docs/design/tool-logos.md). A tool without a mark
  gets its first letter on a colour of its own.
- Native Keep Awake rules for selected applications and manual timers.
- Work that goes on with the lid closed, for when you are on the move: Claude,
  ChatGPT and coding agents keep going until they are done, the battery or the
  chip temperature reaches the limit you set, or the internet is gone. Off by
  default.
- Persistent theme, menu-bar layout, provider priority, cleanup defaults, and
  Keep Awake rules.

The menu-bar panel stops recurring metrics and provider work while hidden. Disk
metrics refresh when the panel opens, memory polling runs only while visible,
and AI usage snapshots use a short backend cache.

## Public Beta Installation

neati is distributed as a public beta for Apple Silicon (ARM64) Macs. A
pre-built `.dmg`, an SPDX software bill of materials, SHA256 checksums, build
metadata, and GitHub build provenance
attestation are available under
[GitHub Releases](https://github.com/jaeyoung0509/neati/releases).
Settings, credentials and permissions use neati's own identities; see the
[identity contract](docs/NEATI_MIGRATION.md).

> **Windows is paused (2026-11-22, #445).** While neati prepares its macOS
> launch, Windows builds are not produced, tested in CI, or published. The
> Windows source and the workflow jobs are kept and can be re-enabled; the
> section below describes the installers of earlier releases, which receive no
> fixes.

### Windows x64 (paused)

Two NSIS installers are published for Windows x64:

- `neati-windows-x64-setup.exe` installs for the current user under
  `%LOCALAPPDATA%\neati` and requires no administrator access.
- `neati-windows-x64-setup-machine.exe` installs for all users under
  `Program Files\neati` and requires elevation. It exists for managed machines
  whose application-control policy (AppLocker default rules, WDAC, or Smart App
  Control) refuses to execute binaries from user-writable locations. Installing
  into `Program Files` does not make the binary trusted.

Both installers embed Microsoft's WebView2 offline installer. Installation
therefore completes without network access and the download grows by roughly
130 MB. When WebView2 is missing, the installer runs Microsoft's WebView2
installer with its own interface, so a failure is visible during installation
instead of surfacing later as a window that never opens.

The Windows beta is intentionally unsigned while neati completes the
[SignPath Foundation](https://signpath.org/) open-source onboarding process.
Microsoft Defender SmartScreen will identify it as an unknown publisher, and
because SignPath Foundation issues organization-validated certificates that
carry no SmartScreen reputation, **that warning is expected to persist after
the first signed release**. Confirm that the installer came from this
repository's GitHub Release and verify its SHA256 value against
`SHA256SUMS.txt` before choosing **More info → Run anyway**. See the
[Windows guide](docs/WINDOWS.md) and [code signing policy](CODE_SIGNING_POLICY.md)
for the install modes, the endpoint-protection review gate, and the GitHub
build provenance attestation.

### macOS ARM64

#### Install with Homebrew

```bash
brew install --cask jaeyoung0509/neati/neati
```

The cask in [jaeyoung0509/homebrew-neati](https://github.com/jaeyoung0509/homebrew-neati)
installs the `.dmg` of the matching GitHub release and checks its SHA256.
Homebrew asks before loading a cask from a third-party tap; if it refuses with
"untrusted tap", review the cask and run `brew trust jaeyoung0509/neati`.
The build is not notarized, so the first launch still needs the **Open Anyway**
step described below. Once installed, **Settings → Updates** can check for and
install newer releases.

#### Local release recipes

- `just distribute` only creates fresh `.app` and `.dmg` package artifacts under `target/release`; it never changes `/Applications`.
- `just release` builds only the `.app`, validates its bundle identity and version, then replaces the exact `/Applications/neati.app`. It does not create a DMG or open Finder. The previous installed bundle is restored if activation or verification fails.
- `just release` and `just distribute` verify the project-local Tauri CLI before stopping neati or removing build artifacts. After a fresh checkout or `just clean`, run `pnpm install --frozen-lockfile` first. Missing or broken CLI dependencies stop preparation with that remedy; they are not installed automatically.
- `just release-and-run` performs the same verified replacement and opens the installed copy rather than the build-tree bundle.
- `just install-release` installs an already-built release bundle using the same transaction. It reports a clear error if the current user cannot write to `/Applications` and does not use `sudo` automatically.

If a Tauri release build fails, the command prints the path of a retained local
build log. Keep that log and the mounted-image state before retrying a DMG
build; redact user paths before sharing either. A successful build removes its
temporary log.

#### Opening unsigned beta builds on macOS

The macOS beta is signed ad hoc, not with an Apple Developer ID, and is not
notarized. That is a dated decision recorded in the
[code signing policy](CODE_SIGNING_POLICY.md#macos-notarization): neati does not
hold a paid Apple Developer ID, so the `.dmg` is never submitted to Apple's
notary service and carries no stapled ticket. macOS Gatekeeper therefore blocks
the first launch and displays a security warning (*"cannot be opened because
the developer cannot be verified"* or *"Apple could not verify..."*).

If macOS instead says *"neati is damaged and can't be opened"*, you have
v0.3.122, whose app bundle shipped without a complete signature (#484).
Download a later release; do not clear the quarantine attribute to get past it.

To launch neati on macOS:
1. Open the downloaded `.dmg` and drag **neati.app** into `/Applications`.
2. Open **neati.app** once. macOS refuses to open it and shows the warning.
3. Open **System Settings → Privacy & Security**, scroll to the message about
   neati, and click **Open Anyway**. Confirm with your password or Touch ID.
   You only need to do this once per installed version.

On macOS 15 (Sequoia) and later, Control-click → **Open** no longer bypasses
this warning; use **Open Anyway** in System Settings instead.
Do not disable Gatekeeper or clear quarantine attributes. A public neati
release remains gated on the signing/notarization review in issue #334; a
locally built app is not evidence of a signed release.

### First launch and starting at login

The first time neati opens it shows a three-step guide: what it cleans, that
cleaning is permanent removal (nothing goes to the Trash), and two optional
settings. You can reopen it from **Settings → General → Show guide**.

**Start neati when you log in** (macOS) registers one LaunchAgent in
`~/Library/LaunchAgents`. neati then starts in the menu bar without opening a
window, from the next login. The switch reads that file back, so it shows what
will actually happen. It is available only for a copy installed as an `.app`
(for example in Applications); turning it off removes the file.

### Updating neati

On macOS, **Settings → Updates** checks this repository's release manifest
when you press **Check now**, and **Check for Updates…** in the menu bar menu
does the same. This also works for a Homebrew install, so you don't need
`brew upgrade`. You can also turn on **Check for updates when
neati opens**, which reads the manifest once per launch; it is off by default,
and neati never checks on a timer. Nothing is downloaded until you choose
**Install and restart**. neati then downloads the update archive, verifies its
minisign signature against the public key built into the app (including the
version the archive was signed for, so an older release cannot be served as a
newer one), replaces the installed copy and restarts.

The update signature is independent of Apple code signing: it proves the
archive came from this repository's release workflow, but the app is still not
notarized and Gatekeeper treats a fresh download as before.

Windows builds do not update themselves. Open
[GitHub Releases](https://github.com/jaeyoung0509/neati/releases) and compare
the newest tag with the version shown in neati. Enabled AI integrations can
still contact their providers for usage data; that is separate from updating.

### Command line and agent skill

From 0.3.134 the app doubles as a command-line tool. The Homebrew cask links it
as `neati`. Without Homebrew, use
`/Applications/neati.app/Contents/MacOS/Neati`.

```bash
neati status          # free space, memory, last cleanup
neati clean           # preview what one-button Clean would remove
neati clean --yes     # permanently remove that set
neati projects --folder ~/code
neati projects add ~/code   # remember it (quit neati first)
neati large-files           # read-only; remove them in the app
neati ports
neati leftovers             # what ended Claude Code sessions left running
neati ai
```

`neati clean` removes only what the app's **Clean** button would: idle,
regenerable caches and idle, verified build output in your project folders,
plus dependency folders of inactive projects and finished Git worktrees if you
turn on those cleanup rules in Settings. `neati worktrees` lists the worktrees
in your project folders and whether each is finished. Settings → Automatic
Clean (off by default) can run the same Clean daily or weekly, only on AC power
while you are away from the Mac.
Without `--yes` it only previews, unless you answer its prompt in a terminal.
Add `--json` to any command for machine-readable output.

To let Claude Code or Codex use neati safely, install the bundled skill:

```bash
neati skill install                  # ~/.claude/skills/neati
```

```bash
neati skill install --target codex   # ~/.codex/skills/neati
```

The skill makes the agent preview first and ask before anything is removed.
**Settings → Command line and agents** shows whether `neati` is on your PATH
and installs the skill with one click. See [docs/CLI.md](docs/CLI.md).

## Privacy & Local Diagnostics

- **Local processing**: Scans, cleanup decisions, and diagnostics stay on your
  machine. neati sends no analytics or telemetry. Enabled AI integrations may
  contact their provider APIs or official tools for authentication and usage.
  Checking for app updates runs only when you press the button. It downloads
  Homebrew's public list and compares it here, and asks each app's own update
  feed, as the app itself does. neati never sends the list of your apps.
- **Secret Redaction**: Subprocess errors and diagnostic messages automatically redact sensitive API keys (`sk-...`, tokens, passwords) before writing to disk.
- **Several accounts**: if you keep one configuration folder per account (for
  example `~/.claude-work` set through `CLAUDE_CONFIG_DIR`, or a second
  `CODEX_HOME`), add each extra folder in **Settings → Accounts** for
  Claude Code, Codex, Gemini/Antigravity, OpenCode or Cursor. neati measures
  the same cache, temporary and log folders there as in the default profile, and
  shows the usage of Claude Code and Codex accounts together.
  Extra profiles are reported for review and are never cleaned automatically.
- **Cleanup history**: Settings lists completed cleanups as totals (time, item
  count, removed data, and how many items were partly cleaned, failed or
  skipped). The history file sits beside the log, stores no file names or
  locations, and keeps the newest 200 cleanups.
- **Local Logs**: Error logs are written under your own platform's application-data directory -- `~/Library/Logs/Neati/neati.log` on macOS, `%LOCALAPPDATA%\Neati\Logs\neati.log` on Windows -- and rotate to `neati.log.1` beside them once the live log exceeds 1 MB. The Settings diagnostics view shows the path this machine actually resolved, and Windows layout details are in [docs/WINDOWS.md](docs/WINDOWS.md).
- **Diagnostics Export**: Inspect or export your local system snapshot anytime in **Settings → Diagnostics**.
- **Doctor Self-Check**: run `Neati --doctor` (or `Neati --doctor --json`) to print a de-identified environment fingerprint and a self-check table; the command exits 1 when a self-check fails. It performs no network access, and nothing it prints contains a user name, machine name, drive letter, or profile path. Windows bug reports ask for this output because it is safe to paste.
- **Minimized Agent Metadata**: Project Cockpit returns opaque project/session
  IDs, compact location hints, resource totals, and evidence labels. It does not
  return process IDs, command lines, environment values, prompts, or transcripts.
- **AI Control Privacy**: AI Control Center reuses those opaque identities for
  provenance-aware usage, advisory resource policy, bounded safety inspection,
  and post-baseline Git metadata. See [AI Control Center](docs/AI_CONTROL_CENTER.md).

## Cleanup safety

neati does not expose an arbitrary path deletion command. Every cleanup target
must come from a registered signature and pass the safety planner before it can
be executed.

- System paths, home roots, credentials, keychains, source repositories, and
  standard user-content folders are blocked.
- Symlinks are not followed.
- Planned files are checked again immediately before deletion using filesystem
  identity metadata to reduce time-of-check/time-of-use risk.
- Temporary-file cleanup is restricted to known tool prefixes and inactivity
  thresholds; neati never scans or deletes all of `/tmp`.
- OrbStack's reviewed VM disk is reported as manually managed container storage
  using allocated bytes; neati never deletes or compacts it through generic
  cleanup.
- Extended cache scanning considers only direct children of approved user cache
  and log roots, under each signature's age and owner-use policy. Symlinks and protected Apple/system namespaces are skipped,
  and inactivity is checked again immediately before deletion.
- Local model weights and rebuildable caches require explicit selection.
- Large Files and App Uninstaller retain backend-owned inventories and use
  short-lived, one-shot permanent-removal plans. The WebView submits opaque IDs rather than
  filesystem paths or deletion strategies.

## Process and development-port safety

neati never exposes an arbitrary PID-kill command. Application Quit actions
resolve a fresh allowlisted app group in Rust, while Development Servers uses a
separate endpoint-level workflow:

- Only current-user TCP listeners on non-privileged ports are considered.
- Runtime names such as `node` or `python` are insufficient by themselves; a
  conservative development-server signature and stable process identity are
  required.
- Testing-tool listeners require exact official executable paths. Chrome for
  Testing additionally requires remote-debugging and isolated-profile arguments;
  standard Google Chrome and renamed lookalike binaries remain ineligible.
- The UI receives a short-lived opaque listener ID, not termination authority
  over a PID, path, process group, or signal.
- Immediately before signaling, Rust rechecks the PID, port, bind address, UID,
  process start time, executable identity, classification, and protected rules.
- Normal release sends `SIGTERM` to the one verified listener. `SIGKILL` is
  available only after that listener remains alive and the backend issues a new
  force-authorized one-shot ID for a second confirmation.
- PID reuse, port handoff, expired IDs, missing identity data, system services,
  terminals, databases, container daemons, and neati itself fail closed.

Signature definitions live in [`signatures/`](signatures). Domain safety tests live in [`crates/neati-core`](crates/neati-core); desktop
adapter and integration tests also live in [`src-tauri/tests/`](src-tauri/tests).

## Stack

- Tauri 2 and Rust for the desktop shell, system integration, and cleanup core
- Svelte 5, TypeScript, Vite, and Tailwind CSS for the interface
- macOS IOKit for Keep Awake assertions
- `sysinfo` and bounded native macOS tooling for memory, disk, process, and TCP
  listener inspection
- Rayon directory-level work stealing with a hardware-aware worker cap for
  signature-scoped size measurement

The two Tauri windows are a persistent menu-bar quick panel and the main
dashboard. Both use typed IPC commands backed by Rust modules for scanning,
cleanup, metrics, provider integrations, and power management. See
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the runtime and data flow,
[`docs/SAFETY.md`](docs/SAFETY.md) for the deletion trust boundaries, and
[`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md) for the credential and privacy
boundaries plus the platform ceilings that cannot be removed.
Windows contributors can follow [`docs/WINDOWS.md`](docs/WINDOWS.md) for the
MSVC, Tauri, and NSIS development workflow. The
[documentation index](docs/README.md) lists every user guide, contributor
guide, decision record and dated audit.

## License

neati is available under the [MIT License](LICENSE). Official Windows release
signing follows the project's [code signing policy](CODE_SIGNING_POLICY.md).

## Development

Requirements:

- macOS, or Windows 10 1809 or newer with the MSVC build tools (see
  [docs/WINDOWS.md](docs/WINDOWS.md))
- Rust 1.95 or newer. The workspace declares `rust-version = "1.95.0"` in
  `Cargo.toml`, and CI verifies the build against exactly that toolchain.
- Node.js 22.22.2 or newer on the 22.x line (24.15+ or 26+ also work);
  `package.json` declares this floor, which comes from the frontend
  toolchain, and CI runs the typecheck and test gate on exactly that
  version.
- pnpm
- `just` (recommended)

Install dependencies and run the desktop development build:

```bash
pnpm install
just dev
```

For browser-only interface work with mocked Tauri commands:

```bash
just dev-web
```

Build and open a debug `.app` bundle:

```bash
just build-fast
just run-fast
```

The app bundle should be used for local macOS verification because it preserves
the configured application and Dock identity. `just build-fast` does not replace
the installed `/Applications/neati.app`; use the release recipes above when you
intend to update that copy.

To increment the patch version and verify all manifests agree:

```bash
just bump-patch
just check-version
```

Rebuild after a version change so the running app includes the updated UI and
version. An already-running process continues to use its previous assets.

## Verification

Run the same checks expected before a change is submitted:

```bash
just lint              # cargo fmt --check, cargo clippy -D warnings, pnpm check
just test              # Rust tests, Vitest, release-installer regression
just check             # Rust lint, architecture, cargo check, pnpm check/build
just supply-chain      # cargo deny, cargo audit, pnpm audit
just build-fast        # macOS: debug .app bundle
```

### What CI does and does not verify

CI verifies frontend typecheck, Vitest, binding drift, and the Vite build; Rust
formatting, clippy, unit and safety tests on macOS; a packaging smoke build for
macOS; the declared MSRV build with Rust 1.95.0; and locked-dependency audits
for both ecosystems. The Windows jobs (Rust checks, Windows-target MSRV and
packaging smoke) are paused behind the `WINDOWS_SUPPORT` repository variable
and do not run, so nothing below about Windows is currently verified. When
enabled, on Windows it also silently
installs the per-user installer, runs `Neati --doctor`, requires every
self-check to pass, silently uninstalls, and fails if the install directory
survives, and the machine-wide installer runs the same gate with its install scope asserted. The same job builds both installers.

CI does **not** verify redirected user folders, machines whose system drive is
not `C:`, UNC or domain-joined profiles, non-NTFS volumes, non-UTF-8 code pages,
standard-user (unprivileged) installation, application-control policy
configurations, or machines without the WebView2 runtime under interactive use.
The Windows validation matrix in
[docs/WINDOWS_VALIDATION.md](docs/WINDOWS_VALIDATION.md) is a plan for manual
runs; a row is evidence only once a run records its application version,
Windows build, and date.

## Adding a cleanup signature

Add or update a TOML file under [`signatures/`](signatures). Keep paths narrowly
scoped and exclude configuration, credentials, and user-owned state.

```toml
[[signatures]]
id = "dev.mytool.cache"
name = "MyTool Cache"
category = "developer"
risk = "safe" # safe | rebuild | manual
strategy = "delete_contents" # delete_contents | delete_directory
paths = ["~/.mytool/cache"]
exclusions = [
  "~/.mytool/config.json",
  "~/.mytool/credentials.json",
]
description = "Compiled artifacts and temporary indices."
```

Signatures that belong to the extended scan declare `intensive_only = true`
(the field keeps its historical name; extended scanning is always enabled). Broad roots must also declare a minimum age and prefix
protections so the scanner emits reviewable direct children instead of the root
itself:

```toml
[[signatures]]
id = "system.intensive.example_cache"
name = "Stale Example Cache"
category = "system"
risk = "safe"
strategy = "delete_stale_contents"
platforms = ["macos"]
paths = ["~/Library/Caches"]
min_age_days = 7
exclude_prefixes = ["com.apple."]
intensive_only = true
description = "Third-party cache trees inactive for at least seven days."
```

A root may be a selector when the catalog cannot spell it out: `*` matches one
directory name and `{a,b}` matches one of several, so one entry covers every
browser profile or every Electron cache subtree. A selector belongs in `paths`
only — an exclusion that contained `*` would protect nothing — and the
signature's `unit` decides whether each match is the cleanup unit
(`named_subtree`) or a root whose children are (`child_namespace`). Selector
expansion never follows a link, is capped at 256 matches per pattern, and is
reported as truncated when it reaches the cap. Windows spellings are accepted
too: `%LOCALAPPDATA%\Temp` is normalized to the placeholder the expander
resolves, and an environment variable this build does not know fails the load
instead of resolving to nothing.

A signature states how its age policy applies. `delete_directory` ages a child
as a whole and removes all of it or none. `delete_stale_contents` ages the
entries inside a unit and removes only those (`min_age_days` is required with
it), which is what a cache namespace needs when an application writes to it
while the cleaner works: a file touched this morning no longer hides the
gigabytes beside it. Structured state — databases, locks, credentials,
configuration, bundles, executables — is never removed by either policy, in a
unit root or inside a pruned tree.

A signature can also state what its deletion would disturb. `fail_if_running`
names the executables whose running state refuses the cleanup (a compiler or
runtime holding its own cache open). `owner` names who the catalog expects to
own the location, and defaults to `provider` when it is omitted. `discovery`
defaults to `mode_gated`; a signature that declares `always` is inventoried in
either scope, and the scope then decides only eligibility — the units it finds
in standard mode are reported as discovered and not cleanable. `priority`
decides which of two signatures that describe the same location wins, so a scan
is deterministic rather than dependent on map order.

See [`AGENTS.md`](AGENTS.md) for implementation constraints and
[`DESIGN.md`](DESIGN.md) for the interface contract.
