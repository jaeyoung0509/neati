<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { FilePlus2 } from '@lucide/svelte';
  import { fileShareStore as share } from '../../lib/stores/fileShare.svelte';
  import {
    CLOUDFLARED_DOWNLOADS,
    SHARE_DOWNLOAD_LIMITS,
    SHARE_END,
    SHARE_LIFETIMES,
    SHARE_REACH,
    downloadsLabel,
    fileCount,
    lifetimeLabel,
    partlyCheckedNote,
    timeLeftLabel,
    warningLabel,
  } from '../../lib/utils/fileShare';
  import { describeError } from '../../lib/utils/errors';
  import { formatBytes } from '../../lib/utils/format';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { TimedValue } from '../../lib/utils/timedValue.svelte';
  import type { ShareFile } from '../../lib/models/types';
  import Badge from '../../lib/components/Badge.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ByteValue from '../../lib/components/ByteValue.svelte';
  import Checkbox from '../../lib/components/Checkbox.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import SegmentedChoice from '../../lib/components/SegmentedChoice.svelte';

  /**
   * Sending files from this Mac (#580): pick, choose who and how long, confirm,
   * and a link that ends by itself. The view holds ids only; files come from
   * the system dialog the backend opens.
   */
  let acknowledged = $state(false);
  let copyError = $state<string | null>(null);
  const copied = new TimedValue<'link' | 'install'>(2000);

  onMount(() => share.observe());
  const notFound = new TimedValue<true>(2000);
  onDestroy(() => {
    copied.dispose();
    notFound.dispose();
  });

  let status = $derived(share.status);
  let active = $derived(status?.active ?? null);
  let starting = $derived(share.step === 'starting' || (status?.starting ?? false));
  let selection = $derived(share.selection);
  let confirmation = $derived(share.confirmation);
  let ended = $derived(status?.last_end && !active && !share.endDismissed ? SHARE_END[status.last_end] : null);
  let choices = $derived([
    { reach: 'local_network' as const, ready: Boolean(status?.local_address) },
    { reach: 'public' as const, ready: status?.tunnel_available ?? false },
  ]);
  let reachReady = $derived(choices.find((choice) => choice.reach === share.terms.reach)?.ready ?? false);

  /** A network link names this Mac's address, so it breaks when that changes. */
  let moved = $derived(
    active?.terms.reach === 'local_network' && !active.url.startsWith(`http://${status?.local_address}:`),
  );

  /** What is true right now, in a few words. */
  let title = $derived.by(() => {
    if (awaitingFirstAnswer(share.phase) || !status) return 'Send files';
    if (active) return `${fileCount(active.files.length)} shared, ${timeLeftLabel(active.seconds_left).toLowerCase()}`;
    if (starting) return 'Opening the link';
    if (selection && selection.files.length > 0) return `${fileCount(selection.files.length)} ready to send`;
    return 'Send files with a link';
  });
  let subtitle = $derived.by(() => {
    if (!active) return 'The link ends by itself. Nothing on this Mac is open until you start it.';
    const who = active.terms.reach === 'public' ? 'Anyone with the link can download them.' : 'Anyone on this network with the link can download them.';
    return active.transfers > 0 ? `${who} ${active.transfers} sending now.` : who;
  });
  let selectedBytes = $derived(selection?.files.reduce((sum, file) => sum + file.size_bytes, 0) ?? 0);

  function review() {
    acknowledged = false;
    void share.review();
  }

  async function copy(kind: 'link' | 'install', text: string) {
    copyError = null;
    try {
      await navigator.clipboard.writeText(text);
      copied.show(kind);
    } catch (error) {
      copyError = describeError(error, 'The text could not be copied. Select it and copy it by hand.');
    }
  }

  /** Looks for cloudflared again; no restart is needed after installing it. */
  async function checkAgain() {
    await share.refresh();
    if (!share.status?.tunnel_available) notFound.show(true);
  }
</script>

{#snippet fileList(files: readonly ShareFile[], label: string)}
  <ul class="rows border-y border-border" aria-label={label}>
    {#each files as file, index (index)}
      <li class="row">
        <div class="min-w-0 flex-1">
          <p class="break-words">{file.name}</p>
          {#if file.warning}
            <p class="text-meta text-muted-foreground"><i class="status-mark mr-1.5 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>{warningLabel(file.warning)}</p>
          {/if}
        </div>
        <ByteValue bytes={file.size_bytes} class="shrink-0 text-right" />
      </li>
    {/each}
  </ul>
{/snippet}

<div class="space-y-5">
  <PageHeader {title} {subtitle} working={starting || (active?.transfers ?? 0) > 0}>
    {#snippet actions()}
      {#if selection && !active && !starting}
        <Button variant="ghost" size="sm" disabled={share.step !== 'idle'} onclick={() => share.clear()}>Clear</Button>
        <Button variant="ghost" size="sm" disabled={share.step !== 'idle'} onclick={() => void share.choose()}>
          <FilePlus2 size={14} strokeWidth={1.6} aria-hidden="true" />Choose other files…
        </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if share.error && share.step !== 'review'}
    <InlineNotice variant="destructive" message={share.error} onDismiss={() => (share.error = null)} />
  {/if}
  {#if copyError}
    <InlineNotice variant="destructive" message={copyError} onDismiss={() => (copyError = null)} />
  {/if}
  {#if ended}
    <InlineNotice variant={ended.variant} title={ended.title} message={ended.message} onDismiss={() => share.dismissEnd()} />
  {/if}

  {#if awaitingFirstAnswer(share.phase)}
    <LoadingState message="Checking what can be shared…" />
  {:else if active}
    {#if moved}
      <InlineNotice
        variant="warning"
        title="This Mac's network address changed"
        message="The link no longer works. Stop sharing, then share again to get a new one."
      />
    {/if}
    <section class="space-y-2" aria-labelledby="share-link-title">
      <h2 id="share-link-title" class="text-body">The link</h2>
      <p class="inset-surface select-all break-all px-3.5 py-2.5" data-share-link>{active.url}</p>
      <p class="max-w-prose text-meta text-muted-foreground">
        Keep this Mac awake and neati open. Closing the lid or quitting breaks the link.
        {#if active.terms.reach === 'public'}
          A new public address can take a few minutes to work everywhere.
        {:else}
          If macOS asks whether neati may accept incoming connections, allow it, or the link will not open.
        {/if}
      </p>
    </section>
    <ul class="rows border-y border-border" aria-label="Shared files">
      {#each active.files as file, index (index)}
        <li class="row">
          <div class="min-w-0 flex-1">
            <p class="break-words">{file.name}</p>
            <p class="text-meta text-muted-foreground tabular-nums">
              {file.started} of {active.terms.max_downloads} downloads used{file.completed > 0 ? ` · ${file.completed} finished` : ''}
            </p>
          </div>
          {#if file.changed}
            <Badge variant="warning">Changed, no longer sent</Badge>
          {:else if file.started >= active.terms.max_downloads}
            <Badge>Limit reached</Badge>
          {/if}
          <ByteValue bytes={file.size_bytes} class="shrink-0 text-right" />
        </li>
      {/each}
    </ul>
    <FloatBar label="Running share">
      <p class="min-w-0 flex-1">{active.terms.reach === 'public' ? 'Open to the internet' : 'Open to this network'}</p>
      <Button variant="ghost" size="lg" disabled={share.step === 'stopping'} onclick={() => void share.stop()}>
        <LoadingActionContent busy={share.step === 'stopping'} busyLabel="Stopping…">Stop sharing</LoadingActionContent>
      </Button>
      <Button size="lg" class="min-w-24" onclick={() => void copy('link', active.url)}>
        <span aria-live="polite">{copied.current === 'link' ? 'Copied' : 'Copy link'}</span>
      </Button>
    </FloatBar>
  {:else if starting}
    <LoadingState message="Opening the link…" detail="A public address can take up to a minute." />
    <FloatBar label="Starting share">
      <p class="min-w-0 flex-1 text-meta text-muted-foreground">Nothing is sent until the link is open.</p>
      <Button variant="secondary" size="lg" onclick={() => void share.stop()}>Stop</Button>
    </FloatBar>
  {:else if !selection}
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
      <Button size="lg" disabled={share.step === 'choosing'} onclick={() => void share.choose()}>
        <LoadingActionContent busy={share.step === 'choosing'} busyLabel="Choosing…">Choose files…</LoadingActionContent>
      </Button>
      <p class="text-meta text-muted-foreground">Up to 20. Compress a folder first.</p>
    </div>
  {:else}
    <section class="space-y-2.5" aria-label="Picked files">
      {#if selection.files.length > 0}{@render fileList(selection.files, 'Files to share')}{/if}
      {#if selection.refused.length > 0}
        <ul class="space-y-1 text-meta text-muted-foreground" aria-label="Files that cannot be shared">
          {#each selection.refused as file, index (index)}
            <li class="break-words"><span class="text-foreground">{file.name}</span> is left out. {file.reason}</li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if selection.files.length > 0}
      <fieldset class="pt-3">
        <legend class="pb-2 text-body">Who can download</legend>
        <div class="rows border-y border-border">
          {#each choices as choice (choice.reach)}
            <label class="row cursor-pointer">
              <input
                type="radio"
                name="share-reach"
                class="accent-control"
                checked={share.terms.reach === choice.reach}
                onchange={() => (share.terms.reach = choice.reach)}
              />
              <span class="min-w-0 flex-1">
                <span class="block">{SHARE_REACH[choice.reach].label}</span>
                <span class="block text-meta text-muted-foreground">{SHARE_REACH[choice.reach].detail}</span>
              </span>
              {#if !choice.ready}<span class="shrink-0 text-meta text-muted-foreground">{choice.reach === 'public' ? 'Needs cloudflared' : 'No network'}</span>{/if}
            </label>
          {/each}
        </div>
        {#if !reachReady && share.terms.reach === 'local_network'}
          <div class="mt-3 flex flex-wrap items-center gap-2 inset-surface p-2.5 pl-3.5 text-meta">
            <span class="min-w-0 flex-1 text-muted-foreground">This Mac is not connected to a private network right now.</span>
            <Button variant="secondary" size="xs" onclick={() => void share.refresh()}>Check again</Button>
          </div>
        {:else if !reachReady && status}
          <div class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-3 inset-surface p-3.5 text-meta text-muted-foreground" data-share-install>
            <div class="min-w-0 flex-1 basis-80 space-y-1">
              <p>
                This needs cloudflared, Cloudflare's free tunnel program. neati never installs it for you.
              </p>
              <p>
                With Homebrew, run <code class="select-all whitespace-nowrap font-mono text-foreground">{status.tunnel_install_command}</code> in Terminal.
                Otherwise use
                <a class="link" href={CLOUDFLARED_DOWNLOADS} target="_blank" rel="noreferrer noopener" title="Opens in your browser">Cloudflare's download page</a>
                and put cloudflared in <span class="text-foreground">/usr/local/bin</span>.
              </p>
            </div>
            <div class="flex gap-1.5">
              <Button variant="secondary" size="xs" onclick={() => status && void copy('install', status.tunnel_install_command)}>
                <span aria-live="polite">{copied.current === 'install' ? 'Copied' : 'Copy command'}</span>
              </Button>
              <Button variant="ghost" size="xs" onclick={() => void checkAgain()}>
                <span aria-live="polite">{notFound.current ? 'Still not found' : 'Check again'}</span>
              </Button>
            </div>
          </div>
        {/if}
      </fieldset>

      <div class="rows border-b border-border">
        <div class="row flex-wrap justify-between">
          <span>Link ends after</span>
          <SegmentedChoice
            label="Link ends after"
            bind:value={() => String(share.terms.lifetime_minutes), (value) => (share.terms.lifetime_minutes = Number(value))}
            options={SHARE_LIFETIMES.map((entry) => ({ value: String(entry.minutes), label: entry.label }))}
          />
        </div>
        <div class="row flex-wrap justify-between">
          <span>Downloads of each file</span>
          <SegmentedChoice
            label="Downloads of each file"
            bind:value={() => String(share.terms.max_downloads), (value) => (share.terms.max_downloads = Number(value))}
            options={SHARE_DOWNLOAD_LIMITS.map((limit) => ({ value: String(limit), label: String(limit) }))}
          />
        </div>
      </div>

      <FloatBar label="Picked files">
        <p class="min-w-0 flex-1 tabular-nums">
          {formatBytes(selectedBytes)} in {fileCount(selection.files.length)}<span class="block text-meta text-muted-foreground">{reachReady
              ? `${SHARE_REACH[share.terms.reach].label} · ${lifetimeLabel(share.terms.lifetime_minutes)}`
              : share.terms.reach === 'public' ? 'A public link needs cloudflared first' : 'Needs a network connection first'}</span>
        </p>
        <Button size="lg" disabled={share.step !== 'idle' || !reachReady} onclick={review}>
          <LoadingActionContent busy={share.step === 'preparing'} busyLabel="Preparing…">Review and share</LoadingActionContent>
        </Button>
      </FloatBar>
    {/if}
  {/if}

  {#if confirmation && share.step === 'review'}
    {@const isPublic = confirmation.terms.reach === 'public'}
    {@const note = partlyCheckedNote(confirmation.files)}
    <Dialog
      onCancel={() => share.cancelReview()}
      initialFocus="#share-cancel"
      aria-labelledby="share-confirm-title"
      aria-describedby="share-confirm-description"
      size="lg"
      class="space-y-4"
    >
      <div>
        <h3 id="share-confirm-title" class="text-title">
          {isPublic ? 'Share these files on the internet?' : 'Share these files on this network?'}
        </h3>
        <p id="share-confirm-description" class="mt-1 text-meta text-muted-foreground">
          {isPublic
            ? 'Anyone with the link can download these files, from anywhere.'
            : 'Anyone on this network with the link can download these files.'}
          The link ends after {lifetimeLabel(confirmation.terms.lifetime_minutes)}, or when you stop it or quit neati. Up to {downloadsLabel(confirmation.terms.max_downloads)}.
        </p>
      </div>
      <div class="max-h-56 overflow-y-auto">
        {@render fileList(confirmation.files, 'Files that will be shared')}
      </div>
      <p class="text-meta text-muted-foreground">
        {#if isPublic}
          Files pass through Cloudflare, which could read them, so send nothing confidential. Its free test tunnel can stop at any time and is not meant for large or video files.
        {:else}
          Files travel unencrypted, so other people on an untrusted network could read them.
        {/if}
        {note ?? ''}
      </p>
      {#if confirmation.needs_secret_consent}
        <div class="inset-surface space-y-2 p-3.5" role="alert">
          <p><i class="status-mark mr-2 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>Some of these files may hold keys or passwords</p>
          <Checkbox
            checked={acknowledged}
            ariaLabel="Share the files that may hold secrets anyway"
            label="Share them anyway"
            class="w-fit justify-start gap-2"
            onchange={(on) => (acknowledged = on)}
          />
        </div>
      {/if}
      {#if share.error}
        <InlineNotice plain variant="destructive" message={share.error} />
      {/if}
      <div class="flex justify-end gap-2">
        <Button id="share-cancel" variant="ghost" size="md" onclick={() => share.cancelReview()}>Cancel</Button>
        <Button
          size="md"
          disabled={confirmation.needs_secret_consent && !acknowledged}
          title={confirmation.needs_secret_consent && !acknowledged ? 'Confirm the warning first' : undefined}
          onclick={() => void share.start(acknowledged)}
        >{isPublic ? 'Share on the internet' : 'Share on this network'}</Button>
      </div>
    </Dialog>
  {/if}
</div>
