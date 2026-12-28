<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import type { CategoryResult, DashboardTab } from '../../lib/models/types';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { settingsPage, settingsPageStore, type SettingsPage } from '../../lib/stores/settingsPage.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import { APP_VERSION, formatVersion } from '../../lib/utils/version';
  import AiToolProfiles from '../../lib/components/AiToolProfiles.svelte';
  import Badge from '../../lib/components/Badge.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Card from '../../lib/components/Card.svelte';
  import CleanupGuidanceList from '../../lib/components/CleanupGuidanceList.svelte';
  import CleanupHistory from '../../lib/components/CleanupHistory.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LaunchAtLoginSetting from '../../lib/components/LaunchAtLoginSetting.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import SegmentedTabs from '../../lib/components/SegmentedTabs.svelte';
  import StorageAccessSetup from '../../lib/components/StorageAccessSetup.svelte';
  import Switch from '../../lib/components/Switch.svelte';
  import UpdateSettings from '../../lib/components/UpdateSettings.svelte';
  import SettingsAgentNotifications from '../../lib/components/settings/SettingsAgentNotifications.svelte';
  import SettingsAiAccounts from '../../lib/components/settings/SettingsAiAccounts.svelte';
  import SettingsAutomaticClean from '../../lib/components/settings/SettingsAutomaticClean.svelte';
  import SettingsCleanupRules from '../../lib/components/settings/SettingsCleanupRules.svelte';
  import SettingsCommandLine from '../../lib/components/settings/SettingsCommandLine.svelte';
  import SettingsDiagnostics from '../../lib/components/settings/SettingsDiagnostics.svelte';
  import SettingsQuickPanel from '../../lib/components/settings/SettingsQuickPanel.svelte';
  import SettingsUsageAlerts from '../../lib/components/settings/SettingsUsageAlerts.svelte';

  /** One Settings page; the sidebar lists and searches them (#579). */
  interface Props {
    onCategory?: (category: CategoryResult) => void;
    onNavigate?: (tab: DashboardTab) => void;
    /** Opens a fixed page instead of the remembered one. */
    page?: SettingsPage;
  }

  let { onCategory, onNavigate, page }: Props = $props();

  let settings = $derived(settingsStore.settings);
  let current = $derived(settingsPage(page ?? settingsPageStore.current));

  let releasesUrl = $derived.by(() => {
    const url = platformContextStore.context?.releases_url;
    return typeof url === 'string' && url.length > 0 ? url : null;
  });
  // Derived from the one release URL the backend states. No query string: the
  // person pastes the report themselves, so nothing personal rides in a URL.
  let issueUrl = $derived(releasesUrl ? releasesUrl.replace(/\/releases\/?$/, '/issues/new') : null);

  let extendedAvailable = $derived(platformCapabilitiesStore.isAvailable('intensive_cleanup'));
  let extendedReason = $derived(platformCapabilitiesStore.feature('intensive_cleanup')?.reason);

  const CATEGORIES = [
    { key: 'clean_ai_tools', name: 'AI tool caches and logs', detail: 'Claude Code, Cursor, Gemini CLI, Codex, Aider.' },
    { key: 'clean_developer_tools', name: 'Compilers and package managers', detail: 'Go, Cargo, npm, pnpm, uv, Xcode DerivedData.' },
    { key: 'clean_docker', name: 'Docker build cache and dangling images', detail: 'Removed through the Docker command line.' },
  ] as const;

  const THEMES = [
    { id: 'system', label: 'System' },
    { id: 'light', label: 'Light' },
    { id: 'dark', label: 'Dark' },
  ];

  onMount(() => {
    void platformContextStore.load();
    void usageStore.loadDescriptors();
  });
</script>

{#snippet section(title: string, body: Snippet)}
  <section class="space-y-2.5">
    <h2 class="text-meta text-muted-foreground">{title}</h2>
    {@render body()}
  </section>
{/snippet}

{#snippet categories()}
  <Card class="rows py-0">
    {#each CATEGORIES as category (category.key)}
      <div class="flex items-center justify-between gap-5 py-3.5">
        <div class="min-w-0 text-body">
          {category.name}
          <p class="text-meta text-muted-foreground">{category.detail}</p>
        </div>
        <Switch
          checked={settings[category.key]}
          onchange={(checked) => void settingsStore.save({ [category.key]: checked })}
          ariaLabel={category.name}
        />
      </div>
    {/each}
  </Card>
{/snippet}

{#snippet coverage()}
  <Card>
    {#if platformCapabilitiesStore.error && !platformCapabilitiesStore.capabilities}
      <InlineNotice
        variant="destructive"
        title="Couldn’t check what this Mac supports"
        message={platformCapabilitiesStore.error}
        actionLabel="Retry"
        onAction={() => void platformCapabilitiesStore.load(true)}
      />
    {:else}
      <p class="flex items-center gap-2 text-body">
        Extended cache scanning
        <Badge variant="outline">{extendedAvailable ? 'Always included' : 'Unavailable'}</Badge>
      </p>
      <p class="mt-1 text-meta text-muted-foreground">
        {#if !extendedAvailable && extendedReason}
          {extendedReason}
        {:else}
          Scans include regenerable Apple and third-party cache payloads without an age delay, plus stale logs.
          DotSlash artifacts unchanged for 30 days can be reviewed one by one; that date does not say when they were
          last used, and DotSlash may download them again. Personal files, settings, credentials, databases and
          compiled model stores stay protected. Scanning never deletes anything.
        {/if}
      </p>
    {/if}
  </Card>
{/snippet}

{#snippet profiles()}<Card><AiToolProfiles /></Card>{/snippet}
{#snippet historyList()}<Card><CleanupHistory /></Card>{/snippet}

<PageHeader title={current.label} subtitle={current.about} />

{#if settingsStore.error}
  <InlineNotice class="mb-6" variant="destructive" message={settingsStore.error} />
{/if}

{#key current.id}
  <div class="rise space-y-7" data-settings-page={current.id}>
    {#if current.id === 'rules'}
      <SettingsCleanupRules />
      {@render section('Caches selected by default', categories)}
    {:else if current.id === 'schedule'}
      <SettingsAutomaticClean />
    {:else if current.id === 'access'}
      {#if platformContextStore.context?.platform === 'macos'}
        <Card><StorageAccessSetup /></Card>
      {/if}
      {@render section('Coverage', coverage)}
      {#if scanStore.lastScan}
        <CleanupGuidanceList scan={scanStore.lastScan} {onCategory} {onNavigate} current={scanStore.canClean} />
      {/if}
    {:else if current.id === 'history'}
      {@render historyList()}
    {:else if current.id === 'accounts'}
      {@render section('Extra accounts', profiles)}
      <SettingsAiAccounts />
    {:else if current.id === 'alerts'}
      <SettingsUsageAlerts />
      <SettingsAgentNotifications />
    {:else if current.id === 'command-line'}
      <SettingsCommandLine />
    {:else if current.id === 'appearance'}
      <Card class="rows py-0">
        <div class="flex items-center justify-between gap-5 py-3.5 text-body">
          Theme
          <SegmentedTabs
            tabs={THEMES}
            activeTab={settings.theme}
            onSelect={(theme) => void settingsStore.save({ theme })}
            ariaLabel="Theme"
          />
        </div>
        <div class="py-3.5"><LaunchAtLoginSetting /></div>
        <div class="flex items-center justify-between gap-5 py-3.5">
          <div class="text-body">
            Welcome guide
            <p class="text-meta text-muted-foreground">What neati cleans, what permanent removal means, and optional setup.</p>
          </div>
          <Button size="sm" variant="outline" onclick={() => void settingsStore.save({ onboarding_completed: false })}>Show guide</Button>
        </div>
      </Card>
    {:else if current.id === 'quick-panel'}
      <SettingsQuickPanel />
    {:else if current.id === 'updates'}
      <Card><UpdateSettings {releasesUrl} /></Card>
      <Card class="text-meta">
        <p class="flex items-center justify-between gap-3 text-body">
          neati <Badge variant="outline" class="tabular-nums">{formatVersion(APP_VERSION)}</Badge>
        </p>
        <p class="mt-1 text-muted-foreground">
          Handles what AI-assisted development leaves behind: caches, build output, containers, models, worktrees and
          sessions. Open source, no analytics, no cloud.
        </p>
        {#if releasesUrl}
          <a
            class="link mt-2 inline-block"
            href={releasesUrl}
            target="_blank"
            rel="noreferrer noopener"
            title="Opens the release page in your browser">All releases</a>
        {/if}
      </Card>
    {:else}
      <SettingsDiagnostics {issueUrl} />
    {/if}
  </div>
{/key}
