<script lang="ts">
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import Select from '../../lib/components/Select.svelte';
  import { onMount } from 'svelte';
  import type { AiControlPreferences, BudgetPeriod, DashboardRoute, ProviderObservation } from '../../lib/models/types';
  import { aiControlStore } from '../../lib/stores/aiControl.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import Badge from '../../lib/components/Badge.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import TickGauge from '../../lib/components/TickGauge.svelte';
  import SegmentedTabs from '../../lib/components/SegmentedTabs.svelte';
  import Switch from '../../lib/components/Switch.svelte';
  import { RotateCw } from '@lucide/svelte';

  interface Props { onNavigateTab?: (tab: DashboardRoute) => void }
  let { onNavigateTab }: Props = $props();
  let preferences = $derived(settingsStore.settings.ai_control);
  let manualProvider = $state('openai-api');
  let manualSpent = $state('');
  let manualLimit = $state('');
  let budgetProvider = $state('openai-api');
  let budgetPeriod = $state<BudgetPeriod>('monthly');
  let budgetLimit = $state('20');
  let selectedSection = $state<'overview' | 'usage' | 'autopilot' | 'safety'>('overview');
  const controlPanelId = $props.id();
  const controlSections = [
    { id: 'overview', label: 'Overview' },
    { id: 'usage', label: 'Budgets' },
    { id: 'autopilot', label: 'Automation' },
    { id: 'safety', label: 'Safety' },
  ] as const;

  onMount(() => {
    void aiControlStore.refresh();
    return aiControlStore.observeRuntimeHealth();
  });

  const dollars = (micros?: number | null) => micros == null ? '—' : `$${(micros / 1_000_000).toFixed(2)}`;
  const compact = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 });
  const titleCase = (value: string) => value.replaceAll('_', ' ').replace(/\b\w/g, (letter) => letter.toUpperCase());

  function metricValue(provider: ProviderObservation) {
    if (provider.metrics.length === 0) return 'No value';
    return provider.metrics.map((metric) => {
      if (metric.used_basis_points != null) return `${metric.label}: ${Math.round(metric.used_basis_points / 100)}% used`;
      if (metric.cost) return `${metric.label}: ${dollars(metric.cost.micros)}`;
      if (metric.tokens != null) return `${metric.label}: ${compact.format(metric.tokens)} tokens`;
      return `${metric.label}: No value`;
    }).join(' · ');
  }

  // One preference save at a time: each rebuilds the snapshot and reloads
  // settings, so a second click would race the first (#491).
  let savingPreference = $state<'autopilot' | 'budget' | 'manual' | null>(null);

  async function guardedSave(kind: 'autopilot' | 'budget' | 'manual', save: () => Promise<void>) {
    if (savingPreference) return;
    savingPreference = kind;
    try {
      await save();
    } finally {
      savingPreference = null;
    }
  }

  async function updateAutopilot(key: keyof NonNullable<AiControlPreferences['autopilot']>, value: boolean) {
    await guardedSave('autopilot', () => saveAutopilot(key, value));
  }

  async function saveAutopilot(key: keyof NonNullable<AiControlPreferences['autopilot']>, value: boolean) {
    await aiControlStore.savePreferences({
      ...preferences,
      autopilot: { ...preferences.autopilot, [key]: value },
    });
    await settingsStore.load(true);
  }

  async function addBudget() {
    await guardedSave('budget', saveBudget);
  }

  async function saveBudget() {
    const limit = Number(budgetLimit);
    if (!Number.isFinite(limit) || limit <= 0) return;
    await aiControlStore.savePreferences({
      ...preferences,
      budgets: [
        ...(preferences.budgets ?? []).filter((budget) => budget.provider_id !== budgetProvider || budget.period !== budgetPeriod),
        { id: `budget-${budgetPeriod}-${budgetProvider}`, provider_id: budgetProvider, period: budgetPeriod, limit: { micros: Math.round(limit * 1_000_000), currency: 'USD' }, threshold_percents: [50, 80, 100], enabled: true },
      ],
    });
    await settingsStore.load(true);
  }

  async function saveManualUsage() {
    await guardedSave('manual', saveManualValue);
  }

  async function saveManualValue() {
    const spent = Number(manualSpent);
    const limit = manualLimit === '' ? null : Number(manualLimit);
    if (!Number.isFinite(spent) || spent < 0 || (limit != null && (!Number.isFinite(limit) || limit <= 0))) return;
    await aiControlStore.savePreferences({
      ...preferences,
      manual_usage: [
        ...(preferences.manual_usage ?? []).filter((entry) => entry.provider_id !== manualProvider),
        { provider_id: manualProvider, spent: { micros: Math.round(spent * 1_000_000), currency: 'USD' }, limit: limit == null ? null : { micros: Math.round(limit * 1_000_000), currency: 'USD' }, resets_at: null, entered_at: Math.floor(Date.now() / 1000) },
      ],
    });
    await settingsStore.load(true);
  }

  async function openRecommendation(id: string) {
    await aiControlStore.createPreview(id);
  }

  async function confirmRecommendation() {
    const destination = await aiControlStore.consumePreview();
    if (destination && onNavigateTab) onNavigateTab(destination);
  }
  const automations = [
    ['keep_awake_for_verified_sessions', 'Keep awake for verified sessions', 'Lets go when the session ends.'],
    ['keep_awake_ac_only', 'Only when plugged in', 'If the power source is unknown, it does not keep this Mac awake.'],
    ['notify_on_battery', 'Tell me about battery', 'Advice only.'],
    ['notify_on_memory_pressure', 'Tell me about memory pressure', 'Advice only.'],
    ['notify_on_session_completion', 'Tell me when a session ends', 'Advice only.'],
  ] as const;

  let openFindings = $derived(aiControlStore.snapshot?.safety.findings.filter((finding) => !finding.dismissed) ?? []);
  let title = $derived.by(() => {
    const snapshot = aiControlStore.snapshot;
    if (!snapshot) return 'Controls';
    if (openFindings.length > 0) return `${openFindings.length} ${openFindings.length === 1 ? 'thing' : 'things'} to look at`;
    const count = snapshot.resources.length;
    return count === 0 ? 'No agent is running' : `${count} ${count === 1 ? 'agent is' : 'agents are'} running`;
  });
</script>

<div class="space-y-6">
  <PageHeader {title} subtitle="What your agents are doing, what they may spend, and what neati may do for them." working={aiControlStore.isLoading || aiControlStore.isScanning}>
    {#snippet actions()}
      <Button variant="ghost" size="sm" disabled={aiControlStore.isLoading} onclick={() => aiControlStore.refresh(true)}><LoadingActionContent busy={aiControlStore.isLoading} busyLabel="Refreshing…"><RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Refresh</LoadingActionContent></Button>
    {/snippet}
  </PageHeader>

  <SegmentedTabs
    tabs={controlSections}
    activeTab={selectedSection}
    onSelect={(id) => (selectedSection = id as typeof selectedSection)}
    ariaLabel="Control Center sections"
    panelId={controlPanelId}
  />

  <div id={controlPanelId} role="tabpanel" aria-label={controlSections.find((item) => item.id === selectedSection)?.label} tabindex="0" class="space-y-8 rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-ring">

  {#if aiControlStore.error}<InlineNotice variant="destructive" message={aiControlStore.error} />{/if}
  {#if aiControlStore.isLoading && !aiControlStore.snapshot}
    <LoadingState message="Looking at your agents…" />
  {:else if aiControlStore.snapshot}
    {@const snapshot = aiControlStore.snapshot}
    {@const runtimeHealth = aiControlStore.runtimeHealth ?? snapshot.runtime_health}
    {#if snapshot.partial_errors.length}<InlineNotice variant="warning" title="Some of this is missing" message={snapshot.partial_errors.join(' · ')} />{/if}
    {#if runtimeHealth.status === 'degraded'}
      <InlineNotice variant="warning" title="The background check failed" message={`${runtimeHealth.last_failure_reason ?? 'unknown error'}. This is the last successful pass; the next one retries.`} />
    {:else if runtimeHealth.last_failed_at !== null}
      <p class="text-meta text-muted-foreground">The background check recovered after: {runtimeHealth.last_failure_reason ?? 'unknown error'}. This is current again.</p>
    {/if}

    {#if selectedSection === 'overview'}
      <section>
        <h3 class="pb-2 text-body">Running now</h3>
        {#if snapshot.resources.length === 0}
          <p class="border-y border-border py-6 text-meta text-muted-foreground">No agent session is running.</p>
        {:else}
          <ul class="rows border-y border-border">
            {#each snapshot.resources as resource}
              <li class="row">
                <ToolLogo names={[resource.tool_name]} size={20} />
                <div class="min-w-0 flex-1">
                  <p class="flex flex-wrap items-center gap-x-3">{resource.tool_name}<Badge variant={resource.mutable_actions_allowed ? 'success' : 'warning'}>{resource.mutable_actions_allowed ? 'Verified' : 'Unassigned'}</Badge></p>
                  <p class="text-meta text-muted-foreground">{resource.reason}</p>
                </div>
                <p class="shrink-0 text-right text-meta tabular-nums text-muted-foreground">{formatBytes(resource.memory_bytes)} · {resource.cpu_percent == null ? 'CPU —' : `CPU ${resource.cpu_percent.toFixed(1)}%`} · {resource.open_dev_ports} {resource.open_dev_ports === 1 ? 'port' : 'ports'}</p>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section>
        <h3 class="pb-2 text-body">Suggestions</h3>
        {#if snapshot.recommendations.length === 0}
          <p class="border-y border-border py-6 text-meta text-muted-foreground">Nothing to suggest right now.</p>
        {:else}
          <ul class="rows border-y border-border">
            {#each snapshot.recommendations as recommendation}
              <li class="row">
                <div class="min-w-0 flex-1"><p>{recommendation.title}</p><p class="text-meta text-muted-foreground">{recommendation.message}</p></div>
                {#if recommendation.action_label}<Button variant="secondary" size="sm" onclick={() => openRecommendation(recommendation.id)}>{recommendation.action_label}</Button>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section>
        <h3 class="pb-2 text-body">What happened here</h3>
        <ul class="rows border-y border-border text-meta">
          {#each snapshot.audit.slice(0, 6) as entry}
            <li class="flex justify-between gap-3 py-2.5"><span class="truncate">{entry.message}</span><span class="shrink-0 text-muted-foreground">{entry.outcome}</span></li>
          {:else}
            <li class="py-6 text-muted-foreground">No action has been recorded.</li>
          {/each}
        </ul>
        <p class="mt-2 text-caption text-muted-foreground">A short log on this Mac only. It is never sent anywhere.</p>
      </section>
    {:else if selectedSection === 'usage'}
      <ul class="rows border-y border-border" aria-label="Provider usage">
        {#each snapshot.providers as provider}
          <li class="row">
            <ToolLogo names={[provider.provider_id, provider.display_name]} size={20} />
            <div class="min-w-0 flex-1">
              <p class="flex flex-wrap items-center gap-x-3">{provider.display_name}<Badge variant={provider.quality === 'fresh' ? 'success' : provider.quality === 'partial' || provider.quality === 'stale' ? 'warning' : 'secondary'}>{titleCase(provider.quality)}</Badge></p>
              <p class="text-meta text-muted-foreground">{provider.status_message} {provider.period.label}{provider.partial_error ? ` · ${provider.partial_error}` : ''} · {titleCase(provider.source_kind)}</p>
            </div>
            <p class="max-w-[45%] shrink-0 text-right tabular-nums">{metricValue(provider)}</p>
          </li>
        {/each}
      </ul>
      <section class="space-y-3">
        <div><h3 class="text-body">Tell me when I spend this much</h3><p class="text-meta text-muted-foreground">An alert on this Mac. It does not change billing or limits at the provider.</p></div>
        <div class="flex flex-wrap gap-2"><Select bind:value={budgetProvider} ariaLabel="Budget provider" options={[{ value: 'openai-api', label: 'OpenAI API' }, { value: 'openrouter', label: 'OpenRouter' }, { value: 'anthropic-api', label: 'Anthropic API' }, { value: 'xai-api', label: 'xAI API' }]} /><Select bind:value={budgetPeriod} ariaLabel="Budget period" options={[{ value: 'weekly', label: 'Weekly' }, { value: 'monthly', label: 'Monthly' }]} /><input bind:value={budgetLimit} aria-label={`${titleCase(budgetPeriod)} budget in USD`} inputmode="decimal" class="field h-8 w-32 px-2.5" placeholder={`${titleCase(budgetPeriod)} USD`} /><Button size="sm" class="h-8" onclick={addBudget} disabled={savingPreference !== null}><LoadingActionContent busy={savingPreference === 'budget'} busyLabel="Saving…">Save alert</LoadingActionContent></Button></div>
        {#each snapshot.budget_statuses as status}<div class="space-y-1.5"><div class="flex justify-between gap-3"><span>{titleCase(status.period)} · {status.source_label}{status.mixed_sources ? ' · mixed sources' : ''}</span><span class="tabular-nums">{dollars(status.spent.micros)}<span class="text-muted-foreground">{' '}of {dollars(status.limit.micros)}</span></span></div><TickGauge value={status.used_basis_points / 100} height={14} /></div>{/each}
      </section>
      <section class="space-y-3">
        <div><h3 class="text-body">Type a value in</h3><p class="text-meta text-muted-foreground">For providers neati cannot read. Kept on this Mac and always marked Manual.</p></div>
        <div class="flex flex-wrap gap-2"><Select bind:value={manualProvider} ariaLabel="Provider" options={[{ value: 'claude-individual', label: 'Claude individual' }, { value: 'cursor-individual', label: 'Cursor individual' }, { value: 'grok-individual', label: 'Grok individual' }, { value: 'gemini-enterprise', label: 'Gemini enterprise' }, { value: 'openai-api', label: 'OpenAI API' }]} /><input bind:value={manualSpent} aria-label="Manual spend in USD" inputmode="decimal" class="field h-8 w-32 px-2.5" placeholder="Spent USD" /><input bind:value={manualLimit} aria-label="Manual limit in USD" inputmode="decimal" class="field h-8 w-36 px-2.5" placeholder="Limit (optional)" /><Button size="sm" class="h-8" onclick={saveManualUsage} disabled={savingPreference !== null}><LoadingActionContent busy={savingPreference === 'manual'} busyLabel="Saving…">Save value</LoadingActionContent></Button></div>
      </section>
    {:else if selectedSection === 'autopilot'}
      <section>
        <p class="pb-3 text-meta text-muted-foreground">Everything here is off until you turn it on. neati never quits a process, frees a port or cleans a file on its own from here.</p>
        <ul class="rows border-y border-border">
          {#each automations as [key, label, detail] (key)}
            <li class="row justify-between"><div><p>{label}</p><p class="text-meta text-muted-foreground">{detail}</p></div><Switch checked={Boolean(preferences.autopilot?.[key])} ariaLabel={label} disabled={savingPreference !== null} onchange={(checked) => updateAutopilot(key, checked)} /></li>
          {/each}
        </ul>
      </section>
    {:else}
      <section>
        <div class="flex items-start justify-between gap-6 pb-3">
          <p class="max-w-prose text-meta text-muted-foreground">neati looks at the projects of running agent sessions. Symlinks, raw secrets, arguments, headers, environment values and email addresses are left out. Credential dotfiles are found by name, and a skipped credential file is always reported as partial.</p>
          <Button size="sm" disabled={aiControlStore.isScanning} onclick={() => aiControlStore.scanSafety()}>{aiControlStore.isScanning ? 'Inspecting…' : 'Inspect now'}</Button>
        </div>
        {#if openFindings.length === 0}
          <p class="border-y border-border py-6 text-meta text-muted-foreground">{snapshot.safety.status_message}</p>
        {:else}
          <ul class="rows border-y border-border">
            {#each openFindings as finding}
              <li class="row">
                <div class="min-w-0 flex-1">
                  <p class="flex flex-wrap items-center gap-x-3">{titleCase(finding.kind)}<Badge variant="warning">{titleCase(finding.severity)}</Badge></p>
                  <p class="text-meta text-muted-foreground">{finding.remediation}</p>
                  <p class="text-meta text-muted-foreground">{finding.relative_path ?? 'Whole project'}{finding.line_start ? `:${finding.line_start}` : ''}</p>
                </div>
                <span class="row-tools"><Button variant="ghost" size="sm" onclick={() => aiControlStore.dismissFinding(finding.id)}>Dismiss</Button></span>
              </li>
            {/each}
          </ul>
        {/if}
        <p class="mt-2 text-meta text-muted-foreground">
          {snapshot.safety.scanned_files} files read, {snapshot.safety.skipped_files} skipped. {#if snapshot.safety.inspected_roots.length > 0}Inspected: {snapshot.safety.inspected_roots.join(', ')}.{:else}No project root has been inspected yet.{/if}{#if snapshot.safety.unreached_roots.length > 0}<span class="text-foreground">{' '}Not inspected: {snapshot.safety.unreached_roots.join(', ')}.</span>{/if}{#if openFindings.length > 0} {snapshot.safety.status_message}{/if}
        </p>
      </section>
      <section>
        <h3 class="text-body">Changes since neati first looked</h3>
        <p class="pb-2 text-meta text-muted-foreground">Counts only. A diff is made when you ask and is never kept.</p>
        <ul class="rows border-y border-border">
          {#each snapshot.git_summaries as git}
            <li class="row">
              <div class="min-w-0 flex-1"><p>{git.status_message}</p><p class="text-meta tabular-nums text-muted-foreground">{git.added} added · {git.modified} changed · {git.deleted} deleted · {git.renamed} renamed · {git.untracked} untracked</p></div>
              {#if git.available}<Button variant="secondary" size="sm" onclick={() => aiControlStore.loadGitDiff(git.project_id)}>Show diff</Button>{/if}
            </li>
          {:else}
            <li class="py-6 text-meta text-muted-foreground">No project to compare.</li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}
  </div>
</div>

{#if aiControlStore.preview}
  <Dialog onCancel={() => (aiControlStore.preview = null)} size="md" class="space-y-4" aria-labelledby="control-preview-title">
    <div><h3 id="control-preview-title" class="text-title">{aiControlStore.preview.title}</h3><p class="mt-1 text-meta text-muted-foreground">{aiControlStore.preview.explanation}</p></div>
    <p class="text-meta text-muted-foreground">No action has run. This preview works once and expires on its own.</p>
    <div class="flex justify-end gap-2"><Button variant="ghost" size="sm" onclick={() => (aiControlStore.preview = null)}>Cancel</Button><Button size="sm" onclick={confirmRecommendation}>{aiControlStore.preview.action_label || ('Open ' + titleCase(aiControlStore.preview.destination))}</Button></div>
  </Dialog>
{/if}
{#if aiControlStore.gitDiff != null}
  <Dialog onCancel={() => aiControlStore.clearGitDiff()} size="lg" class="flex max-h-[80vh] flex-col gap-3" aria-labelledby="control-diff-title">
    <h3 id="control-diff-title" class="text-title">Changes in this project</h3>
    <pre class="inset-surface overflow-auto scroll-stable whitespace-pre-wrap p-3 font-mono text-caption select-text">{aiControlStore.gitDiff || 'No diff since the first look.'}</pre>
    <div class="flex justify-end"><Button variant="ghost" size="sm" onclick={() => aiControlStore.clearGitDiff()}>Close</Button></div>
  </Dialog>
{/if}
