<script lang="ts">
  import { FolderOpen } from '@lucide/svelte';
  import Button from './Button.svelte';
  import { platformContextStore } from '../stores/platformContext.svelte';
  import { canReveal, revealUnavailableReason, runReveal } from '../utils/reveal';

  interface Props {
    /** What is shown, for the button's accessible name. Without it the button carries its label. */
    name?: string;
    reveal: () => Promise<void>;
    /** Null when a new attempt starts, then the reason when it fails. */
    onerror: (message: string | null) => void;
  }

  let { name, reveal, onerror }: Props = $props();
  let label = $derived(platformContextStore.revealLabel);
  let reason = $derived(canReveal() ? undefined : revealUnavailableReason());

  function show() {
    onerror(null);
    void runReveal(reveal, onerror);
  }
</script>

{#if name === undefined}
  <Button variant="ghost" size="sm" disabled={!canReveal()} title={reason} onclick={show}>
    <FolderOpen size={14} strokeWidth={1.6} aria-hidden="true" />{label}
  </Button>
{:else}
  <Button variant="ghost" size="icon" class="text-muted-foreground" disabled={!canReveal()} aria-label={`${label}: ${name}`} title={reason ?? label} onclick={show}>
    <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
  </Button>
{/if}
