<script lang="ts">
  import InlineNotice from './InlineNotice.svelte';
  import { onMount } from 'svelte';
  import { scanStore } from '../stores/scan.svelte';
  import { storageAccessStore } from '../stores/storageAccess.svelte';
  import Button from './Button.svelte';

  let { contextual = false, compact = false }: { contextual?: boolean; compact?: boolean } = $props();
  let gapCount = $derived(scanStore.lastScan?.gaps
    ?.filter((gap) => gap.kind === 'full_disk_access')
    .reduce((total, gap) => total + gap.count, 0) ?? 0);
  let busy = $derived(scanStore.isScanning || scanStore.isCleaning);
  let showStatus = $derived(!compact || !['idle', 'checked'].includes(storageAccessStore.phase));
  let helpOpen = $state(false);

  onMount(() => storageAccessStore.subscribe());
  $effect(() => {
    if (!busy) storageAccessStore.checkWhenIdle();
  });
</script>

{#snippet instructions()}
  {#if compact}<p class="text-muted-foreground">With Full Disk Access neati can also look at Mail, Messages and the folders of other apps. It is your choice, and looking deletes nothing.</p>{/if}
  <ol class="mt-2 list-decimal space-y-1 pl-5 text-muted-foreground">
    <li>Open System Settings → Privacy &amp; Security → Full Disk Access.</li>
    <li>Click +, choose neati in Applications, and turn it on.</li>
    <li>Come back here. If macOS asks to reopen neati, let it.</li>
  </ol>
  <p class="mt-2 text-muted-foreground">It gives no administrator rights. After an update you may have to turn it on again.</p>
  {#if compact && gapCount > 0}<p class="mt-2 text-muted-foreground">The last scan could not read {gapCount} protected {gapCount === 1 ? 'location' : 'locations'}.</p>{/if}
{/snippet}

{#snippet actions()}
  <div class="flex flex-wrap gap-2">
    <Button size="sm" variant="secondary" disabled={storageAccessStore.phase === 'opening' || storageAccessStore.phase === 'checking'} onclick={() => void storageAccessStore.openSettings()}>Open System Settings</Button>
    <Button size="sm" variant="outline" disabled={busy || storageAccessStore.phase === 'opening' || storageAccessStore.phase === 'checking'} onclick={() => void storageAccessStore.check()}>{storageAccessStore.phase === 'checking' ? 'Checking…' : 'Check Access'}</Button>
  </div>
{/snippet}

<div class="space-y-2 text-meta leading-relaxed {compact && helpOpen ? 'w-full' : ''}" data-storage-access-setup>
  {#if !compact}
  <div>
    <h4 class="text-body text-foreground">{contextual ? 'Check protected locations' : 'Full Disk Access'}</h4>
    <p class="mt-1 text-muted-foreground">With Full Disk Access neati can also look at Mail, Messages and the folders of other apps. It is your choice, and looking deletes nothing.</p>
  </div>
  {/if}
  <details bind:open={helpOpen} class={compact ? '' : 'text-muted-foreground'}>
    <summary class="w-fit cursor-pointer rounded-sm py-1 text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">{compact ? 'Manage access' : 'How to allow access'}</summary>
    <div class="mt-2 space-y-3 {compact ? 'surface p-3' : ''}">
      {@render instructions()}
      {#if compact}{@render actions()}{/if}
    </div>
  </details>
  {#if showStatus}
  <p class="text-muted-foreground" role="status" aria-live="polite">
    {#if storageAccessStore.phase === 'opening'}
      Opening System Settings…
    {:else if storageAccessStore.phase === 'waiting'}
      neati checks again when you come back.
    {:else if storageAccessStore.phase === 'queued'}
      neati checks as soon as it is done with this.
    {:else if storageAccessStore.phase === 'checking'}
      Checking access…
    {:else if scanStore.isScanning}
      Checking storage…
    {:else if gapCount > 0}
      The last scan could not read {gapCount} protected {gapCount === 1 ? 'location' : 'locations'}.
    {:else if storageAccessStore.phase === 'checked'}
      macOS kept nothing closed in the last scan.
    {:else}
      Check Access scans once to see what neati can read.
    {/if}
  </p>
  {/if}
  {#if storageAccessStore.error}
    <InlineNotice plain variant="destructive" message={storageAccessStore.error} />
  {/if}
  {#if !compact}{@render actions()}{/if}
</div>
