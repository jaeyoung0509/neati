<script lang="ts">
  /**
   * A reading as a row of thin ticks. The value beside it is the accessible
   * one, so the picture is hidden from assistive technology.
   */
  interface Props {
    /** 0–100; null draws the empty scale. */
    value: number | null;
    height?: number;
    tone?: 'default' | 'warning' | 'critical';
    class?: string;
  }

  let { value, height = 11, tone = 'default', class: className = '' }: Props = $props();
  // Rounded up to a whole tick, so a reading above zero never looks empty.
  let filled = $derived(value === null || !Number.isFinite(value) ? 0 : Math.min(100, Math.max(0, value)));
</script>

<div class="ticks {className}" data-tone={tone} style="height:{height}px" aria-hidden="true">
  <i style="--filled:{filled}%"></i>
</div>
