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
    <h2 class="text-meta text-muted-foreground">Usage alerts</h2>
    <p class="text-meta text-muted-foreground mt-1">
      Based on the last time neati read your usage. It does not check by itself.
    </p>
  </div>
  <Card class="p-4">
    <div class="flex items-start justify-between gap-5 text-meta">
      <div class="min-w-0">
        <div class="text-body text-foreground">Notify about usage</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          At 90% of a limit, when it resets, and before a free reset expires.
        </div>
      </div>
      <Switch
        checked={enabled}
        onchange={(checked) => void settingsStore.save({ usage_alerts: checked })}
        ariaLabel="Notify about usage"
      />
    </div>
  </Card>
</div>
