<script lang="ts">
  /**
   * A reading and the limit for it on one bar: filled up to now, the handle
   * where to stop, and the part where this Mac sleeps tinted. Dragging shows
   * the limit at once and saves it on release. Moves made while a save runs are
   * kept: the last one is saved next, so arrow keys lose no step and no focus.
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
    /** The side of the limit on which this Mac sleeps. */
    sleeps: 'below' | 'above';
    /** Both ends of the scale. */
    scale: readonly [number, number];
    /** What the handle may reach, which can be less than the scale. */
    range: readonly [number, number];
    step?: number;
    unit: string;
    /** The reading is past the limit. */
    reached?: boolean;
    disabled?: boolean;
    onchange: (limit: number) => unknown;
  }

  let { name, now, label, value, limit, sleeps, scale, range, step = 5, unit, reached = false, disabled = false, onchange }: Props = $props();

  const HANDLE_PX = 22;

  /** The limit under the finger, until it is saved. */
  let dragged = $state<number | null>(null);
  let shown = $derived(dragged ?? limit);
  let wanted: number | null = null;
  let saving = false;

  function share(at: number): number {
    return Math.min(100, Math.max(0, ((at - scale[0]) / (scale[1] - scale[0])) * 100));
  }

  function part(from: number, to: number): string {
    return `left:${share(from)}%;width:${Math.max(0, share(to) - share(from))}%`;
  }

  let zone = $derived(sleeps === 'below' ? part(scale[0], shown) : part(shown, scale[1]));
  // What is left above a lower limit is what there is to use.
  let fill = $derived(value === null ? null : part(sleeps === 'below' && value > shown ? shown : scale[0], value));

  function read(event: Event & { currentTarget: HTMLInputElement }): number {
    const next = Math.min(range[1], Math.max(range[0], Number(event.currentTarget.value)));
    event.currentTarget.value = String(next);
    return next;
  }

  /** A press on a part the limit cannot reach does nothing; it is no wish for the nearest one. */
  function press(event: MouseEvent & { currentTarget: HTMLInputElement }) {
    const box = event.currentTarget.getBoundingClientRect();
    const width = box.width - HANDLE_PX;
    const x = event.clientX - box.left - HANDLE_PX / 2;
    const at = scale[0] + (x / width) * (scale[1] - scale[0]);
    const onHandle = Math.abs(x - (share(shown) / 100) * width) <= HANDLE_PX / 2;
    if (!onHandle && (at < range[0] - step / 2 || at > range[1] + step / 2)) event.preventDefault();
  }

  async function save(next: number) {
    wanted = next;
    if (saving) return;
    saving = true;
    let saved = next;
    try {
      while (wanted !== null) {
        saved = wanted;
        wanted = null;
        await onchange(saved);
      }
    } finally {
      saving = false;
      // A new drag may already be under way.
      if (dragged === saved) dragged = null;
    }
  }
</script>

<div class="flex items-baseline justify-between gap-3">
  <span class="min-w-0 truncate">{name} <span class="pl-1.5 text-meta text-muted-foreground tabular-nums">{now}</span></span>
  <span class="shrink-0 text-meta tabular-nums">Sleeps at {shown}{unit}</span>
</div>
<div class="limit" class:disabled>
  <div class="track" aria-hidden="true">
    <i class="zone" style={zone}></i>
    {#if fill}<i class="fill" class:reached style={fill}></i>{/if}
  </div>
  <input
    type="range"
    min={scale[0]}
    max={scale[1]}
    {step}
    value={shown}
    {disabled}
    aria-label={label}
    aria-valuetext={`${shown}${unit}, ${now}`}
    onmousedown={press}
    oninput={(event) => { dragged = read(event); }}
    onchange={(event) => {
      const next = read(event);
      if (next === limit && !saving) dragged = null;
      else void save(next);
    }}
  />
  <i class="handle" style="left:{share(shown)}%" aria-hidden="true"></i>
</div>

<style>
  .limit { position: relative; height: 28px; display: flex; align-items: center; }
  .disabled { opacity: 0.5; }
  .track { position: relative; width: 100%; height: 12px; border-radius: 6px; overflow: hidden; background: hsl(var(--foreground) / 0.09); }
  .track i { position: absolute; inset-block: 0; }
  .fill { background: hsl(var(--foreground) / 0.82); border-radius: 0 6px 6px 0; }
  .fill.reached { background: hsl(var(--warning-fill)); }
  .zone { background: hsl(var(--warning-fill) / 0.36); }
  /* The native control takes the pointer and the keys; its centre, not its
     edge, runs from end to end of the track, as the drawn handle does. */
  input { position: absolute; inset: 0 -11px; width: calc(100% + 22px); height: 28px; margin: 0; opacity: 0; cursor: pointer; }
  input:disabled { cursor: default; }
  input::-webkit-slider-thumb { width: 22px; height: 28px; appearance: none; }
  /* Its edge is what shows that the bar can be moved, so it clears 3:1. */
  .handle {
    position: absolute;
    width: 20px;
    height: 20px;
    margin-left: -10px;
    border-radius: 50%;
    background: white;
    box-shadow: 0 0 0 1px hsl(0 0% 0% / 0.58);
    pointer-events: none;
    transition: scale var(--duration-fast) var(--ease-out-cubic);
  }
  input:not(:disabled):hover ~ .handle { scale: 1.08; }
  input:not(:disabled):active ~ .handle { scale: 1.16; }
  input:focus-visible ~ .handle { box-shadow: 0 0 0 2px hsl(var(--background)), 0 0 0 4px hsl(var(--ring)); }
</style>
