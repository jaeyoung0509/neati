<script lang="ts">
  import { onMount } from 'svelte';
  import { observeMotion } from '../utils/motionVisibility';
  import { createValueMotion } from '../utils/valueMotion';

  let { value, active = true, class: className = '' }: { value: string; active?: boolean; class?: string } = $props();
  let element: HTMLSpanElement;
  let allowed = $state(false);
  let controller = $state<ReturnType<typeof createValueMotion>>();
  onMount(() => {
    controller = createValueMotion(element);
    const dispose = observeMotion(element, (next) => { allowed = next; });
    return () => { dispose(); controller?.stop(); };
  });
  $effect(() => { controller?.update(value, allowed && active); });

  /** `9.7 GB`, `49%` or `84% used`: the unit (and one trailing word) is set
   *  apart so headline sizes can quiet it (#541). The text, separators
   *  included, is unchanged. */
  const UNIT = /^(.*\d)(\s?)((?:B|KB|MB|GB|TB|PB|%)(?: [a-z]+)?)$/;
  let parts = $derived(value.match(UNIT));
</script>

<!-- The accessible and visible value are always the actual latest reading. -->
<span bind:this={element} data-animated-value class="inline-block whitespace-nowrap tabular-nums {className}">{#if parts}{parts[1]}{parts[2]}<span class="metric-unit">{parts[3]}</span>{:else}{value}{/if}</span>
