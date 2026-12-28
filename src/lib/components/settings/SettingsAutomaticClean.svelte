<script lang="ts">
  import Select from '../Select.svelte';
  import { onMount } from 'svelte';
  import type { AutomaticCleanInterval, AutomaticCleanStatus } from '../../models/types';
  import { settingsStore } from '../../stores/settings.svelte';
  import { tauriGetAutomaticCleanStatus } from '../../utils/tauri';
  import { automaticCleanSummary } from '../../utils/automaticClean';
  import Button from '../Button.svelte';
  import Card from '../Card.svelte';
  import Dialog from '../Dialog.svelte';
  import Switch from '../Switch.svelte';

  /**
   * Automatic Clean (#507): the one-button set on a schedule, off by default.
   * Turning it on asks once, because removal then happens without a click.
   */
  let { initialStatus = null }: { initialStatus?: AutomaticCleanStatus | null } = $props();

  let status = $state<AutomaticCleanStatus | null>(null);
  let confirming = $state(false);
  // The switch is a native checkbox: a click flips it before the person
  // confirms. Re-creating it after a cancel shows the saved state again.
  let switchKey = $state(0);

  function cancel() {
    confirming = false;
    switchKey += 1;
  }

  let settings = $derived({
    enabled: settingsStore.settings.automatic_clean?.enabled ?? false,
    interval: settingsStore.settings.automatic_clean?.interval ?? 'weekly',
  });

  async function refresh() {
    try {
      status = await tauriGetAutomaticCleanStatus();
    } catch {
      status = null;
    }
  }

  onMount(() => {
    status = initialStatus;
    if (!initialStatus) void refresh();
  });

  async function save(enabled: boolean, interval: AutomaticCleanInterval) {
    if (await settingsStore.save({ automatic_clean: { enabled, interval } })) {
      await refresh();
    }
  }

  function toggle(enabled: boolean) {
    if (enabled) {
      confirming = true;
    } else {
      void save(false, settings.interval);
    }
  }
</script>

<div class="space-y-3">
  <Card class="p-4 space-y-3">
    <div class="flex items-start justify-between gap-5 text-meta">
      <div class="min-w-0">
        <div class="text-body text-foreground">Clean automatically</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          Only while your Mac is plugged in and you have been away for 10 minutes. Deleted permanently; anything in use stays.
        </div>
        {#if settings.enabled}
          <div class="mt-2 flex items-center gap-2">
            <label for="automatic-clean-interval" class="text-muted-foreground">How often</label>
            <Select
              id="automatic-clean-interval"
              value={settings.interval}
              options={[{ value: 'daily', label: 'Daily' }, { value: 'weekly', label: 'Weekly' }] satisfies { value: AutomaticCleanInterval; label: string }[]}
              onchange={(interval) => void save(true, interval)}
            />
          </div>
        {/if}
      </div>
      {#key switchKey}
        <Switch
          checked={settings.enabled}
          disabled={status?.available === false}
          onchange={toggle}
          ariaLabel="Clean automatically"
        />
      {/key}
    </div>
    {#if status}
      <p class="text-caption text-muted-foreground" data-automatic-clean-summary>{automaticCleanSummary(status)}</p>
    {/if}
  </Card>
</div>

{#if confirming}
  <Dialog onCancel={cancel} size="md" tone="destructive" aria-labelledby="automatic-clean-confirm">
    <div class="space-y-4">
      <h2 id="automatic-clean-confirm" class="text-title">Clean automatically?</h2>
      <p class="text-meta text-muted-foreground">
        neati will permanently delete caches and what your project rules include, without asking each time. It runs {settings.interval === 'daily' ? 'once a day' : 'once a week'}, only while your Mac is plugged in and you are away, and tells you what went.
      </p>
      <div class="flex justify-end gap-2">
        <Button variant="ghost" size="sm" onclick={cancel}>Cancel</Button>
        <Button
          variant="destructive"
          size="sm"
          onclick={() => {
            confirming = false;
            void save(true, settings.interval);
          }}
        >
          Turn on
        </Button>
      </div>
    </div>
  </Dialog>
{/if}
