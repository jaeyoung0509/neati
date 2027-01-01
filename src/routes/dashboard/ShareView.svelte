<script lang="ts">
  import ReceiveFiles from '../../lib/components/share/ReceiveFiles.svelte';
  import SendFiles from '../../lib/components/share/SendFiles.svelte';
  import SegmentedChoice from '../../lib/components/SegmentedChoice.svelte';
  import { shareDirection } from '../../lib/stores/shareDirection.svelte';

  /** Files to and from another device (#580, #636), one direction at a time. */
</script>

<div class="space-y-5">
  {#if shareDirection.current === 'receive'}<ReceiveFiles {direction} />{:else}<SendFiles {direction} />{/if}
</div>

{#snippet direction()}
  <SegmentedChoice
    label="Direction"
    bind:value={shareDirection.current}
    options={[
      { value: 'send', label: 'Send' },
      { value: 'receive', label: 'Receive' },
    ]}
  />
{/snippet}
