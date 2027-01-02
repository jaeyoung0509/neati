<script lang="ts" module>
  import { loadMoreToolLogos, loadToolLogos, moreToolLogosReady, toolLogosReady } from '../utils/toolLogos';

  // One flag for each file of marks: every logo that waits for it appears when it does.
  let files = $state({ first: toolLogosReady(), more: moreToolLogosReady() });
  function load() {
    if (!files.first) void loadToolLogos().then(() => { files.first = true; });
  }
  function loadMore() {
    if (!files.more) void loadMoreToolLogos().then(() => { files.more = true; });
  }
</script>

<script lang="ts">
  import { iconQuestion, knownAppIcon, readAppIcon } from '../stores/namedAppIcons';
  import { whenNear } from '../utils/nearScreen';
  import { chooseLogo, resolveToolLogo, toolHue, toolLogoArt, type LogoNames } from '../utils/toolLogos';

  interface Props {
    /** Names to look the tool up by, most telling first; the last also gives the fallback its letter. */
    names: LogoNames;
    /** The row is an app, or files of one: its own icon comes before any mark. */
    app?: boolean;
    /** The row is a command: `dash` is a shell, and the icon of the app Dash is not its. */
    command?: boolean;
    size?: number;
    class?: string;
  }

  let { names, app = false, command = false, size = 20, class: className = '' }: Props = $props();

  load();
  // A page made without a window, as in a test, has nobody to ask.
  const asks = typeof window !== 'undefined';
  let near = $state(false);
  let read = $state.raw<{ question: string; icon: string | null }>();

  let question = $derived(command ? '' : iconQuestion(names));
  let icon = $derived(read?.question === question ? read.icon : asks ? knownAppIcon(question) : null);
  let mark = $derived.by(() => {
    const key = files.first ? resolveToolLogo(names, app) : undefined;
    if (key) return toolLogoArt(key);
    return key === null || (files.first && (files.more || !asks)) ? null : undefined;
  });
  let shown = $derived(chooseLogo(app, icon, mark));
  let wantsIcon = $derived(shown.icon === undefined);
  let wantsMore = $derived(files.first && shown.mark === undefined);
  let label = $derived(names.findLast((name) => !!name) ?? '?');
  let letter = $derived(label.match(/[\p{L}\p{N}]/u)?.[0].toUpperCase() ?? '?');

  const watch = (node: Element) => whenNear(node, () => { near = true; });
  $effect(() => {
    if (!near) return;
    if (wantsMore) loadMore();
    if (!wantsIcon) return;
    const asked = question;
    void readAppIcon(asked).then((found) => { read = { question: asked, icon: found }; });
  });
</script>

<!-- Decorative: the name always stands beside it. -->
<span class="tool-logo inline-flex shrink-0 items-center justify-center {className}" style="width:{size}px;height:{size}px" aria-hidden="true" {@attach !near && (wantsIcon || wantsMore) && watch}>
  {#if shown.icon}
    <img src={shown.icon} alt="" draggable="false" />
  {:else if shown.mark?.path}
    <svg viewBox="0 0 24 24" width={size} height={size} fill="currentColor" style="--on-light:{shown.mark.light ?? 'hsl(var(--foreground))'};--on-dark:{shown.mark.dark ?? 'hsl(var(--foreground))'}"><path d={shown.mark.path} /></svg>
  {:else if shown.mark?.svg}
    <!-- Bundled artwork from this repository, never a value from the Mac. -->
    {@html shown.mark.svg}
  {:else if shown.icon === null && shown.mark === null}
    <span class="tile" style="background:hsl({toolHue(label)} 48% 50%);font-size:{Math.max(9, Math.round(size * 0.5))}px">{letter}</span>
  {/if}
</span>

<style>
  .tool-logo > svg { color: var(--on-light); }
  :global(.dark) .tool-logo > svg { color: var(--on-dark); }
  .tool-logo > :global(svg) { width: 100%; height: 100%; }
  /* An app's icon has an empty border of a tenth on each side; a mark has none. */
  .tool-logo > img { width: 120%; height: 120%; max-width: none; flex-shrink: 0; }
  .tile {
    display: flex;
    width: 100%;
    height: 100%;
    align-items: center;
    justify-content: center;
    border-radius: 28%;
    color: #fff;
    line-height: 1;
  }
</style>
