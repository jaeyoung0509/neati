<script lang="ts">
  import SliderBar from './SliderBar.svelte';

  /**
   * A reading and the limit for it on one bar: filled up to now, the handle
   * where to stop, and the part where this Mac sleeps in the handle's colour.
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

  let dragged = $state<number | null>(null);
  let shown = $derived(dragged ?? limit);
  let zone = $derived<[number, number]>(sleeps === 'below' ? [scale[0], shown] : [shown, scale[1]]);
  // What is left above a lower limit is what there is to use.
  let fill = $derived<[number, number] | null>(value === null ? null : [sleeps === 'below' && value > shown ? shown : scale[0], value]);
</script>

<div class="flex items-baseline justify-between gap-3">
  <span class="min-w-0 truncate">{name} <span class="pl-1.5 text-meta text-muted-foreground tabular-nums">{now}</span></span>
  <span class="shrink-0 text-meta tabular-nums">Sleeps at {shown}{unit}</span>
</div>
<SliderBar min={scale[0]} max={scale[1]} {step} {range} value={limit} bind:dragged {fill} {zone} warning={reached} {label} valueText={`${shown}${unit}`} {disabled} {onchange} />
