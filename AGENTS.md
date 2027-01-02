# neati Engineering Guide

neati is a macOS app that cleans up after AI-assisted development: caches,
build output, worktrees, agent sessions and the processes they leave behind.
These instructions apply to the entire repository.

This page holds what every change needs. The rest is split by subject: **read
the matching page before you start**, and only that one.

| If you change… | Read first |
|---|---|
| A branch, version, PR, CI or a release | [workflow](docs/agents/workflow.md) |
| Rust code, a command, a dependency, platform facts | [architecture](docs/agents/architecture.md) |
| Anything in `src` or how the app looks and reads | [interface](docs/agents/interface.md), then [DESIGN.md](DESIGN.md) |
| Scanning, signatures, planning or removal | [cleanup safety](docs/agents/cleanup-safety.md) |
| Projects, worktrees, cleanup rules, Automatic Clean, scan totals | [cleanup owner decisions](docs/agents/cleanup-owner-decisions.md), with cleanup safety |
| Agent sessions, agents that wait, leftover processes, finishing a task, the growth record | [agent aftermath](docs/agents/agent-aftermath.md) |
| AI providers, accounts, usage or alerts | [AI usage](docs/agents/ai-usage.md) |
| Updates of other apps, developer tools, or what opens at login | [apps on this Mac](docs/agents/apps.md) |
| The disk map, identical files, or disk alerts | [disk space](docs/agents/disk-space.md) |
| Windows, tray, Quick Panel, preferences, updates, Keep Awake | [app shell](docs/agents/app-shell.md) |
| `neati` on the command line, or its agent skill | [command line](docs/agents/cli.md) |
| Sending or receiving files, or anything that listens on a port | [sending and receiving files](docs/agents/file-sharing.md) |

A rule belongs on one page. When an approved change alters a rule, update that
page in the same PR; add a line here only if every change needs it. Do not
replace these files with session notes or a competing `agents.md`.

## Always

- **Deletion is permanent and exact.** Remove only what a person was shown and
  confirmed, through the validated planner or the identity-bound removal
  backend, never an interpolated `rm -rf`. Do not follow links.
- **An unfinished check never deletes.** What could not be read, was cut off or
  took too long is unknown. Unknown keeps the file and the process; it never
  frees one.
- **What a person left out stays,** also inside something the same run would
  remove whole.
- **Restorable means all of it.** Say that data is kept or can be brought back
  only after every part of it was written and read back.
- **New kinds of removal default off.** Changing a default is the owner's
  decision, recorded with its issue number and date.
- **Paths and secrets stay in Rust.** The window sends opaque ids, never a
  path. Never read a credential file, and never log a token, a path, a file
  name or transcript text.
- **Idle costs nothing.** No timer, poll or provider call while nobody is
  looking, unless an owner decision names it.
- **Layers point inward.** Commands and the CLI adapt; services own workflows;
  `neati-core` owns rules and knows neither Tauri nor the OS.
- **Plain words.** Say what happens to the person's files in one short
  sentence. No internal terms in the interface or the catalog.
- **Tests use temporary fixtures**, never a real user folder, and every safety
  boundary change brings a regression test.
- Keep unrelated user changes intact and avoid destructive Git commands. Never
  commit to `main` or `develop` directly.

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
