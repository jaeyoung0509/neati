<script lang="ts">
  import { settingsStore } from '../stores/settings.svelte';
  import { awakeRuleName, shortList } from '../utils/awake';
  import AwakeAppList from './AwakeAppList.svelte';
  import SentenceValue from './SentenceValue.svelte';
  import SettingSentence from './SettingSentence.svelte';

  /** The apps this Mac stays awake for, as one sentence; the list opens under it. */
  let open = $state(false);
  let chosen = $derived(settingsStore.settings.awake_rules.filter((rule) => rule.enabled));
  let pluggedInOnly = $derived(chosen.length > 0 && chosen.every((rule) => rule.power_condition === 'ac_power_only'));
</script>

{#snippet power()}Only when plugged in.{/snippet}
{#snippet list()}<AwakeAppList />{/snippet}

<SettingSentence heading="Apps that keep it awake" off={chosen.length === 0} line={pluggedInOnly ? power : undefined} panel={open ? list : undefined}>
  Stay awake while <SentenceValue text={shortList(chosen.map(awakeRuleName)) || 'an app you pick'} label="Choose apps" {open} onclick={() => (open = !open)} /> is open.
</SettingSentence>
