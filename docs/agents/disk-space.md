# Disk space: the disk map, identical files and disk alerts

Part of the [engineering guide](../../AGENTS.md). Read before changing `disk_map`, `identical_files`,
`neati_platform::shared_blocks`, their services or their pages.

## Disk map (#615)

Owner direction, December 30, 2026: a person should see what fills the disk
without another app.

- It only shows. There is no delete here, now or as a shortcut: a known place
  opens the neati page that has its own rules, and everything else is shown in
  Finder.
- It measures only when the person asks, on the shared scan pool, inside the
  read gate and a storage-read permit. One map is held in memory, never
  written to disk, and replaced by the next one. A stopped walk leaves the old
  map as it was.
- `disk_map::Walk` reads names and sizes, never contents. It follows no link,
  stays on one volume, does not list a folder that is only in iCloud (that
  would download it), and counts a file with several names once. It goes level
  by level, because recursion over a person's folders can use up a stack.
- Sizes are allocated bytes. Clones are counted for each copy, and the page
  says so. A folder that cannot be read is counted as unread and never as
  empty.
- What the volume uses and the map did not find is one number, "macOS and
  more". Do not split it by guessing.
- `neati_core::domain::disk_map` owns the tree and the known places. A place is
  known by its path below the home folder; `node_modules` is the only one known
  by name. Its words and its page are in `src/lib/utils/diskMap.ts`.
- A view carries the large things two levels inside its items for the ring
  (#618): at least a 150th of the folder, at most 60 per folder. The ring draws
  them; `src/lib/utils/diskRing.ts` owns the geometry.
- The window holds ids of the current map. A path is never sent or accepted.

## Identical files (#616)

Owner direction, December 30, 2026: copies share one place on the disk instead
of being deleted.

- This is not a removal. Every file keeps its name, folder, dates, permissions,
  tags and content; only its blocks become a clone of another file's. It runs
  only after a question that names each group.
- `shared_blocks::share` is the only way to do it, and its order is the safety:
  clone first, compare that fixed snapshot byte by byte, copy and verify the
  metadata, check that the file is not open, swap in one step, then check the
  old file again under its new name. A write or an open file at any point puts
  the old file back.
- The way back can lose something too: a program may have saved under the
  file's name while the clone had it. The clone is removed only when it is
  provably untouched and not open. Otherwise both versions stay, the one that
  changed last keeps the name, and the result names the other one
  ("… (kept by neati)"). From the first swap on, nothing is removed without
  that proof, also when a check breaks off.
- Never act on a hash alone. A hash only finds candidates.
- Refused: a file with several names, one with any flag except hidden or
  no-dump (compressed, locked, versioned, only in the cloud), one on another
  volume, and whatever changed since the search. Unknown open-file state counts
  as open.
- The search covers Downloads, Desktop, Documents, Movies and the saved project
  folders, at files of 1 MiB and more. It leaves out `.git`, `Library`,
  packages, folders with a `CACHEDIR.TAG`, folders of a cloud drive and files
  with holes, whose size says more than they take.
- Copies whose first, middle and last blocks are the same place already share
  their space and are never offered. The saving counts only a set of files that
  moved completely.
- Tests use temporary files on the real file system. None may touch a person's
  folders.

## Disk alerts (#632)

Owner direction, January 1, 2027: say when the disk is nearly full.

- Off by default (`NeatiSettings.disk_alerts`); the limit is 5 to 500 GB and
  starts at 20. Turning it on asks for notification permission, and a refusal
  only silences it.
- A check reads the free space of the system volume and what the scan neati
  already holds found ready. It never starts a scan and removes nothing. An
  unknown reading is not a full disk.
- One shortage is said once, also across a restart. It ends when free space is
  a quarter above the limit; a limit the person lowered asks again.
- Only the desktop app checks, every ten minutes. The rule is the pure
  `disk_alerts::decide::check`.
- Small records such as this one, the usage alerts' and Automatic Clean's go
  through `state_file`, and every timer speaks through one `TauriNotifier`.
