<script lang="ts" module>
  import { loadToolLogos, toolLogosReady } from '../utils/toolLogos';

  // One flag for every logo on screen: they all appear when the artwork does.
  let artwork = $state({ settled: toolLogosReady() });
  function request() {
    if (!artwork.settled) void loadToolLogos().then(() => { artwork.settled = true; });
  }
</script>

<script lang="ts">
  import { resolveToolLogo, toolHue, toolLogoArt } from '../utils/toolLogos';

  interface Props {
    /** Names to look the tool up by, most telling first; the last also gives the fallback its letter. */
    names: readonly (string | null | undefined)[];
    size?: number;
    class?: string;
  }

  let { names, size = 20, class: className = '' }: Props = $props();

  request();
  let art = $derived.by(() => {
    const key = artwork.settled ? resolveToolLogo(names) : null;
    return key ? toolLogoArt(key) : null;
  });
  let label = $derived(names.findLast((name) => !!name) ?? '?');
  let letter = $derived(label.match(/[\p{L}\p{N}]/u)?.[0].toUpperCase() ?? '?');
</script>

<!-- Decorative: the name always stands beside it. -->
<span class="tool-logo inline-flex shrink-0 items-center justify-center {className}" style="width:{size}px;height:{size}px" aria-hidden="true">
  {#if art?.path}
    <svg viewBox="0 0 24 24" width={size} height={size} fill="currentColor" style="--on-light:{art.light ?? 'hsl(var(--foreground))'};--on-dark:{art.dark ?? 'hsl(var(--foreground))'}"><path d={art.path} /></svg>
  {:else if art?.svg}
    <!-- Bundled artwork from this repository, never a value from the Mac. -->
    {@html art.svg}
  {:else if artwork.settled}
    <span class="tile" style="background:hsl({toolHue(label)} 48% 50%);font-size:{Math.max(9, Math.round(size * 0.5))}px">{letter}</span>
  {/if}
</span>

<style>
  .tool-logo > svg { color: var(--on-light); }
  :global(.dark) .tool-logo > svg { color: var(--on-dark); }
  .tool-logo > :global(svg) { width: 100%; height: 100%; }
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
