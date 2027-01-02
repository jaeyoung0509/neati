# Cleanup safety

Part of the [engineering guide](../../AGENTS.md). Read before changing scanning, signatures, planning or removal. These are the rules that keep neati from deleting the wrong thing.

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
  planned items in their store and list them in `ConfirmDialog` (#561, #603).
- Uninstalling asks once (#604): the choices in that dialog are read when the
  person answers, and nothing can change them afterwards. The store refuses a
  plan whose count differs from the answer. Quitting a running app is a separate
  question on `AppQuitPreview` leases and never leads to a deletion by itself.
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
- Trash vocabulary remains for the explicit home-Trash emptying action. Cleanup
  has no Trash mode, port or catalog value (#620); do not add one back.
- An answer that allows a removal, stops a process or says that nothing is there
  is read whole (#642). `subprocess::run_for_whole_output` refuses one that was
  cut at the cap or broke off. `run_with_timeout` is for a version, a change and
  other output nobody decides on.
- Each unit of a run ends in exactly one `CleanStatus` (#642): gone, partly
  removed, left alone or not removed. Counts come from that list only, and a unit
  with anything left never counts as removed. `RemovalError` says which of them
  it is; never tell them apart by their text.
- Measuring a folder, proving whose it is and removing it share one size limit,
  `neati_platform::removal::MOST_ENTRIES` (#642). With a lower limit in one of
  them the largest folders are offered and can never be removed.
- When one unit lies inside another, the outer one is removed and the two count
  once. A plan finds them through `units_inside_broader` (#642), which reads
  each location and the folders above it once instead of every pair. That
  reading settles counting only: each target is still checked live right before
  its removal.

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
- In that review a coding agent's own temporary folder is opened one level
  (#599): `claude-<uid>`, only when it is private to and owned by the current
  user. Each session folder in it is one unit, blocked while it was active in
  the last day; everything else in it is shared between sessions and stays. A
  link inside a whole unit is recorded by its own metadata and target text,
  never followed, and removed as itself. A socket or pipe refuses the unit but
  not its measurement. A scan may read open files for all units in one batch;
  preparing and deleting always probe each unit again.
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
  failed nor skipped. A reviewed removal names it as already gone (#642).
  `safety::is_already_absent` alone decides absence of a cache. A
  per-entry policy promises nothing about folders, so one that keeps a file is
  not an error; a folder authorized as a whole that remains still is.
- Add a regression test for every safety boundary change. Tests must use
  temporary fixtures and must never clean real user directories.
- A made-up `HOME` is no fixture for the real binary. macOS keeps a cache folder
  of this person outside it (`getconf DARWIN_USER_CACHE_DIR`), so `neati clean
  --yes` there deletes real caches. Try Clean by hand only with `--projects-only`
  or with `--only project:…` references.
- A signature's `description` is one plain line of at most 110 characters that a
  person who never heard of the tool can follow (#593). Maintainer detail goes in
  a `# Contract:` comment beside it. A registry test enforces both.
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
