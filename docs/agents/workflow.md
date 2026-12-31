# Issues, pull requests and versions

Part of the [engineering guide](../../AGENTS.md). Read before branching, bumping a version, opening a PR or changing CI.

## Issue, PR, and version workflow

- Read the root `AGENTS.md`, the page for your subject and, for interface work,
  `DESIGN.md` before implementation.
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
- Rebuild after the final version or asset change. Run the checks in the root
  guide's Stack and commands and inspect the `.app` bundle's version and packaged icon.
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
- Actions are pinned to a commit with the version beside it, checkouts do not
  keep a token, and Dependabot proposes updates. A new action follows the same
  form; never use a moving tag.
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
