<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { ChevronDown } from '@lucide/svelte';
  import type { AwakeAgentId, AwakeRule } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { AWAKE_AGENT_OPTIONS, POWER_CHOICES, SCREEN_CHOICES, awakeRuleLine, awakeRuleLogo, awakeRuleName, byRuleName, rulePower, toggleAwakeAgent, typedAwakeRule } from '../utils/awake';
  import { isFocusRingShown } from '../utils/focus';
  import { intoView, type OpenRow } from '../utils/openRow.svelte';
  import AwakeRuleEditor from './AwakeRuleEditor.svelte';
  import ChoiceRow from './ChoiceRow.svelte';
  import Switch from './Switch.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * Every app this Mac can stay awake for, one switch each, and under its name
   * what only some people need: its own power and screen, which agents have to
   * run as well, and the process it looks for. A change counts at once.
   */
  let { row }: { row: OpenRow<'apps' | 'power' | 'list'> } = $props();

  let apps = $derived(byRuleName(settingsStore.settings.awake_rules));
  let locked = $derived(!settingsStore.hasLoaded);
  let openId = $state<string | null>(null);
  /** The process-name editor: a rule, `new`, or closed. */
  let editing = $state<AwakeRule | 'new' | null>(null);
  let list: HTMLUListElement;
  let fewer: HTMLButtonElement;
  const everyAgent = AWAKE_AGENT_OPTIONS.map(({ id }) => id);

  onMount(() => row.entered(list));

  function change(rule: AwakeRule, next: Partial<AwakeRule>) {
    void awakeStore.updateRule({ ...rule, ...next });
  }

  /** Being open is enough, or an agent has to run as well. At first every agent counts, and pressing one leaves it out. */
  function needsAgent(rule: AwakeRule, needed: boolean) {
    if (needed !== (rule.agent_ids ?? []).length > 0) change(rule, { agent_ids: needed ? everyAgent : [] });
  }

  /** Without any agent being open would be enough, which is the other choice. So every agent counts again after the last one. */
  function chooseAgent(rule: AwakeRule, id: AwakeAgentId) {
    const agents = toggleAwakeAgent(rule.agent_ids ?? [], id);
    change(rule, { agent_ids: agents.length > 0 ? agents : everyAgent });
  }

  /** What was pressed goes with the app, so the focus goes to the next one. */
  async function remove(rule: AwakeRule) {
    const at = apps.findIndex(({ id }) => id === rule.id);
    const ring = isFocusRingShown();
    void awakeStore.deleteRule(rule.id);
    await tick();
    const heads = list.querySelectorAll<HTMLElement>('.head');
    (heads[Math.min(at, heads.length - 1)] ?? fewer).focus({ focusVisible: ring } as FocusOptions);
  }

  /** `a|b` in words. */
  function anyOf(pattern: string): string {
    return pattern.split('|').join(' or ');
  }
</script>

<ul bind:this={list} class="enter-reveal" aria-label="All apps">
  {#each apps as rule (rule.id)}
    {@const name = awakeRuleName(rule)}
    {@const open = openId === rule.id}
    {@const status = awakeStore.state.rule_evaluations.find((evaluation) => evaluation.rule_id === rule.id)?.status}
    {@const line = awakeRuleLine(rule, status, awakeStore.state.active_rule_id === rule.id)}
    {@const agents = rule.agent_ids ?? []}
    <li class="app">
      <div class="flex items-center gap-3">
        <button type="button" class="head" aria-expanded={open} aria-label={`${name} options`} onclick={() => (openId = open ? null : rule.id)}>
          <ToolLogo names={[awakeRuleLogo(rule)]} size={20} />
          <span class="min-w-0">
            <span class="flex items-center gap-1.5">
              <span class="truncate" title={rule.application?.path}>{name}</span>
              <ChevronDown size={14} strokeWidth={1.6} aria-hidden="true" class="shrink-0 text-muted-foreground transition-[rotate] duration-fast {open ? 'rotate-180' : ''}" />
            </span>
            {#if line}<span class="block truncate text-meta text-muted-foreground" title={line}>{line}</span>{/if}
          </span>
        </button>
        <Switch checked={rule.enabled} disabled={locked} onchange={() => void awakeStore.toggleRule(rule.id)} ariaLabel={`Keep awake for ${name}`} />
      </div>

      {#if open}
        <div class="options enter-reveal" {@attach intoView}>
          <div class="option">
            <span>Power</span>
            <ChoiceRow label={`When ${name} counts`} choices={POWER_CHOICES} chosen={[rulePower(rule)]} disabled={locked} onchoose={(power_condition) => change(rule, { power_condition })} />
          </div>
          <div class="option">
            <span>Screen</span>
            <ChoiceRow label={`The screen while ${name} keeps this Mac awake`} choices={SCREEN_CHOICES} chosen={[rule.behavior]} disabled={locked} onchoose={(behavior) => change(rule, { behavior })} />
          </div>
          {#if typedAwakeRule(rule)}
            <div class="option">
              <span>Awake</span>
              <div class="grid gap-1">
                <ChoiceRow label={`When ${name} keeps this Mac awake`} choices={[{ id: 'open' as const, name: 'While it is open' }, { id: 'agent' as const, name: 'Only while a coding agent runs too' }]} chosen={[agents.length > 0 ? 'agent' as const : 'open' as const]} disabled={locked} onchoose={(id) => needsAgent(rule, id === 'agent')} />
                {#if agents.length > 0}
                  <ChoiceRow several label={`Agents that count in ${name}`} choices={AWAKE_AGENT_OPTIONS.map(({ id, label }) => ({ id, name: label, logo: label }))} chosen={agents} disabled={locked} onchoose={(id) => chooseAgent(rule, id)} />
                {/if}
              </div>
            </div>
          {:else}
            <div class="option">
              <span>Looks for</span>
              <span class="min-w-0 [overflow-wrap:anywhere]">{anyOf(rule.executable_pattern)}{rule.requires_process_pattern ? `, together with ${anyOf(rule.requires_process_pattern)}` : ''} <button type="button" class="link ml-1" disabled={locked} aria-label={`Edit ${name}`} onclick={() => (editing = rule)}>Edit</button></span>
            </div>
          {/if}
          <button type="button" class="quiet mt-1.5" disabled={locked} aria-label={`Remove ${name}`} onclick={() => void remove(rule)}>Remove from this list</button>
        </div>
      {/if}
    </li>
  {/each}
</ul>

<div class="flex flex-wrap items-center gap-x-5 gap-y-1 pt-3">
  <button bind:this={fewer} type="button" class="quiet" onclick={(event) => row.show('apps', event)}>Fewer options</button>
  <button type="button" class="quiet" disabled={locked} onclick={() => (editing = 'new')}>Add a program that is not an app</button>
</div>

{#if editing}
  {#key editing}
    <AwakeRuleEditor rule={editing === 'new' ? null : editing} onClose={() => (editing = null)} />
  {/key}
{/if}

<style>
  .app + .app { border-top: 1px solid hsl(var(--border)); }
  .head { display: flex; flex: 1; min-width: 0; min-height: 3rem; align-items: center; gap: 0.75rem; text-align: left; border-radius: 8px; }
  .options { padding: 0 0 0.75rem calc(20px + 0.75rem); }
  .option { display: grid; grid-template-columns: 5rem minmax(0, 1fr); gap: 0 1.25rem; padding-block: 0.125rem; line-height: 2rem; }
  .option > :first-child, .quiet { color: hsl(var(--muted-foreground)); }
  .quiet { border-radius: 4px; transition: color var(--duration-fast); }
  .quiet:hover:not(:disabled) { color: hsl(var(--foreground)); }
  .head:focus-visible, .quiet:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .quiet:disabled { opacity: 0.6; }
</style>
