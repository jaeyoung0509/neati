# Disk space: the disk map

Part of the [engineering guide](../../AGENTS.md). Read before changing `disk_map`, its service or its page.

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
- The window holds ids of the current map. A path is never sent or accepted.
