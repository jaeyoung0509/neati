<script lang="ts">
  import TickGauge from './TickGauge.svelte';

  /**
   * A reading and the limit for it on one scale: the ticks are now, the handle
   * is where to stop. Dragging shows the limit at once and saves on release.
   */
  interface Props {
    /** What is measured, such as Battery. */
    name: string;
    /** The reading in words. */
    now: string;
    /** What the handle sets, for assistive technology. */
    label: string;
    /** The reading now; null while it is unknown. */
    value: number | null;
    limit: number;
    /** Both ends of the scale. */
    scale: readonly [number, number];
    /** What the handle may reach, which can be less than the scale. */
    range: readonly [number, number];
    step?: number;
    unit: string;
    /** The reading is past the limit. */
    reached?: boolean;
    disabled?: boolean;
    onchange: (limit: number) => void;
  }

  let { name, now, label, value, limit, scale, range, step = 5, unit, reached = false, disabled = false, onchange }: Props = $props();

  /** The limit under the finger, until it is let go. */
  let dragged = $state<number | null>(null);
  let shown = $derived(dragged ?? limit);
  let share = $derived(value === null ? null : ((value - scale[0]) / (scale[1] - scale[0])) * 100);

  function read(event: Event & { currentTarget: HTMLInputElement }): number {
    const next = Math.min(range[1], Math.max(range[0], Number(event.currentTarget.value)));
    event.currentTarget.value = String(next);
    return next;
  }
</script>

<div class="flex items-baseline justify-between gap-3">
  <span class="min-w-0 truncate">{name} <span class="pl-1.5 text-meta text-muted-foreground tabular-nums">{now}</span></span>
  <span class="shrink-0 text-meta tabular-nums">Sleeps at {shown}{unit}</span>
</div>
<div class="limit" class:disabled>
  <TickGauge value={share} height={14} tone={reached ? 'warning' : 'default'} />
  <input
    type="range"
    min={scale[0]}
    max={scale[1]}
    {step}
    value={shown}
    {disabled}
    aria-label={label}
    aria-valuetext={`${shown}${unit}`}
    oninput={(event) => { dragged = read(event); }}
    onchange={(event) => {
      const next = read(event);
      dragged = null;
      if (next !== limit) onchange(next);
    }}
  />
</div>

<style>
  .limit { position: relative; height: 26px; display: flex; align-items: center; }
  .disabled { opacity: 0.5; }
  /* The handle's centre, not its edge, runs from end to end of the scale. */
  input {
    position: absolute;
    inset: 0 -8px;
    width: calc(100% + 16px);
    margin: 0;
    appearance: none;
    background: none;
    cursor: ew-resize;
  }
  input:disabled { cursor: default; }
  input:focus-visible { outline: none; }
  input::-webkit-slider-runnable-track { height: 26px; background: none; }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 16px;
    height: 26px;
    border-radius: 8px;
    border: 5px solid hsl(var(--background));
    background: hsl(var(--switch));
    transition: border-width var(--duration-fast) var(--ease-out-cubic);
  }
  input:not(:disabled):hover::-webkit-slider-thumb { border-width: 4px; }
  input:focus-visible::-webkit-slider-thumb { box-shadow: 0 0 0 2px hsl(var(--ring)); }
</style>
