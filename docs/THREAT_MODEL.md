# neati Threat Model

This document records the security boundaries that neati actually enforces and
the platform ceilings it cannot remove. It is intentionally narrow: it covers
credential persistence, provider authorization, diagnostics redaction, the
local inspection surface, and sending files. Cleanup trust boundaries live in
[SAFETY.md](SAFETY.md).

## Assets

- Provider API keys and OAuth material held in the OS credential store.
- Subprocess output, provider errors, and log/audit entries that may quote
  secrets, request URLs, or filesystem locations.
- Project identity and local paths that cross into the WebView.
- Third-party agent configuration files that neati may rewrite during
  integration removal.

## Boundaries that are enforced

- **Credentials never cross IPC.** `SecretString` has no `Serialize` derive,
  its `Debug` and `Display` are fixed redactions, and no command returns a
  stored secret. Secrets are never passed on a command line or through a child
  environment.
- **Provider authorization is bound to one attempt.** The OpenRouter loopback
  callback requires a high-entropy `state` value carried in the callback URL
  (the shape OpenRouter echoes back), verifies the peer is loopback, and bounds
  the bytes it reads. An unsolicited request cannot abort a pending legitimate
  flow.
- **Disconnect is local and honest.** OpenRouter OAuth returns a non-expiring
  key, and OpenRouter's documented key-deletion API requires a management key
  that neati never holds, so an OAuth key cannot self-revoke. Disconnecting
  removes the key from the OS credential store, and the UI directs the user to
  delete it in the OpenRouter dashboard. If persistence fails after the
  provider issues a key, the flow fails with the same manual-revocation
  guidance instead of pretending the key was invalidated.
- **Third-party files keep their permissions.** Rewriting an agent settings
  file preserves the original owner-only mode, and a failed rename removes the
  temporary copy.
- **Diagnostics are redacted on every exit.** One shared pattern table backs
  both the log sanitizer and the AI Control Center secret scanner. Log and audit
  files are created owner-only on Unix; on Windows they inherit the user-profile
  ACL. Subprocess or provider error text is sanitized before it is returned
  across IPC.
- **Display paths are masked.** Identity paths render as `~/…` or
  `.../basename`; the diagnostics clipboard export cannot carry the home
  directory or user name. Storage and cleanup views that exist to show a
  location are explicit, documented exceptions.
- **An allowed command is not an authorization.** Tauri capabilities decide
  which window may call a command; the application service decides what that
  call may do, from backend state the interface cannot supply. No command
  accepts a path, a cleanup strategy, a filesystem identity, or an arbitrary
  PID, so a compromised renderer with every capability granted still reaches
  only the opaque IDs and inventories the backend already produced, under the
  same plan TTL, one-shot, scope, unit, ownership, entry-kind, structured-state,
  identity, and TOCTOU checks the dashboard runs. `CleanupService`, `StorageService`, and `SystemService` apply their
  capability and operation gates themselves, and the capability split is
  asserted against a reviewed allowlist (`capability_contract_tests.rs`) rather
  than trusted to review.
- **The desktop framework stays outside the trusted logic.** `neati-core` and
  `neati-platform` cannot depend on `tauri*` or on `neati-desktop` at any
  depth, which `scripts/check_core_boundaries.cjs` refuses from the resolved
  dependency graph. A domain rule therefore cannot silently start reading a
  window, a `Channel`, or a capability file.

## Sending files (#580)

A share deliberately opens a port, so it is the one place where neati answers
strangers. The person who started it is trusted; everyone who can reach the
port, and everything they send, is not.

- **Off until started.** No socket exists before a person confirms a share.
  One share runs at a time and ends on stop, expiry (15 minutes to 1 day),
  tunnel loss or quit. Expiry uses a clock that keeps counting during sleep and
  also cuts running transfers.
- **The link is the authorization.** It carries 244 random bits, compared in
  constant time. A wrong token, a wrong index and an unknown path get the same
  answer. Whoever holds the link can download until it ends; there is no login.
- **A request cannot name a file.** Files are opened without following a link
  when they are picked, and a request carries only an index into those open
  files. A file that changed on disk is no longer sent. There is no listing of
  a folder, no upload and no write.
- **Bounded work.** 16 connections, an 8 KiB request head, read and write
  timeouts, and a download cap. A resumed download does not use up another one.
  All bytes sent count against the cap, plus up to 16 MiB per download for bytes
  a broken connection lost, so a file smaller than that can be fetched about
  twice per allowed download.
- **The narrowest address.** A public share listens on loopback only. A network
  share listens on this Mac's private address, not on every interface.
- **The tunnel is the person's own `cloudflared`,** started with fixed
  arguments, no configuration file and an empty environment, and ended with its
  whole process group, also when neati crashes. neati holds no Cloudflare
  credential.
- **Nothing about a share is logged:** no token, name, path or address.

What this does not protect against:

- On the local network the transfer is plain HTTP. Others on an untrusted
  network can read the link and the files.
- Cloudflare ends the encryption of a public share and can read its content.
  Quick tunnels are a test service without an uptime promise.
- The secret check covers names and the first 16 MiB of each file. No warning
  is not proof that a file holds no secret.
- A recipient can pass on the link, or the files.

### Receiving files (#636)

An inbox lets strangers write to this Mac, so it is narrower than a share.

- **Off until started, and local only.** It listens on this Mac's private
  address, never on every interface and never through a tunnel. One inbox runs
  at a time and ends on stop, expiry or quit, which also cuts running uploads.
- **One folder, held open.** Files are created, named and removed relative to
  the folder opened when it was picked. The home folder itself, hidden folders
  and Library (except cloud drives) cannot be picked.
- **A sent name is only a name.** It loses separators, control and direction
  characters and leading dots, and is cut to a length the disk takes. A rename
  that cannot replace anything gives it to the finished file.
- **Bounded.** 200 files, 50 GiB, and 5 GiB of the disk always left free, all
  booked at the declared length before a byte is read. An upload without a
  length is refused, and one that breaks off leaves nothing.
- **Inert.** A file is marked as downloaded before its first byte, is never
  executable, and is never opened, unpacked or run by neati.
- **The page** shows nothing of this Mac. Its one script is allowed by a nonce
  and can reach only the address it came from.

It does not protect against what an authorized sender puts in a file, against
others on an untrusted network who read the link, or against someone with the
link filling the allowance. If neati crashes during an upload, its unfinished
`Receiving ….neati-part` file stays in the folder.

## Workspace-supplied repository content

neati inspects the projects an AI agent is observed working in. Those
directories are chosen by the work, not nominated by the user: a project root
comes from an observed agent process working directory, so the repositories
neati reads are the directories the user happens to work in. neati reads state
there; it does not execute or rewrite the configuration it finds.

- **One constructor builds every invocation and neutralizes fixed-name program
  hooks.** Git reads a repository's own `.git/config` whenever it
  operates on that repository, and several documented keys name a program Git
  then runs:
  `core.fsmonitor` is consulted by `git status` specifically, and `core.pager`,
  `core.hooksPath`, `diff.external`, and `core.sshCommand` are the same class.
  Those keys have fixed names, so `git::git_command` replaces each of them on
  the command line, where Git gives them precedence over any configuration file.
  Content diffs also pass `--no-ext-diff` and `--no-textconv`, which Git gates
  separately from configuration, and a content diff that omits `--no-ext-diff`
  fails closed rather than running the repository's program. The allowed
  behavior of an invocation is: report state for the project it was pointed at
  (status, `HEAD`, name-status, and file content already limited to 256 KiB per
  diff), plus the configuration listing that decides whether a driver definition
  is present, which reads configuration and runs nothing.
- **A driver definition is refused rather than neutralized.**
  `filter.<driver>.*`, `diff.<driver>.*`, and `merge.<driver>.*` name programs
  too, but the driver name is whatever the repository writes, so no command line
  can name the key in advance. `$GIT_DIR/info/attributes` is the same problem
  from the other side: it outranks every other attribute source and no
  command-line configuration replaces it. A repository carrying a non-empty
  `info/attributes`, or one whose own configuration defines a driver program —
  read through Git's own parser with includes expanded, so a file an `include`
  directive pulls in cannot hide it — therefore has its git-derived state
  refused: the status and diff invocations are never made, the reason is
  recorded in the diagnostics log, and the Control Center carries it as the
  summary's status message. The refusal pass is repeated immediately before
  every command is built, so an earlier `GitInspection` does not silently stay
  valid after the repository adds a driver definition or `info/attributes`.
  One value is
  weaker than that: `ProjectIdentity::is_dirty` is a boolean, so a refused or
  failed read shows as "no observed changes" in the project list while only the
  log carries the reason.
- **Nothing else is neutralized, because a checkout has to read the way the
  user's own shell reads it.** The machine's Git configuration, the user's own
  configuration, and the repository's attribute files are all honored. Removing
  them made neati's answer differ from `git status` in the user's terminal:
  with the attribute source pinned to the empty tree, a clean `text eol=crlf`
  checkout read as modified, and with `GIT_CONFIG_NOSYSTEM` set, a Windows
  checkout whose `core.autocrlf` came from the system configuration did too.
  `tests/git_boundary_tests.rs` holds that parity against the user's own git for
  both kinds of line-ending configuration, in a checkout and in a linked
  worktree. The residual is stated rather than hidden: a repository may *select*
  a driver program that the user's own configuration defines — git-lfs installed
  machine-wide is the ordinary case — which is the same program the user's own
  `git status` runs in that directory. A same-user process can also race any
  filesystem preflight by replacing repository metadata after the last check;
  this boundary reduces that window but is not process isolation.
- **A `.git` pointer must be tied to this checkout, not merely shaped like one.**
  `.git` may be a *file* naming the git directory that holds the repository,
  which is how a linked worktree and a submodule record it. The pointer file, the
  `HEAD` it resolves to, and the metadata used to validate the relation are read
  under a 4 KiB cap enforced on the open handle, so growth between a check and
  the read cannot exceed it. A target inside the project is validated by
  `SymlinkGuard`; a target outside it is accepted only through Git's own
  backlink — a linked worktree records `gitdir` naming this project's `.git`, a
  submodule records `core.worktree` naming this project — and anything else is
  refused and recorded rather than reported as "not a repository". A link at
  `.git`, including a Windows directory junction, is resolved and judged instead
  of followed.
- **Repository-derived strings are bounded before they cross IPC.** A branch
  name longer than neati's own 1 KiB bound is refused rather than truncated into
  a name Git never created, and a detached `HEAD` whose content is not an object
  id (40 hex digits, or 64 in a SHA-256 repository) is reported as no state
  instead of being echoed to the interface.

## Other apps: updates and login items

- **Untrusted feed addresses.** An installed app names its own update feed, so a
  hostile bundle could name anything. neati asks only https on a named host and
  the standard port, checks each redirect the same way, bounds time and size,
  sends no cookie or identifier, and reads only version fields from the answer.
  A named host is not resolved first, so one that points into the local network
  would receive a plain GET request.
- **No inventory leaves the Mac.** Homebrew's whole public catalogue is
  downloaded and matched locally. A developer's feed learns that some neati asked
  for it, as it learns from the app's own updater.
- **No downloaded code.** neati never downloads, unpacks or runs an app update.
- **Login items.** Turning one off changes launchd's record for this user and
  deletes nothing. Only a leftover in the user's own LaunchAgents folder, whose
  program is certainly gone, can be removed, one at a time and rechecked by
  identity. The maker shown comes from the code signature and is not a verdict
  about safety.

## Hearing from agents (#613)

Connecting an agent adds one command to that agent's own settings. The agent
runs it with JSON that can hold a prompt or an answer, and it passes on only the
event, a session id, a folder, a transcript path and a process id.

- **The socket.** It is in neati's own folder with owner-only access, and on
  macOS the peer's user is checked too. It has no answer and starts nothing. A
  program already running as the person can send a false message: the result is
  a wrong line on Home or a wrong notification, never an action. Messages are
  bounded and checked again on arrival.
- **The settings file.** It is read, changed in memory and replaced atomically
  only if it did not change meanwhile. The command holds neati's own path, which
  may not contain a quote, and nothing from the file or the agent.
- **A missing neati.** The command does nothing and succeeds, so removing neati
  never stops an agent.

## Platform ceilings recorded, not fixed

- **macOS Keychain ACL is bound to a code-signing identity.** For an unsigned
  application in a user-writable bundle, the generic-password ACL is effectively
  path-based. An attacker who can replace the application bundle inherits access
  to the stored items. This is tied to the signing work tracked separately;
  until the application is signed with a stable identity, treat the Keychain
  item as protected against other users but not against a same-user bundle
  replacement.
- **Windows generic credentials are readable by any process running as the same
  user.** DPAPI protects the blob at rest but does not prompt for a per-process
  identity, so a same-user process can call `CredReadW` for the same target
  name. This is a property of the Windows Credentials API, not of neati.
- **Linux and other platforms have no credential store.** The credential
  store fails closed there: reads and writes return `StorageUnavailable`, and a
  plaintext file fallback is explicitly not acceptable. If the OpenRouter flow
  receives a key and cannot persist it, it fails with instructions to revoke the
  key manually in the OpenRouter dashboard; it cannot self-revoke an OAuth key.
- **Same-user process inspection is cooperative.** Agent activity and memory
  features rely on OS process metadata. They do not provide an isolation
  boundary against code already running as the same user.
- **Unsigned and unnotarized distribution.** Windows artifacts are unsigned and
  macOS artifacts are not notarized, which is a dated decision recorded in
  [CODE_SIGNING_POLICY.md](../CODE_SIGNING_POLICY.md). Do not assume
  operating-system attestation of the binary. Release trust currently rests on
  published SHA256 checksums, GitHub build provenance attestation, SPDX SBOMs,
  and, for Windows installers, a recorded Microsoft endpoint-protection review. Those bind an artifact
  to this repository, workflow, and commit, but none of them make the binary's
  behavior trustworthy to the operating system, and none of them confer
  SmartScreen reputation.
- **Updates wait for the person.** neati looks for its own update when asked, or
  once per launch when that setting is on, and never on a timer, so a vulnerable
  installation can persist until someone checks. See [UPDATER.md](UPDATER.md)
  for how an update is verified.
- **Homebrew is trusted to replace an app.** An update installed from neati is
  `brew upgrade --cask` for an app Homebrew installed. Homebrew downloads,
  checks and replaces it with this user's rights; neati adds no check of its own
  to the new version.

## Out of scope

- A compromised operating system, kernel, or debugger attached to neati.
- Network attackers who can terminate TLS or modify provider responses.
- Adversarial third-party configuration that the user explicitly executes
  outside neati. neati never executes or rewrites discovered configuration.
