# Apps on this Mac: updates, developer tools and what opens at login

Part of the [engineering guide](../../AGENTS.md). Read before changing `app_updates`,
`developer_tools`, `startup_items`, their services or their pages. Uninstalling is in [cleanup safety](cleanup-safety.md).

## Updates of other apps (#610)

Owner direction, December 29, 2026: people should see every app that has an update in one place.

- A check runs only when the person presses a button. No timer, no check at
  launch, none from the Quick Panel or the CLI.
- The list of installed apps never leaves this Mac. Homebrew's whole public
  catalogue (`formulae.brew.sh/api/cask.json`) is downloaded and matched here;
  never ask a service about one app by name. An app's own feed (Sparkle
  `SUFeedURL`, electron-updater's `app-update.yml`) is asked the way that app
  asks it.
- An address from a bundle is untrusted. `app_updates::web` allows https on a
  public named host only, checks every redirect, and bounds size and time.
- `neati_core::domain::app_updates` decides. An answer nobody gave, or two
  versions that count differently, is `Unclear` and never "up to date". Add the
  real version pair to `real_apps_are_compared_the_way_their_makers_count` when
  an app is compared wrongly.
- A cask is this app only when Homebrew installed it here, or when the entry's
  own `quit`, `signal` or `zap` values name the bundle id. A shared app name is
  not evidence.
- neati installs an update only through `brew upgrade --cask <token>`, for a
  cask Homebrew installed that needs no installer, script or administrator
  (`Cask::is_plain_app`). It confirms both versions first, refuses an open app
  or a bundle that changed since the check, and then reads the app again. Only the
  same bundle id at or past the offered version counts as updated, not
  Homebrew's exit code; anything else is an `AppUpgrade` with the real version
  and the reason, and the app can be updated again (#642). Everything else
  opens the app, its website or the App Store, or copies a command. neati never
  downloads or replaces an app itself.
- App Store, macOS and neati's own updates are not looked up.

## Developer tools (#614)

Owner direction, December 30, 2026.

- Homebrew is asked only when the person presses the button. When its list
  cannot be refreshed, the page says the answer is from the older list.
- Tools the person installed (`installed_on_request`) come first; what they
  brought along is folded. Pinned tools are counted and never changed.
- An update is `brew upgrade --formula <name>`, one tool at a time, after a
  question that names every tool and both versions. The answer is the version
  `opt/<name>` points at afterwards, not Homebrew's exit code, and a version older
  than the offered one is not an update. The environment
  keeps Homebrew from a full cleanup or an autoremove on the side.
- Parts nothing needs come from `brew autoremove --dry-run`. A line neati does
  not understand, or a list that was cut off, is an error, never an empty list.
  `brew autoremove` runs only while that list is exactly the one that was
  confirmed.
- rustup runs from `/`, so no project can make it download a toolchain. The
  default, one a folder is set to, one a project's `rust-toolchain` file names
  and a linked one are never removable, and this is judged again right before
  `rustup toolchain uninstall`. Say that no saved project asks for a toolchain;
  never say it is unused.
- "No project asks for it" needs the whole answer (`developer_tools::projects`):
  every folder below the saved ones read, however deep and hidden ones too, and
  every toolchain file understood. rustup goes by the real folder and those
  above it, so a linked folder is looked into where it is, and a file above a
  saved folder counts. A folder that cannot be read, a saved folder that is not
  there, a link that ends on another disk that is not there (through other links
  too), a link out to a folder around a saved one, too many folders or an unclear
  file makes it `Unknown`; no saved folder at all makes it `NoFolders`. Both stay.
  Only folders a tool writes (`.git`, `node_modules`, a marked cache, a Python
  environment, an app) are passed over.
- neati never deletes a file of Homebrew's or rustup's itself. Tests use fakes;
  none may run a real `brew upgrade`, `brew autoremove` or `rustup` change.

## Claude Code versions (#635)

Owner direction, January 1, 2027: let the person remove old versions.

- Only the person's own pick on Developer tools removes one, after a question
  that names it. Never preselected, never part of Clean, Automatic Clean or the
  CLI; the catalog entry stays observation-only.
- `developer_tools::claude_code` understands exactly one layout: real folders
  down to `~/.local/share/claude/versions`, holding single program files named
  `x.y.z`, and `~/.local/bin/claude` linking to one of them. Any other entry, a
  second hard link or a command that leads elsewhere makes every version
  `Unknown`, and it stays.
- The version the command starts, the newest one and one a process has open are
  never removable. An open-file check that proves nothing counts as in use.
- `ClaudeVersions` takes an id from its last answer, holds the operation gate,
  and judges everything again after the native inspection, right before the
  identity-bound removal. Tests use a temporary home, never the real folder.

## Other programs' bundles

- An app is a folder somebody else made. Read its `Info.plist` through
  `property_list` and any other file of it through
  `neati_platform::file_ops::read_regular`: bounded, never a device or a pipe.
- An app states its own bundle id. When two installed apps state the same one,
  their data is shown for review and nothing of it is preselected.
- `AppIdentities` knows the installed apps by name and identifier (#643), for what
  a list shows and nothing else: no removal relies on it. It reads the folders
  that hold apps once, and again after one of them changed. What a window sends
  to `find_app_icons` is compared with names found there and never becomes a path;
  the call is bounded in rows, names and length, and answers with pictures only.
- A folder named after an app is shown by the app's name, and a scan row says whose
  it is in `ScanItem.app` (`neati_core::domain::app_names`). That is the last step
  and only for showing: ids, owners, paths and references stay raw, and nothing
  decides by it. Leftovers of apps use the same names.

## What opens at login (#611)

- Listed: `~/Library/LaunchAgents`, `/Library/LaunchAgents`,
  `/Library/LaunchDaemons`, and helpers inside apps that launchd holds.
  A `com.apple.*` label is left out only when its program is where macOS alone
  installs (`/System`, `/usr/libexec`, `/Library/Apple`): anyone can write a
  label. A script's text and arguments never name the item's app. macOS shows its "Open at Login" list only to an
  administrator, so the page says it is incomplete and opens System Settings.
- Turning an item off is `launchctl disable` then `bootout`; on is `enable`
  then `bootstrap`. Nothing is deleted. The answer shown is what launchd says
  afterwards, so a switch macOS overrides goes back and says why.
- `/Library/LaunchDaemons` and app helpers are read-only here. neati's own item
  belongs to Settings.
- The one file neati may remove is a leftover: a regular, unlinked file in the
  person's own LaunchAgents whose program is certainly gone. A program on
  another disk, behind a dangling link, or not named by an absolute path is
  `Unknown`, never `Missing`. Each removal is confirmed on its own and rechecks
  identity and the missing program in the same call.
- A label reaches `launchctl` only through `is_usable_label`. Tests use a fake
  `LaunchControl`; none may call the real one.
- The maker comes from the code signature. It names the company and never says
  a program is safe.
