# neati Design System

This document is the visual contract. The executable half of it, colour, radius,
type and motion tokens, lives in `src/app.css` and is enforced by
`src/test/designSystem.test.ts`.

Cache scope and retained-byte semantics are defined in [Cache cleanup policy](docs/CACHE_POLICY.md).
Apple and third-party regenerable payloads share the ordinary cleanup flow.
Settings names the protected state classes; it does not imply a blanket Apple exclusion.
Storage's “Scan details” disclosure explains retained observations using
backend eligibility and measurement facts. Keep ready-now, close-app-first and
review bytes distinct. The primary headline and category metric show ready-now
bytes; conditional amounts appear in secondary copy. App shutdown is a separate
reviewed action followed by a fresh scan and cleanup review. Partial results and overlapping observations must retain
their visible qualifications; a conditional candidate is not recovered space.

Extended cache scanning is always included on supported platforms. Settings
explain its scope without an on/off control; scanning never triggers deletion.
Verified provider quotas render as soon as available, independently of other
providers and optional token-history enrichment. Failure states retain an
explicit retry action, without inventing authentication or zero-usage data.

## Product character

Owner direction #579 (December 27, 2026) replaces the blue palette, the water
ripples, the handwritten B mark and the three-section navigation of earlier
versions. The history is in Git; do not bring parts of it back.

- **A quiet page beside a glass sidebar.** Paper, ink and thin type. The page
  states its answer as a headline ("41 GB free"), then the rows that explain it,
  then one floating action. Lists sit directly on the page and separate by a
  hairline; there are no grey cards around them.
- **Five clay friends do the work**, and the app is organised by them. Each owns
  one section and one job, and its movement means that job:

  | Who | Section | Job | At work |
  | --- | --- | --- | --- |
  | Dusty | Caches | Caches, containers, models, temporary folders | Vacuums with both hands on the pipe |
  | Bricks | Apps & projects | Apps, build output, large files, sending files | Empties crates |
  | Twig | Worktrees | Finished worktrees, sessions, ports | Prunes and walks the line |
  | Tally | Usage | AI usage, this Mac, disks | Counts |
  | Hoot | Keep awake | Timers, rules, working with the lid closed | Sits on the closed laptop with a lamp and keeps watch |

- **Colour belongs to the crew, to tool logos and to a state that needs you.**
  The interface itself stays neutral. No gradients, gloss, bevels or tinted
  boxes.
- **Clay is for the crew only.** Home, Settings and every control use thin line
  icons that move once on hover, each in its own way.
- **Performance comes first.** Nothing is rendered in 3D at runtime, nothing
  loops unless something is really happening, and nothing moves in a hidden
  window.
- Calm and trustworthy: a logo or a character is identity, not a certificate. No
  screen claims a machine is healthy, safe or protected in general terms.

### Native material

On macOS 26 and later an `NSGlassEffectView` with the public `Regular` style
hosts the WKWebView as its `contentView`. The sidebar and the Quick Panel show
the desktop through it; the page beside the sidebar is an opaque sheet with its
own rounded edge. The native appearance follows the saved theme. Windows keeps
its opaque adapter, and Reduce Transparency makes all chrome opaque.

### Protected native glass contract — user-approved v0.3.59

The user supplied the v0.3.59 Quick Panel screenshot on September 26, 2026 as
the accepted reference (issue #304). Its frosted surface transmits broad desktop
colors and light/dark regions while blurring detail; text, icons, and controls
remain crisp. Preserve this appearance in both the sidebar and the Quick
Panel. A flat grey replacement over a colorful backdrop is a regression.

**Agents and contributors must not redesign or replace this material as part of
cleanup, polish, accessibility tuning, or unrelated UI work. A deliberate change
to the rules below requires an explicit user request approving that visual
change.** A generic request to fix or refactor a page is not that approval.

- Where `NSGlassEffectView` is available, **both `main` and `quick`** use its
  `Regular` style. Keep WKWebView as `contentView`, transparent window/WebView/
  HTML backing, and the Quick Panel's 20 px native corner radius. Use one shared
  decision for effect removal, the `native-liquid-glass` marker, and host
  installation. Do not special-case Quick Panel back to Popover on newer macOS.
- Never stack Sidebar/Popover vibrancy beneath Liquid Glass or add CSS backdrop
  blur to a native material. Native Liquid Glass tint is **18% light / 55% dark**;
  older-macOS Sidebar/Popover fallback tint is **62% light / 55% dark**. Keep these
  values and selectors together. Do not increase opacity to hide a composition
  bug or apply whole-window opacity, which would also fade text.
- Main content and operational lists remain opaque; only the navigation chrome
  and Quick Panel transmit the desktop. Preserve theme synchronization, Windows'
  opaque adapter, and Reduce Transparency's solid fallback.
- Compare native app builds over the **same colorful backdrop and the same
  neutral dark backdrop**, with the same theme and accessibility settings.
  A neutral dark backdrop can legitimately make glass look grey. Browser
  screenshots, CSS-only contrast tests, and unrelated background comparisons do
  not establish native material correctness. Record app revision/version, OS
  build, date, and which cases actually ran; never present an unrun matrix as QA.

Regression history: v0.3.59 (`a34783e`, #291) already used Liquid Glass in both
windows. #303 (`61283ac`) restricted glass to `main` and changed the Quick Panel
fallback tint to 32% / 38%. The main material and sidebar gradients did not
change between these versions. #304 restores the approved Quick Panel path;
the earlier claim that Liquid Glass itself caused the reported regression was
not established by a controlled comparison. See
[Apple's contentView contract](https://developer.apple.com/documentation/appkit/nsglasseffectview/contentview)
for the supported native hosting relationship.

## Foundation and semantic tokens

Tokens live in `src/app.css` with Tailwind CSS 4's CSS-first `@theme`. The app
targets the Tailwind 4 WebView baseline (Safari 16.4+, Chrome 111+, Firefox
128+). `pnpm build` verifies that the utilities the design depends on reached
the bundle.

### Colour

Bare HSL triplets, one set per theme. Normal text targets ≥ 4.5:1 and meaningful
controls, boundaries and focus ≥ 3:1, both enforced by the design test.

| Token | Light | Dark | Role |
| --- | --- | --- | --- |
| `--background`, `--card` | `60 14% 99%` | `60 1% 13.5%` | The page |
| `--overlay` | `60 14% 99%` | `40 2% 17%` | Dialogs, menus, hover cards |
| `--foreground`, `--primary`, `--action`, `--control` | `40 5% 12%` | `48 11% 91%` | Ink: text, the primary button, a checked box |
| `--muted-foreground` | `43 4% 42%` | `45 5% 67%` | Supporting text |
| `--border` | `40 6% 91%` | `45 2% 20%` | Decorative hairline |
| `--border-strong` | `40 4% 52%` | `45 3% 50%` | Essential boundary |
| `--switch` | `10 72% 57%` | `10 72% 60%` | A switch that is on: the logo's clay |
| `--success` | `145 40% 30%` | `147 38% 62%` | An observed good outcome |
| `--warning`, `--warning-fill` | `33 82% 31%`, `36 82% 47%` | `37 66% 60%`, `37 70% 58%` | Caution as text, as a mark or tick |
| `--destructive` | `356 62% 45%` | `356 78% 74%` | Destructive actions, hard errors |

A state is told in ink with one small coloured mark (`status-mark`), never by
tinting the box around it. Colour is never the only carrier of meaning.

### Keyboard focus

`--ring` is the focus token in each theme, applied through one recipe:
`focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring`. A
surface that sets its own `box-shadow` outside Tailwind's layers also sets an
`outline`. A focus ring is never removed without a visible replacement.

### Typography

System font with Korean fallbacks for everything a person reads, paths and
numbers included; monospace only for code and commands. Two light weights:
regular for text, 450 for a name, 500 for a headline or a button. Hierarchy
comes from size and tone, never from heavy type.

| Step | Size / line | Use |
| --- | --- | --- |
| `text-micro` | 11.5 / 15 px | Keys and counters |
| `text-caption` | 12.5 / 17 px | Captions, timestamps |
| `text-meta` | 13 / 19 px | Supporting information |
| `text-body` | 14 / 20 px | Body copy and controls |
| `text-metric` | 17 / 24 px | A reading beside others |
| `text-title` | 19 / 26 px | Dialogs and panels |
| `text-display` | 32 / 36 px | The one headline of a page |

- These steps are the whole scale; Tailwind's other text sizes and arbitrary
  `text-[Npx]` are rejected by the design test.
- Numbers use tabular numerals. The unit of a headline reading is quieter than
  its number (`.metric-unit`).
- Sentence case everywhere. Korean words stay together. Subtitles keep a bounded
  reading width.
- Copy names the person's task and the measured outcome, in plain words. An
  unknown estimate, a partial scan, a kept item, removed bytes and a change in
  free space keep their distinct meanings.

### Spacing and geometry

- 4 px spacing scale. Radii: 9–11 px controls, 13 px grouped surfaces
  (`rounded-xl`), 16 px dialogs, 20 px Quick Panel.
- Main window 960 × 660 default, 800 × 560 minimum. Insets follow the content
  width through container queries, not the viewport.
- `rows` / `row` are the list recipe: hairlines between rows, a flexible name, a
  right-aligned value, and `row-tools` that appear on hover or focus.
- `surface` groups Settings, forms and plan or outcome cards. `inset-surface` and
  `field` are the quiet box and the text field. Never nest cards.
- Controls are at least 28 × 28 px, normally 32–40 px high.

### Native window corners

The rounded main-window silhouette is owned by macOS. neati keeps the real
overlay title-bar controls, drag region, resizing, full-screen behaviour, and
the OS shadow. On macOS its WebView backing is transparent so native vibrancy
shows through the sidebar; the main content paints an opaque surface. CSS
`border-radius` does not round the OS window. The Quick Panel keeps its transparent, undecorated backing and
clips its own 20 px radius, which is what the shadow and hit testing follow.
The main window hides its native title, which stays for the Window menu and
Mission Control: the wordmark on the window buttons' line is the one name shown.
Do not simulate traffic lights in CSS and do not add private window hacks to
chase a mockup radius.

## Motion

Motion communicates a change or real work. It never delays input, and leaving is
always immediate so focus never waits.

- **Numbers count** from the old reading to the new one (`AnimatedValue`), and a
  page's one headline counts up when first seen. At rest the text is exactly the
  latest reading. Assistive technology, hidden windows and reduced motion get
  the reading at once.
- **The crew** are strips of 12 baked frames stepped by CSS (`CrewMember`), so a
  moving one costs one compositor transform and a still one nothing. They move
  while their work runs, or while the pointer is on their row or menu entry.
  In `neati ui` they are 12×8 pixel drawings under the same rule (#607): still on
  a list, stepping only during a scan or a removal.
- **Scenes** (Dusty vacuuming, Bricks emptying crates) follow the backend's real
  progress. They never invent progress, and they stop with the work.
- **Entering content** uses `enter-page`, `enter-reveal`, `enter-menu`,
  `enter-bar`, `enter-fade` and `enter-late` (150 ms before a wait is announced).
  A list may rise once when it first appears; it is never replayed.
- **Line icons** move once on hover or focus (`MenuIcon`).
- Transitions use `duration-instant|fast|normal|overlay` and `ease-standard`.
  Literal durations are rejected by the design test.
- `prefers-reduced-motion` stops all of it. One shared observer pauses motion
  that is offscreen or in a hidden document.

## Layout and information architecture

### Navigation

Owner direction #579, superseding #519. The glass sidebar holds Home, one entry
for each crew member, and Settings at the bottom. The model is `SECTIONS` in
`dashboardNavigation.ts`.

```text
Home
            Send files
Dusty     Caches
            Containers, Models, Temporary folders
Bricks    Apps · Projects · Large files
Twig      Worktrees · Sessions
Tally     Usage · This Mac
            Usage: Workspaces, Controls
            This Mac: Memory, CPU, Disks, Battery, Ports
Hoot      Keep awake
Settings  Cleanup · Agents · App, as a searchable list beside its page
```

- Tabs are the places people go back and forth between: at most three in a
  section, and no second row of tabs under them (#606). Every other view is a
  page `under` the tab someone would look in for it, listed there as a row: its
  name and what it is for, or its live reading. Nothing waits in a menu.
- An open page shows one Back control where the tabs were, naming the place it
  returns to: the page that opened it, otherwise its own tab. Opening a page
  moves the keyboard to Back; going back returns it to the row.
- The app opens on Home. A section opens on the view it last showed, or its
  first available one, never on a page.
- A route whose capability is missing stays as a disabled tab or row that gives
  the reason.
- Route ids are stable, so the tray, the Quick Panel and saved links keep
  working. Sidebar order and visibility are not customizable; saved
  `dashboard_tabs` still load and are ignored.
- Home and Caches are always ready. Any other view loads on first use with a
  named `LoadingState`, and a failed load offers Retry.
- Beta is a label owned by `dashboardStage`; it never changes visibility or what
  a view may do.

### Standard page

**Headline that states the answer → one sentence → rows → closed details → one
floating action.** One primary action per page, in `FloatBar`, last in keyboard
order. `CrewHead` draws the headline with the section's friend standing on its
line; the friend steps aside in a narrow window.

## Components

- **Button**: `primary` (ink, one per task), `secondary`, `outline`, `ghost`,
  `destructive`; sizes `xs` 28, `sm` 32, `md` 36, `lg` 40 px and `icon`. A
  disabled button explains itself nearby. Native attributes are forwarded and
  `class` is merged with `cn()`.
- **Dialog**: every modal renders through `Dialog.svelte`: `showModal()`, Escape
  calls `onCancel`, Tab stays inside and focus returns to the trigger. A raw
  `<dialog>` elsewhere fails the design test.
- **ConfirmDialog** (#603): the one question asked before something happens. A
  title that is the question, one sentence with the size and what cannot be
  undone, the things it is about by name and place, and two equal buttons,
  Cancel first and focused. The crew member who does the work sits on the top
  edge. Required statements are plain checkboxes above the buttons. The time
  left shows only in the last minute; after it, the way on is `Look again`.
  Extra facts go in one closed disclosure. Leave out `onConfirm` to report a
  result with one button. Never build a second review card or ask twice.
- **InlineNotice**: `info`, `warning`, `success`, `destructive`. A title that
  says what happened, the reason, and one action. `role="alert"` only for
  `destructive`. Ink on the page with one coloured mark, never a tinted box.
- **Badge**: plain text with a small dot of its tone.
- **ChoiceRow**: how a word in a sentence is changed (#640): plain words in one
  row right under it, the chosen ones in a soft clay tint, and one line below
  that helps to choose with the reading it is about. One press chooses. A single
  choice closes the row at once; a row of apps stays open, so several can be
  picked. No boxes, bars, sliders or switches inside. Arrow keys move without
  choosing. Opened with a key, the focus goes into the choices, and a choice or
  Escape brings it back to the word (`OpenRow`). A press elsewhere closes
  nothing.
- **TickGauge**: every gauge that only reads is a row of thin flat ticks, 5 px apart, filled up
  to the reading; amber when spent or tight, red only when critical. No track,
  gloss or gradient. An unknown value has no filled tick and no 0%.
- **ToolLogo**: the tool's real mark from the bundled set, or its first letter on
  a stable colour of its own. Decorative; the name always stands beside it.
- **SegmentedTabs**: one `tabindex="0"`, `aria-selected`, `aria-controls`.
- **Switch / Checkbox**: a switch for a persistent setting, a checkbox for
  selection. Position and mark carry the state, not colour alone.
- **LoadingIndicator / LoadingState / LoadingActionContent**: three dots, a named
  wait, and a button that keeps its width while busy. Decorative for
  accessibility; the operation owns the status.
- **Long operations** (#491) name their phase from backend events and add seconds
  elapsed. The clock belongs to the mounted surface. Progress counts finished
  targets only, and a second press never starts a second request.
- **Load phases**: `idle`, `loading`, `ready`, `error`. Only `ready` may render an
  empty list as final. A refresh keeps the previous answer.
- **RemovalOutcomeCard**: the result of a reviewed removal, shared by Projects,
  Large files and Apps. It states each kept reason once and never claims a
  free-space change.
- **EmptyState**: separate states for no match, nothing here, a missing
  capability and a failed load.
- **First-run guide**: one dialog, three steps, always skippable, reopened from
  Settings. It must keep stating that cleaning is permanent removal.

### Brand identity

- The public spelling is always lowercase `neati`, sentence starts included. The
  bundle is `neati.app`; the private executable stays `Neati`. Existing
  credential, bundle and log identifiers are technical and stay unchanged.
- The mark is a clay `n` with two eyes, from the same clay as the crew. The app
  icon and in-app mark come from the render `src-tauri/icons/neati-clay.png`
  (`node design/crew/bake.mjs logo`); the silhouette for the menu bar is
  authored once in `src-tauri/icons/neati-mark.svg`. `pnpm icons:generate`
  derives every size and `pnpm icons:check` detects drift. Do not hand-edit
  generated copies.
- macOS uses a one-ink template PNG for the menu bar and tints it itself.
  Windows and Linux use the full-colour icon.
- The crew are authored as signed-distance shapes in `design/crew/crew.js` and
  rendered to strips at authoring time (`bake.mjs sprites`). Change the source
  and bake again; never retouch a frame.
- Tool marks, their sources and licences are recorded in
  [tool-logos.md](docs/design/tool-logos.md). They are served from the bundle,
  never fetched, stretched or tinted, except that a mark which would vanish on
  the page uses ink.

## Feature-specific patterns

### Home

The free space as the headline, what the crew found in one line per friend, the
disk / memory / CPU as three gauges right under them, the project folders when
there are any, and Keep Awake. The action is always `Clean everything` with a review, `Scan` when there
is no current estimate, or `Open Caches` for a paused scan. Pointing at a line
wakes its friend. Under the lines, and only when there is something to do: the
folder neati thinks holds the person's code, with **Add** beside it, while no
project folder is saved; and the space open apps hold, with the same reviewed way
to close them as Caches. A place that was never checked never reads as empty. A reading that could not be taken says so.

- **A gauge names what is behind it** (#624, #626). The line under the ticks is
  the first app or folder and its amount, always in view. Pointed at or focused,
  that line grows into the list of at most five (`ReadingCard`): the card starts
  on the line, in the same column, and opens downward, so nothing moves and the
  gauge stays readable. It is wider only for a name that does not fit, and opens
  above only when there is no room below. It repeats nothing the gauge says, has
  no buttons, and pressing any of it opens the page.
- **CPU says how warm the chip is**, `12% · 48°C`. Once macOS reports heat, its
  word takes the number's place (`91% · Hot`) and the ticks turn amber. The word
  is the system's verdict; a number of degrees never becomes one.
- While it is hot, one line under the headline names the app that does most of
  the work. Nothing else is said there: what grew stands under Disk.

### Usage

- Every account of every tool is on screen together, one line each: name, plan,
  and its two main windows as gauges. A tool with several accounts names itself
  once above them.
- Hovering, focusing or pressing a line opens a card with every limit, its reset
  time, resets that can still be redeemed, and token totals.
- A window is always named, so a model-specific limit never reads as the whole
  account. A spent one says when it is back. No reading is never 0%. Quotas of
  different tools are never summed.
- Usage, observed processes, cost and disk storage stay separate facts. Session
  identity comes from the observed session, never from a parent editor's logo.

### Quick Panel

- **One line per thing: name, ticks, number.** Everything else (reset times,
  other limits, the reason a scan is partial) waits in the hover card or the main
  window. Never add a second line of supporting text to a row.
- Keep the approved native glass, its 20 px corner and its own cool surface;
  cards that open over it use that surface, not the page's.
- The lead row is what Clean would free, with `Partial` beside it when coverage
  is incomplete, `Deletes permanently` under it, and `Review` beside `Clean`. The
  consequence never lives only in a tooltip.
- One click cleans exactly the backend's preview. A stale or missing scan offers a
  scan instead and never shows old bytes as cleanable. With nothing eligible,
  Clean stays visible and disabled with a reason and Details.
- A finished clean is said in the panel, never in a dialog (#634): the amount
  takes the lead row until there is something to clean again, then one quiet
  line. What was kept stands under it, each reason once. Closing the panel or
  asking for another scan clears it.
- The panel fits between 300 and 740 px within the display's work area once
  settings and capabilities are ready, and keeps those bounds across streaming
  readings. Configured accounts keep their row while loading.
- Subscriptions belong to the open panel. Hiding it releases them.

### Caches and cleanup

- Home cleans caches and project build output together, always through a review
  that names each unit. Caches cleans caches only, and finished worktrees are
  cleared on their own page.
- Caches reads in task order: headline amount, freshness, the ready items with
  one mixed-state select-all, what needs you first (open apps, reviews, actions
  without an estimate), the kinds, closed details, then the floating action. The
  ready amount appears once; the selected amount belongs to the action bar.
- Coverage is qualified in place: `Ready in checked locations`, `Checked
  estimate`, `Last ready-to-clean estimate`, and one line for unread locations.
  Observations that may overlap state the uncertain amount in Scan details.
  Paused, stopped and stale scans keep their measured bytes, select nothing and
  authorize nothing. Unread is never shown as zero.
- A scan names its current area, items found and elapsed time, and offers Stop.
  A cleanup shows the crew at work with the target being removed, its place in
  the plan and the elapsed time. Neither invents a percentage or an ending.
- A selection that blocks the action says so in the action bar, not in a
  tooltip.
- The confirmation lists every unit it deletes, project build output included,
  and executes exactly those (#547). Caches and projects finish before one result
  reports both, with the backend's reason for anything kept. A quit review never
  adds project output.
- Projects with no saved folder asks one question, "Where do you keep your
  projects?", with the best suggestion as the primary action (#548). Adding a
  folder scans it, and Caches checks the folders again when they changed.
- Tool-managed pruning without a reclaim estimate reads `Not estimated`, with
  the tool's role explained. Mixed selections explicitly count actions without
  estimates; measured bytes never imply that those actions reclaim zero.
- **A finished clean is reported on the page, never in a dialog** (#628). The
  headline that counted up during the run stays as `1.4 GB cleaned up`, with one
  sentence for what it mostly was. "Mostly" needs more than half of the bytes.
  Anything not fully removed follows at once: a count, then each reason one time
  with the items it applies to; paths and OS errors stay in closed Details.
- The rest waits behind one closed "What was removed" (`CleanReport`): at most
  five tools and "Everything else", each opening to its item names, then files
  left alone, items already gone and the disk free-space reading. Only a tool the
  backend names is named; never read an app out of a folder name or bundle id.
- The report stays until the person scans, cleans again or leaves the page. It
  has no timer and nothing to dismiss. Starting a run brings the page's top into
  view; ending one moves neither scroll nor focus and is announced once.
- Removed bytes and the disk free-space change are separate readings and never
  stand side by side. Counts that are zero are not shown.
- A Trash that macOS keeps private opens a small dialog that says so and offers
  System Settings (#576), never an OS error beside the button.
- Rebuild cost does not determine recoverability. Preview groups use the
  backend's permanent mutation channel for every current action.
  Rebuild caches are permanently removed and may need downloading or rebuilding.
  Observed advisory stores never increase the cleanup estimate.
- Required cleanup review leads with backend-defined permanent-delete totals and the irreversible consequence, unknown-estimate counts, owner summaries and
  consequences. Exact names and paths live in closed, keyboard-accessible
  disclosures. Keep different modes and consequences separate, retain every
  authorized target in details, and keep Cancel/confirm visible while scrolling.
- Owner-managed actions remain visually distinct by name and consequence.
  Browser offline CacheStorage states that offline assets may need the network
  again while preserved profile data is named. Ready Homebrew downloads and
  Cargo registry archives are selected by default and included in Quick Clean
  through their owner adapters without a second confirmation. Homebrew cleanup
  of installed versions and browser offline stores remain reviewed actions
  outside Quick Clean.
- `Developer Artifacts`: workspace/project list with generated-directory
  amounts aligned in a fixed value column, workspace authorization, and its
  own inventory freshness. Comparable projects share one list surface. Keep a
  warning reason visible in the row, with a neutral `Partial measurement` badge
  for incomplete measurements. Reserve amber for action-level caution and
  explicit partial-cleanup consent, rather than tinting each project row. Keep evidence and rebuild guidance in an
  accessible disclosure. No automatic whole-home scan and no unreviewed
  project deletion.
  Tracked content, nested repository/worktree metadata, deployment keypair names
  and unfinished ownership checks retain their observed bytes and a visible
  reason, with selection disabled. Byte measurement and ownership completeness
  are separate facts. Exact recorded SvelteKit 2.37.1 sync-only `.svelte-kit`
  and Next.js 15.5.14 cache-only `.next` variants may be reviewed as whole units
  only after complete generated-format, ownership and fresh macOS project-use
  checks. Their default `.svelte-kit/types` and `.next/cache/webpack` children
  may qualify independently; select one overlapping parent or child scope at
  a time, with nothing selected initially. Other parent layouts, deployment,
  offline and unknown entries retain observed bytes and a disabled action.
  Do not suggest that custom configuration was evaluated or add these bytes
  to ordinary cleanup totals. Keep exact scope and rebuild consequences in
  the evidence disclosure. Follow
  [the framework removal contract](docs/FRAMEWORK_ARTIFACT_CONTRACT.md).
- `Temporary folders`, a page of Caches: opening it reads the folders. Three
  groups, in this order: what can be deleted (largest first, nothing selected),
  what stays with its one reason, and what neati couldn't read, closed. A
  session's scratch folder shows its agent's logo and project. Items under 1 MB
  are one line with their count and size. Each row says when it was last used,
  whether a program is using it and what it holds; "No program is using it"
  never means abandoned, and the path and evidence sit in `Where it is`. These
  bytes stay separate from cache totals. One dialog names the exact paths and
  asks for the source-loss and unknown-use acknowledgements that apply. The same
  dialog reports the result and the reason for each folder that stayed, then the
  list is read again.
- `Large Files`, `Disks`: searchable size-sorted files and volume capacity. No
  invented disk-map engine.
- `Applications` is the first tab of its section and has a row on Home (#604).
  Each row is the app's own icon, name, when it was last opened, its size and
  one `Uninstall` button; sort by size, by longest unopened, or by name. macOS
  keeping no date is said as such and never sorts as unused. `Uninstall` asks
  once: the app, and each file that goes with it. Data that is certainly the
  app's is ticked; data that might be, or is shared, is listed unticked with
  the reason. A running app gets its own `Quit … first?` question, which
  deletes nothing.
- `Updates` (#610) opens from Apps and asks nobody until its button is pressed.
  Each row is the icon, name, `installed → newer` and one button that says where
  the update happens: `Update`, `Open to update`, `Website` or `Copy command`.
  Apps without an answer stay in a closed list with the reason, never under
  `Up to date`.
- `Opens at login` (#611) opens from Apps. Leftovers first, then what has a
  switch, then what only System Settings can change. A row says its state and its
  maker in words; a switch shows what macOS answered, not what was pressed.
- Applications keeps possible leftover resources in a closed, read-only
  disclosure. Show observed size, typed ownership uncertainty and Reveal;
  protected or incomplete rows never become removal selections or Cleanup
  totals. Refresh public bundle identities explicitly; absence from the checked
  Applications folders is not proof of uninstall.

### Performance

- This Mac is one line per reading (memory, CPU, disk, battery): name, ticks,
  value. Its headline is the system's own memory verdict. A line opens that
  reading in full. The CPU page has a short real history when samples exist. CPU history uses a fixed trailing 2m 30s window, capped at
  60 real samples. The existing foreground refresh advances its right edge and
  expires old entries, including on failed/stale refreshes and reactivation; no
  chart timer or hidden-window sampling is added. Performance uses a 112 px
  plot with visible 0/50/100% and relative-time labels. Recording gaps remain disconnected; empty
  history is named rather than drawn at zero. Single samples and the latest
  point use non-scaling round strokes, never stretched circles.
- The direct Memory destination reuses the subscriber-owned memory panel in a
  page titled Memory.
- Memory pressure is shown first and is distinct from percent used; supporting
  facts are used/total and swap.
- Battery is a small 2D outline with a proportional solid fill: percentage plus
  the actual charging state. Lightning appears only while actually charging —
  AC power alone is not charging. Time remaining appears only when the platform
  returns a meaningful estimate. A desktop without a battery omits the row.
- Warm-up, stale, unavailable, and failed readings are stated instead of being
  drawn as zero.
- Graceful application actions come before force, through the existing backend
  routes and allowlists.

### Agent sessions

Sessions (#508, #509) is a Beta tab beside Worktrees. It lists Claude Code
and Codex sessions grouped by project.
Each project shows a header row with a select-all checkbox, the folder path, the session count and the size. Each session row shows a
checkbox, the capped first prompt (or a short id), the tool, the last
activity, the file count and the size. A project whose folder is gone carries
a `Folder gone` badge. A file date stands in for a missing record date
and is labelled as such. Loading, empty, missing-folder and failed reads are
separate states.

Export is the page's one primary action. Its dialog states the session, file
and byte counts and lists likely secrets as counts per kind. An
acknowledgement checkbox is required before the save dialog opens. Import
opens the file dialog, then a review that names the verified bundle and the
files that are kept rather than replaced. For a folder that is not on this
Mac, a `Choose folder…` action offers a remap. Both dialogs offer Stop while
they run. A row can also keep a copy
or delete that one conversation; delete always asks and says it is permanent.

### Disk map

- One folder is a clay ring (`DiskRing`, #618): its items inside, largest first
  from the top, and two more levels of what is in them farther out and paler.
  The list beside it shows the same items; pointing at one marks the other. The
  first level has the home folder's own folders beside the other places, because
  one piece that is nearly everything answers nothing.
- Each of at most eight large items has its own colour (`data-hue` in
  `src/app.css`), shared by the ring and the dot in the list. A colour here says
  which item, nothing else. Whatever is not one item, "Smaller things" and
  "macOS and more", is plain clay.
- The clay is a gradient whose crest leans toward the upper left, and one
  blurred layer below for the shadow. No filter runs on a piece, and the shadow
  waits until the ring stands still. This is the one place outside the crew
  that looks like clay.
- The middle names what is pointed at, else the total, and goes back up. A
  folder opens out of its own piece and folds back into it. Reduced motion
  shows the new ring at once.
- A piece too narrow to look like a pebble is left out; its bytes stay in
  "Smaller things" or as a gap in its folder. The list is how a keyboard and a
  screen reader use the page, and has every size.

### Containers (Docker)

Missing runtime, stopped daemon, and load failure are different states.
Volumes are stateful resources and are not generic cache; the reviewed owner
actions stay, with no extra global cleanup shortcut.

### Local models

Model weights are not cleanup junk. Provider grouping, model/revision identity,
storage amount, and the supported per-item actions are preserved, including
typed deletion where the backend supports it.

### Development servers

Port, project/tool identity, observed address and exposure come first, then the
resource and action menu. A listening process is not a server neati started,
and release/termination keeps its verified flow.

### Keep Awake

Chosen by the owner from three drawings on January 2, 2027, because a page of
buttons, bars and rows felt cluttered: one big number, then sentences. At rest
the page holds nothing else, and a control is not added beside them.

Everything is set in one way: press an underlined word (`SentenceValue`), press
one choice in the `ChoiceRow` under that sentence, and the sentence says it. Each
sentence opens one row at a time, so nothing above it moves, and all of them are
closed when the page opens. What is true right now is one line in ink under its
sentence; everything that only helps is grey. A button that saves, or has nothing
left to do, keeps the focus (`aria-busy`, `aria-disabled`): a disabled one would
send somebody with a keyboard back to the top of the page.

- **The timer.** Hoot stands over the number: how long the timer will run, grey,
  or the time left once it runs, in ink. − and + beside it take 15 minutes below
  an hour, 30 up to three hours and whole hours above, and one button starts or
  stops. The sentence under it says the length in words, because "1:00" alone can
  be a minute, and its end. The number and the length open the common lengths. The
  end opens the next whole hours, and a text field for any other time has the
  focus, so nobody presses twice to type. "1130" is enough: without am or pm it is
  the next time a clock shows it, it counts as it is typed, and the sentence says
  how it was read. The time field of the system is not used: it speaks the
  language of the Mac, and where that begins with am or pm it takes no digit. Both
  rows stay open until Start. The last word says what the screen does. All of them
  change the same timer, before and during a run. An end on the next day says
  "tomorrow", and the two twelves are "noon" and "midnight". Without an end the
  number is ∞. The next timer starts like the last one, here, on Home and in the
  Quick Panel, whose one button says for how long. A clock time is not remembered:
  it means today.
- **With the lid closed** (#640) is a `SettingSentence` with one switch. It says
  whose work goes on and where it stops: the battery, the heat of the chip and
  the internet. Only AI apps that are on this Mac are offered, with "Any AI app"
  first. A saved limit that is not one of the usual ones stands among them. The
  help under a limit tells the reading it is compared with and how the last
  closed time went; a reading nobody has is named, not shown as zero. The help
  under the apps says how long after their work this Mac sleeps, or what keeps it
  running besides them. The line that says what closing the lid does right now
  stays while it is on, with the short warning about a bag, and so does a last
  time that a limit or macOS cut short. Only a lid that can be closed has the
  green mark: when the work or the internet has just ended, the line says after
  how many minutes this Mac sleeps. A choice never turns the switch on. While it
  is off, the line says so after a choice, and as long as the timer runs, because
  a closed lid ends that as well.
- **Stay awake while an app is open** offers the apps that are open right now, the
  chosen and the added ones, by name, and "Another app…" for any other. Each app
  stands there once: one that neati came with an entry for is that entry, and
  picking it means this very app from then on. One that was just switched off
  keeps its place, and the next press brings it back as it was. The other word
  says whether they count on battery too: none, all, or only some, which are
  picked in one more row of the same kind and then named. What is picked next
  counts like the rest, so the sentence stays true. The line under it says which
  app keeps this Mac awake, or why an open one does not, as soon as it is picked:
  nobody has to wonder whether Start belongs to it. That a closed lid ends this
  stands there too, not under the sentence above, where it would move the choices
  under the pointer. Every app with its own power, screen, agents and process name
  is behind "More options". Names are plain (`awakeRuleName`), and nothing is
  called a "rule".

The state changes only after the backend confirms it. Hoot works only while this
Mac is really kept going, and a lid that can be closed is that too: "On" in the
sidebar, Home and the Quick Panel say so (`awakeSessionLabel`).

### Send and receive files

Bricks carries crates, so Bricks stands on this page (#580). It opens from Home,
because sending has nothing to do with apps or projects (#606). The
headline says what the page does until files are picked, then how many are ready,
or how many are shared and for how long. Then one path from top to bottom: the
picked files, who can download, how long the link lives and how often, and the
floating action that opens the confirmation. The narrower reach, this network,
is the default. An unavailable reach stays visible with its reason. Only once
the public reach is chosen does a missing `cloudflared` say why it is needed,
with the command to copy, a link to Cloudflare's download page and Check again,
never an install button.

The confirmation names every file, says who can download, and states the expiry
in words. Its primary action repeats the reach ("Share on the internet"). While
a share runs, the link replaces the form, and the floating bar holds Copy link
and Stop sharing. Counts say "downloads used" and "finished", because neati
cannot know what the recipient kept. An ended share says why.

A small Send / Receive switch at the right end of the page's tools picks the
direction (#636), and the page comes back to the one used last. Receiving is the
same path with one step less: choose a folder, then Start receiving, whose bar
says who can send and that files travel unencrypted, so no dialog follows. While
it runs, the code and the link stand on top, the headline counts what arrived
and the line below it what is on its way, and the newest file is first. After
the end, one notice says how many files arrived where, with Show in Finder.

### Settings

A grouped list with search on the left (Cleanup, Agents, App) and one subject per
page on the right, as cards. A new setting joins the page it belongs to. Search
finds a page by words its label does not say. No telemetry opt-in, charge limit
or other invented setting. Usage alerts (#536) are off by default and say they
come only from usage neati already collected. Disk alerts (#632) are off by
default and say that nothing is removed.

### Storage access setup

Settings offers macOS storage-access guidance before the first scan; Storage
shows the same setup beside typed privacy-access gaps. Instructions name
Privacy & Security > Full Disk Access, the actual neati.app bundle and the
user-controlled enable switch. The user may leave access disabled and continue
using verified locations. Opening Settings never marks permission granted.

Returning from the explicitly opened Settings flow requests one fresh scan,
deferred until ongoing storage work finishes. No polling or automatic cleanup
is introduced. A Check Access action remains available if focus delivery is
unavailable or macOS requires relaunch. Report actual scan gaps, including
revocation, without asserting an app-wide permission grant. Explain that Full
Disk Access does not grant administrator access or make protected stores
removable; privacy and filesystem permissions may both deny access. Browser
preview states that permission checks require the desktop application.

## Data policy for system readings

- One collector per fact, shared by Overview, Performance, and the Quick Panel
  through subscriber-owned stores. A reading stops when its last visible
  subscriber leaves; a hidden window never polls or redraws.
- **CPU**: a defined system-wide 0–100% normalization across all logical cores,
  sampled no faster than the platform's minimum CPU update interval. Warm-up
  (fewer than two readings), stale (older than the freshness budget),
  unavailable (no adapter), and failed (probe error) are explicit states; a
  percentage is only ever reported from a real pair of readings.
- **Heat**: macOS's own thermal pressure level, plus the warmest sensor on the
  chip, read at most once in 10 seconds. Unknown is stated as nothing, never as
  normal.
- **Busiest apps**: a share of the whole processor per app with its helpers,
  from the pass that reads memory, and only between two passes close together.
- **Memory**: pressure first, used/total and swap as supporting facts. Health is
  never inferred from a single usage ratio and incompatible categories are
  never summed.
- **Battery**: percentage plus the actual charge state
  (charging / discharging / full / plugged-in-not-charging / unknown). Absent
  and unavailable are different from zero.
- **Activity**: current observed adapter and session states only. A resident
  process is not proof of inference, and prompts, edited files, active hours, or
  model generations are never invented.

## Accessibility and visual QA

- WCAG AA contrast: normal text ≥ 4.5:1, meaningful controls, boundaries, and
  focus ≥ 3:1 in both themes. Decorative separators are not the only boundary
  between two interactive regions.
- Full keyboard traversal with visible focus; dialogs trap focus and return it
  to the invoking control. Containers, Dev Servers and Keep Awake use native
  modal isolation with the shared keyboard/focus action. Destructive reviews
  start at Cancel; long editors start at their title. Hidden disclosure controls
  never enter the modal tab cycle, and busy workflows own cancellation.
  Existing cleanup and process dialogs share that visible-control Tab cycle
  while preserving their own plan, Stop and confirmation lifetimes.
- Accessible names, tooltips, and labels on every icon-only button.
- No information is conveyed by colour alone, and long English/Korean labels
  wrap between words instead of shrinking or breaking inside a word.
- Every new screen is checked at 800 × 560, 960 × 660, and a larger desktop
  size, in light and dark themes, with reduced motion enabled.

## Permanent deletion — owner-approved #416

All current removal actions, including files, apps, generated directories and
explicit temporary scopes, permanently delete their authorized units. Existing
review surfaces keep Cancel, expiry and exact scope details, and name that the
action cannot be undone from Trash. Whole temporary folders retain source-loss
and unknown-use acknowledgements. Ordinary safe/rebuild cleanup keeps its
explicit Clean action without an additional mandatory review dialog.

Deletion results distinguish removed file data from measured disk free-space
change. A partial failure must never imply that deleted entries were restored;
only remaining staged entries can return to their original location.

## Reviewed home Trash action

Storage offers a secondary Review Trash action on macOS. It presents the exact
home scope, observed bytes and names before a destructive confirmation. Use the
shared destructive button style for permanent removal, a native modal focus
trap, focus restoration, Stop while running, and per-entry results. Other-volume
Trash is outside this action. Observed Trash bytes do not increase cache
candidates; removed file data is not presented as measured free-space recovery.

## Scan explanations and outcomes

Storage and Settings share the same typed presentation of each item's owner,
backend eligibility and next action. Keep the item list in a keyboard-accessible
disclosure; name unavailable operations rather than offering a cleanup button.
Review links open the relevant category, and owner review reuses the existing
graceful quit flow. A previous scan stays visibly marked as previous.

Observed storage uses a range when containment or shared physical storage cannot
be resolved. Explain that row amounts are upper bounds in that case. Unknown
locations remain visible without contributing an invented zero or cleanup authority.
Results show permanently removed bytes. Disk free-space change is a separate signed reading, including
zero and negative changes; other activity can affect it.

## Inspection diagnostics

Storage and Quick Panel show the backend's typed inspection reasons. Tool
unavailability, unsupported adapters, safety exclusions and unknown causes do
not open privacy setup. Only an actual access refusal at a protected macOS
location offers contextual Full Disk Access guidance; ownership or ACLs may
still be responsible. Diagnostics never change cleanup eligibility.
