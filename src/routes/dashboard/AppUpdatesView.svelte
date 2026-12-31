<script lang="ts">
  import type { AppUpdate } from '../../lib/models/types';
  import Button from '../../lib/components/Button.svelte';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import AppIcon from '../../lib/components/apps/AppIcon.svelte';
  import { appUpdateIcon } from '../../lib/stores/appIcons.svelte';
  import { appUpdatesStore as updates } from '../../lib/stores/appUpdates.svelte';
  import { groupAppUpdates, unclearReason } from '../../lib/utils/appUpdates';
  import { countLabel, formatTimeAgo } from '../../lib/utils/format';
  import { RotateCw } from '@lucide/svelte';

  /** Which apps have a newer version, and the one step that updates each (#610). */
  let groups = $derived(groupAppUpdates(updates.report?.apps ?? []));
  let count = $derived(groups.available.length);
  let title = $derived(
    updates.checking ? 'Looking for updates'
      : !updates.report ? 'Are your apps up to date?'
      : count > 0 ? `${countLabel(count, 'app has', 'apps have')} an update`
      : 'No updates found',
  );

  let asker: HTMLElement | null = null;
  function ask(app: AppUpdate, button: HTMLElement) {
    asker = button;
    updates.ask(app);
  }

  let copied = $state<string | null>(null);
  let copyError = $state<string | null>(null);
  async function copy(app: AppUpdate, command: string) {
    copyError = null;
    try {
      await navigator.clipboard.writeText(command);
      copied = app.id;
    } catch {
      copyError = `The command could not be copied. In Terminal, run: ${command}`;
    }
  }
</script>

{#snippet row(app: AppUpdate, detail: string)}
  <AppIcon source={appUpdateIcon(app)} size={30} />
  <div class="min-w-0 flex-1">
    <p class="truncate">{app.name}</p>
    <p class="truncate text-meta tabular-nums text-muted-foreground" title={detail}>{detail}</p>
  </div>
{/snippet}

{#snippet folded(label: string, apps: AppUpdate[], detail: (app: AppUpdate) => string)}
  {#if apps.length > 0}
    <details>
      <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
        {label} <span class="ml-1 text-meta tabular-nums text-muted-foreground">{apps.length}</span>
      </summary>
      <ul class="rows mt-2 border-y border-border">
        {#each apps as app (app.id)}<li class="row">{@render row(app, detail(app))}</li>{/each}
      </ul>
    </details>
  {/if}
{/snippet}

<div class="space-y-6">
  <PageHeader
    {title}
    subtitle={updates.report ? 'The list of your apps stays on this Mac.' : 'neati asks each app’s developer and Homebrew’s public list. The list of your apps stays on this Mac.'}
    working={updates.checking || updates.upgrading !== null}
  >
    {#snippet actions()}
      {#if updates.checkedAt && !updates.checking}<span class="text-meta text-muted-foreground">Checked {formatTimeAgo(updates.checkedAt).toLowerCase()}</span>{/if}
      <Button variant={updates.report ? 'ghost' : 'primary'} size="sm" disabled={updates.checking || updates.upgrading !== null} onclick={() => void updates.check()}>
        <LoadingActionContent busy={updates.checking} busyLabel="Checking…">
          {#if updates.report}<RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />{/if}<span>{updates.report ? 'Check again' : 'Check for updates'}</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if updates.error}<InlineNotice variant="destructive" message={updates.error} onDismiss={() => (updates.error = null)} />{/if}
  {#if copyError}<InlineNotice variant="destructive" message={copyError} onDismiss={() => (copyError = null)} />{/if}
  {#if updates.updated}
    <InlineNotice variant="success" message={`${updates.updated.name} is now ${updates.updated.installed_version ?? 'updated'}.`} onDismiss={() => (updates.updated = null)} />
  {/if}
  {#if updates.report && !updates.report.catalogue_read}
    <InlineNotice variant="warning" title="Homebrew’s list did not answer" message="Only apps that publish their own updates were checked. Check again when you are online." />
  {/if}

  {#if count > 0}
    <ul class="rows border-y border-border" aria-label="Apps with an update">
      {#each groups.available as app (app.id)}
        {@const next = app.status.kind === 'available' ? app.status.version : ''}
        <li class="row min-h-[60px]">
          {@render row(app, `${app.installed_version ?? '?'} → ${next}`)}
          {#if app.step.kind === 'homebrew'}
            <Button size="sm" disabled={updates.checking || updates.upgrading !== null} aria-label={`Update ${app.name}`} onclick={(event) => ask(app, event.currentTarget as HTMLElement)}>Update</Button>
          {:else if app.step.kind === 'open_app'}
            <Button variant="secondary" size="sm" aria-label={`Open ${app.name} to update it`} title="It updates itself once it is open" onclick={() => void updates.open(app)}>Open to update</Button>
          {:else if app.step.kind === 'website'}
            <Button variant="secondary" size="sm" aria-label={`Open the website of ${app.name}`} onclick={() => void updates.open(app)}>Website</Button>
          {:else if app.step.kind === 'command'}
            {@const command = app.step.command}
            <Button variant="secondary" size="sm" aria-label={`Copy the update command for ${app.name}`} title={command} onclick={() => void copy(app, command)}>{copied === app.id ? 'Copied' : 'Copy command'}</Button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if updates.report}
    <div class="space-y-3">
      {#if groups.appStore.length > 0}
        <div class="row">
          <div class="min-w-0 flex-1">
            <p>{groups.appStore.length} from the App Store</p>
            <p class="text-meta text-muted-foreground">Their updates are in the App Store.</p>
          </div>
          <Button variant="secondary" size="sm" onclick={() => void updates.open(groups.appStore[0])}>Open App Store</Button>
        </div>
      {/if}
      {@render folded('Up to date', groups.current, (app) => app.installed_version ?? '')}
      {@render folded('No answer', groups.unclear, unclearReason)}
    </div>
  {/if}
</div>

{#if updates.asked}
  {@const app = updates.asked}
  {#snippet picture()}<AppIcon source={appUpdateIcon(app)} size={52} />{/snippet}
  <ConfirmDialog
    title={`Update ${app.name}?`} {picture}
    detail={`Homebrew replaces version ${app.installed_version ?? '?'} with ${app.status.kind === 'available' ? app.status.version : ''}. Your settings and files stay.`}
    confirmLabel="Update" busy={updates.upgrading !== null} busyLabel="Homebrew is downloading and replacing it…" error={updates.upgradeError}
    returnFocusTarget={() => asker}
    onCancel={() => updates.dismiss()} onConfirm={() => void updates.upgrade()}
  />
{/if}
