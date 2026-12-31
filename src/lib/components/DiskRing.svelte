<script lang="ts">
  import { onMount } from 'svelte';
  import { ChevronLeft } from '@lucide/svelte';
  import type { DiskMapFolder, DiskMapItem } from '../models/types';
  import { HUES, LEVELS, RING_SIZE, edges, outward, piecePath, ringStep, spanDuring, type RingPiece, type RingStep } from '../utils/diskRing';
  import { formatBytes } from '../utils/format';
  import { observeMotion } from '../utils/motionVisibility';

  /**
   * One folder as a clay ring: its items inside, what is in them around (#618).
   * The list beside it says the same in rows and is how a keyboard gets there.
   */
  interface Props {
    folder: DiskMapFolder;
    pieces: RingPiece[];
    /** The piece the pointer is on, here or in the list. */
    marked?: string | null;
    onOpen: (item: DiskMapItem) => void;
    onBack: (id: string) => void;
  }

  let { folder, pieces, marked = $bindable(null), onOpen, onBack }: Props = $props();

  const uid = $props.id();
  const STEP_MS = 520;
  const LIFT = 5;
  const levels = Array.from({ length: LEVELS }, (_, level) => level);
  const hues = [...Array.from({ length: HUES }, (_, hue) => String(hue)), 'plain'];

  let element: HTMLDivElement;
  /** Null until it is known whether anyone can see it. */
  let moves: boolean | null = null;
  onMount(() => observeMotion(element, (allowed) => (moves = allowed)));

  let step = $state.raw<RingStep>({ kind: 'new' });
  let share = $state(1);
  let before: { id: string; pieces: RingPiece[] } | null = null;
  let id = $derived(folder.trail[folder.trail.length - 1].id);
  let above = $derived(folder.trail[folder.trail.length - 2] ?? null);

  // Before the new pieces are drawn, so they never flash at their final place.
  $effect.pre(() => {
    const now = { id, pieces };
    if (before?.id === now.id && before.pieces === now.pieces) return;
    step = ringStep(before, now);
    before = now;
    // A hidden window gets no frames, so there it is drawn as it ends.
    share = document.hidden ? 1 : 0;
    if (document.hidden) return;
    let startedAt = performance.now();
    let frame = requestAnimationFrame(function draw() {
      if (moves === null) startedAt = performance.now();
      const part = moves !== false ? Math.min(1, (performance.now() - startedAt) / STEP_MS) : 1;
      share = 1 - (1 - part) ** 4;
      if (part < 1) frame = requestAnimationFrame(draw);
    });
    return () => { cancelAnimationFrame(frame); share = 1; };
  });

  let shown = $derived(pieces.find((piece) => piece.id === marked) ?? null);
  let shapes = $derived(pieces.map((piece) => ({ piece, path: piecePath(spanDuring(piece, step, share)) })).filter((shape) => shape.path));
  /** Everything that lifts goes the same way. */
  let lift = $derived(shown ? outward(shown, LIFT) : { x: 0, y: 0 });
  let total = $derived(formatBytes(folder.bytes + (folder.elsewhere_bytes ?? 0)));
  let reading = $derived((shown ? formatBytes(shown.bytes) : total).split(' '));

  /** The marked piece takes what is in it along, so nothing runs into it. */
  function lifted(piece: RingPiece): boolean {
    return shown !== null && piece.branch === shown.branch && piece.level >= shown.level
      && piece.from >= shown.from - 1e-9 && piece.to <= shown.to + 1e-9;
  }

  function open(piece: RingPiece) {
    if (piece.item?.opens) onOpen(piece.item);
  }
</script>

<div bind:this={element} class="relative aspect-square w-full select-none">
  <svg viewBox={`0 0 ${RING_SIZE} ${RING_SIZE}`} class="clay-ring block size-full overflow-visible" aria-hidden="true" role="presentation" onmouseleave={() => (marked = null)}>
    <defs>
      {#each levels as level (level)}
        {@const [inner, outer] = edges(level)}
        {@const thick = outer - inner}
        <!-- Light from the upper left: the crest of the clay leans toward it. -->
        {#each hues as hue (hue)}
          <radialGradient id={`${uid}-${hue}-${level}`} data-hue={hue} gradientUnits="userSpaceOnUse" cx={RING_SIZE / 2 - thick * 0.16} cy={RING_SIZE / 2 - thick * 0.2} r={outer + thick * 0.26}>
            <stop class="shade" data-level={level} offset={(inner - thick * 0.26) / (outer + thick * 0.26)} />
            <stop class="crest" data-level={level} offset={(inner + thick * 0.52) / (outer + thick * 0.26)} />
            <stop class="body" data-level={level} offset={(inner + thick * 0.86) / (outer + thick * 0.26)} />
            <stop class="shade" data-level={level} offset="1" />
          </radialGradient>
        {/each}
      {/each}
      <filter id={`${uid}-soft`} x="-10%" y="-10%" width="120%" height="120%"><feGaussianBlur stdDeviation="6" /></filter>
    </defs>
    <!-- A filter element: WebKit draws no CSS blur inside an SVG. -->
    <g class="shadow" class:settled={share >= 1} filter={`url(#${uid}-soft)`} transform="translate(0 7)">
      {#if share >= 1}{#each shapes as { piece, path } (piece.id)}<path d={path} />{/each}{/if}
    </g>
    {#each shapes as { piece, path } (piece.id)}
      <path
        role="presentation"
        d={path}
        class="piece {piece.item?.opens ? 'cursor-pointer' : ''}"
        class:quiet={shown !== null && shown.branch !== piece.branch}
        style:transform={lifted(piece) ? `translate(${lift.x.toFixed(2)}px, ${lift.y.toFixed(2)}px)` : undefined}
        fill={`url(#${uid}-${piece.hue ?? 'plain'}-${piece.level})`}
        onmouseenter={() => (marked = piece.id)}
        onclick={() => open(piece)}
      />
    {/each}
    <!-- A piece that lifts leaves the pointer behind, so only the middle and the
         outside let go of it. -->
    <circle role="presentation" cx={RING_SIZE / 2} cy={RING_SIZE / 2} r="74" fill="transparent" onmouseenter={() => (marked = null)} />
  </svg>

  <div class="pointer-events-none absolute inset-0 grid place-items-center">
    <svelte:element
      this={above ? 'button' : 'div'}
      type={above ? 'button' : undefined}
      role={above ? undefined : 'group'}
      class="middle flex flex-col items-center justify-center rounded-full px-2 text-center {above ? 'pointer-events-auto cursor-pointer hover:bg-secondary' : ''} focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      aria-label={above ? `Back to ${above.name}` : total}
      title={above ? `Back to ${above.name}` : undefined}
      onmouseenter={above ? () => (marked = null) : undefined}
      onclick={above ? () => onBack(above.id) : undefined}
    >
      <span class="text-display tabular-nums tracking-tight">{reading[0]}</span>
      <span class="text-meta text-muted-foreground">{reading[1]}{shown ? '' : above ? '' : ' in use'}</span>
      <span class="mt-0.5 flex max-w-full items-center text-meta {shown || above ? '' : 'invisible'}">
        {#if !shown && above}<ChevronLeft size={13} strokeWidth={1.6} class="-ml-1 shrink-0 text-muted-foreground" aria-hidden="true" />{/if}
        <span class="truncate">{shown?.name ?? above?.name ?? ' '}</span>
      </span>
    </svelte:element>
  </div>
</div>

<style>
  .middle { width: 38%; aspect-ratio: 1; transition: background-color var(--duration-fast) var(--ease-out-cubic); }

  /* One colour per large item, the same in the list. Farther out is paler. */
  .clay-ring :global([data-level='0']) { --part: 100%; }
  .clay-ring :global([data-level='1']) { --part: 74%; }
  .clay-ring :global([data-level='2']) { --part: 50%; }
  .clay-ring :global(stop) { --clay: color-mix(in oklab, var(--hue) var(--part), hsl(var(--background))); }
  .crest { stop-color: color-mix(in oklab, var(--clay), white var(--clay-light)); }
  .body { stop-color: var(--clay); }
  .shade { stop-color: color-mix(in oklab, var(--clay), var(--clay-dark)); }

  .piece { transition: transform var(--duration-normal) var(--ease-spring), opacity var(--duration-fast) var(--ease-out-cubic); }
  .quiet { opacity: 0.5; }

  /* A layer of its own, so a piece that lifts never redraws the blur. */
  .shadow { opacity: 0; fill: var(--clay-shadow); }
  .settled { opacity: 1; transition: opacity var(--duration-page) var(--ease-out-cubic); }
</style>
