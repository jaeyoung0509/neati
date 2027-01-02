<script lang="ts">
  import { onMount } from 'svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { lidWorkStore } from '../../lib/stores/lidWork.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import AwakeApps from '../../lib/components/AwakeApps.svelte';
  import AwakeTimer from '../../lib/components/AwakeTimer.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LidWork from '../../lib/components/LidWork.svelte';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { observeWhileVisible } from '../../lib/utils/visiblePolling';
  import { awakeRuleName, awakeSessionRemaining } from '../../lib/utils/awake';

  let now = $state(Date.now());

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
  let activeRule = $derived(rules.find((rule) => rule.id === awakeState.active_rule_id) ?? null);
  // Before the first state read answers, "Normal sleep is active" is not a result (#491).
  let checking = $derived(awaitingFirstAnswer(awakeStore.loadPhase));
  let unread = $derived(awakeStore.loadPhase === 'error');
  let remaining = $derived(awakeSessionRemaining(awakeState, now));

  let lidReady = $derived(lidWorkStore.state?.ready === true);

  let title = $derived.by(() => {
    if (checking) return 'Keep awake';
    if (unread) return 'Keep awake state unknown';
    if (!awakeState.is_active) return lidReady ? 'You can close the lid' : 'This Mac sleeps as usual';
    if (remaining) return `Awake for ${remaining.replace(/ (remaining|left)$/, '')}`;
    return activeRule ? `Awake for ${awakeRuleName(activeRule)}` : 'Awake until you stop it';
  });
</script>

<div class="space-y-9">
  <header data-view-title class="pt-6">
    <h1 class="sr-only">{title}</h1>
    <AwakeTimer {now} working={!checking && (awakeState.is_active || lidReady)} />
  </header>

  {#if unread}
    <InlineNotice variant="warning" title="Keep awake state unknown" message={`${awakeStore.readError ?? 'The current session could not be read.'} neati tries again while this page is open.`} />
  {/if}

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
      title="Couldn’t check the apps"
      message={`The background evaluation failed: ${awakeState.evaluation_health.last_failure_reason ?? 'unknown error'}. The displayed state is the last successful evaluation; the next interval retries automatically.`}
    />
  {:else if awakeState.evaluation_health?.last_failed_at != null}
    <InlineNotice
      variant="info"
      title="Checking the apps works again"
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

  <LidWork />

  <AwakeApps />
</div>
