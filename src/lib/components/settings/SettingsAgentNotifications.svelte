<script lang="ts">
  import type { AgentNotificationPreferences } from '../../models/types';
  import { settingsStore } from '../../stores/settings.svelte';
  import Badge from '../Badge.svelte';
  import Card from '../Card.svelte';
  import Switch from '../Switch.svelte';

  let settings = $derived(settingsStore.settings);

  function handleNotificationToggle(key: keyof AgentNotificationPreferences) {
    const current = settings.agent_notifications ?? {
      enabled: false,
      notify_on_turn_completed: true,
      notify_on_approval_or_input: true,
      notify_on_possibly_inactive: true,
      hide_project_basename: false,
      inactivity_threshold_minutes: 15,
    };
    const updated = {
      ...current,
      [key]: !current[key],
    };
    settingsStore.save({ agent_notifications: updated });
  }

  function handleThresholdChange(minutes: number) {
    const current = settings.agent_notifications ?? {
      enabled: false,
      notify_on_turn_completed: true,
      notify_on_approval_or_input: true,
      notify_on_possibly_inactive: true,
      hide_project_basename: false,
      inactivity_threshold_minutes: 15,
    };
    const updated = {
      ...current,
      inactivity_threshold_minutes: Math.max(5, Math.min(120, minutes)),
    };
    settingsStore.save({ agent_notifications: updated });
  }

</script>

<!-- Agent Activity Notifications -->
<div class="space-y-3">
  <div class="flex items-center justify-between">
    <h2 class="text-meta text-muted-foreground">
      Agent notifications
    </h2>
    
  </div>
  <Card class="px-4 py-0 divide-y divide-border">
    <!-- Master toggle -->
    <div class="flex items-center justify-between text-meta py-3.5">
      <div>
        <div class="text-body text-foreground">Notify about agents</div>
        <div class="text-meta text-muted-foreground">Only on this Mac. Your prompts never appear.</div>
      </div>
      <Switch
        checked={settings.agent_notifications?.enabled ?? false}
        onchange={() => handleNotificationToggle('enabled')}
        ariaLabel="Notify about agents"
      />
    </div>

    {#if settings.agent_notifications?.enabled}
      <!-- Turn completed -->
      <div class="flex items-center justify-between text-meta py-3.5">
        <div>
          <div class="text-body text-foreground">Finished a turn</div>
          <div class="text-meta text-muted-foreground">The agent has answered.</div>
        </div>
        <Switch
          checked={settings.agent_notifications?.notify_on_turn_completed ?? true}
          onchange={() => handleNotificationToggle('notify_on_turn_completed')}
          ariaLabel="Notify when an agent finished a turn"
        />
      </div>

      <!-- Approval or input needed -->
      <div class="flex items-center justify-between text-meta py-3.5">
        <div>
          <div class="text-body text-foreground">Waiting for you</div>
          <div class="text-meta text-muted-foreground">It asked a question or needs permission.</div>
        </div>
        <Switch
          checked={settings.agent_notifications?.notify_on_approval_or_input ?? true}
          onchange={() => handleNotificationToggle('notify_on_approval_or_input')}
          ariaLabel="Notify when an agent waits for you"
        />
      </div>

      <!-- Possibly inactive -->
      <div class="flex items-center justify-between text-meta py-3.5">
        <div>
          <div class="text-body text-foreground">Gone quiet</div>
          <div class="text-meta text-muted-foreground">It is running, but nothing has happened for a while.</div>
        </div>
        <Switch
          checked={settings.agent_notifications?.notify_on_possibly_inactive ?? true}
          onchange={() => handleNotificationToggle('notify_on_possibly_inactive')}
          ariaLabel="Notify when an agent went quiet"
        />
      </div>

      <!-- Hide project basename -->
      <div class="flex items-center justify-between text-meta py-3.5">
        <div>
          <div class="text-body text-foreground">Hide project names</div>
          <div class="text-meta text-muted-foreground">Says “an active project” instead of the folder name.</div>
        </div>
        <Switch
          checked={settings.agent_notifications?.hide_project_basename ?? false}
          onchange={() => handleNotificationToggle('hide_project_basename')}
          ariaLabel="Hide project names"
        />
      </div>

      <!-- Inactivity threshold slider -->
      <div class="text-meta pt-3 space-y-2">
        <div class="flex items-center justify-between">
          <span class="text-body text-foreground">Quiet for</span>
          <span class="tabular-nums text-muted-foreground">{settings.agent_notifications?.inactivity_threshold_minutes ?? 15} minutes</span>
        </div>
        <input
          type="range"
          min="5"
          max="60"
          step="5"
          value={settings.agent_notifications?.inactivity_threshold_minutes ?? 15}
          oninput={(e) => handleThresholdChange(Number((e.target as HTMLInputElement).value))}
          class="w-full h-1.5 bg-secondary rounded-lg appearance-none cursor-pointer accent-control"
        />
      </div>
    {/if}
  </Card>
</div>
