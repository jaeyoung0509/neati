<script lang="ts">
  import type { AgentQuickSummary } from '../../lib/models/types';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import {
    formatQuickProviderUsage,
    projectAiProviders,
    projectQuickAiRows,
    quickProviderUsageWindow,
    resetCreditSummary,
  } from '../../lib/utils/quickPanel';
  import LoadingIndicator from '../../lib/components/LoadingIndicator.svelte';
  import ProgressBar from '../../lib/components/ProgressBar.svelte';
  import { ArrowRight, RefreshCw } from '@lucide/svelte';

  /** Connected AI accounts and the sessions observed for them. */
  interface Props {
    /** The panel is on screen; indicators rest otherwise. */
    active: boolean;
    /** The panel's clock, in milliseconds. */
    now: number;
    summary: AgentQuickSummary | null;
    onOpen: () => void;
  }

  let { active, now, summary, onOpen }: Props = $props();

  /** Keep the panel useful without turning it into an agent inventory. */
  const AI_ROW_LIMIT = 5;

  let settings = $derived(settingsStore.settings);
  let aiCapability = $derived(platformCapabilitiesStore.feature('ai_integrations'));
  let aiAvailable = $derived(aiCapability?.status === 'available');
  let selectedProviders = $derived(
    projectAiProviders(
      settingsStore.hasLoaded ? settings.quick_panel_ai_providers : [],
      usageStore.snapshot?.providers,
      usageStore.isLoading,
      settings.ai_accounts_quota_providers
    )
  );
  let aiRows = $derived(projectQuickAiRows(selectedProviders, summary?.sessions ?? []));
  let visibleAiRows = $derived(aiRows.slice(0, AI_ROW_LIMIT));
  let hiddenAiCount = $derived(Math.max(0, aiRows.length - AI_ROW_LIMIT));
  let activeCount = $derived(summary?.active_count ?? 0);
</script>

<section class="quick-list-section" aria-label="Active AI and services">
  <div class="flex items-center justify-between gap-2 px-1 pb-1">
    <span class="inline-flex items-center gap-1.5 text-meta font-semibold text-foreground">
      <span class="accent-marker h-3.5 w-0.5 rounded-full" aria-hidden="true"></span>
      AI Activity{activeCount > 0 ? ` · ${activeCount} active` : ''}
    </span>
    <button
      type="button"
      class="inline-flex min-h-7 shrink-0 items-center gap-1 rounded px-1 text-caption text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      onclick={onOpen}
      aria-label="Open AI Activity in the main window"
    >
      Open <ArrowRight size={11} aria-hidden="true" />
    </button>
  </div>

  {#if !aiAvailable}
    <p class="px-1 text-caption text-muted-foreground">{aiCapability?.reason ?? 'AI integrations are unavailable on this platform.'}</p>
  {:else if settingsStore.isLoading && !settingsStore.hasLoaded}
    <p class="px-1 text-caption text-muted-foreground" role="status">Loading your provider preferences…</p>
  {:else if !settingsStore.hasLoaded}
    <p class="px-1 text-caption text-muted-foreground" role="status">Provider preferences could not be loaded. Reopen the panel to retry.</p>
  {:else if aiRows.length === 0}
    <p class="px-1 text-caption text-muted-foreground">No connected providers or observed sessions.</p>
  {:else}
    <ul class="quick-ai-list">
      {#each visibleAiRows as row (row.id)}
        {@const loading = row.provider ? usageStore.isProviderLoading(row.provider.id) : false}
        {@const stale = row.provider ? usageStore.isProviderUsageStale(row.provider.id, now) : false}
        {@const usageWindow = row.provider ? quickProviderUsageWindow(row.provider, loading, stale) : null}
        <li class="min-w-0 px-1 py-1">
          <div class="min-w-0">
            <div class="flex min-w-0 items-baseline justify-between gap-2">
              <span class="min-w-0 break-words text-meta font-medium text-foreground">{row.name}</span>
              <span class="flex shrink-0 items-baseline gap-2">
                {#if row.provider && !loading && !stale}
                  {@const resets = resetCreditSummary(row.provider, Math.floor(now / 1000))}
                  {#if resets}
                    <span class="rounded-full border border-border px-1.5 text-caption tabular-nums text-muted-foreground" title={resets.description} aria-label={resets.description}>{resets.label}</span>
                  {/if}
                {/if}
                {#if row.sessions.length > 0}
                  <span class="text-caption font-medium text-primary">{row.sessions.length} active</span>
                {/if}
              </span>
            </div>
            <p class="flex min-h-5 items-center text-caption leading-snug text-muted-foreground">
              {#if row.provider}
                <span class="inline-flex items-center gap-1.5">
                  {#if loading}<LoadingIndicator active={active} size="xs" class="text-primary" />{/if}
                  <span>{formatQuickProviderUsage(row.provider, loading, stale)}</span>
                  {#if (stale || (row.provider.collection_status && row.provider.collection_status !== 'fresh')) && !loading}
                    <button
                      type="button"
                      disabled={usageStore.isLoading}
                      onclick={() => void usageStore.refresh(true)}
                      class="-my-1 flex h-7 w-7 items-center justify-center rounded text-primary hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
                      aria-label="Refresh AI usage"
                      title="Refresh AI usage"
                    ><RefreshCw size={12} aria-hidden="true" /></button>
                  {/if}
                </span>
              {:else}
                {row.sessions.length} observed session{row.sessions.length === 1 ? '' : 's'}
              {/if}
            </p>
            <div class="quick-ai-gauge-slot mt-1.5 mb-1 min-h-1">
              {#if usageWindow}
                <div
                  role="meter"
                  aria-label={`${row.name} ${usageWindow.label} usage`}
                  aria-valuemin="0"
                  aria-valuemax="100"
                  aria-valuenow={usageWindow.used_percent}
                  aria-valuetext={`${usageWindow.used_percent}% used`}
                  title={`${usageWindow.label} · ${usageWindow.used_percent}% used`}
                >
                  <ProgressBar value={usageWindow.used_percent} height="h-1" color={usageWindow.used_percent >= 100 ? 'bg-warning' : 'bg-primary'} />
                </div>
              {/if}
            </div>
          </div>
        </li>
      {/each}
      {#if hiddenAiCount > 0}
        <li class="px-1 pt-1.5 text-caption text-muted-foreground">+{hiddenAiCount} more in AI Activity</li>
      {/if}
    </ul>
  {/if}
</section>
