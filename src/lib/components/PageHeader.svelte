<script lang="ts">
  import type { Snippet } from 'svelte';
  import CrewHead from './CrewHead.svelte';
  import { usePageHeaderSlot } from '../utils/pageHeaderSlot.svelte';

  /** A page's name, one line about it, and whoever works in its section. */
  interface Props {
    title: string;
    subtitle?: string;
    /** The state of what the page shows, before the line about it. */
    badge?: Snippet;
    actions?: Snippet;
    /** The page is reading or changing something right now. */
    working?: boolean;
  }

  let { title, subtitle, badge, actions, working = false }: Props = $props();
  const slot = usePageHeaderSlot();
</script>

{#snippet detail()}<span class="mr-3 inline-block">{@render badge?.()}</span>{subtitle}{/snippet}

<CrewHead {title} detail={badge ? detail : subtitle} crew={slot?.crew ? [slot.crew] : []} tools={actions} {working} />
