<script lang="ts">
  import { settingsStore } from '../../stores/settings.svelte';
  import Card from '../Card.svelte';
  import Select from '../Select.svelte';
  import Switch from '../Switch.svelte';

  /**
   * Disk alerts (#632): a notification when free space runs low, off by
   * default. The backend asks macOS for permission as part of the save.
   */
  const LIMITS = [10, 20, 50, 100];

  let enabled = $derived(settingsStore.settings.disk_alerts?.enabled ?? false);
  let limit = $derived(settingsStore.settings.disk_alerts?.below_gb ?? 20);
  // A limit set elsewhere stays visible instead of looking like another one.
  let options = $derived(
    [...new Set([...LIMITS, limit])].sort((a, b) => a - b).map((value) => ({ value, label: `${value} GB` }))
  );
  const save = (next: { enabled?: boolean; below_gb?: number }) =>
    void settingsStore.save({ disk_alerts: { enabled, below_gb: limit, ...next } });
</script>

<div class="space-y-3">
  <h2 class="text-meta text-muted-foreground">Disk space</h2>
  <Card class="p-4">
    <div class="flex items-start justify-between gap-5 text-meta">
      <div class="min-w-0">
        <div class="text-body text-foreground">Notify when the disk is nearly full</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          Once each time space runs low, with what is ready to clean. Nothing is removed.
        </div>
        {#if enabled}
          <div class="mt-2 flex items-center gap-2">
            <label for="disk-alert-limit" class="text-muted-foreground">When free space is under</label>
            <Select id="disk-alert-limit" value={limit} {options} onchange={(below_gb) => save({ below_gb })} />
          </div>
        {/if}
      </div>
      <Switch checked={enabled} onchange={(checked) => save({ enabled: checked })} ariaLabel="Notify when the disk is nearly full" />
    </div>
  </Card>
</div>
