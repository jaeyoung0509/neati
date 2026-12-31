<script lang="ts">
  import { RotateCw } from '@lucide/svelte';
  import Button from './Button.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';

  interface Props {
    busy: boolean;
    /** Other work that must end first. */
    disabled?: boolean;
    busyLabel?: string;
    /** What is read again, where the page alone does not say it. */
    ariaLabel?: string;
    onclick: () => void;
  }

  let { busy, disabled = false, busyLabel = 'Refreshing…', ariaLabel, onclick }: Props = $props();
</script>

<Button variant="ghost" size="sm" disabled={busy || disabled} aria-label={ariaLabel} title={ariaLabel} {onclick}>
  <LoadingActionContent {busy} {busyLabel}>
    <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Refresh
  </LoadingActionContent>
</Button>
