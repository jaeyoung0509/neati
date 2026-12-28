<script lang="ts">
  import { onMount } from 'svelte';
  import { observeMotion } from '../utils/motionVisibility';
  import { createValueMotion } from '../utils/valueMotion';

  interface Props {
    value: string;
    active?: boolean;
    /** Counts the first reading up from nothing: for a page's one headline. */
    intro?: boolean;
    class?: string;
  }

  let { value, active = true, intro = false, class: className = '' }: Props = $props();
  let element: HTMLSpanElement;
  // Null until first seen: nothing counts before a person could watch it.
  let allowed = $state<boolean | null>(null);
  let passing = $state<string | null>(null);
  let controller = $state.raw<ReturnType<typeof createValueMotion>>();
  onMount(() => {
    controller = createValueMotion((text) => { passing = text; }, { intro });
    const dispose = observeMotion(element, (next) => { if (next || allowed !== null) allowed = next; });
    return () => { dispose(); controller?.stop(); };
  });
  $effect(() => { if (allowed !== null) controller?.update(value, allowed && active); });

  /** `9.7 GB`, `49%` or `84% used`: the unit (and one trailing word) is set
   *  apart so headline sizes can quiet it (#541). The text, separators
   *  included, is unchanged. */
  const UNIT = /^(.*\d)(\s?)((?:B|KB|MB|GB|TB|PB|%)(?: [a-z]+)?)$/;
  let text = $derived(passing ?? value);
  let parts = $derived(text.match(UNIT));
</script>

<!-- At rest the text is exactly the latest reading; it only passes through others while counting. -->
<span bind:this={element} data-animated-value class="inline-block whitespace-nowrap tabular-nums {className}">{#if parts}{parts[1]}{parts[2]}<span class="metric-unit">{parts[3]}</span>{:else}{text}{/if}</span>
