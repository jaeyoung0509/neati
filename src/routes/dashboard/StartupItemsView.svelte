<script lang="ts">
  import { onMount } from 'svelte';
  import type { StartupItem } from '../../lib/models/types';
  import Button from '../../lib/components/Button.svelte';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import Switch from '../../lib/components/Switch.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import { startupItemsStore as startup } from '../../lib/stores/startupItems.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { describeError } from '../../lib/utils/errors';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { isOn, startupFacts } from '../../lib/utils/startupItems';
  import { tauriOpenLoginItemsSettings } from '../../lib/utils/tauri';
  import { FolderOpen, RotateCw } from '@lucide/svelte';

  /** What starts by itself on this Mac, with a switch where one is possible (#611). */
  let { onNavigateTab }: { onNavigateTab?: (tab: string) => void } = $props();

  let items = $derived(startup.inventory?.items ?? []);
  let leftovers = $derived(items.filter((item) => item.control === 'remove'));
  let own = $derived(items.filter((item) => item.control === 'switch' || item.control === 'neati_settings'));
  let elsewhere = $derived(items.filter((item) => item.control === 'system_settings' || item.control === 'none'));
  let on = $derived(items.filter((item) => item.program !== 'missing' && isOn(item)).length);
  let title = $derived(
    awaitingFirstAnswer(startup.phase) || !startup.inventory ? 'What starts by itself'
      : !startup.inventory.state_known ? `${items.length} things can start by themselves`
      : on === 0 ? 'Nothing starts by itself'
      : `${on} ${on === 1 ? 'thing starts' : 'things start'} by ${on === 1 ? 'itself' : 'themselves'}`,
  );

  onMount(() => { void startup.load(); });

  let asker: HTMLElement | null = null;
  function askToRemove(item: StartupItem, button: HTMLElement) {
    asker = button;
    startup.askToRemove(item);
  }

  async function openSystemSettings() {
    try {
      await tauriOpenLoginItemsSettings();
    } catch (error) {
      startup.error = describeError(error, 'System Settings could not be opened.');
    }
  }
</script>

{#snippet facts(item: StartupItem)}
  <ToolLogo names={[item.app_name, item.maker, item.name]} size={26} />
  <div class="min-w-0 flex-1">
    <p class="truncate">{item.name}</p>
    <p class="truncate text-meta text-muted-foreground" title={item.program_path ?? item.label}>{startupFacts(item, items)}</p>
  </div>
  <span class="row-tools">
    <Button variant="ghost" size="icon" aria-label={`${platformContextStore.revealLabel}: ${item.label}`} title={platformContextStore.revealLabel} onclick={() => void startup.reveal(item)}>
      <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
    </Button>
  </span>
{/snippet}

<div class="space-y-6">
  <PageHeader {title} subtitle="Turning one off deletes nothing, and you can turn it back on." working={startup.reading || startup.changing !== null}>
    {#snippet actions()}
      <Button variant="ghost" size="sm" disabled={startup.reading || startup.changing !== null} onclick={() => void startup.load()}>
        <LoadingActionContent busy={startup.reading} busyLabel="Reading…">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if startup.error}<InlineNotice variant="destructive" message={startup.error} onDismiss={() => (startup.error = null)} />{/if}
  {#if startup.note}
    <InlineNotice
      message={startup.note.message} onDismiss={() => (startup.note = null)}
      actionLabel={startup.note.inSystemSettings ? 'Open System Settings' : undefined} onAction={() => void openSystemSettings()}
    />
  {/if}
  {#if startup.inventory && startup.inventory.unread > 0}
    <InlineNotice variant="warning" message={`${startup.inventory.unread} ${startup.inventory.unread === 1 ? 'entry' : 'entries'} could not be read, so there may be more.`} />
  {/if}

  {#if awaitingFirstAnswer(startup.phase)}
    <LoadingState message="Reading what starts by itself…" />
  {:else if startup.phase === 'error'}
    <EmptyState title="Couldn’t read what starts by itself" />
  {:else}
    {#if leftovers.length > 0}
      <section aria-labelledby="startup-leftovers">
        <h2 id="startup-leftovers" class="text-title">Left behind</h2>
        <p class="mt-0.5 mb-3 text-meta text-muted-foreground">macOS still tries to start these, but their programs are gone.</p>
        <ul class="rows border-y border-border">
          {#each leftovers as item (item.id)}
            <li class="row min-h-[56px]">
              {@render facts(item)}
              <Button variant="secondary" size="sm" class="danger" aria-label={`Remove what ${item.name} left behind`} onclick={(event) => askToRemove(item, event.currentTarget as HTMLElement)}>Remove</Button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if own.length > 0}
      <section aria-labelledby="startup-own">
        <h2 id="startup-own" class="mb-3 text-title">You can turn these off</h2>
        <ul class="rows border-y border-border">
          {#each own as item (item.id)}
            <li class="row min-h-[56px]">
              {@render facts(item)}
              {#if item.control === 'neati_settings'}
                <Button variant="secondary" size="sm" onclick={() => onNavigateTab?.('settings')}>In Settings</Button>
              {:else}
                <Switch
                  checked={startup.shownOn(item)} disabled={startup.changing !== null || item.state === 'unknown'}
                  ariaLabel={`${item.name} starts by itself (${item.label})`} onchange={(checked) => void startup.setEnabled(item, checked)}
                />
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section aria-labelledby="startup-elsewhere">
      <div class="mb-3 flex items-start gap-4">
        <div class="min-w-0 flex-1">
          <h2 id="startup-elsewhere" class="text-title">Changed in System Settings</h2>
          <p class="mt-0.5 text-meta text-muted-foreground">These need an administrator. Apps you added to “Open at Login” yourself are listed only there.</p>
        </div>
        <Button variant="secondary" size="sm" onclick={() => void openSystemSettings()}>Open System Settings</Button>
      </div>
      {#if elsewhere.length > 0}
        <ul class="rows border-y border-border">
          {#each elsewhere as item (item.id)}<li class="row min-h-[56px]">{@render facts(item)}</li>{/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

{#if startup.asked}
  {@const item = startup.asked}
  <ConfirmDialog
    title={`Remove what ${item.name} left behind?`}
    detail="This permanently deletes the small file that tells macOS to start it. Nothing else is touched."
    items={[{ id: item.id, name: item.label, detail: item.program_path ?? undefined }]}
    confirmLabel="Remove" tone="destructive" busy={startup.removing} busyLabel="Removing…" error={startup.removeError}
    returnFocusTarget={() => asker} onCancel={() => startup.dismiss()} onConfirm={() => void startup.remove()}
  />
{/if}
