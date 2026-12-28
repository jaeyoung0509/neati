# neati Design System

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

neati is a compact, native-feeling macOS and desktop utility for developers.
Its visual direction pairs cool near-white surfaces and ink-blue type with
soft blue-to-cyan actions and blue navigation. Frosted translucency gives navigation and
the Quick Panel a native sense of depth. Technical data and cleanup decisions
stay on legible solid surfaces; amber, red, and green remain semantic signals
for caution, failure, and observed success. The dark theme follows the same
cool-neutral and periwinkle relationship.

The owner-approved direction for issue #378 (October 1, 2026) pairs the
handwritten neati identity with quiet water ripples. Overview and Cleanup use
five thin SVG curves as atmosphere on solid focal surfaces. Two bounded
transform/opacity groups drift over 18–22 seconds at rest and 7–9 seconds during
an actual scan. Stopping freezes the scene into its static composition. The
shared loading indicator defaults to the familiar three staggered bouncing dots
(owner revision #411, October 2, 2026). Quick Panel statuses, busy actions,
Overview and all other main-window loaders use dots. The main Cleanup scan-progress
card alone opts into the handwritten operation word from #409: original connected
cursive pen paths inspired by the neati wordmark. Callers choose its typed word
from workflow state; labels are never parsed to infer it. A 3.8-second paint-only
cycle writes for 2.4 seconds, dots the i, holds the complete word for about 0.8
seconds and gently clears it. There is no moving n, tile or badge; the canonical
brand assets stay unchanged. There are no
filters, frame loops, simulation, telemetry requests, dynamic particles or list
animations. A shared IntersectionObserver removes motion offscreen and in a
hidden document. Reduced motion keeps a static readable indicator; reduced
transparency also removes decorative scenes. Dots inherit their foreground and
retain the original 1.2-second cycle, 0.18-second stagger and 4.5 px rise through
SVG centre geometry and fill opacity. The handwritten brand tone has a readable blue/azure/cyan gradient and a staggered
left-to-right colour pass. Ink tone inherits the action foreground, preserving
contrast on coloured/destructive buttons. `write` draws the pen stroke and
then dots the i; the artwork's `flow` option keeps the whole word readable while
the gradient moves (or a thicker pen segment travels in monochrome). Loading
motion uses only SVG geometry, fill/stroke opacity, stroke dash offset and
gradient stop colour, preserving
the paint-only WKWebView teardown contract without transform/compositor layers.
The former planet scene is no longer used by Overview.

This document is the visual contract. The executable half of it — colour,
radius, type, and motion tokens — lives in `src/app.css` and is enforced by
`src/test/designSystem.test.ts`.

## Product character

The material reference is the macOS Bluetooth popover supplied during the
September 25, 2026 design review: one rounded translucent surface, fine internal
dividers, and crisp text. Use this material for transient chrome and navigation;
keep operational lists on solid working surfaces. The UI UX Pro Max glassmorphism
and accessibility guidance informs this treatment; existing neati tokens and
desktop sizing remain the source of truth.

On macOS 26 and later, an `NSGlassEffectView` using the public `Regular`
style hosts the WKWebView as its `contentView`. This provides native Liquid
Glass behind the sidebar and Quick Panel; the main working surface stays
opaque. The native appearance follows the saved Light / Dark / System setting,
so a light interface never intentionally sits on a dark AppKit material.
A light 18% / dark 55% CSS tint adds the pastel tone. The Quick Panel uses a
20 px native corner radius. Runtime class detection retains the existing
`Sidebar` / `Popover` vibrancy with 62% / 55% tint on older macOS. The two
native materials are never stacked. Browser previews cannot demonstrate desktop
translucency. Windows retains its opaque adapter. Reduced transparency makes
chrome opaque; native visual QA must inspect actual composited readability.

### Protected native glass contract — user-approved v0.3.59

The user supplied the v0.3.59 Quick Panel screenshot on September 26, 2026 as
the accepted reference (issue #304). Its frosted surface transmits broad desktop
colors and light/dark regions while blurring detail; text, icons, and controls
remain crisp. Preserve this appearance in both navigation chrome and the Quick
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

- Native desktop developer utility, not a marketing dashboard.
- Calm, technical, trustworthy. Ink blue carries reading text. The mark's own
  blue (`#376CDA`, deepened for contrast) identifies the one primary action of
  a task and checked switches and checkboxes (owner direction #521, November
  24, 2026). Icon tiles are a pale tint of that blue. Since #541 (November 29,
  2026) selected navigation is a raised card-colored pill with the label in
  `--primary`, so the saturated blue stays with the one primary action. Generic resource readings use cobalt; green is
  reserved for a completed success or cleanup eligibility and never marks a
  control's on state.
- The user-approved neati B identity (September 28, 2026, #334) is a flowing,
  rounded lowercase `n`, white on a restrained blue tile. Its lifted tail adds
  warmth without a face, mascot, cleaning prop, or status badge. Use the same
  stroke geometry and round terminals in the monochrome macOS template.
  The original handwritten `neati` wordmark is reserved for brand headers;
  controls and operational text retain the system font. Its color follows the
  foreground token in both themes and it exposes the accessible name neati.
  The mark has no status dot or badge.
- A logo is identity, not a trust certificate. No screen claims a machine is
  healthy, safe, or protected in general terms.

## Foundation and semantic tokens

The canonical colour, typography, radius, and motion tokens live in
`src/app.css`, using Tailwind CSS 4's CSS-first `@theme` configuration.
Tailwind's Vite plugin is the only build integration; there is no legacy
JavaScript theme configuration. The root app targets the Tailwind 4 WebView
baseline (Safari 16.4+, Chrome 111+, or Firefox 128+) and keeps the onboarding
package on its own independent Vite pipeline. `pnpm build` verifies the
generated CSS contains the utilities the redesign depends on before a bundle is
considered valid.

### Colour and surface hierarchy

Tokens are stored as bare HSL triplets so both themes can be swapped without a
rebuild. Measured contrast (WCAG 2.1, sRGB) is recorded per pair; normal text
targets ≥ 4.5:1 and meaningful controls, boundaries, and focus target ≥ 3:1.

| Token | Light | Dark | Role |
| --- | --- | --- | --- |
| `--background` | `228 26% 95.5%` | `222 24% 8%` | Cool window / page |
| `--card` | `0 0% 100%` | `222 20% 13%` | Solid working surface |
| `--secondary` | `230 35% 94%` | `222 20% 12%` | Sidebar and grouped surface |
| `--accent` | `223 82% 94%` | `219 42% 24%` | Selected / quiet blue surface, icon tiles |
| `--border` | `228 22% 89.5%` | `220 16% 21%` | Decorative hairline separator |
| `--border-strong` | `225 13% 49%` | `220 20% 49%` | Essential boundary (inputs, interactive chrome) |
| `--foreground` | `225 24% 17%` | `230 35% 95%` | Ink-blue primary text |
| `--muted-foreground` | `222 10% 39%` | `220 14% 74%` | Supporting text |
| `--primary` | `221 64% 42%` | `220 86% 76%` | Readable blue text accent, selected navigation |
| `--action` | `221 66% 48%` | `221 86% 72%` | Primary button: the mark's blue, deepened |
| `--action-end` | `214 72% 45%` | `210 82% 70%` | Primary button gradient end (short azure lift) |
| `--control` | `221 66% 48%` | `221 86% 72%` | Checked switch track, checked checkbox, native `accent-control` inputs |
| `--control-foreground` | `0 0% 100%` | `225 52% 12%` | Checkmark and on-state switch thumb |
| `--meter-start` | `222 78% 55%` | `225 90% 76%` | Royal blue gauge start |
| `--meter-middle` | `209 87% 44%` | `204 90% 69%` | Azure gauge middle |
| `--meter-end` | `193 74% 33%` | `187 62% 60%` | Cyan gauge end |
| `--meter-track` | `218 24% 90%` | `220 18% 23%` | Gauge track |
| `--action-foreground` | `0 0% 100%` | `225 52% 12%` | Text on the primary button |
| `--primary-foreground` | `0 0% 100%` | `224 48% 13%` | Text on saturated cobalt surfaces |
| `--ring` | `220 82% 36%` | `217 88% 68%` | Focus outline |
| `--success` | `162 71% 24%` | `157 58% 68%` | Safe candidates, protected items, healthy readings |
| `--warning` | `33 100% 27%` | `38 76% 63%` | Rebuild caches, cautionary states, elevated pressure |
| `--destructive` | `3 71% 41%` | `4 75% 70%` | Destructive actions, kills, hard errors |
| `--ai` | `221 64% 42%` | `217 85% 72%` | AI metadata accent, shared blue family |

Measured contrast is enforced from the executable tokens in
`src/test/designSystem.test.ts`. Normal text targets ≥ 4.5:1 and meaningful
controls, boundaries, and focus target ≥ 3:1 in both themes. Keep supporting
copy readable on both the cool canvas and white working surfaces; do not rely
on a previous palette's contrast measurements when changing a token.

The dark palette is checked by the design-system contrast test whenever its
tokens change. Translucent chrome falls back to an opaque surface when the
system requests reduced transparency.

Decorative `--cosmic-*` tokens are separate from semantic status colours.
Reduced transparency removes atmospheric backgrounds and the ripples. Narrow
content areas hide the artwork before it can crowd text or actions. Cards and
data tables retain solid surfaces in both themes.

The brand mapping uses a pale blue selected surface and the mark's saturated
blue for the primary action and checked controls in light mode. Dark mode uses
a light tint of the same hue for both, with dark text. This keeps action text legible and selected state distinct
from both the page and the action. Brand colour is never the only carrier of
meaning: every selected, safe, or cautionary state also carries text, an icon,
or a shape. Success remains green because it names an observed outcome, not the
brand.

### Keyboard focus

`--ring` is the focus token in each theme, applied through one recipe:
`focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring`
(buttons add `focus-visible:ring-offset-1`). The former `.focus-ring` outline
helper is retired and rejected by the design test. A focus ring is never removed without a visible replacement. Measure
it against the surface immediately outside each focused control, including
offset rings, rather than assuming every control sits on the page background.

### Typography scale

- System UI font with Korean fallbacks for labels, navigation, prose and
  numbers; monospace only for paths, ports, commands and identifiers (#521).
- Numbers (bytes, percentages, counts, prices) use the system font with
  tabular numerals (`tabular-nums`), so a value that changes in place does
  not shift; key metrics add `font-semibold tracking-tight`. Timestamps and
  status words are prose, not monospace.
- Page headings: `text-title` (22 px). Key metrics: `text-metric` (28 px) or
  `text-metric-lg` (32 px) for a single headline metric per page.
- Body and controls: `text-body` (13 px) / `text-sm` (14 px).
- Supporting information: `text-meta` (12 px). Captions and timestamps:
  `text-caption` (11 px). Micro badges and status dots: `text-micro` (10 px).
- These named steps plus `text-sm` are the whole scale. Tailwind's `text-xs`,
  `text-base`, `text-lg` and `text-xl`…`text-9xl` are rejected by the design
  test: `text-xs` duplicated `text-meta` with a shorter 16 px line height, and
  the larger steps sat between `text-sm`, `text-title` and `text-metric`.
- A critical warning never uses `text-micro`, and "9 px" warnings are not
  allowed anywhere. Arbitrary `text-[Npx]` utilities are rejected by the design
  test; use the named steps.
- Native system fonts come first; no optional locally installed font changes
  the application's default appearance. Do not download a body font.
- Body copy uses 13/20 px and supporting text 12/18 px. Page subtitles use body
  text with a bounded reading width. Headings may balance across lines; Korean
  words stay together, with overflow wrapping as the long-token fallback.
- Section labels use sentence case instead of all-caps tracking. Technical
  values retain monospace/tabular numerals; descriptions and status sentences
  use the body font. The approved handwritten wordmark remains unchanged.
- Copy names the user's task and measured outcome, not implementation jargon:
  `Found in scanned locations`, `Cleanup complete`, and `Completed items`.
  A completed action is not a promise of disk-space recovery. Unknown estimates,
  partial scans, protected items, removed bytes and disk free-space changes keep their distinct meaning.

### Spacing, geometry, and density

- 4 px spacing scale: 4 / 8 / 12 / 16 / 24 / 32 px.
- Radii: 10–12 px controls (`rounded-md`/`rounded-lg`), 16 px grouped surfaces
  and rows inside a surface (`rounded-xl`), 20 px overlays and the Quick Panel
  shell (`rounded-2xl`). `rounded` (4 px) is reserved for inline technical
  tokens (paths, ports, key caps) and micro chips. Neither hard squares nor
  pill-shaped everything.
- Main window: 960 × 660 default, 800 × 560 minimum, expanded by users on
  larger displays. Sidebar 224 px expanded, 64 px collapsed.
- Content insets are driven by the **content width**, not the viewport: 16 px
  until the content column passes 48 rem, 24 px above it. `<main>` is a
  container (`@container`) so a 960 px window and a 1440 px window inset the
  column by the same rule when the sidebar is expanded.
- Resource rows 52–64 px; compact rows 40–44 px; main controls 32–36 px high;
  icon-only targets at least 28 × 28 px, preferably 32 × 32 px.
- Separate a flexible name from a fixed-width value or action column. Keep a
  value and its unit together, wrap long names between words, and let technical
  paths truncate into a readable detail surface instead of shrinking every
  label.
- Group comparable rows inside one surface. Never nest a card around every
  line. Working cards (`Card`, `surface-raised`) separate by a hairline border
  and one soft, low shadow rather than a strong outline (#541); dense rows
  inside them stay flat so the glass layer remains distinct.
- A headline reading's unit is quieter than its number (#541): `AnimatedValue`
  sets a trailing `B`…`PB` or `%` (plus one trailing word such as `used`) in
  `.metric-unit`, which shrinks to 0.6 em in muted ink only at metric sizes
  (`text-metric`, `text-metric-lg`, the Overview and Quick Panel readings). The
  text, separators included, is unchanged for assistive technology.

### Native window corners

The rounded main-window silhouette is owned by macOS. neati keeps the real
overlay title-bar controls, drag region, resizing, full-screen behaviour, and
the OS shadow. On macOS its WebView backing is transparent so native vibrancy
shows through the sidebar; the main content paints an opaque surface. CSS
`border-radius` does not round the OS window. The Quick Panel keeps its transparent, undecorated backing and
clips its own 20 px radius, which is what the shadow and hit testing follow.
Do not simulate traffic lights in CSS and do not add private window hacks to
chase a mockup radius.

## Motion specification

Functional motion communicates state change; it never delays input, replays a
list, or animates a number continuously. The actual new value appears
immediately and no intermediate values are invented. A value that has stood
still for at least 10 seconds gets a small reveal when it changes (2 px,
180 ms, no overshoot). A live reading changes on every poll, so it updates in
place (#568, replacing the 6 px reveal of #378). Tabular numbers and reserved
metric slots keep the layout still. One shared, subscriber-owned observer
handles visibility and accessibility preferences; no animation timers are added.

Entering content uses the four utilities in `src/app.css` and nothing else:
`enter-page` (a page or tab), `enter-reveal` (a menu or an opened disclosure),
`enter-fade` (a notice) and `enter-late` (a loading card, which appears only
when the wait passes 150 ms). `Dialog` and `<details>` get theirs from the open
attribute. Leaving is always immediate, so focus never waits. A dialog that
follows another within one workflow keeps the page dimmed and only fades its
content. Selecting a tab never moves its neighbours: the bold width is always
reserved. Attention loops (`animate-ping`, `animate-pulse`) are not used.

### Material and emphasis

- New installations open in the light theme. A saved theme choice is retained.
- The sidebar and Quick Panel header/footer may blur the content behind them.
  The Overview cleanup focal surface is a solid near-white surface with a
  restrained cobalt edge.
  File lists, category rows, dialogs, warnings, and selected cleanup targets
  also use solid surfaces.
- Keep gradients, decorative rings, inflated type, and repeated floating cards
  out of operational screens. Reduced transparency substitutes an opaque
  chrome surface, and reduced motion removes decorative movement.
- Give each operational surface one focal point: a primary action, meaningful
  state, or key measured value. Supporting metadata stays quieter, and
  comparable values align to one column.
- Use surface luminance and blue/lavender accents and surface grouping to add character before adding
  decoration. Reserve saturated cobalt for actions, selection, focus, and a
  small number of identity cues.
- The cleanup workflow has one visible phase at a time: cache selection,
  execution, then inventory refresh. While refreshing after a completed clean,
  hide the old selection toolbar and category list. The result dialog opens
  after the new inventory is measured. Overview and Quick Panel use the same
  cleanup phase projection: stale, failed, unknown, and partial inventories
  never render an unverified zero as a confirmed cleanable total.

| Interaction | Duration & easing | Behaviour |
| --- | --- | --- |
| Hover / focus / pressed | 100–140 ms (`--duration-instant`, `--duration-fast`) | Colour, border, or opacity only; dense rows never move |
| Navigation / content change | 140–180 ms (`--duration-normal`) | Opacity plus at most 2–4 px translation; route changes never queue |
| Dialog / sheet | 160–220 ms (`--duration-overlay`) | Opacity-led; focus is trapped on open and returned on close |
| Value update | 180 ms, cubic ease out | Actual reading replaces immediately; only a value that stood still for 10 s gets a 2 px reveal |
| Sidebar collapse | 180 ms | Width only; every icon keeps its position, labels fade, content stays fluid |
| Observed working state | 2–3 s breathing dot | Only for an actually observed, currently running agent session while the surface is visible |

Components spell motion through utilities generated from these tokens:
`duration-instant`, `duration-fast`, `duration-normal`, `duration-overlay` and
`ease-standard` (`--ease-out-cubic`). Literal `duration-N` and arbitrary
`ease-[…]` values are rejected by the design test. Keyframe animations that are
not transitions (loading dots, ripples) keep their own timing in the component.

`prefers-reduced-motion: reduce` removes decorative movement: breathing,
spinners, and every transition are disabled while value updates and focus
feedback remain. Nothing animates in a hidden window.

## Layout and information architecture

### Navigation

The tab strip and its More menu share one rule across the content width (#548).
More sits right after the tabs and says what each view is for in a few words. A
section never shows a strip with a single tab. Tabs inside a page use the
segmented appearance, so they never repeat the section's underline strip.

Owner direction #519 (November 24, 2026, superseding #450): the sidebar holds
three sections and Settings. Each section shows at most two primary tabs; the
rest sit in one More menu. Every feature is still reachable; none was removed.

```text
Home              Overview · Performance      More: Disks · Share
Clean             Caches · Projects           More: Large Files · Apps · Containers · Models
Agents            Activity · Sessions         More: Ports · Keep Awake · Controls

Settings          anchored at the bottom; Cleanup · Agents · App groups
```

- A More view opened from the menu or a deep link shows as the active tab.
- Home always opens on Overview, the one main path: the cleanup summary and
  action, the three readings, and Keep Awake. Containers, Models, Ports, AI
  activity and Battery live in their sections, not repeated on Home (#523).

- A section opens on the view it last showed, or its first available view.
  The app opens on Clean → Caches when cleanup is supported.
- One underline tab strip sits above the page for a section with more than one
  view. A focused detail (a cache category, the standalone Memory page) hides
  it so the page keeps a single selector. A page's own local tabs stay below
  its header.
- A view whose platform capability is missing stays as a disabled tab whose
  tooltip states the reason.
- Route ids are unchanged (`storage`, `docker`, `development_servers`, …), so
  the tray, the Quick Panel and saved deep links open the same view. Legacy
  `memory` and `disk` ids still normalize.
- The sidebar is fixed: order and visibility are no longer customizable. Saved
  `dashboard_tabs` still load and are ignored.
- `Overview` summarizes the existing services and links to them; it is not a
  second policy layer and it never mounts a full route offscreen to collect
  data.
- The Clean entry carries the reclaimable total from the current scan.
- A view never repeats its section's tabs as a selector or a cross-link button.
- One name per view (#462): a view's page title is its section tab label
  (Caches, Projects, Large Files, Apps, Containers, Models, Disks; Performance,
  Ports, Keep Awake; Activity, Sessions, Controls; Home). Copy that sends someone to the
  cleanup views says **Clean**, the section's name.
- A view starts at the top: the content column scrolls to 0 whenever the open
  view changes.
- Caches and Overview are always ready. Any other view, the first time it
  opens, shows the shared `LoadingState` naming it (`Opening Containers…`)
  while its code loads (#540), and a failed load is a destructive
  `InlineNotice` with Retry. A view opened once renders at once afterwards.
- A summary card is as tall as its content. A rule or an actions row is drawn
  only when it has something under it, so the list it summarizes stays in the
  first screen at the default window size.
- One primary action per surface. The primary button carries a cobalt hairline
  and semibold label over the unchanged action tokens; a neighbouring action is
  `ghost` or `outline`.

### Standard page pattern

**Page heading + one contextual action → useful summary → filter/list →
details when requested.** Not every screen is a row of equal-weight metric
cards; a page that has one task shows one task.

Summary cards are navigation, not concealed destructive buttons. A summary
click opens the exact destination with its relevant filter or selection
context, and returning restores the list, filter, and scroll position while the
inventory is still valid.

## Components and interaction contract

- **Button**: semantic variants (`primary`, `secondary`, `outline`, `ghost`,
  `destructive`) and distinct sizes (`xs` 28 px, `sm` 32 px, `md` 36 px,
  `icon` 32 × 32 px) with the shared focus recipe, a visible disabled state,
  and a tooltip or explanation when disabled. Native attributes (`type`,
  `aria-*`, `title`, handlers) are forwarded as written, and `class` is merged
  through `cn()` (`clsx` + `tailwind-merge` taught the named type steps) so a
  caller's override wins regardless of stylesheet order.
- **Dialog**: every modal renders through `Dialog.svelte`. Mounting it calls
  `showModal()`, Escape calls the owner's `onCancel`, Tab stays inside, and
  unmounting closes it and returns focus to the trigger (or an explicit
  `returnFocusTarget`; `restoreFocusOnClose` lets a confirmation hand focus to
  the next step). One shell: `rounded-2xl`, 1 px border, `bg-card`,
  `shadow-xl`, `backdrop:bg-foreground/30`; sizes `sm`…`xl`, `compact` density
  for the Quick Panel, `flex` layout for a fixed header and footer, and a
  `destructive` tone border. A raw `<dialog>` elsewhere fails the design test.
- **Cleanup history**: a flat list inside one surface, newest first, five rows
  before a disclosure. Each row is a date, an item count and a monospace byte
  total; outcomes that did not fully succeed are named in `--warning` text.
  The summary line repeats that removed data is not a free-space measurement.
- **First-run guide**: one `Dialog` with three steps (what neati cleans,
  permanent removal, optional setup), a visible step count, Skip always
  available, and focus moved to the step heading on each change. It appears
  once and is reopened from Settings → General. It never blocks scanning.
- **Card / surface**: `bg-card` + 1 px `--border` + `rounded-xl`. Data rows
  remain opaque; the optional `surface="subtle"` variant groups rows on
  `--secondary`. Navigation and Quick Panel chrome carry translucency. A card is
  a static surface; its actions are Buttons or links inside it.
- **Status surfaces**: one recipe per tone — `status-panel-{warning,destructive,success,ai}`
  (30 % border, 5 % fill) for an explanatory box, and
  `status-chip-{…}` (30 % border, 10 % fill) for a compact notice or badge.
  Text colour stays with the caller. Hand-built `border-<tone>/N bg-<tone>/N`
  pairs are rejected by the design test.
- **v1 core and Beta**: Overview, Caches, Projects, Large Files, Apps,
  Performance and Keep Awake are the v1 core. Containers, Models, Ports and the
  AI views are labelled **Beta** with one small badge on their section tab and
  a tooltip. Beta is a label owned by `dashboardStage`; it never changes
  visibility or what a view may do.
- **Section navigation**: selected navigation is a raised pill on the card
  surface (hairline and soft lift; a tinted accent in dark) with cobalt text,
  and carries `aria-current="page"` (#541). Section tabs use the `underline`
  `SegmentedTabs` appearance with `role="tablist"`.
- **Badge**: status carries text meaning beyond colour (`success`, `warning`,
  `destructive`, `ai`, `outline`), at `text-caption` or above, on the
  `status-chip-*` recipe.
- **ProgressBar**: 4–8 px tall, no looping shimmer, no indeterminate gradient.
- **ByteValue**: monospace tabular numerals for every byte metric.
- **LoadingIndicator**: three staggered bouncing dots by default, in compact
  20×16 / 23×20 / 26×28 px slots for `xs` / `sm` / `md`. Only the main Cleanup
  scan-progress card sets `variant="handwriting"`; its connected cursive word
  uses 64×24 / 76×28 / 104×38 px slots for `loading`, with longer words growing
  proportionally at the same letter height. Typed `word`, `size`, `tone` and
  `motion` options remain available for that artwork. Adjacent system text names
  the operation, and compact actions reserve their complete content width.
  Quick Panel dots sit inline with one short status sentence rather than a
  separate word row. Static dots or a fully written word replace motion on
  hidden, offscreen, inactive, reduced-motion and reduced-transparency surfaces.
  Both variants are decorative for accessibility; their operation owns the status.
  `LoadingActionContent` overlaps the idle and busy slots so both determine
  the reserved action width; only the active operation is exposed. Buttons use
  dots in the readable action foreground, while Quick Panel statuses use inline
  dots and accurate system-font operation text. It never supplies a percentage, completion time
  or new telemetry requests.
- **Long operations** (#491): catalog cleanup, update install, a running
  removal plan and the OpenRouter browser sign-in name their current phase from
  the events the backend already sends (`Removing npm cache · 3 of 12`) and add
  seconds elapsed (`ElapsedTime`). The clock belongs to the mounted surface and
  stops in a hidden document; the phase sentence is the live region, not the
  seconds. A wait with a backend limit states it. Progress bars count finished
  targets only. Every such action is disabled while it runs, so a second press
  never starts a second request.
- **Load phases**: a first read is `idle`, `loading`, `ready` or `error`
  (`utils/loadPhase.ts`). Only `ready` may render an empty list as final; before
  it, the view shows `LoadingState`. A later refresh keeps the previous answer.
- **RemovalPlanCard**: the one-shot permanent-removal review shared by
  Projects, Large Files and Apps. The view supplies its title, count/size line,
  consequence note and expiry recovery; the card owns the countdown, the
  expiring/expired tones, focus on the recovery action, and the busy and
  disabled states of Cancel and the destructive confirm.
- **AI usage rows** (#531, #533): a Quick Panel row keeps one text line and
  one gauge. The line names its window ("5h · 38% used · Resets in 3h"); a
  spent window that continues on credits reads "Weekly limit spent · credits
  87% used", never a bare 100%. Free limit resets are a count pill beside the
  name with the expiry in its tooltip; neati reports them and never redeems.
- **RemovalOutcomeCard**: the result of that review in the same three views
  (#528). A run that removed nothing leads with "Nothing was removed" and its
  reasons in the open; otherwise the kept reasons fold under "Why … kept".
  Identical reasons are counted once, and the size never claims a free-space
  delta.
- **AnimatedValue**: brief reveal for headline readings only; no row-list replay,
  no interpolated totals, no motion while hidden or under reduced motion/transparency.
- **SelectionToolbar**: a dock that floats over the list it acts on (#548):
  opaque card, `rounded-2xl`, one soft shadow, 12 px above the window edge, with
  rows fading out behind it. Count, measured bytes, the permanence note, and one
  primary action; no unrelated action sits beside it.
- **PageHeader**: title, one sentence, and the page's actions, on every view
  (#548). No icon tile: the sidebar and tab already carry identity.
- **Focus**: a surface that sets its own `box-shadow` outside Tailwind's layers
  (`.neati-action`, the sidebar pill) also sets an `outline` for
  `:focus-visible`, because the shadow hides the ring utilities (#548).
- **Contrast**: `prefers-contrast: more` strengthens `--border` and
  `--muted-foreground`. Glass material is unchanged.
- **SegmentedTabs**: `role="tablist"` with one `tabindex="0"`, `aria-selected`
  on the active tab, and `aria-controls` pointing at the panel; the selected
  tab uses the pale blue `--accent` surface rather than a dark pill.
- **Switch / Checkbox**: switches are for persistent on/off state only,
  checkboxes for selection. The enabled switch track and the selected checkbox
  use `--control` with its paired `--control-foreground` mark (#521). An
  unchecked switch is a grey track with a light thumb, as on macOS; position,
  not colour alone, carries the state, and both themes retain the shared
  visible focus ring.
- **Button**: `primary` is the brand action (one per task); `outline` is a
  hairline on a raised card surface, because its label already carries the
  boundary; `secondary` and `ghost` tint to `--accent` on hover.
- **Badge**: a rounded pill in the caption step.
- **EmptyState**: separate states for empty search results, no inventory,
  missing platform capability, and failed loading.
  Cleanup distinguishes a verified empty scan from an unread/partial result,
  stale previous results and retained-only inventory. Unknown totals use a dash;
  known partial totals are labeled as checked locations. Empty or retained-only
  lists do not show an unusable bulk selector or cleanup toolbar. The header's
  Scan Storage action remains available, with reason-specific recovery nearby.
  Permission setup uses an accessible disclosure for the detailed instructions.
- **InlineNotice**: variants `info`, `warning`, `success` and `destructive`
  (one name per tone, shared with Badge and Button). `role="status"` for
  information, `role="alert"` for `destructive`,
  with the concrete reason and, when the action can be retried, one retry.

### Brand identity

- The public product spelling is always lowercase `neati`, including sentence
  starts, native titles, accessibility labels and installer display names.
  The bundle is `neati.app`; the private desktop executable remains `Neati`
  (`Neati.exe` on Windows), never installed onto PATH. CLI issue #335 owns the
  future `neati` command. Existing credential, bundle and log identifiers stay
  unchanged; they are technical identities, not display copy.

- neati's own mark is authored once in `src-tauri/icons/neati-mark.svg`.
  `pnpm icons:generate` derives every packaged size, native `.icns` / `.ico`,
  the menu-bar PNG, public assets, compact frontend SVG, and its registry hash.
  `pnpm icons:check` detects drift. Do not hand-edit generated copies or recreate
  the n with a font, emoji, or another icon library. The registry key and
  generated frontend filename are both `neati`.
- The master owns the white n stroke; the generator owns the blue tile.
  Compact artwork has no external shadow or Dock padding,
  so the 20 px Quick Panel and 24 px sidebar uses remain readable. The native
  tile has its own padding and restrained relief. Preserve B's rounded pen
  gesture. The monochrome template derives its path, width and caps from the
  same master; never draw a different menu-bar n.
- macOS uses a black-alpha 44 px template PNG for its 22 pt menu-bar surface;
  AppKit owns the light/dark appearance. Windows/Linux use the full-color tray
  icon, never a black template. These logo variants do not change window glass
  materials or their tint. Use the same blue compact tile in light and dark themes.
- `BrandIcon` resolves an identity through one typed registry: a reviewed local
  asset when the copyright holder's licence clearly permits redistribution, and
  otherwise a neutral two-letter monogram beside the factual product name.
  Provider lists in the Quick Panel and AI usage view use names without identity
  icons, so mixed asset availability never changes their hierarchy.
- Reviewed assets live in `src/lib/assets/brands/`, are served offline from the
  bundle, keep their intrinsic proportions and colours, and are never filtered,
  recoloured, distorted, or clipped. The asset register with source URL,
  revision, licence, and notices is `docs/design/brand-assets.md`.
- A brand mark is decorative next to its name (`alt=""` / `aria-hidden`); the
  adjacent text carries the accessible name.
- Tool rows use 18–20 px action glyphs and a 32 px identity slot (24 px
  artwork) so logos sit next to useful names rather than in a wall of
  promotional cards.
- The Quick Panel and main sidebar share the same neati asset and restrained
  functional navigation icons. Provider rows never borrow sparkle or rocket
  symbols as substitute logos.

## Feature-specific patterns

### Overview (control tower)

Compact heading, a cleanup summary with one primary action (#548), CPU / memory / disk tiles showing real measurements, a compact battery
reading, a
compact list of active tools and services, and a compact Keep Awake control. At
960 × 660 the next action and the core metrics are visible without scrolling;
secondary detail scrolls. Each tile opens its exact detail page.

The primary action follows the state: `Review and clean` opens Caches when there
is a current estimate, `Scan storage` / `Scan again` starts a scan when there is
not, and `Open Clean` continues a paused one. `Running apps…` opens the Memory
page, which owns the lease-backed, graceful-before-force quit flow. The amount is
stated once; a selection line appears only when it differs. Home never advertises
an automatic CPU or RAM cleanup.
Overview subscribes to the shared memory collector only while visible.

### Quick Panel

- At 320–400 px, use compact full-width reading rows. A label, current value,
  and one supporting fact should fit in roughly 48 px; details stay in the
  main window. The header and footer stay fixed while the body scrolls.
- The panel fits once after saved settings and platform capabilities are ready,
  between a 300 px minimum and a 740 px maximum, capped by the active display
  work area. Keep those bounds across streaming readings, provider states and
  repeated openings. Refit for saved section/provider preferences, capability
  availability, width or display work-area changes; preserve tray
  alignment when reopening the persistent window.
- Visible metric subscriptions belong to the current activation and selected
  sections. Removing a section, hiding, or unmounting releases that consumer
  once; retries must not accumulate polling or stop another visible consumer.
- Cleanup is the lead actionable summary. A missing or stale scan shows an
  explicit scan-needed state and `Scan Again`; it never presents stale bytes
  as verified cleanable space. A fresh non-zero estimate may use the focal
  value treatment. Scanning, cleanup, and post-clean verification use the
  shared three-dot loader beside one short status sentence. Hide stale
  category rows and review actions until the new inventory is ready.
- Current complete and partial scans offer one-click `Clean` for backend-verified
  Safe and Rebuild caches. There is no mandatory review dialog for ordinary
  cache cleanup. Unknown locations never contribute bytes or authorization;
  incomplete items, running owners, and stateful operations stay outside direct
  cleanup. Show the measured result immediately while the follow-up scan checks
  what remains. Preserve the approved native glass material.
- A current scan with no Quick Clean candidates keeps `Clean` visible and
  disabled, with a visible reason and a secondary `Details` action. Explain the backend's typed access/scan gaps and counts of reviewable,
  blocked, recent, advisory, and policy-gated items inside the panel. Keep an
  explicit rescan and a route to Storage. Partial coverage does not disable
  direct cleanup of verified caches. Classification remains backend-owned.
- Nonnumeric scan states use compact system text, never the large numeric
  byte style. The cleanup summary uses a compact icon, stable `Cleanup` label,
  small status or byte value, and exactly one contextual action. Detailed
  reasons are available in the tooltip and Storage, not a repeated paragraph. It has no leading
  warning stripe or bright enclosing border; resource icons
  share one pastel treatment.
- Resource values align consistently and carry more visual weight than their
  labels and metadata. Use a compact proportional indicator only when it
  represents a measured quantity; memory pressure remains separate from used
  memory.
- Show each AI provider once. Merge observed sessions into its identity row,
  use a readable name and an explicit loading/stale/unavailable state, and
  express reset times with units rather than a bare minute counter. AI activity
  uses typography and grouping for identity, with no separate purple brand.
- Loading provider usage uses inline three-dot feedback. Stale usage has
  a labeled refresh action in place. The battery row uses the same filled
  indicator as the dashboard, including a bolt only for actual charging.
- On macOS the Quick Panel follows the protected native glass contract above:
  Liquid Glass where available, Popover only as the older-macOS fallback. The
  surface must reveal the desktop behind it. Respect Reduce Transparency.
- The reclaimable amount is the panel's headline (`quick-cleanup-value`). Beside
  the one-click Clean, the panel states that it deletes permanently and offers
  `Review first`; that consequence never lives only in a tooltip (#548). When
  nothing is eligible, the disabled Clean is a quiet secondary button.
- Cleanup and Keep Awake keep their actions within the same flat row hierarchy.
  The storage safety and freshness rules do not change with the presentation.
- Memory leads with the measured used amount. Pressure is a smaller explicit
  label (`Low pressure`, `Elevated pressure`, or `Critical pressure`), not a
  large monospace verdict. Overview follows the same hierarchy and displays
  total capacity, swap when present, and a usage bar separately from pressure.

### Gauge And Accent Treatment

Normal gauges are one flat `--action` fill on a neutral track (#548); a gradient
that rescaled with every fill looked like a scale without being one. Quick Panel
disk readings, main-window disk/memory readings, and AI usage bars use the same
fill. A spent limit uses `--warning` and reads "Limit reached"; other warning and
error fills retain their semantic colors. Labels and numbers remain solid,
readable colors.
Quick Panel text uses zero tracking and tabular numerals; metric values use
medium weight. None of these accents changes native glass tint or opacity.

Quick Panel AI rows add a compact usage gauge beneath their usage/reset text.
Configured providers keep their row and gauge slot when absent from a partial
response. Reserve the gauge space while data loads; render a meter only for a
verified finite usage window. Longer status copy can use the body scroller.
The gauge and text refer to the same window: the one closest to its limit, or the
credit limit while a spent window continues on credits (#548). The window is
always named, so a model-specific limit never reads as the whole account. Loading,
stale, disconnected, unavailable, and session-only rows never imply a quota.
Freshness follows each streamed provider independently until the aggregate
snapshot completes. Visible Quick Panels subscribe to the shared TTL refresh;
hiding the panel disposes that subscription. Stale copy asks for a refresh and
must not suggest that the account has exhausted its quota.

### Storage

- The category list starts with a global Select all checkbox showing mixed
  selection. It selects eligible idle items, including owner actions that still
  require confirmation; running owners and protected rows are excluded. The
  estimate explains ready-now, close-app-first and review-required bytes rather
  than implying that every candidate is immediately removable.
- The confirmation lists every unit it deletes, project build output included,
  and executes exactly those (#547). Caches and projects finish before one result
  reports both, with the backend's reason for anything kept. A quit review never
  adds project output.
- Projects with no saved folder asks one question, "Where do you keep your
  projects?", with the best suggestion as the primary action (#548). Adding a
  folder scans it, and Caches checks the folders again when they changed.
- Cleanup reads in task order: scan summary, freshness, category selection,
  then `Clean selected`. The primary figure is the cleanup estimate; observed bytes use
  a smaller secondary figure and respect ambiguous overlap ranges. Selected
  bytes belong to the cleanup toolbar, not the estimate. Regenerable caches are
  preselected; ordinary cleanup prepares and executes its private plan from one
  click. Only dedicated stateful operations retain a confirmation dialog.
- The summary shows the ready amount once, with a neutral `Partial scan` badge
  beside checked-location copy when coverage is incomplete. Conditional byte
  amounts sit beside their review actions; unestimated actions keep a visible
  `Not estimated` count. Observed ranges retain a short overlap qualifier.
  Paused and stopped inventories retain their checked estimates without
  ready-to-clean labels or automatic selection. Cleanup requires exhausted
  discovery; a completed partial-coverage scan can still authorize its verified
  eligible rows. The next step is shown concisely, with a stopped scan's detailed
  reason kept in the closed scan details.
  The scanning surface reserves the same focal height as the summary, shows the
  actual current area, found-item count and request elapsed time, and exposes
  Stop scan and current-path disclosure. Static result placeholders carry no
  candidates, bytes, percentages or cleanup authority. Preparing and stopping
  are named states; no invented percentage or completion time is shown. The
  elapsed clock is owned by the mounted scan surface and stops in a hidden
  document.
  One concise coverage notice precedes closed `Manage access` and `Scan details`
  disclosures. Typed inspection counts, retained reasons, rebuild consequences
  and detailed permission instructions remain available without repeating full
  paragraphs above the category list. Access progress and errors remain visible.
  The complete `Item details` inventory follows category selection and groups review/owner
  actions before kept/unverified observations; its count is not a count of
  available cleanup actions. The sticky cleanup toolbar remains last in keyboard
  order. Native disclosures remain keyboard accessible.
- Category rows share one bordered surface, with aligned value columns and
  descending cleanable-byte order. Storage tools use one native select in the
  page header instead of five peer tabs. Its selected workflow and return action
  stay synchronized with the shell route. Developer Artifacts, Large Files, and
  Applications also appear as direct child destinations beneath Storage so the
  primary cleanup and deletion workflows remain one click away; hiding Storage
  hides those shortcuts together. The cleanup toolbar follows the list in
  keyboard order and remains visible while scrolling.

- Top summary separates disk capacity, observed store size, the known cleanup
  estimate, and the selected amount. Unknown prune size can still be reviewed
  and cleaned.
- Tool-managed pruning without a reclaim estimate reads `Not estimated`, with
  the tool's role explained. Mixed selections explicitly count actions without
  estimates; measured bytes never imply that those actions reclaim zero.
- Current cleanup results report permanently removed bytes; historical Trash
  movement remains separately labelled. Only a measured free-space delta
  describes a disk reading. Policy-preserved entries are reported as
  kept. Long diagnostic paths wrap within one scrolling result dialog.
- The result states each reason once with the items it applies to; file paths and
  OS errors stay in a closed Details section (#574). An item that was already
  gone is one quiet line, never a warning. Counts that are zero are not shown.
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
- `Cleanup`: category rows with risk tiers, an actionable selection footer, and
  the existing backend eligibility, consent, and one-shot plan rules.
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
- `Temporary folders`, reached from Developer Artifacts: a size-sorted bounded
  inventory with nothing selected, exact whole-folder/generated-subtree scopes,
  timestamps and three use states. `No use detected` never means abandoned.
  Keep unknown sizes, partial coverage and shared physical storage visible;
  these bytes stay separate from ready cache totals. One dialog confirms the
  exact paths and required unknown-use/source-loss acknowledgements. New active
  use or changed identity blocks the unit. Explain that descriptor staging precedes permanent deletion. Successful
  deletion cannot be restored from Trash; a failed or partial operation reports
  the location of remaining entries. Removed bytes do not establish free space.
- `Large Files`, `Applications`, `Disks`: searchable size-sorted files,
  installed-app rows with related data, and volume capacity. No invented
  disk-map engine.
- Applications keeps possible leftover resources in a closed, read-only
  disclosure. Show observed size, typed ownership uncertainty and Reveal;
  protected or incomplete rows never become removal selections or Cleanup
  totals. Refresh public bundle identities explicitly; absence from the checked
  Applications folders is not proof of uninstall.

### Performance

- CPU, memory, and battery summaries with local tabs and a short real history
  when samples exist. CPU history uses a fixed trailing 2m 30s window, capped at
  60 real samples. The existing foreground refresh advances its right edge and
  expires old entries, including on failed/stale refreshes and reactivation; no
  chart timer or hidden-window sampling is added. Performance uses a 112 px
  plot with visible 0/50/100% and relative-time labels. The compact Overview
  plot (#532) draws only the latest unbroken run across the tile on the same
  0–100% scale, with a soft fill, once three readings exist; before that it
  says "Collecting readings…". Recording gaps remain disconnected; empty
  history is named rather than drawn at zero. Single samples and the latest
  point use non-scaling round strokes, never stretched circles.
- The direct Memory destination reuses the subscriber-owned memory panel in a
  focused page titled Memory, without a second navigation strip. Selecting
  Memory from Performance opens the same destination.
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

### AI Activity

Provider usage, account quota, token/cost readings, disk storage, and observed
process activity stay separate; incomparable provider quotas are never summed.
Session identity comes from the observed adapter/session state, so a parent
editor's logo is never used as proof of a specific agent. Unknown and
unavailable states are named explicitly.

AI Activity has two task tabs: Usage and Projects. Built-in tool detection is
diagnostic information, not a plugin marketplace. It lives in an initially
collapsed Settings diagnostics disclosure, mounted and refreshed only when
opened, with manual refresh and no polling. Use compact rows and a single
plain-language status per tool; raw evidence, versions and paths are optional
technical details. Process observation never establishes inference or task
progress. Keep legacy-marker removal available without implying plugin setup.
Control Center retains its budget, manual-usage and advisory controls.

### Agent sessions

Sessions (#508, #509) is a Beta tab in the AI section. It lists Claude Code
and Codex sessions grouped by project in one bordered surface per project.
Each project shows a header row with a select-all checkbox, the folder path
in monospace, the session count and the size. Each session row shows a
checkbox, the capped first prompt (or a short id), the tool, the last
activity, the file count and the size. A project whose folder is gone carries
a `Folder gone` warning badge. A file date stands in for a missing record date
and is labelled as such. Loading, empty, missing-folder and failed reads are
separate states.

Export is the page's one primary action. Its dialog states the session, file
and byte counts and lists likely secrets as counts per kind. An
acknowledgement checkbox is required before the save dialog opens. Import
opens the file dialog, then a review that names the verified bundle and the
files that are kept rather than replaced. For a folder that is not on this
Mac, a `Choose folder…` action offers a remap. Both dialogs offer Stop while
they run. The view never offers to delete a session.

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

Current session, duration, source, start/stop, readable rules, and the native
application picker. Manual and rule priorities are preserved and the state
changes only after the backend confirms it.

### Share

One path from top to bottom (#580): the picked files, who can download, how
long the link lives and how often, then one primary action that opens the
confirmation. The narrower reach, this network, is the default. An unavailable
reach stays visible with its reason. Only once the public reach is chosen does a
missing `cloudflared` say why it is needed, with the command to copy, a link to
Cloudflare's download page and Check again, never an install button.

The confirmation names every file, says who can download, and states the expiry
in words. Its primary action repeats the reach ("Share on the internet"). While
a share runs, the link with Copy, the time left and Stop sharing replace the
form. Counts say "downloads started" and "sent in full", because neati cannot
know what the recipient kept. An ended share says why.

### Settings

Focused sections for appearance, navigation and Quick Panel, cleanup,
providers, notifications, and diagnostics. No telemetry opt-in, charge limit,
safety buffer, or other invented setting.
Settings → Agents carries one Usage alerts switch (#536), off by default,
between AI accounts and Agent notifications. Its copy names the three
notices (90% used, a limit reset, a free reset expiring within a day) and
says they come only from usage neati already collected.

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
Results show permanently removed bytes; historical Trash movement stays
separate when displaying older results. Disk free-space change is a separate signed reading, including
zero and negative changes; other activity can affect it.

## Inspection diagnostics

Storage and Quick Panel show the backend's typed inspection reasons. Tool
unavailability, unsupported adapters, safety exclusions and unknown causes do
not open privacy setup. Only an actual access refusal at a protected macOS
location offers contextual Full Disk Access guidance; ownership or ACLs may
still be responsible. Diagnostics never change cleanup eligibility.

### Settings presentation

Appearance is the first settings group, with keyboard focus and explicit pressed
states on System / Dark / Light. Preference lists remain on solid grouped
surfaces, and saved navigation/provider order continues to control the shell.
Page headers carry no divider rule since #541; spacing separates them from the
content. Page headers and measured-value components are shared across Overview, Storage,
Performance / Memory, AI Activity, Settings and the compact Quick Panel. Numeric
reveals do not participate in native panel fitting or change its durable bounds.
