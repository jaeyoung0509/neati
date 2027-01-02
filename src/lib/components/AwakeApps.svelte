<script lang="ts">
  import { Plus } from '@lucide/svelte';
  import type { PowerCondition, SelectedApplication } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { POWER_CHOICES, awakeAppChoices, awakeAppsNote, awakeRuleLogo, awakeRuleName, awakeRuleWord, byRuleName, chosenPower, chosenPowerWords, rulePower, shortList } from '../utils/awake';
  import { describeError } from '../utils/errors';
  import { OpenRow, intoView } from '../utils/openRow.svelte';
  import { tauriListOpenApplications, tauriPickKeepAwakeApplication } from '../utils/tauri';
  import AwakeAppList from './AwakeAppList.svelte';
  import ChoiceRow from './ChoiceRow.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingIndicator from './LoadingIndicator.svelte';
  import SentenceValue from './SentenceValue.svelte';
  import SettingSentence from './SettingSentence.svelte';
  import StatusMark from './StatusMark.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * The apps this Mac stays awake for (#640), as one sentence. Its first word
   * offers what is open right now, so an app is one press; the full list with
   * everything about each app is behind "More options".
   */
  const row = new OpenRow<'apps' | 'power' | 'list'>();

  let rules = $derived(settingsStore.settings.awake_rules);
  let chosen = $derived(byRuleName(rules.filter((rule) => rule.enabled)));
  let power = $derived(chosenPower(rules));
  let locked = $derived(!settingsStore.hasLoaded);
  /** What the apps do right now. Choosing them has a line of its own. */
  let note = $derived(row.name === 'apps' || row.name === 'list' ? '' : awakeAppsNote(chosen, awakeStore.state));
  let holds = $derived(awakeStore.state.is_active && !awakeStore.timerRuns);
  /** The apps that are open, read each time the choices open; `null` until then. */
  let openApps = $state.raw<readonly SelectedApplication[] | null>(null);
  let unreadable = $state(false);
  /** Switched off while the choices are open: they keep their place, so a slip is one press to undo. */
  let kept = $state.raw<readonly string[]>([]);
  let choices = $derived(awakeAppChoices(rules, openApps ?? [], kept));
  /** Each app is asked for by itself, until these choices close. */
  let each = $state(false);
  let picking = $state(false);
  let problem = $state<string | null>(null);

  $effect(() => {
    if (row.name !== 'power') each = false;
  });

  $effect(() => {
    if (row.name !== 'apps') return;
    let wanted = true;
    unreadable = false;
    kept = [];
    tauriListOpenApplications().then(
      (apps) => { if (wanted) openApps = apps; },
      () => { if (wanted) { openApps = []; unreadable = true; } },
    );
    return () => { wanted = false; openApps = null; };
  });

  function choose(id: string) {
    const choice = choices.find((candidate) => candidate.id === id);
    if (choice?.app) void awakeStore.addApplication(choice.app);
    else if (choice?.rule?.enabled) {
      kept = [...kept, choice.rule.id];
      void awakeStore.toggleRule(choice.rule.id);
    } else if (choice?.rule) void awakeStore.switchOn(choice.rule);
  }

  function choosePower(id: PowerCondition | 'each') {
    each = id === 'each';
    if (id !== 'each') void awakeStore.setPower(id);
  }

  async function pick() {
    if (picking) return;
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

{#snippet panel()}
  {#if row.name === 'apps'}
    {#if openApps}
      <ChoiceRow {row} several label="Apps that keep this Mac awake" {choices} chosen={chosen.map((rule) => rule.application?.path ?? rule.id)} disabled={locked} help={unreadable ? 'The apps that are open could not be read.' : 'Open now, or added before. Pick as many as you like.'} onchoose={choose}>
        <button type="button" class="another" disabled={locked || picking} onclick={() => void pick()}><Plus size={14} strokeWidth={1.6} aria-hidden="true" />Another app…</button>
        {#snippet further()}<button type="button" class="link" onclick={(event) => row.show('list', event)}>More options</button>{/snippet}
      </ChoiceRow>
      {#if problem}<InlineNotice class="mt-3" variant="destructive" message={problem} />{/if}
    {:else}
      <p class="enter-late flex h-8 items-center" role="status"><LoadingIndicator size="sm" /><span class="sr-only">Looking at the apps that are open</span></p>
    {/if}
  {:else if row.name === 'power'}
    {@const perApp = each || power === 'mixed'}
    <ChoiceRow {row} label="When they count" choices={chosen.length > 1 ? [...POWER_CHOICES, { id: 'each' as const, name: 'Different for each app' }] : POWER_CHOICES} chosen={perApp ? ['each'] : power ? [power] : []} stays={each} disabled={locked} onchoose={choosePower} />
    {#if perApp && chosen.length > 1}
      <ul class="each enter-reveal" {@attach intoView}>
        {#each chosen as rule (rule.id)}
          {@const name = awakeRuleName(rule)}
          <li>
            <span class="flex min-w-0 items-center gap-2"><ToolLogo names={[awakeRuleLogo(rule)]} size={16} /><span class="truncate">{name}</span></span>
            <ChoiceRow label={`When ${name} counts`} choices={POWER_CHOICES} chosen={[rulePower(rule)]} disabled={locked} onchoose={(power_condition) => void awakeStore.updateRule({ ...rule, power_condition })} />
          </li>
        {/each}
      </ul>
    {/if}
  {:else if row.name === 'list'}
    <AwakeAppList {row} />
  {/if}
{/snippet}

{#snippet line()}
  {#if holds}<p class="text-body text-foreground"><StatusMark tone="success" />{note}</p>{:else}{note}{/if}
{/snippet}

<SettingSentence heading="Apps that keep it awake" off={chosen.length === 0} choices={row.name ? panel : undefined} line={note ? line : undefined}>
  Stay awake while <SentenceValue {row} name="apps" text={shortList(chosen.map(awakeRuleWord)) || 'an app you pick'} label="Choose apps" /> {chosen.length > 3 ? 'are' : 'is'} open{#if power}, <SentenceValue {row} name="power" text={chosenPowerWords(rules)} label="Choose when they count" then="." />{:else}.{/if}
</SettingSentence>

<style>
  .another { display: inline-flex; align-items: center; gap: 0.4rem; height: 2rem; padding: 0 0.7rem; border-radius: 999px; transition: background-color var(--duration-fast); }
  .another:hover:not(:disabled) { background: hsl(var(--switch) / 0.07); }
  .another:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .another:disabled { opacity: 0.6; }
  .each { padding-top: 0.5rem; }
  .each li { display: flex; flex-wrap: wrap; align-items: center; gap: 0 1.75rem; min-height: 2.5rem; }
  .each li > :first-child { width: 9rem; }
</style>
