<script lang="ts">
  import { settingsStore } from '../../stores/settings.svelte';
  import Card from '../Card.svelte';
  import Switch from '../Switch.svelte';

  /**
   * Usage alerts (#536): notifications from the AI usage neati already
   * collected, off by default. Turning them on asks macOS for notification
   * permission; the backend does that as part of the save.
   */
  let enabled = $derived(settingsStore.settings.usage_alerts ?? false);
</script>

<div class="space-y-3">
  <div>
    <h3 class="text-meta font-semibold text-muted-foreground tracking-normal">Usage alerts</h3>
    <p class="text-meta text-muted-foreground mt-1">
      Uses only the usage neati already collected. It never checks a provider by itself, so alerts follow your last
      refresh.
    </p>
  </div>
  <Card class="p-4 bg-card">
    <div class="flex items-start justify-between gap-5 text-meta">
      <div class="min-w-0">
        <div class="font-medium text-foreground">Notify about AI usage</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          When a usage window reaches 90%, when a limit you nearly used resets, and when a free limit reset expires
          within a day.
        </div>
      </div>
      <Switch
        checked={enabled}
        onchange={(checked) => void settingsStore.save({ usage_alerts: checked })}
        ariaLabel="Notify about AI usage"
      />
    </div>
  </Card>
</div>
