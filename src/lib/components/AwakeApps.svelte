<script lang="ts">
  import { ChevronDown, Plus } from '@lucide/svelte';
  import type { AwakeRule } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { AWAKE_AGENT_OPTIONS, awakeRuleLine, awakeRuleName, toggleAwakeAgent, typedAwakeRule } from '../utils/awake';
  import { describeError } from '../utils/errors';
  import { tauriPickKeepAwakeApplication } from '../utils/tauri';
  import AwakeRuleEditor from './AwakeRuleEditor.svelte';
  import Button from './Button.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import Switch from './Switch.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * The apps this Mac stays awake for: one switch each. Picking an app is all
   * it takes to add one, and the few options open under its own row and save at
   * once. While a change saves every control waits, so a second click cannot
   * race the first (#491).
   */
  let rules = $derived(settingsStore.settings.awake_rules);
  /** What the person picked stands above what neati came with. */
  let apps = $derived([...rules.filter(typedAwakeRule), ...rules.filter((rule) => !typedAwakeRule(rule))]);
  let locked = $derived(awakeStore.isLoading || !settingsStore.hasLoaded);
  let openId = $state<string | null>(null);
  let picking = $state(false);
  let problem = $state<string | null>(null);
  /** The process-name editor: a rule, `new`, or closed. */
  let editing = $state<AwakeRule | 'new' | null>(null);

  function isPending(rule: AwakeRule, action: 'toggle' | 'delete' | 'save'): boolean {
    const pending = awakeStore.pending;
    return pending?.kind === 'rule' && pending.ruleId === rule.id && pending.action === action;
  }

  function change(rule: AwakeRule, next: Partial<AwakeRule>) {
    void awakeStore.updateRule({ ...rule, ...next });
  }

  /** `a|b` in words. */
  function anyOf(pattern: string): string {
    return pattern.split('|').join(' or ');
  }

  async function addApp() {
    if (picking || locked) return;
    picking = true;
    problem = null;
    try {
      const app = await tauriPickKeepAwakeApplication();
      if (app) await awakeStore.addApplication(app);
    } catch (error) {
      problem = describeError(error) || 'The app could not be added.';
    } finally {
      picking = false;
    }
  }
</script>

<section aria-labelledby="automatic-heading">
  <div class="flex items-center justify-between gap-4 pb-3">
    <div class="min-w-0">
      <h2 id="automatic-heading" class="text-body">Keep awake while these are open</h2>
      <p class="text-meta text-pretty text-muted-foreground">Only when plugged in, unless you change it for an app.</p>
    </div>
    <Button variant="secondary" size="sm" disabled={locked || picking} aria-busy={picking} onclick={() => void addApp()}>
      <LoadingActionContent busy={picking} busyLabel="Choosing…"><Plus size={14} strokeWidth={1.6} aria-hidden="true" />Add app</LoadingActionContent>
    </Button>
  </div>

  {#if problem}<InlineNotice class="mb-3" variant="destructive" message={problem} />{/if}

  {#if apps.length === 0}
    <p class="border-y border-border py-8 text-center text-meta text-balance text-muted-foreground">No apps yet. Add one, and this Mac stays awake while it is open.</p>
  {:else}
    <ul class="border-y border-border">
      {#each apps as rule (rule.id)}
        {@const name = awakeRuleName(rule)}
        {@const open = openId === rule.id}
        {@const status = awakeStore.state.rule_evaluations.find((evaluation) => evaluation.rule_id === rule.id)?.status}
        {@const line = awakeRuleLine(rule, status, awakeStore.state.active_rule_id === rule.id)}
        <li class="app" aria-busy={isPending(rule, 'toggle') || isPending(rule, 'delete') || isPending(rule, 'save')}>
          <div class="flex items-center gap-3">
            <button type="button" class="head" aria-expanded={open} aria-label={`${name} options`} onclick={() => (openId = open ? null : rule.id)}>
              <ToolLogo names={[name.replace(/^Agents in /, '')]} size={22} />
              <span class="min-w-0">
                <span class="block truncate" title={rule.application?.path}>{name}</span>
                {#if line}<span class="block truncate text-meta text-muted-foreground" title={line}>{line}</span>{/if}
              </span>
              <ChevronDown size={14} strokeWidth={1.6} aria-hidden="true" class="chevron shrink-0 text-muted-foreground transition-[rotate,opacity] duration-fast {open ? 'rotate-180' : ''}" />
            </button>
            <Switch checked={rule.enabled} disabled={locked} onchange={() => void awakeStore.toggleRule(rule.id)} ariaLabel={`Keep awake for ${name}`} />
          </div>

          {#if open}
            <div class="options enter-reveal">
              <div class="option">
                <span>On battery too</span>
                <Switch checked={rule.power_condition === 'always'} disabled={locked} ariaLabel={`${name}: on battery too`} onchange={(on) => change(rule, { power_condition: on ? 'always' : 'ac_power_only' })} />
              </div>
              <div class="option">
                <span>Keep the display on</span>
                <Switch checked={rule.behavior === 'keep_display_awake'} disabled={locked} ariaLabel={`${name}: keep the display on`} onchange={(on) => change(rule, { behavior: on ? 'keep_display_awake' : 'prevent_system_sleep' })} />
              </div>
              {#if typedAwakeRule(rule)}
                <div class="pt-1.5 pb-1">
                  <p id={`agents-${rule.id}`}>Only while one of these works in it</p>
                  <div class="flex flex-wrap gap-1.5 pt-2" role="group" aria-labelledby={`agents-${rule.id}`}>
                    {#each AWAKE_AGENT_OPTIONS as agent (agent.id)}
                      <button type="button" class="agent" title={agent.hint} disabled={locked} aria-pressed={(rule.agent_ids ?? []).includes(agent.id)} onclick={() => change(rule, { agent_ids: toggleAwakeAgent(rule.agent_ids ?? [], agent.id) })}>
                        <ToolLogo names={[agent.label]} size={14} />{agent.label}
                      </button>
                    {/each}
                  </div>
                </div>
              {/if}
              <div class="flex flex-wrap items-center gap-2 pt-2">
                {#if !typedAwakeRule(rule)}
                  <span class="min-w-0 flex-1 text-muted-foreground [overflow-wrap:anywhere]">Looks for {anyOf(rule.executable_pattern)}{rule.requires_process_pattern ? `, together with ${anyOf(rule.requires_process_pattern)}` : ''}</span>
                  <Button variant="ghost" size="sm" disabled={locked} onclick={() => (editing = rule)}>Edit</Button>
                {/if}
                <Button variant="ghost" size="sm" class={typedAwakeRule(rule) ? '-ml-3' : ''} disabled={locked} aria-label={`Remove ${name}`} onclick={() => void awakeStore.deleteRule(rule.id)}>{isPending(rule, 'delete') ? 'Removing…' : 'Remove'}</Button>
              </div>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <button type="button" class="mt-3 rounded text-meta text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50" disabled={locked} onclick={() => (editing = 'new')}>Not an app? Add it by process name</button>
</section>

{#if editing}
  {#key editing}
    <AwakeRuleEditor rule={editing === 'new' ? null : editing} onClose={() => (editing = null)} />
  {/key}
{/if}

<style>
  .app + .app { border-top: 1px solid hsl(var(--border)); }
  .head { display: flex; flex: 1; min-width: 0; min-height: 3.25rem; align-items: center; gap: 0.875rem; text-align: left; border-radius: 8px; }
  .head:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .options { padding: 0 0 0.75rem calc(22px + 0.875rem); font-size: var(--text-meta); }
  .option { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 2.25rem; }
  .agent { display: inline-flex; align-items: center; gap: 0.4rem; height: 1.875rem; padding: 0 0.7rem; border-radius: 999px; color: hsl(var(--muted-foreground)); background: hsl(var(--foreground) / 0.05); transition: background-color var(--duration-fast), color var(--duration-fast); }
  .agent:hover:not(:disabled) { color: hsl(var(--foreground)); }
  .agent[aria-pressed='true'] { color: hsl(var(--background)); background: hsl(var(--foreground)); }
  .agent:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .agent:disabled { opacity: 0.6; }
</style>
