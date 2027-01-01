<script lang="ts">
  import { countLabel } from '../../lib/utils/format';
  import { onMount } from 'svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { lidWorkStore } from '../../lib/stores/lidWork.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import AwakeRuleEditor from '../../lib/components/AwakeRuleEditor.svelte';
  import AwakeRuleActions from '../../lib/components/AwakeRuleActions.svelte';
  import LidWork from '../../lib/components/LidWork.svelte';
  import AwakeManualDurations from '../../lib/components/AwakeManualDurations.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { observeWhileVisible } from '../../lib/utils/visiblePolling';
  import {
    awakeAgentLabel,
    awakeRuleSummary,
    awakeSessionRemaining,
    typedAwakeRule,
  } from '../../lib/utils/awake';
  import { lidWorkSource } from '../../lib/utils/lidWork';
  import type { AwakeRule, AwakeRuleStatus } from '../../lib/models/types';
  import Button from '../../lib/components/Button.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import Badge from '../../lib/components/Badge.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import { Plus } from '@lucide/svelte';

  type EditorMode = 'basic' | 'advanced';

  let now = $state(Date.now());
  /** The open rule editor, or `null`. Each open gets a fresh draft. */
  let editor = $state<{ mode: EditorMode; rule: AwakeRule | null } | null>(null);

  onMount(() => {
    // UI countdown/read ownership follows the visible route. The backend
    // Keep Awake watcher remains independent and keeps enabled rules active.
    const stopCountdown = observeWhileVisible(() => { now = Date.now(); }, 1000);
    const stopRefresh = observeWhileVisible(() => { void awakeStore.refresh(); void lidWorkStore.refresh(); }, 5000);
    return () => {
      stopCountdown();
      stopRefresh();
    };
  });

  let awakeState = $derived(awakeStore.state);
  let rules = $derived(settingsStore.settings.awake_rules);
  let typedRules = $derived(rules.filter(typedAwakeRule));
  let legacyRules = $derived(rules.filter((rule) => !typedAwakeRule(rule)));
  let activeRule = $derived(rules.find((rule) => rule.id === awakeState.active_rule_id) ?? null);
  // Before the first state read answers, "Normal sleep is active" is not a result (#491).
  let checking = $derived(awaitingFirstAnswer(awakeStore.loadPhase));
  let unread = $derived(awakeStore.loadPhase === 'error');
  let pending = $derived(awakeStore.pending);
  let remaining = $derived(awakeSessionRemaining(awakeState, now));

  function openBasicEditor(rule?: AwakeRule) {
    editor = { mode: 'basic', rule: rule ?? null };
  }

  function openAdvancedEditor(rule?: AwakeRule) {
    editor = { mode: 'advanced', rule: rule ?? null };
  }

  function getRuleEvaluation(ruleId: string) {
    return awakeState.rule_evaluations?.find((evaluation) => evaluation.rule_id === ruleId);
  }

  function statusLabel(status: AwakeRuleStatus): string {
    switch (status) {
      case 'active': return 'Ready';
      case 'waiting_application': return 'Waiting for app';
      case 'waiting_agent': return 'Waiting for an agent';
      case 'waiting_power': return 'Waiting for AC power';
      case 'invalid_application': return 'Application unavailable';
      case 'waiting_process': return 'Waiting for process';
      case 'disabled': return 'Disabled';
    }
  }

  const statusTone: Record<AwakeRuleStatus, 'success' | 'warning' | 'destructive' | 'secondary'> = {
    active: 'success',
    waiting_power: 'warning',
    invalid_application: 'destructive',
    waiting_application: 'secondary',
    waiting_agent: 'secondary',
    waiting_process: 'secondary',
    disabled: 'secondary',
  };

  let lidReady = $derived(lidWorkStore.state?.ready === true);

  let title = $derived.by(() => {
    if (checking) return 'Keep awake';
    if (unread) return 'Keep awake state unknown';
    if (!awakeState.is_active) return lidReady ? 'You can close the lid' : 'This Mac sleeps as usual';
    if (remaining) return `Awake for ${remaining.replace(/ (remaining|left)$/, '')}`;
    return activeRule ? `Awake for ${activeRule.app_name}` : 'Awake until you stop it';
  });

  let subtitle = $derived.by(() => {
    if (checking) return 'Reading the current session and rules.';
    if (unread) return `${awakeStore.readError ?? 'The current session could not be read.'} neati tries again while this page is open.`;
    const display = awakeState.behavior === 'keep_display_awake' ? 'Display stays awake.' : 'Display may sleep.';
    if (awakeState.is_active) {
      if (awakeState.trigger === 'manual') return `You started this. ${display}`;
      if (activeRule) return awakeRuleSummary(activeRule);
      return awakeState.active_process_name ? `Because ${awakeState.active_process_name} is running. ${display}` : display;
    }
    if (lidReady) return `${lidWorkSource(lidWorkStore.state?.source ?? null)}, and it goes on with the lid closed.`;
    const count = awakeState.active_rules_count;
    return count > 0
      ? `${countLabel(count, 'rule is', 'rules are')} watching. Starting it yourself always wins.`
      : 'No rule is on. Start it yourself, or add a rule for an app.';
  });

  const power = { ac: 'Plugged in', battery: 'On battery' } as Record<string, string>;
</script>

<div class="space-y-6">
  <PageHeader {title} {subtitle} working={!checking && (awakeState.is_active || lidReady)}>
    {#snippet actions()}
      <span class="px-2 text-meta text-muted-foreground" aria-label="Current power source">{power[awakeState.power_source] ?? 'Power unknown'}</span>
    {/snippet}
  </PageHeader>

  {#if awakeState.last_error}
    <InlineNotice
      variant="destructive"
      title="macOS refused to stay awake"
      message={awakeState.last_error}
    />
  {/if}

  {#if awakeState.evaluation_health?.status === 'degraded'}
    <InlineNotice
      variant="warning"
      title="Couldn’t check the Keep awake rules"
      message={`The background evaluation failed: ${awakeState.evaluation_health.last_failure_reason ?? 'unknown error'}. The displayed state is the last successful evaluation; the next interval retries automatically.`}
    />
  {:else if awakeState.evaluation_health?.last_failed_at != null}
    <InlineNotice
      variant="info"
      title="Keep awake rules work again"
      message={`The background evaluation recovered after: ${awakeState.evaluation_health.last_failure_reason ?? 'unknown error'}. The displayed state is current again.`}
    />
  {/if}

  {#if awakeStore.error}
    <InlineNotice
      variant="destructive"
      title="Keep awake didn’t change"
      message={awakeStore.error}
    />
  {/if}

  {#if settingsStore.error}
    <InlineNotice
      variant="destructive"
      title="Settings weren’t saved"
      message={settingsStore.error}
    />
  {/if}

  {#if !checking && !unread && awakeState.is_active}
    {#if awakeState.trigger === 'manual'}
      <Button size="lg" disabled={pending !== null} aria-busy={pending?.kind === 'stop-manual'} onclick={() => void awakeStore.disableManual()}>
        <LoadingActionContent busy={pending?.kind === 'stop-manual'} busyLabel="Stopping…">Let it sleep again</LoadingActionContent>
      </Button>
    {:else if activeRule}
      {@const disabling = pending?.kind === 'rule' && pending.ruleId === activeRule.id}
      <Button size="lg" disabled={pending !== null || !settingsStore.hasLoaded} aria-busy={disabling} onclick={() => void awakeStore.toggleRule(activeRule.id)}>
        <LoadingActionContent busy={disabling} busyLabel="Turning off…">Turn off the {activeRule.app_name} rule</LoadingActionContent>
      </Button>
    {/if}
  {/if}

  <AwakeManualDurations />

  <LidWork />

  <section class="pt-3" aria-labelledby="automatic-heading">
    <div class="flex items-center justify-between gap-4 pb-2">
      <div>
        <h2 id="automatic-heading" class="text-body">When these apps run</h2>
        <p class="text-meta text-muted-foreground">A rule keeps this Mac awake while its app, or an agent in it, is working.</p>
      </div>
      <Button variant="secondary" size="sm" onclick={() => openBasicEditor()}><Plus size={14} strokeWidth={1.6} aria-hidden="true" />Add rule</Button>
    </div>

    {#if rules.length > 0 && rules.every((rule) => !rule.enabled)}
      <InlineNotice
        class="mb-3"
        message="Every rule is off, to protect the battery. Turn on the ones you want."
        actionLabel={pending?.kind === 'recommended-rules' ? 'Turning on…' : 'Turn on recommended'}
        onAction={() => { if (pending === null && settingsStore.hasLoaded) void awakeStore.enableRecommendedRules(); }}
      />
    {/if}

    {#if typedRules.length === 0}
      <p class="border-y border-border py-8 text-center text-meta text-balance text-muted-foreground">For example: while Codex works in Warp, and only when plugged in.</p>
    {:else}
      <ul class="rows border-y border-border">
        {#each typedRules as rule (rule.id)}
          {@const evaluation = getRuleEvaluation(rule.id)}
          {@const name = rule.application?.display_name ?? rule.app_name}
          <li class="row">
            <ToolLogo names={[name]} size={22} />
            <div class="min-w-0 flex-1">
              <p class="flex flex-wrap items-center gap-x-3">
                <span class="truncate" title={rule.application?.path}>{name}{#if (rule.agent_ids ?? []).length > 0}<span class="text-muted-foreground">{' '}with {(rule.agent_ids ?? []).map((agentId) => awakeAgentLabel(agentId)).join(' or ')}</span>{/if}</span>
                {#if rule.enabled && evaluation}
                  <Badge variant={statusTone[evaluation.status]}>{statusLabel(evaluation.status)}</Badge>
                {/if}
              </p>
              <p class="text-meta text-muted-foreground">{rule.power_condition === 'ac_power_only' ? 'Only when plugged in' : 'On battery too'} · {rule.behavior === 'keep_display_awake' ? 'Display stays awake' : 'Display may sleep'}</p>
            </div>
            <AwakeRuleActions {rule} label={`${rule.app_name} rule`} onEdit={() => openBasicEditor(rule)} />
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <details class="text-meta text-muted-foreground">
    <summary>Rules by process name ({legacyRules.length})</summary>
    <div class="mt-3 space-y-3">
      <p>Older rules that match raw process names. They are kept exactly as they were and never mixed with the rules above.</p>
      {#if legacyRules.length > 0}
        <ul class="rows border-y border-border">
          {#each legacyRules as rule (rule.id)}
            {@const evaluation = getRuleEvaluation(rule.id)}
            <li class="row">
              <div class="min-w-0 flex-1">
                <p class="flex flex-wrap items-center gap-x-3 text-body text-foreground">
                  {rule.app_name}
                  {#if rule.enabled && evaluation}<Badge variant={statusTone[evaluation.status]}>{statusLabel(evaluation.status)}</Badge>{/if}
                </p>
                <p class="break-all">{rule.executable_pattern}{rule.requires_process_pattern ? ` and ${rule.requires_process_pattern}` : ''}</p>
              </div>
              <AwakeRuleActions {rule} label={`${rule.app_name} legacy rule`} onEdit={() => openAdvancedEditor(rule)} />
            </li>
          {/each}
        </ul>
      {/if}
      <Button variant="secondary" size="sm" onclick={() => openAdvancedEditor()}><Plus size={14} strokeWidth={1.6} aria-hidden="true" />Add rule by process name</Button>
    </div>
  </details>

  {#if editor}
    {#key editor}
      <AwakeRuleEditor mode={editor.mode} rule={editor.rule} onClose={() => (editor = null)} />
    {/key}
  {/if}
</div>
