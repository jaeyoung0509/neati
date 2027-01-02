<script lang="ts">
  /**
   * A bar that is filled up to where things are, with a handle that sets
   * something on the same scale. Dragging shows the new value at once and saves
   * it on release. Moves made while a save runs are kept: the last one is saved
   * next, so arrow keys never lose a step or the focus.
   */
  interface Props {
    min: number;
    max: number;
    step?: number;
    /** What the handle may reach, when that is less than the scale. */
    range?: readonly [number, number];
    /** What is saved now. */
    value: number;
    /** Where the handle rests when that is finer than a step, such as time left. */
    rest?: number;
    /** The value under the finger, until it is saved. */
    dragged?: number | null;
    /** The filled part, on the same scale; null draws none. */
    fill: readonly [number, number] | null;
    /** A part that means something else, such as where this Mac sleeps. */
    zone?: readonly [number, number] | null;
    warning?: boolean;
    label: string;
    valueText: string;
    disabled?: boolean;
    onchange: (value: number) => unknown;
  }

  let {
    min, max, step = 1, range = [min, max], value, rest = value, dragged = $bindable(null), fill, zone = null,
    warning = false, label, valueText, disabled = false, onchange,
  }: Props = $props();

  let wanted: number | null = null;
  let saving = false;

  function share(at: number): number {
    return Math.min(100, Math.max(0, ((at - min) / (max - min)) * 100));
  }

  function part([from, to]: readonly [number, number]): string {
    return `left:${share(from)}%;width:${Math.max(0, share(to) - share(from))}%`;
  }

  function read(event: Event & { currentTarget: HTMLInputElement }): number {
    const next = Math.min(range[1], Math.max(range[0], Number(event.currentTarget.value)));
    event.currentTarget.value = String(next);
    return next;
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

<div class="slider" class:disabled>
  <div class="track" aria-hidden="true">
    {#if zone}<i class="zone" style={part(zone)}></i>{/if}
    {#if fill}<i class="fill" class:warning style={part(fill)}></i>{/if}
  </div>
  <input
    type="range"
    {min}
    {max}
    {step}
    value={dragged ?? value}
    {disabled}
    aria-label={label}
    aria-valuetext={valueText}
    oninput={(event) => { dragged = read(event); }}
    onchange={(event) => {
      const next = read(event);
      if (next === value && !saving) dragged = null;
      else void save(next);
    }}
  />
  <i class="knob" style="left:{share(dragged ?? rest)}%" aria-hidden="true"></i>
</div>

<style>
  .slider { position: relative; height: 28px; display: flex; align-items: center; }
  .disabled { opacity: 0.5; }
  .track { position: relative; width: 100%; height: 12px; border-radius: 6px; overflow: hidden; background: hsl(var(--foreground) / 0.09); }
  .track i { position: absolute; inset-block: 0; }
  .fill { background: hsl(var(--foreground) / 0.82); border-radius: 0 6px 6px 0; }
  .fill.warning { background: hsl(var(--warning-fill)); }
  .zone { background: hsl(var(--switch) / 0.32); }
  /* The native control takes the pointer and the keys; its centre, not its
     edge, runs from end to end of the track, as the drawn handle does. */
  input { position: absolute; inset: 0 -11px; width: calc(100% + 22px); height: 28px; margin: 0; opacity: 0; cursor: pointer; }
  input:disabled { cursor: default; }
  input::-webkit-slider-thumb { width: 22px; height: 28px; appearance: none; }
  .knob {
    position: absolute;
    width: 22px;
    height: 22px;
    margin-left: -11px;
    border-radius: 50%;
    background: white;
    box-shadow: 0 0 0 1px hsl(0 0% 0% / 0.1), 0 1px 4px hsl(0 0% 0% / 0.22);
    pointer-events: none;
    transition: scale var(--duration-fast) var(--ease-out-cubic);
  }
  input:not(:disabled):hover ~ .knob { scale: 1.08; }
  input:not(:disabled):active ~ .knob { scale: 1.16; }
  input:focus-visible ~ .knob { box-shadow: 0 0 0 2px hsl(var(--background)), 0 0 0 4px hsl(var(--ring)); }
</style>
