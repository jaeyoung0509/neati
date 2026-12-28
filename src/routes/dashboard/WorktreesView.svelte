<script lang="ts">
  import { onMount } from 'svelte';
  import { RotateCw } from '@lucide/svelte';
  import type { WorktreeItem } from '../../lib/models/types';
  import { projectCleanupStore } from '../../lib/stores/projectCleanup.svelte';
  import { settingsPageStore } from '../../lib/stores/settingsPage.svelte';
  import { worktreeStore as defaultStore, type WorktreeStore } from '../../lib/stores/worktrees.svelte';
  import { taskFinishStore } from '../../lib/stores/taskFinish.svelte';
  import { finishSummary } from '../../lib/utils/agentAftermath';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { worktreeAgentLabel, worktreeStateDetail, worktreeStateLabel } from '../../lib/utils/worktrees';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Checkbox from '../../lib/components/Checkbox.svelte';
  import CrewHead from '../../lib/components/CrewHead.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import ElapsedTime from '../../lib/components/ElapsedTime.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import TaskFinishDialog from '../../lib/components/TaskFinishDialog.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import ProjectFolderOffer from '../../lib/components/projects/ProjectFolderOffer.svelte';
  import PruneScene from '../../lib/components/scenes/PruneScene.svelte';

  /**
   * Twig's page (#505, #579): checkouts whose work is committed. Removal goes
   * through Git and keeps branches; the backend re-checks every fact right
   * before it runs.
   */
  let { store = defaultStore, onNavigateTab }: {
    store?: WorktreeStore;
    onNavigateTab?: (tab: string) => void;
  } = $props();

  let idleDays = $derived(store.inventory?.idle_days ?? 14);
  let removing = $derived(store.phase === 'removing' && !store.isForgetting);
  let busy = $derived(store.phase === 'scanning' || store.phase === 'removing');
  let finished = $derived(store.finished.length);
  let kept = $derived(store.items.filter((item) => item.state !== 'finished' && item.state !== 'missing'));

  onMount(() => {
    // Asking Git is read-only; the page would be empty without it.
    if (!store.inventory && store.phase === 'idle' && projectCleanupStore.hasSavedFolders) void store.scan();
  });

  const agentName = (item: WorktreeItem) => worktreeAgentLabel(item.agent) ?? 'git';

  function openRule() {
    settingsPageStore.current = 'rules';
    onNavigateTab?.('settings');
  }
</script>

{#snippet scene()}<PruneScene agents={store.finished.map(agentName)} />{/snippet}

{#snippet facts(item: WorktreeItem)}
  <ToolLogo names={[agentName(item)]} size={20} />
  <span class="min-w-0 flex-1" title={item.path}>
    <span class="block truncate text-body">{item.name}</span>
    <span class="block truncate text-caption text-muted-foreground">
      {#if worktreeAgentLabel(item.agent)}{worktreeAgentLabel(item.agent)} · {/if}{item.branch ?? `detached at ${item.head}`}{#if item.last_activity} · {formatTimeAgo(item.last_activity)}{/if}
    </span>
  </span>
{/snippet}

{#snippet finishAction(item: WorktreeItem)}
  <span class="row-tools">
    <Button variant="ghost" size="sm" disabled={busy} onclick={() => { if (store.inventory) void taskFinishStore.open(store.inventory.scan_id, item); }} aria-label={`Finish ${item.name}`} title="Stop what it left running, keep its sessions and delete its folder">Finish…</Button>
  </span>
{/snippet}

<CrewHead crew={['twig']} working={store.phase === 'scanning'} scene={removing ? scene : undefined}>
  {#snippet title()}
    {#if removing}Clearing finished worktrees
    {:else if store.phase === 'scanning'}Checking your worktrees
    {:else if !store.inventory}{projectCleanupStore.hasSavedFolders ? 'Worktrees' : 'Where is your code?'}
    {:else if finished > 0}<AnimatedValue intro value={String(finished)} /> {finished === 1 ? 'worktree is' : 'worktrees are'} finished
    {:else}No finished worktrees{/if}
  {/snippet}
  {#snippet detail()}
    {#if busy && store.startedAt}<p role="status" aria-live="polite">{removing ? 'Git removes each checkout; branches and commits stay' : 'Asking Git about the repositories in your project folders'} · <ElapsedTime since={store.startedAt} /></p>
    {:else if !store.inventory && !projectCleanupStore.hasSavedFolders}<p>Add the folder that holds your projects. Agents leave a checkout behind for every task.</p>
    {:else if finished > 0}<p>Everything in them is saved to Git. Branches and commits stay.</p>
    {:else}<p>One is finished when its work is on a branch, nothing uses it, and nobody has touched it for {idleDays} days.</p>{/if}
  {/snippet}
  {#snippet actions()}
    {#if !store.inventory && !busy && !projectCleanupStore.hasSavedFolders}
      <ProjectFolderOffer onChoose={() => onNavigateTab?.('developer-artifacts')} />
    {/if}
  {/snippet}
  {#snippet tools()}
    <Button variant="ghost" size="sm" motion="paint" onclick={() => void store.scan()} disabled={busy}>
      <LoadingActionContent busy={store.phase === 'scanning'} busyLabel="Checking…">
        <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />{store.inventory ? 'Check again' : 'Check worktrees'}
      </LoadingActionContent>
    </Button>
  {/snippet}
</CrewHead>

<div class="space-y-6">
  {#if store.error}
    <InlineNotice variant="destructive" message={store.error} />
  {/if}

  {#if store.result && (store.result.removed.length > 0 || store.result.failed.length > 0)}
    <InlineNotice
      variant={store.result.failed.length > 0 ? 'warning' : 'success'}
      title={`Removed ${store.result.removed.length} ${store.result.removed.length === 1 ? 'worktree' : 'worktrees'} · ${formatBytes(store.result.reclaimed_bytes)}`}
      message={store.result.failed.length > 0
        ? store.result.failed.map((failure) => `${failure.name}: ${failure.message}`).join(' ')
        : 'Their branches and commits are still in the repository.'}
    />
  {/if}

  {#if taskFinishStore.outcome}
    {@const { name, result } = taskFinishStore.outcome}
    <InlineNotice
      variant={result.problem ? 'warning' : 'success'}
      title={result.problem ? `${name} is not finished yet` : `${name} is finished`}
      message={finishSummary(result)}
      onDismiss={() => (taskFinishStore.outcome = null)}
    />
  {/if}

  {#if store.forgotten !== null && store.forgotten > 0}
    <InlineNotice
      variant="success"
      title={`Git forgot ${store.forgotten} gone ${store.forgotten === 1 ? 'worktree' : 'worktrees'}`}
      message="Only Git's own records changed. Their branches are still there."
    />
  {/if}

  {#if store.inventory}
    {#if store.inventory.repositories === 0}
      <p class="text-body text-muted-foreground">No repository found in your project folders. Add the folder that holds your code in Projects.</p>
    {:else if store.items.length === 0}
      <p class="text-body text-muted-foreground">
        No extra worktrees in {store.inventory.repositories} {store.inventory.repositories === 1 ? 'repository' : 'repositories'}.
      </p>
    {/if}

    {#if finished > 0}
      <section aria-label="Finished worktrees">
        <ul class="rows rise border-t border-border">
          {#each store.finished as item (item.id)}
            <li class="row" data-worktree-state={item.state}>
              <Checkbox class="h-8 w-6 shrink-0" checked={store.selectedIds.includes(item.id)} disabled={busy} onchange={() => store.toggle(item.id)} ariaLabel={`Select worktree ${item.name}`} />
              {@render facts(item)}
              <span class="shrink-0 text-body tabular-nums">{#if !item.measurement_complete}<span class="text-caption text-muted-foreground">at least </span>{/if}{formatBytes(item.allocated_bytes)}</span>
              {@render finishAction(item)}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if kept.length > 0}
      <section aria-labelledby="worktrees-kept">
        <h2 id="worktrees-kept" class="border-b border-border pb-2 text-meta text-muted-foreground">Still growing</h2>
        <ul class="rows">
          {#each kept as item (item.id)}
            <li class="row" data-worktree-state={item.state}>
              {@render facts(item)}
              <span class="shrink-0 text-right text-meta text-muted-foreground">{worktreeStateLabel(item.state)}</span>
              <span class="sr-only">{worktreeStateDetail(item, idleDays)}</span>
              {@render finishAction(item)}
            </li>
          {/each}
        </ul>
        <details class="mt-2 text-meta text-muted-foreground">
          <summary class="w-fit cursor-pointer rounded-sm py-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Why these stay</summary>
          <dl class="mt-1 space-y-2">
            {#each kept as item (item.id)}<div><dt class="text-foreground">{item.name}</dt><dd>{worktreeStateDetail(item, idleDays)}</dd></div>{/each}
          </dl>
        </details>
      </section>
    {/if}

    {#if store.missing.length > 0}
      <div class="row border-t border-border">
        <p class="min-w-0 flex-1 text-body">
          {store.missing.length} {store.missing.length === 1 ? 'record points' : 'records point'} to a folder that is gone
          <span class="block text-caption text-muted-foreground">Git can forget them. Nothing on disk changes and branches stay.</span>
        </p>
        <Button variant="outline" size="sm" disabled={busy} onclick={() => void store.forgetMissing()}>Forget {store.missing.length} gone</Button>
      </div>
    {/if}

    {#if store.items.length > 0}
      <div class="row border-t border-border">
        <p class="min-w-0 flex-1 text-body">
          Clear them with Automatic Clean and the command line
          <span class="block text-caption text-muted-foreground">{store.inventory.rule_enabled ? 'The worktree rule is on' : 'The worktree rule is off'}</span>
        </p>
        <Button variant="ghost" size="sm" onclick={openRule}>Rules</Button>
      </div>
    {/if}

    {#if finished > 0 && !busy}
      <FloatBar label="Finished worktrees">
        <p class="min-w-0 flex-1 text-meta text-muted-foreground">
          <span class="text-body text-foreground">{#if store.selectedItems.length > 0}<AnimatedValue value={formatBytes(store.selectedBytes)} /> selected{:else}Nothing selected{/if}</span>
          <span class="block">Folders are deleted permanently</span>
        </p>
        <Button variant="primary" size="lg" disabled={store.selectedItems.length === 0 || store.phase === 'confirming'} onclick={() => void store.review()}>
          Remove {store.selectedItems.length || ''} {store.selectedItems.length === 1 ? 'worktree' : 'worktrees'}…
        </Button>
      </FloatBar>
    {/if}
  {/if}
</div>

{#if store.phase === 'confirming'}
  <Dialog onCancel={() => store.cancelReview()} size="md" tone="destructive" aria-labelledby="worktree-confirm-title">
    <div class="space-y-4 p-5">
      <h2 id="worktree-confirm-title" class="text-body font-medium">
        Remove {store.preview?.items.length ?? store.selectedItems.length} finished
        {(store.preview?.items.length ?? 0) === 1 ? 'worktree' : 'worktrees'}?
      </h2>
      <p class="text-meta text-muted-foreground">
        Git removes each checkout folder, including its ignored build output and dependencies. This is permanent.
        Branches and commits stay in the repository, so you can check a branch out again later. neati checks each one
        again right before removal and skips any that changed.
      </p>
      {#if store.preview}
        <ul class="max-h-48 space-y-1 overflow-auto text-meta">
          {#each store.preview.items as item (item.id)}
            <li class="flex justify-between gap-3">
              <span class="truncate">{item.name} <span class="text-muted-foreground">· {item.branch ?? `detached at ${item.head}`}</span></span>
              <span class="shrink-0 whitespace-nowrap tabular-nums">{formatBytes(item.allocated_bytes)}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => store.cancelReview()}>Cancel</Button>
        <Button variant="destructive" size="sm" onclick={() => void store.remove()}>Remove permanently · {formatBytes(store.preview?.total_bytes ?? 0)}</Button>
      </div>
    </div>
  </Dialog>
{/if}

<TaskFinishDialog onFinished={() => void store.scan()} />
