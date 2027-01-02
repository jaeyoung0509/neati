<script lang="ts">
  import type { AgentQuickSummary } from '../../lib/models/types';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import {
    formatQuickProviderUsage,
    projectAiProviders,
    projectQuickAiRows,
    quickAccountLines,
    quickProviderUsageWindow,
    quickUsageReading,
    resetCreditSummary,
  } from '../../lib/utils/quickPanel';
  import AccountLimits from '../../lib/components/AccountLimits.svelte';
  import LoadingIndicator from '../../lib/components/LoadingIndicator.svelte';
  import TickGauge from '../../lib/components/TickGauge.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import { RefreshCw, Ticket } from '@lucide/svelte';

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
  <div class="flex items-center justify-between gap-2 px-1">
    <span class="text-caption text-muted-foreground">AI limits used</span>
    <button
      type="button"
      class="inline-flex min-h-7 shrink-0 items-center gap-1 rounded px-1 text-caption text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      onclick={onOpen}
      aria-label="Open AI Activity in the main window"
    >
      {activeCount > 0 ? `${activeCount} running` : 'Open'}
    </button>
  </div>

  {#if !aiAvailable}
    <p class="px-1 text-caption text-muted-foreground">{aiCapability?.reason ?? 'AI integrations are unavailable on this platform.'}</p>
  {:else if settingsStore.isLoading && !settingsStore.hasLoaded}
    <p class="px-1 text-caption text-muted-foreground" role="status">Loading your provider preferences…</p>
  {:else if !settingsStore.hasLoaded}
    <p class="px-1 text-caption text-muted-foreground" role="status">Provider preferences could not be loaded. Reopen the panel to retry.</p>
  {:else if aiRows.length === 0}
    <p class="px-1 text-caption text-muted-foreground">No accounts connected and no sessions running.</p>
  {:else}
    <ul class="quick-ai-list">
      {#each visibleAiRows as row (row.id)}
        {@const loading = row.provider ? usageStore.isProviderLoading(row.provider.id) : false}
        {@const stale = row.provider ? usageStore.isProviderUsageStale(row.provider.id, now) : false}
        {@const lines = row.provider ? quickAccountLines(row.provider) : []}
        <li class="flex min-w-0 gap-2.5 px-1 py-1.5">
          <ToolLogo names={[row.provider?.id ?? row.name, row.name]} size={20} class="mt-1" />
          <div class="min-w-0 flex-1">
            {#if lines.length !== 1}
              <p class="flex min-h-7 items-center justify-between gap-2 text-meta">
                <span class="min-w-0 truncate">{row.name}</span>
                {#if lines.length === 0}<span class="shrink-0 text-caption text-muted-foreground">{row.sessions.length} running</span>{/if}
              </p>
            {/if}
            {#each lines as line (line.key)}
              {@const usageWindow = quickProviderUsageWindow(line.usage, loading, stale, now)}
              {@const reading = usageWindow ? quickUsageReading(line.usage, usageWindow, now) : null}
              {@const resets = !loading && !stale ? resetCreditSummary(line.usage, Math.floor(now / 1000)) : null}
              {@const text = formatQuickProviderUsage(line.usage, loading, stale, now)}
              <div class="quick-ai-gauge-slot flex min-h-7 items-center gap-1">
                <!-- One line: whose limit, how full, how much. The card has the rest. -->
                <AccountLimits account={line.account} provider={row.provider!} {now} {loading} disabled={!usageWindow} cardClass="bg-[hsl(var(--glass-surface))]!" class="flex min-h-7 min-w-0 flex-1 items-center gap-3">
                  <span class="flex items-center gap-1.5 text-meta {line.label ? 'w-[94px] shrink-0 text-muted-foreground' : usageWindow ? 'w-[94px] shrink-0' : 'shrink-0'}">
                    <span class="truncate">{line.label ?? row.name}</span>
                    {#if resets}<span class="inline-flex shrink-0 items-center gap-0.5 text-caption text-muted-foreground" title={resets.description}><Ticket size={12} strokeWidth={1.6} aria-hidden="true" />{resets.count}</span>{/if}
                  </span>
                  {#if usageWindow && reading}
                    <span
                      class="min-w-0 flex-1"
                      role="meter"
                      aria-label={`${row.name}${line.label ? ` ${line.label}` : ''} ${usageWindow.label} usage`}
                      aria-valuemin="0"
                      aria-valuemax="100"
                      aria-valuenow={usageWindow.used_percent}
                      aria-valuetext={text}
                    >
                      <TickGauge value={usageWindow.used_percent} height={10} tone={reading.spent ? 'warning' : 'default'} />
                    </span>
                    <span class="flex w-[106px] shrink-0 items-baseline justify-end gap-1 text-meta tabular-nums {reading.spent ? 'text-warning' : ''}">
                      {#if reading.scope}<span class="min-w-0 truncate text-caption text-muted-foreground">{reading.scope}</span>{/if}<span class="shrink-0">{reading.value}</span>
                    </span>
                  {:else}
                    <span class="ml-auto inline-flex min-w-0 items-center gap-1.5 text-caption text-muted-foreground" title={text}>
                      {#if loading}<LoadingIndicator {active} size="xs" />{/if}<span class="truncate">{text}</span>
                    </span>
                  {/if}
                </AccountLimits>
                {#if (stale || (line.usage.collection_status && line.usage.collection_status !== 'fresh')) && !loading}
                  <button
                    type="button"
                    disabled={usageStore.isLoading}
                    onclick={() => void usageStore.refresh(true)}
                    class="flex h-7 w-7 shrink-0 items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
                    aria-label="Refresh AI usage"
                    title="Refresh AI usage"
                  ><RefreshCw size={12} aria-hidden="true" /></button>
                {/if}
              </div>
            {/each}
          </div>
        </li>
      {/each}
      {#if hiddenAiCount > 0}
        <li class="px-1 pt-1.5 text-caption text-muted-foreground">{hiddenAiCount} more in neati</li>
      {/if}
    </ul>
  {/if}
</section>
