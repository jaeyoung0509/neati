# Command line and agent skill

Part of the [engineering guide](../../AGENTS.md). Read before changing `src-tauri/src/cli`, `skills/neati` or the one-button use case. The user-facing reference is [CLI](../CLI.md).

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
- Text goes out through `say!` (`cli/text.rs`), which cleans every line, and a
  name from the disk is `clean`ed on its own first so its line break cannot
  start a line of neati's. A test refuses `println!` in a command.
- `CleanUseCase` removes only the one-button set: caches from
  `select_quick_clean_safe_candidates` through `reviewed_quick_clean_safe`,
  and the `developer_artifacts::preselection` set (build output, plus
  dependency stores when the person's rule is on) through a one-shot
  developer-artifact plan, and finished worktrees the person's worktree rule
  includes through `WorktreeService`. It never accepts a path. `--only`/`--skip`
  references narrow that set, and an unknown reference refuses the whole run. So
  does one that was left out but lies inside a unit the run would remove whole
  (`selection::narrow`, #642): an inner unit goes with its outer one, which is
  named once, and is never taken against the person's word.
  Without `--yes` it is a preview unless a person answers the terminal prompt;
  `--json` without `--yes` never removes.
- The command a preview prints names the units it showed (#642), so what turns
  up between the two runs is not removed unseen. Every unit ends in one of four
  ways (`words::LEFT` and gone), and the exit code is 1 while anything that was
  approved is still there, also when neati left it alone for a good reason.
- `neati ui` (#582) is the full-screen interface in `cli/ui`, built on ratatui.
  It receives `CleanUseCase` and `InsightQueries` only, takes no path, and
  removes nothing outside the one-button set. The confirmation is drawn from a
  frozen `CleanPreview` and `y` executes that same value, once; `state.rs` is
  pure and holds every rule about when that may happen. It refuses without a
  terminal on stdin and stdout. Nothing polls: the loop sleeps on one channel,
  and a clock runs only during a scan or a removal: `App::clock` is 250 ms while
  the crew (#607, `cli/ui/crew.rs`) are on screen and one second otherwise. The
  crew move for real work only, never on a list, and whose turn it is comes from
  `ActivityPort::entered`, not from reading a message. Every way out,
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
- People read the names the window uses, also for a kind of project folder
  (`DeveloperArtifactKind::label`, "CMake build"; a test compares both lists). The
  `kind` in `--json` keeps its own spelling (`c make build`), because scripts
  compare it (#643).
- `agent-event` is not a command for people. An agent's hook starts it (#613);
  it is left out of the help, prints nothing and always succeeds. See
  [agent aftermath](agent-aftermath.md).
