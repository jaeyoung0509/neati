# Interface rules

Part of the [engineering guide](../../AGENTS.md). Read before changing anything in `src`. The visual contract is [DESIGN.md](../../DESIGN.md).

## Svelte conventions

- Use Svelte 5 runes (`$state`, `$derived`) and typed component props. Avoid a
  local identifier named `state`, which is easy to confuse with the `$state`
  rune.
- Keep route views focused on composition. Shared controls belong in
  `src/lib/components`, stateful domain logic in `src/lib/stores`, and IPC types
  in `src/lib/models/types.ts`.
- An `onMount` callback must return cleanup synchronously. Start async work from
  inside it rather than making the callback itself async.
- Motion uses the shared `enter-*` utilities and duration tokens in
  `src/app.css`; see the Motion specification in `DESIGN.md` (#568). Leaving is
  immediate, a live reading changes in place, and no `animate-ping`/`pulse`.
- Icon-only buttons require an accessible label and tooltip. Preserve visible
  loading, empty, error, disabled, hover, and focus states.
- Do not duplicate backend business rules in the UI. Browser mocks should match
  the real command response shape, not become a second implementation.
- Name domain states and user-facing actions once at their owning boundary.
  Avoid message-substring branching and repeated magic strings or numeric
  thresholds when they express the same rule. Use typed reasons for decisions;
  keep copy in a presentation helper where several views share it. Extract a
  shared helper only after confirming the callers have the same semantics, and
  keep deliberately different limits or platform contracts separate.
- Showing something in the file manager is `RevealButton`, reading a page
  again is `RefreshButton`, a tick is `Checkbox`, and a count with its noun is
  `countLabel` (`src/lib/utils/format.ts`). A line that needs a look starts
  with `StatusMark`, and a list that can hold thousands is `VirtualList`.
  Cleaning caches goes through `CleanFlow` and `CleanFlowDialogs`, and its
  result through `cleanReportStore` and `CleanReport` on the page, never a
  dialog (#628); a page that
  shows part of the scan passes its own items, so a selection made elsewhere
  never joins its run (#620). A store action that a button starts
  catches its own failure into the page's `error`.
- Turn a thrown value into text only with `describeError`
  (`src/lib/utils/errors.ts`, #553); it returns the bare message. Every wrapper
  in `src/lib/utils/tauri.ts` and every command needs a caller, or it is
  deleted together with its permission and mock (`ipcCallers.test.ts`, #551).
- A plan freezes the items it was made from when it is requested, and the
  confirmation lists those, never the live selection (#547, #556). Whether an
  item may be selected at all is the backend's answer (`reviewable`), not a
  status rule restated in a view.
- Keep browser-preview fixtures in domain files under `src/lib/api/mocks` and
  preserve exact top-level key parity with the native API via contract tests.
  Fixtures load on first use (`lazyPreviewApi`); never import one statically
  from code the packaged app runs.
- Main-window views other than Caches and Home load on
  first use (#540): list a new view in `src/routes/dashboard/dashboardViews.ts`,
  render it through `LazyView`, and never import it statically. `pnpm build`
  fails when a listed view has no chunk of its own or a chunk passes 500 KiB.
- Recurring store work must be owned by explicit subscribers. Hold it through
  `SharedSubscription` over `observeWhileVisible`, so one consumer cannot stop
  another and a hidden window reads nothing (#620); a view never listens for
  visibility itself. Start no timer in constructors, and cover
  start/stop/idempotency with fake-timer tests.
- Text that shows for a while uses `TimedValue`, disposed with its component;
  a component does not call `setTimeout` itself (#566).

## Product and design

- Treat `DESIGN.md` as the visual contract. Reuse existing tokens and shared
  components before adding new one-off styles.
- Cleanup leads with ready bytes and a visible partial-scan qualification.
  Keep inspection reasons and access instructions in closed accessible details;
  category selection precedes the complete grouped item inventory. Compact guidance must
  not expand every diagnostic or imply that unknown estimates are zero.
- Keep copy concise and operational. For partial provider integrations, state
  precisely whether data is live, local, or manual instead of implying a quota
  is available.
- Keep unrelated user changes intact and avoid destructive Git commands.
- Navigation is Home, one section per crew member, and Settings (owner
  direction #579, December 27, 2026, superseding #519): Dusty/Caches,
  Bricks/Apps & projects (Apps first, #604), Twig/Worktrees, Tally/Usage. The model lives in `SECTIONS`
  (`src/lib/utils/dashboardNavigation.ts`); a feature is a route in the section
  of the member whose job it is, never in a More menu or as its own sidebar
  entry. A section has at most three tabs (#606): a new feature is a page
  `under` the tab someone would look in for it, with a `note` for its row, and
  becomes a tab only by replacing one. A route states the capability it `needs`
  there, and `DashboardNavigation` decides what may open and where Back goes. A page has no second tab row. Settings is one subject per page from
  `stores/settingsPage.svelte.ts`; add a setting to the page it belongs to and
  its search words to that page. Keep route ids stable so tray, Quick Panel and
  deep links keep working, and do not reintroduce sidebar order or visibility
  customization. Beta is presentation only (`dashboardStage`): it must not hide
  a view or gate a capability.
- The clay crew are baked strips (`design/crew`), never rendered in 3D at
  runtime, and move only for real work or under the pointer. Clay is for the
  crew only: other icons are line icons. A state is ink with one small mark,
  never a tinted box, and lists sit on the page without cards.
- Two text weights, and both are light: emphasis comes from size and ink
  (`designSystem.test.ts`). The headline states the answer, and a button that
  only opens another page is a link.
- The Quick Panel shows one line per item (name, ticks, number). Details belong
  in the hover card or the main window.
- Pictures of tools and apps come from `ToolLogo`: bundled marks, and with `app`
  the installed app's own icon first (#643). Only the pages about apps, which know
  each one by its id, draw the icon with `AppIcon`. How a name finds its picture,
  sources and licences: `docs/design/tool-logos.md`.
