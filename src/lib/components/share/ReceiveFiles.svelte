<script lang="ts">
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import { fileInboxStore as inbox } from '../../stores/fileInbox.svelte';
  import { INBOX_END, SHARE_LIFETIMES, fileCount, timeLeftLabel } from '../../utils/fileShare';
  import { describeError } from '../../utils/errors';
  import { formatBytes } from '../../utils/format';
  import { awaitingFirstAnswer } from '../../utils/loadPhase';
  import { TimedValue } from '../../utils/timedValue.svelte';
  import type { InboxFile } from '../../models/types';
  import Button from '../Button.svelte';
  import ByteValue from '../ByteValue.svelte';
  import FloatBar from '../FloatBar.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';
  import LoadingState from '../LoadingState.svelte';
  import PageHeader from '../PageHeader.svelte';
  import SegmentedChoice from '../SegmentedChoice.svelte';
  import ShareLink from './ShareLink.svelte';

  /**
   * Receiving files (#636): pick a folder, start, and a link another device on
   * this network opens in its browser. Nothing in the folder is replaced.
   */
  let { direction }: { direction: Snippet } = $props();
  const copied = new TimedValue<true>(2000);
  let copyError = $state<string | null>(null);

  onMount(() => inbox.observe());
  onDestroy(() => copied.dispose());

  let status = $derived(inbox.status);
  let active = $derived(status?.active ?? null);
  let selection = $derived(inbox.selection);
  let last = $derived(!active && !inbox.lastDismissed ? (status?.last ?? null) : null);
  let connected = $derived(Boolean(status?.local_address));
  /** The link names this Mac's address, so it breaks when that changes. */
  let moved = $derived(Boolean(active) && !active?.url.startsWith(`http://${status?.local_address}:`));

  let title = $derived.by(() => {
    if (!active) return 'Receive files with a link';
    const left = timeLeftLabel(active.seconds_left).toLowerCase();
    return active.files.length > 0 ? `${fileCount(active.files.length)} received, ${left}` : `Ready to receive, ${left}`;
  });
  let subtitle = $derived.by(() => {
    if (!active) return 'The other device needs only a browser. Nothing on this Mac is open until you start it.';
    if (active.arriving > 0) {
      return `${fileCount(active.arriving)} arriving, ${formatBytes(active.arrived_bytes)} of ${formatBytes(active.arriving_bytes)}.`;
    }
    return `Files go to ${active.folder}.`;
  });

  async function copy(url: string) {
    copyError = null;
    try {
      await navigator.clipboard.writeText(url);
      copied.show(true);
    } catch (error) {
      copyError = describeError(error, 'The link could not be copied. Select it and copy it by hand.');
    }
  }
</script>

{#snippet received(files: readonly InboxFile[])}
  <ul class="rows border-y border-border" aria-label="Received files">
    {#each files.toReversed() as file, index (files.length - index)}
      <li class="row">
        <p class="min-w-0 flex-1 break-words">{file.name}</p>
        <ByteValue bytes={file.size_bytes} class="shrink-0 text-right" />
      </li>
    {/each}
  </ul>
{/snippet}

<div class="space-y-5">
  <PageHeader {title} {subtitle} working={inbox.step === 'starting' || (active?.arriving ?? 0) > 0}>
    {#snippet actions()}
      {#if active && active.files.length > 0}
        <Button variant="ghost" size="sm" onclick={() => void inbox.show()}>Show in Finder</Button>
      {/if}
      {@render direction()}
    {/snippet}
  </PageHeader>

  {#if inbox.error}
    <InlineNotice variant="destructive" message={inbox.error} onDismiss={() => (inbox.error = null)} />
  {/if}
  {#if copyError}
    <InlineNotice variant="destructive" message={copyError} onDismiss={() => (copyError = null)} />
  {/if}

  {#if awaitingFirstAnswer(inbox.phase)}
    <LoadingState message="Checking this Mac's network…" />
  {:else if active}
    {#if moved}
      <InlineNotice
        variant="warning"
        title="This Mac's network address changed"
        message="The link no longer works. Stop receiving, then start again to get a new one."
      />
    {/if}
    <ShareLink url={active.url} works={!moved} title="Scan it with a phone, or send the link">
      The other device has to be on this network. If macOS asks whether neati may accept incoming connections, allow it, or the link will not open.
      Keep this Mac awake and neati open.
    </ShareLink>
    {#if active.files.length > 0}{@render received(active.files)}{/if}
    <FloatBar label="Running inbox">
      <p class="min-w-0 flex-1">Anyone on this network with the link can send</p>
      <Button variant="ghost" size="lg" disabled={inbox.step === 'stopping'} onclick={() => void inbox.stop()}>
        <LoadingActionContent busy={inbox.step === 'stopping'} busyLabel="Stopping…">Stop receiving</LoadingActionContent>
      </Button>
      <Button size="lg" class="min-w-24" onclick={() => void copy(active.url)}>
        <span aria-live="polite">{copied.current ? 'Copied' : 'Copy link'}</span>
      </Button>
    </FloatBar>
  {:else}
    {#if last}
      <InlineNotice
        title={INBOX_END[last.end]}
        message={last.files.length > 0 ? `${fileCount(last.files.length)} arrived in ${last.folder}.` : 'Nothing arrived. The link no longer works.'}
        actionLabel={last.files.length > 0 ? 'Show in Finder' : undefined}
        onAction={() => void inbox.show()}
        onDismiss={() => (inbox.lastDismissed = true)}
      />
    {/if}
    {#if !selection}
      <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Button size="lg" disabled={inbox.step !== 'idle'} onclick={() => void inbox.choose()}>
          <LoadingActionContent busy={inbox.step === 'choosing'} busyLabel="Choosing…">Choose a folder…</LoadingActionContent>
        </Button>
        <p class="text-meta text-muted-foreground">Received files go there. Nothing in it is replaced.</p>
      </div>
    {:else}
      <div class="rows border-y border-border">
        <div class="row">
          <div class="min-w-0 flex-1">
            <p class="break-words">{selection.folder}</p>
            <p class="text-meta text-muted-foreground">Received files go here. Nothing in it is replaced, and macOS checks each file like a download.</p>
          </div>
          <Button variant="secondary" size="sm" disabled={inbox.step !== 'idle'} onclick={() => void inbox.choose()}>Change…</Button>
        </div>
        <div class="row flex-wrap justify-between">
          <span>Link ends after</span>
          <SegmentedChoice
            label="Link ends after"
            bind:value={() => String(inbox.lifetimeMinutes), (value) => (inbox.lifetimeMinutes = Number(value))}
            options={SHARE_LIFETIMES.map((entry) => ({ value: String(entry.minutes), label: entry.label }))}
          />
        </div>
      </div>
      {#if !connected}
        <div class="flex flex-wrap items-center gap-2 inset-surface p-2.5 pl-3.5 text-meta">
          <span class="min-w-0 flex-1 text-muted-foreground">This Mac is not connected to a private network right now.</span>
          <Button variant="secondary" size="xs" onclick={() => void inbox.refresh()}>Check again</Button>
        </div>
      {/if}
      <FloatBar label="Picked folder">
        <p class="min-w-0 flex-1">
          Anyone on this network with the link can send<span class="block text-meta text-muted-foreground">Files travel unencrypted, so use a network you trust</span>
        </p>
        <Button size="lg" disabled={inbox.step !== 'idle' || !connected} onclick={() => void inbox.start()}>
          <LoadingActionContent busy={inbox.step === 'starting'} busyLabel="Starting…">Start receiving</LoadingActionContent>
        </Button>
      </FloatBar>
    {/if}
  {/if}
</div>
