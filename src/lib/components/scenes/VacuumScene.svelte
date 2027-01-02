<script lang="ts">
  import { onMount } from 'svelte';
  import { clamp01, runScene, scatter } from '../../utils/sceneLoop';
  import { resolveToolLogo, toolHue, toolLogoArt } from '../../utils/toolLogos';
  import type { Pile } from '../../utils/cachePiles';
  import CrewMember from '../CrewMember.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /**
   * Dusty vacuums the piles being cleaned. How far the vacuum has come is the
   * share of targets that really finished; between two results it only works
   * the spot it stands on. The words beside it carry the state.
   */
  let { piles, percent, size = 124, height = 134 }: {
    piles: readonly Pile[];
    /** Share of finished targets, 0–100. */
    percent: number;
    size?: number;
    height?: number;
  } = $props();

  let stage: HTMLDivElement;
  let dusty: HTMLSpanElement;
  let width = $state(600);
  let wake: (() => void) | undefined;

  const scale = $derived(size / 116);
  const shown = $derived([...piles].sort((a, b) => b.bytes - a.bytes).slice(0, 5));
  const centres = $derived(shown.map((_, index) => width * (shown.length === 1 ? 0.6 : 0.29 + (index * 0.62) / (shown.length - 1))));

  function tint(pile: Pile): string {
    const key = resolveToolLogo(pile.names, pile.app);
    const art = key ? toolLogoArt(key) : null;
    if (art) return art.light ?? 'hsl(var(--muted-foreground))';
    return `hsl(${toolHue(pile.names.findLast((name) => !!name) ?? '')} 48% 50%)`;
  }

  /** A pile earns crumbs by its share of the largest one. */
  const crumbs = $derived(shown.flatMap((pile, index) => {
    const count = 9 + Math.round(15 * Math.sqrt(pile.bytes / Math.max(1, shown[0].bytes)));
    const color = tint(pile);
    const half = (18 + count * 0.5) * scale;
    const made = [];
    for (let made_ = 0, row = 0; made_ < count; row++) {
      const across = Math.max(1, Math.round(8 - row * 1.6));
      for (let place = 0; place < across && made_ < count; place++, made_++) {
        const seed = made_ + index * 31;
        const grain = (5 + scatter(seed) * 4) * scale;
        made.push({
          x: centres[index] + ((place + 0.5) / across - 0.5) * 2 * half * (1 - row * 0.17) + scatter(seed * 3) * 3,
          y: row * 5.6 * scale,
          speed: scatter(seed * 7),
          style: `width:${grain}px;height:${grain}px;border-radius:${scatter(seed) > 0.45 ? grain * 0.32 : grain}px;background:${color};opacity:${0.45 + scatter(seed * 5) * 0.55}`,
        });
      }
    }
    return made;
  }));

  onMount(() => {
    width = stage.clientWidth || width;
    let position = 0;
    const range = 78 * scale;
    const mouth = size * 0.3 - 9;
    const last = new WeakMap<Element, number>();

    /** The nearer the nozzle, the faster: it stretches toward it and is gone. */
    function pull(node: HTMLElement, x: number, y: number, share: number, nozzle: number, lift: number, spin: number) {
      if (last.get(node) === share) return;
      last.set(node, share);
      const near = share ** 3;
      const shiver = share > 0 && share < 0.45 ? Math.sin(share * 70) * 1.4 : 0;
      const stretch = 1 + Math.sin(share * Math.PI) * 0.55;
      const shrink = 1 - near * 0.86;
      node.style.transform = `translate(${x + (nozzle - x) * near + shiver}px,${-(y * (1 - near) + mouth * near + Math.sin(share * Math.PI) * lift)}px) rotate(${near * spin}deg) scale(${shrink * stretch},${shrink / stretch})`;
      node.style.visibility = share >= 1 ? 'hidden' : '';
    }

    const scene = runScene(stage, (seconds) => {
      const goal = clamp01(percent / 100);
      // Walks in at once, then follows the results; never jumps to one.
      const target = Math.max(0.16, goal);
      position += Math.min(target - position, Math.max(0.004, (target - position) * 0.07));
      const x = -size + position * (width + size * 1.15);
      const nozzle = x + size * 0.88;
      let gulp = 0;
      const grains = stage.querySelectorAll<HTMLElement>('[data-crumb]');
      crumbs.forEach((crumb, index) => {
        const node = grains[index];
        if (!node) return;
        const share = clamp01((nozzle - (crumb.x - range) - crumb.speed * 26 * scale) / (range * 0.92));
        if (share > 0.8 && share < 1) gulp += 0.25;
        pull(node, crumb.x - 3, crumb.y + 1, share, nozzle, 16 * scale * crumb.speed, 200 * (crumb.speed - 0.5));
      });
      stage.querySelectorAll<HTMLElement>('[data-mark]').forEach((node, index) => {
        const share = clamp01((nozzle - (centres[index] - range * 0.72)) / (range * 0.8));
        if (share > 0.75 && share < 1) gulp += 1;
        pull(node, centres[index] - 17 * scale, 17 * scale, share, nozzle, 24 * scale, 70);
      });
      gulp = Math.min(gulp, 1);
      dusty.style.transform = `translateX(${x + Math.sin(seconds * 80) * 0.5}px) scale(${1 + gulp * 0.045},${1 - gulp * 0.035})`;
      return position < 0.999;
    });
    wake = scene.wake;
    return scene.stop;
  });
  $effect(() => { void percent; wake?.(); });
</script>

<div bind:this={stage} class="stage" style="height:{height}px" aria-hidden="true" data-scene="vacuum">
  {#each crumbs as crumb, index (index)}
    <i data-crumb style="{crumb.style};transform:translate({crumb.x - 3}px,{-crumb.y - 1}px)"></i>
  {/each}
  {#each shown as pile, index (pile.id)}
    <span data-mark style="transform:translate({centres[index] - 17 * scale}px,{-17 * scale}px)"><ToolLogo names={pile.names} app={pile.app} size={Math.round(34 * scale)} /></span>
  {/each}
  <span bind:this={dusty} class="actor" style="transform:translateX(-{size}px)"><CrewMember who="dusty" motion="work" active {size} /></span>
</div>

<style>
  .stage { position: relative; overflow: hidden; border-bottom: 1.5px solid hsl(var(--foreground)); contain: strict; }
  .stage > * { position: absolute; bottom: 0; left: 0; }
  .actor { bottom: -7px; transform-origin: 40% 94%; }
</style>
