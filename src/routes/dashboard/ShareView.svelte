<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { Check, CircleStop, Copy, FilePlus2, Globe, Share2, TriangleAlert, Wifi } from '@lucide/svelte';
  import { fileShareStore as share } from '../../lib/stores/fileShare.svelte';
  import {
    CLOUDFLARED_DOWNLOADS,
    SHARE_DOWNLOAD_LIMITS,
    SHARE_END,
    SHARE_LIFETIMES,
    SHARE_REACH,
    downloadsLabel,
    lifetimeLabel,
    partlyCheckedNote,
    timeLeftLabel,
    warningLabel,
  } from '../../lib/utils/fileShare';
  import { describeError } from '../../lib/utils/errors';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { TimedValue } from '../../lib/utils/timedValue.svelte';
  import type { ShareFile, ShareReach } from '../../lib/models/types';
  import Badge from '../../lib/components/Badge.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ByteValue from '../../lib/components/ByteValue.svelte';
  import Checkbox from '../../lib/components/Checkbox.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';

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
    { reach: 'local_network' as const, icon: Wifi, ready: Boolean(status?.local_address) },
    { reach: 'public' as const, icon: Globe, ready: status?.tunnel_available ?? false },
  ]);
  let reachReady = $derived(choices.find((choice) => choice.reach === share.terms.reach)?.ready ?? false);

  /** A network link names this Mac's address, so it breaks when that changes. */
  let moved = $derived(
    active?.terms.reach === 'local_network' && !active.url.startsWith(`http://${status?.local_address}:`),
  );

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

  function setReach(reach: ShareReach) {
    share.terms.reach = reach;
  }
</script>

{#snippet fileList(files: readonly ShareFile[], label: string)}
  <ul class="divide-y divide-border" aria-label={label}>
    {#each files as file, index (index)}
      <li class="flex items-start gap-3 px-4 py-2.5">
        <div class="min-w-0 flex-1">
          <p class="break-words text-body text-foreground">{file.name}</p>
          {#if file.warning}
            <p class="mt-0.5 flex items-start gap-1 text-meta text-warning">
              <TriangleAlert size={12} class="mt-0.5 shrink-0" aria-hidden="true" /><span>{warningLabel(file.warning)}</span>
            </p>
          {/if}
        </div>
        <ByteValue bytes={file.size_bytes} class="w-20 text-right text-meta text-foreground" />
      </li>
    {/each}
  </ul>
{/snippet}

{#snippet option(name: string, label: string, checked: boolean, choose: () => void)}
  <label class="cursor-pointer">
    <input type="radio" {name} {checked} onchange={choose} class="peer sr-only" />
    <span
      class="inline-flex h-8 items-center rounded-md border px-3 text-meta font-medium transition-ui peer-focus-visible:ring-2 peer-focus-visible:ring-ring {checked
        ? 'border-control bg-accent font-semibold text-foreground'
        : 'border-border text-muted-foreground hover:text-foreground'}">{label}</span>
  </label>
{/snippet}

<div class="space-y-6">
  <PageHeader
    title="Share"
    subtitle="Give someone a link to files on this Mac. The link ends by itself, and nothing is open until you start a share."
  />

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
    <section class="space-y-4 rounded-xl border border-border bg-card p-4" aria-labelledby="share-live-title">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 id="share-live-title" class="text-body font-semibold text-foreground">
            {active.terms.reach === 'public' ? 'Shared with anyone who has the link' : 'Shared on this network'}
          </h2>
          <p class="mt-0.5 text-meta text-muted-foreground">
            {timeLeftLabel(active.seconds_left)} · up to {downloadsLabel(active.terms.max_downloads)}{active.transfers > 0
              ? ` · ${active.transfers} sending now`
              : ''}
          </p>
        </div>
        <Button variant="outline" size="sm" class="gap-1.5 text-meta" disabled={share.step === 'stopping'} onclick={() => void share.stop()}>
          <LoadingActionContent busy={share.step === 'stopping'} busyLabel="Stopping…">
            <CircleStop size={13} aria-hidden="true" /><span>Stop sharing</span>
          </LoadingActionContent>
        </Button>
      </div>
      <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-secondary p-2 pl-3">
        <code class="min-w-0 flex-1 select-all break-all font-mono text-meta text-foreground" data-share-link>{active.url}</code>
        <Button size="sm" class="gap-1.5 text-meta" onclick={() => void copy('link', active.url)}>
          {#if copied.current === 'link'}
            <Check size={13} aria-hidden="true" /><span>Copied</span>
          {:else}
            <Copy size={13} aria-hidden="true" /><span>Copy link</span>
          {/if}
        </Button>
      </div>
      {#if moved}
        <InlineNotice
          variant="warning"
          title="This Mac's network address changed"
          message="The link no longer works. Stop sharing, then share again to get a new one."
        />
      {/if}
      <p class="text-meta text-muted-foreground">
        Keep this Mac awake and neati open: closing the lid or quitting breaks the link.
        {#if active.terms.reach === 'public'}
          A new public address can take a few minutes to work everywhere.
        {:else}
          If macOS asks whether neati may accept incoming connections, allow it, or the link will not open.
        {/if}
      </p>
      <ul class="divide-y divide-border border-t border-border" aria-label="Shared files">
        {#each active.files as file, index (index)}
          <li class="flex items-center gap-3 py-2.5">
            <div class="min-w-0 flex-1">
              <p class="break-words text-body text-foreground">{file.name}</p>
              <p class="text-meta text-muted-foreground">
                {file.started} of {active.terms.max_downloads} downloads started · {file.completed} sent in full
              </p>
            </div>
            {#if file.changed}
              <Badge variant="warning">Changed, no longer sent</Badge>
            {:else if file.started >= active.terms.max_downloads}
              <Badge variant="outline">Limit reached</Badge>
            {/if}
            <ByteValue bytes={file.size_bytes} class="w-20 text-right text-meta text-foreground" />
          </li>
        {/each}
      </ul>
    </section>
  {:else if starting}
    <section class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border bg-card p-4">
      <LoadingState message="Opening the link…" detail="A public address can take up to a minute." />
      <Button variant="ghost" size="sm" class="gap-1" onclick={() => void share.stop()}>
        <CircleStop size={13} aria-hidden="true" /><span>Stop</span>
      </Button>
    </section>
  {:else if !selection}
    <EmptyState
      icon={Share2}
      title={share.step === 'choosing' ? 'Waiting for the file dialog…' : 'Choose files to share'}
      description="Up to 20 files. Folders have to be compressed first."
      actionLabel={share.step === 'choosing' ? undefined : 'Choose files…'}
      onAction={() => void share.choose()}
    />
  {:else}
    <section class="rounded-xl border border-border bg-card" aria-labelledby="share-files-title">
      <header class="flex flex-wrap items-center justify-between gap-2 border-b border-border px-4 py-3">
        <h2 id="share-files-title" class="text-body font-semibold text-foreground">
          {selection.files.length} {selection.files.length === 1 ? 'file' : 'files'}
        </h2>
        <div class="flex items-center gap-2">
          <Button variant="ghost" size="sm" class="text-meta" disabled={share.step !== 'idle'} onclick={() => share.clear()}>Clear</Button>
          <Button variant="outline" size="sm" class="gap-1.5 text-meta" disabled={share.step !== 'idle'} onclick={() => void share.choose()}>
            <FilePlus2 size={13} aria-hidden="true" /><span>Choose other files…</span>
          </Button>
        </div>
      </header>
      {@render fileList(selection.files, 'Files to share')}
      {#if selection.refused.length > 0}
        <ul class="space-y-1 border-t border-border px-4 py-3 text-meta text-muted-foreground" aria-label="Files that cannot be shared">
          {#each selection.refused as file, index (index)}
            <li class="break-words"><span class="font-medium text-foreground">{file.name}</span> is left out. {file.reason}</li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if selection.files.length > 0}
      <fieldset class="space-y-2">
        <legend class="text-body font-semibold text-foreground">Who can download</legend>
        <div class="grid gap-3 @2xl:grid-cols-2">
          {#each choices as choice (choice.reach)}
            {@const chosen = share.terms.reach === choice.reach}
            <label class="flex cursor-pointer items-start gap-3 rounded-xl border bg-card p-4 transition-ui focus-within:ring-2 focus-within:ring-ring {chosen ? 'border-control' : 'border-border'}">
              <input type="radio" name="share-reach" class="sr-only" checked={chosen} onchange={() => setReach(choice.reach)} />
              <choice.icon size={16} class="mt-0.5 shrink-0 {chosen ? 'text-foreground' : 'text-muted-foreground'}" aria-hidden="true" />
              <span class="min-w-0 flex-1 space-y-1">
                <span class="flex flex-wrap items-center gap-2 text-body font-medium text-foreground">
                  {SHARE_REACH[choice.reach].label}
                  {#if !choice.ready}<Badge variant="outline">Unavailable</Badge>{/if}
                </span>
                <span class="block text-meta text-muted-foreground">{SHARE_REACH[choice.reach].detail}</span>
              </span>
              {#if chosen}<Check size={16} class="shrink-0 text-foreground" aria-hidden="true" />{/if}
            </label>
          {/each}
        </div>
        {#if !reachReady && share.terms.reach === 'local_network'}
          <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-secondary p-3 text-meta">
            <span class="min-w-0 flex-1 text-muted-foreground">This Mac is not connected to a private network right now.</span>
            <Button variant="ghost" size="xs" onclick={() => void share.refresh()}>Check again</Button>
          </div>
        {:else if !reachReady && status}
          <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-secondary p-3 text-meta" data-share-install>
            <div class="min-w-0 flex-1 basis-80 space-y-1 text-muted-foreground">
              <p>
                The internet can only reach this Mac through cloudflared, Cloudflare's free tunnel program. neati never installs it.
              </p>
              <p>
                With Homebrew, run <code class="select-all whitespace-nowrap font-mono text-foreground">{status.tunnel_install_command}</code> in Terminal.
                Otherwise use
                <a class="text-primary underline underline-offset-2" href={CLOUDFLARED_DOWNLOADS} target="_blank" rel="noreferrer noopener" title="Opens in your browser">Cloudflare's download page</a>
                and put cloudflared in <code class="font-mono text-foreground">/usr/local/bin</code>.
              </p>
            </div>
            <Button variant="outline" size="xs" class="gap-1" onclick={() => status && void copy('install', status.tunnel_install_command)}>
              {#if copied.current === 'install'}
                <Check size={12} aria-hidden="true" /><span>Copied</span>
              {:else}
                <Copy size={12} aria-hidden="true" /><span>Copy command</span>
              {/if}
            </Button>
            <Button variant="ghost" size="xs" onclick={() => void checkAgain()}>
              <span aria-live="polite">{notFound.current ? 'Still not found' : 'Check again'}</span>
            </Button>
          </div>
        {/if}
      </fieldset>

      <div class="flex flex-wrap gap-x-8 gap-y-4">
        <fieldset class="space-y-2">
          <legend class="text-body font-semibold text-foreground">Link ends after</legend>
          <div class="flex flex-wrap gap-1.5">
            {#each SHARE_LIFETIMES as lifetime (lifetime.minutes)}
              {@render option('share-lifetime', lifetime.label, share.terms.lifetime_minutes === lifetime.minutes, () => (share.terms.lifetime_minutes = lifetime.minutes))}
            {/each}
          </div>
        </fieldset>
        <fieldset class="space-y-2">
          <legend class="text-body font-semibold text-foreground">Downloads per file</legend>
          <div class="flex flex-wrap gap-1.5">
            {#each SHARE_DOWNLOAD_LIMITS as limit (limit)}
              {@render option('share-downloads', String(limit), share.terms.max_downloads === limit, () => (share.terms.max_downloads = limit))}
            {/each}
          </div>
        </fieldset>
      </div>

      <div class="flex justify-end">
        <Button size="sm" class="gap-1.5" disabled={share.step !== 'idle' || !reachReady} onclick={review}>
          <LoadingActionContent busy={share.step === 'preparing'} busyLabel="Preparing…">
            <Share2 size={13} aria-hidden="true" /><span>Review and share…</span>
          </LoadingActionContent>
        </Button>
      </div>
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
        <h3 id="share-confirm-title" class="text-sm font-semibold">
          {isPublic ? 'Share these files on the internet?' : 'Share these files on this network?'}
        </h3>
        <p id="share-confirm-description" class="mt-1 text-meta leading-relaxed text-muted-foreground">
          {isPublic
            ? 'Anyone with the link can download these files, from anywhere.'
            : 'Anyone on this network with the link can download these files.'}
          The link ends after {lifetimeLabel(confirmation.terms.lifetime_minutes)}, or when you stop it or quit neati. Up to {downloadsLabel(confirmation.terms.max_downloads)}.
        </p>
      </div>
      <div class="max-h-56 overflow-y-auto rounded-lg border border-border">
        {@render fileList(confirmation.files, 'Files that will be shared')}
      </div>
      <p class="text-meta text-muted-foreground">
        {#if isPublic}
          Files pass through Cloudflare, which could read them. Its free test tunnel has no uptime promise and is not meant for large or video files. Do not use it for confidential files.
        {:else}
          Files travel unencrypted, so other people on an untrusted network could read them.
        {/if}
        {note ?? ''}
      </p>
      {#if confirmation.needs_secret_consent}
        <div class="status-panel-warning space-y-2 rounded-lg border p-3" role="alert">
          <p class="text-meta font-semibold text-warning">Some of these files may hold keys or passwords</p>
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
        <InlineNotice variant="destructive" message={share.error} />
      {/if}
      <div class="flex justify-end gap-2">
        <Button id="share-cancel" variant="ghost" size="sm" onclick={() => share.cancelReview()}>Cancel</Button>
        <Button
          size="sm"
          class="gap-1.5"
          disabled={confirmation.needs_secret_consent && !acknowledged}
          title={confirmation.needs_secret_consent && !acknowledged ? 'Confirm the warning first' : undefined}
          onclick={() => void share.start(acknowledged)}
        >
          <Share2 size={13} aria-hidden="true" /><span>{isPublic ? 'Share on the internet' : 'Share on this network'}</span>
        </Button>
      </div>
    </Dialog>
  {/if}
</div>
