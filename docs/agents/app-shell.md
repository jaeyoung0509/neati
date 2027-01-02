# Windows, tray, settings and updates

Part of the [engineering guide](../../AGENTS.md). Read before changing a window, the tray, the Quick Panel, preferences, launch at login, the updater, Keep Awake or memory actions.

## App shell

- Self-update is macOS-only and person-initiated: **Check now**, or once per
  launch when the opt-in `check_updates_on_launch` setting is on; never a
  timer. **Check for Updates…** in the menu bar menu is the same check (#598):
  it opens Settings → Updates through the `updates` route, which is a request
  to check, not a tab. A found update waits in the sidebar until it is
  installed, and one shown for longer than the backend remembers is checked
  again first; a different version is never installed unasked. The WebView receives only an `UpdateCheck` and sends back the version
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
  Toggle Quick Panel, and Quit neati, and on macOS Check for Updates….
- Position the quick panel from the tray click coordinates, clamp it to the
  active display, and align its right edge beneath the menu-bar icon.
- Window labels are `main` and `quick`. Closing the quick panel hides it, and
  closing the main window releases it; neither ends neati, which stays in the
  menu bar (#630). Windows are created on first use, so the main window can be
  the last one: `RunEvent::ExitRequested` without a code is that case and is
  prevented. Quit neati and the restart after an update carry a code. Every frameless window needs an
  obvious keyboard-accessible close control.
- Closing the main window while something is being removed only hides it
  (`window_hold`, #633), so the run ends with its result. The window reports
  its own Clean with `set_main_window_working`, because the work between two
  removals holds no lock; every other removal is seen through the operation
  gate. The main window keeps `backgroundThrottling` at `disabled`: otherwise
  macOS suspends a hidden page after about five seconds and the run stops. In
  exchange nothing in the main window may poll while its page is not visible.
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
  bundle path. Cancellation is a normal empty result, not an error. The apps that
  are open (`list_open_applications`, #640) come in the same shape from one read
  of the process list each time the choices open, never on a timer, and only for
  the main window: the outermost bundle whose own program runs, in the folders
  for apps, without neati and apps that only work in the background, at most 40.
  Safari in `/Applications` is a link, and a process names the file behind it, so
  a rule follows the link (`behind_a_link`) and keeps the path the person chose.
  An app without its program in `Contents/MacOS` is refused with a reason: no
  process would ever be it.
- What a Keep Awake entry stands for (#640): a picked app is that app's own
  program and nothing else. An entry neati came with looks for whole names
  (`AwakeRule::names_programs`): the program, the app around it, or the script
  that node or bun runs. Only a name somebody typed may be a part of a name, a
  path or a command, and its dialog says so. Picking an app turns the entry neati
  came with for it into that app. On a Mac only a capital letter tells the app
  `Claude` from the agent `claude`, so agents are compared with it.
- What only waits for somebody else is nobody at work, and never counts for an
  entry, an agent or the lid: the server Codex leaves in the background, the one
  of Claude Code that Chrome talks to (`adapters::only_waits`), and every process
  neati started itself, for example to read a limit
  (`process_list::is_started_by_neati`).
- A coding agent is verified by the place its program is in
  (`agent_activity::adapters`), or the script that node or bun runs. A process has
  the path it was started with: the link in `bin` from a shell, often the file
  behind it from another program. A new installer needs both folders there, or its
  agents never count as work.
- The Keep Awake timer starts like the last one in every window:
  `NeatiSettings.awake_timer`, a length or no end, and whether the screen stays
  on. The Quick Panel may start and stop that timer and change nothing else about
  Keep Awake; it reads the settings again each time it opens.
- Working with the lid closed (#640, owner direction January 1, 2027) is off by
  default and macOS only. `neati_core::domain::lid_work` decides, and every
  reading it cannot get means sleep: battery (on battery only), chip
  temperature, internet, and whether anything works. Work is an AI app that
  holds a sleep assertion, a verified coding agent, or Keep Awake. Do not add
  a source that is merely running. `LidWorkSettings.apps` narrows the first two
  to the chosen names (`AI_APPS`, `TERMINAL_AGENTS`); empty means all of them,
  and an active Keep Awake session always counts. Which of these apps are on this
  Mac is looked up only when the window asks (`LidWorkState.ai_apps`). Other pages
  and the Quick Panel read the last answer with the Keep Awake state
  (`AwakeState.lid_ready`) and never cause a check. A pause of the work or the
  internet still goes on for some minutes, but is never called ready.
- The kernel keeps the lid switch after the program that set it ends, so only
  the guard sets it: neati's own executable started with `--hold-lid-sleep`
  (`neati_platform::lid_hold`). It puts the switch back when its pipe closes,
  after 45 seconds of silence and on a signal. Never set the switch from the
  app's process. After a sleep with the lid closed nothing holds again before
  the lid opens. It asks for no administrator rights and sends no packet.
- macOS dialogs go through `neati_platform::dialogs`: one static script, the
  question as an argument, NUL-ended paths. Do not write another `osascript`
  picker.
- A path from the window is an echo, never a choice. Saving refuses a new
  project folder or account folder that no dialog returned and neati did not
  suggest (`SettingsAuthority::require_chosen_folders`), and a session import
  refuses such a project folder. Add a picked or suggested folder with
  `chose_folder`; do not add a field where a path is typed.
- Windows native pickers must use static, non-interpolated PowerShell/COM
  scripts, explicitly decode UTF-8 output, and treat user cancellation as an
  empty result rather than an error.
