<script lang="ts">
  import type { IdenticalGroup } from '../../lib/models/types';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import { identicalFilesStore as files } from '../../lib/stores/identicalFiles.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { keptReason } from '../../lib/utils/identicalFiles';
  import { Copy, RotateCw } from '@lucide/svelte';

  /** Files with the same content that can share one copy on the disk (#616). */
  let groups = $derived(files.report?.groups ?? []);
  let saves = $derived(groups.reduce((sum, group) => sum + group.saves, 0));
  let stayed = $derived((files.summary?.kept.length ?? 0) + (files.summary?.failed.length ?? 0));
  let title = $derived(
    files.looking ? 'Comparing your files'
      : files.sharing ? 'Storing copies once'
      : !files.report ? 'Keep every copy, store it once'
      : groups.length > 0 ? `${formatBytes(saves)} stored more than once`
      : files.summary && files.summary.saved > 0 && groups.length === 0 ? `${formatBytes(files.summary.saved)} saved`
      : stayed > 0 && groups.length === 0 ? 'These files stayed as they were'
      : 'Nothing is stored twice',
  );
  let subtitle = $derived(
    files.busy || (files.summary && groups.length === 0) ? undefined
      : files.report && groups.length === 0 ? `In ${files.report.files.toLocaleString()} files of yours.`
      : 'Identical files can share one place on the disk. No file is deleted or moved.',
  );

  let asker: HTMLElement | null = null;
  function ask(event: MouseEvent, asked: IdenticalGroup[]) {
    asker = event.currentTarget as HTMLElement;
    files.ask(asked);
  }
  const copies = (group: IdenticalGroup) => `${group.copies.length} copies`;
  const where = (group: IdenticalGroup) => [...new Set(group.copies.map((copy) => copy.folder))].join(', ');
</script>

<div class="space-y-6">
  <PageHeader {title} {subtitle} working={files.busy}>
    {#snippet actions()}
      {#if files.busy}
        <Button variant="secondary" size="sm" disabled={files.stopping} onclick={() => void files.stop()}>{files.stopping ? 'Stopping…' : files.sharing ? 'Stop after this one' : 'Stop'}</Button>
      {:else}
        <Button variant={files.report ? 'ghost' : 'primary'} size="sm" onclick={() => void files.find()}>
          {#if files.report}<RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />{/if}{files.report ? 'Look again' : 'Look for copies'}
        </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if files.error}<InlineNotice variant="destructive" message={files.error} onDismiss={() => (files.error = null)} />{/if}

  {#if files.looking}
    <p class="text-meta tabular-nums text-muted-foreground" role="status">
      {#if files.progress}{files.progress.files.toLocaleString()} files looked at, <AnimatedValue value={formatBytes(files.progress.bytes)} /> compared{:else}Starting…{/if}
    </p>
  {:else if files.sharing}
    <p class="text-meta tabular-nums text-muted-foreground" role="status">{files.sharing.at} of {files.sharing.of}. Every file is compared once more before anything changes.</p>
  {/if}

  {#if files.summary}
    {@const summary = files.summary}
    <InlineNotice
      variant={stayed > 0 ? 'warning' : 'success'}
      title={summary.shared > 0 ? `${summary.shared} ${summary.shared === 1 ? 'file shares' : 'files share'} a copy now, ${summary.saved > 0 ? `which saves ${formatBytes(summary.saved)}` : 'but others still hold the space'}` : 'Nothing was changed'}
      message={summary.shared > 0 ? 'Every file is still where it was. Time Machine snapshots can hold the space a little longer.' : 'Every file is as it was.'}
      onDismiss={() => (files.summary = null)}
    />
    {#if stayed > 0}
      <ul class="rows border-y border-border" aria-label="Files that stayed as they were">
        {#each summary.kept as kept (`${kept.copy.folder}/${kept.copy.name}`)}
          <li class="row"><p class="min-w-0 flex-1 truncate" title={kept.copy.folder}>{kept.copy.name}<span class="block truncate text-meta text-muted-foreground">{keptReason(kept.reason)}</span></p></li>
        {/each}
        {#each summary.failed as reason, index (index)}<li class="row text-meta text-muted-foreground">{reason}</li>{/each}
      </ul>
    {/if}
  {/if}

  {#if groups.length > 0}
    <section class="space-y-3">
      <div class="flex items-center justify-between gap-3">
        <h2 class="text-meta text-muted-foreground">Identical files</h2>
        {#if groups.length > 1}<Button size="sm" disabled={files.busy} onclick={(event) => ask(event, groups)}>Store all once</Button>{/if}
      </div>
      <ul class="rows border-y border-border">
        {#each groups as group (group.id)}
          <li class="row min-h-[56px]">
            <Copy size={17} strokeWidth={1.5} class="shrink-0 text-muted-foreground" aria-hidden="true" />
            <div class="min-w-0 flex-1">
              <p class="truncate" title={group.copies[0].name}>{group.copies[0].name}</p>
              <p class="truncate text-meta text-muted-foreground" title={where(group)}>{copies(group)} · {where(group)}</p>
            </div>
            <span class="shrink-0 tabular-nums">{formatBytes(group.saves)}</span>
            <Button variant="secondary" size="sm" disabled={files.busy} aria-label={`Store ${group.copies[0].name} once`} onclick={(event) => ask(event, [group])}>Store once</Button>
          </li>
        {/each}
      </ul>
    </section>
  {:else if !files.report && !files.busy}
    <p class="max-w-prose text-meta text-pretty text-muted-foreground">neati looks in Downloads, Desktop, Documents, Movies and your project folders, at files of 1 MB and more. Copies that already share their space are left out.</p>
  {/if}
</div>

{#if files.asked}
  {@const asked = files.asked}
  <ConfirmDialog
    title={asked.length === 1 ? `Store ${asked[0].copies.length} copies once?` : `Store ${asked.length} files once each?`}
    detail="Every copy keeps its name, folder, dates and content. macOS stores the content once and separates a copy again when you change it. One that is open or changed stays as it is."
    items={asked.map((group) => ({ id: group.id, name: group.copies[0].name, detail: `${copies(group)} · ${where(group)}`, size: formatBytes(group.saves) }))}
    itemsLabel="Files to store once" confirmLabel="Store once"
    returnFocusTarget={() => asker} onCancel={() => files.dismiss()} onConfirm={() => void files.confirm()}
  />
{/if}
