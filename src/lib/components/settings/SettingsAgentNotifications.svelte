<script lang="ts">
  import type { AgentNotificationPreferences } from '../../models/types';
  import { settingsStore } from '../../stores/settings.svelte';
  import { onMount } from 'svelte';
  import { agentWaitsStore } from '../../stores/agentWaits.svelte';
  import AgentConnectDialog from '../agents/AgentConnectDialog.svelte';
  import Button from '../Button.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import ToolLogo from '../ToolLogo.svelte';
  import Card from '../Card.svelte';
  import Switch from '../Switch.svelte';

  let settings = $derived(settingsStore.settings);

  onMount(() => void agentWaitsStore.loadTools());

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

<AgentConnectDialog />

<!-- Agent Activity Notifications -->
<div class="space-y-3">
  <div class="flex items-center justify-between">
    <h2 class="text-meta text-muted-foreground">
      Agent notifications
    </h2>
    
  </div>
  <Card class="px-4 py-0 divide-y divide-border">
    {#each agentWaitsStore.connectable as tool (tool.tool_id)}
      <div class="flex items-center gap-3 text-meta py-3.5">
        <ToolLogo names={[tool.tool_id, tool.display_name]} size={22} />
        <div class="min-w-0 flex-1">
          <div class="text-body text-foreground">{tool.display_name}</div>
          <div class="truncate text-meta text-muted-foreground">
            {#if !tool.integration_active}Cannot tell neati that it waits{:else if tool.tool_id === 'codex'}Connected. Type /hooks in Codex once to trust it.{:else}Connected{/if}
          </div>
        </div>
        {#if tool.integration_active}
          <Button variant="ghost" size="sm" disabled={agentWaitsStore.connecting} onclick={() => void agentWaitsStore.disconnect(tool)} aria-label={`Disconnect ${tool.display_name}`}>Disconnect</Button>
        {:else}
          <Button variant="outline" size="sm" disabled={agentWaitsStore.connecting} onclick={() => agentWaitsStore.ask([tool])} aria-label={`Connect ${tool.display_name}`}>Connect…</Button>
        {/if}
      </div>
    {/each}
    {#if agentWaitsStore.error}<InlineNotice plain variant="warning" message={agentWaitsStore.error} />{/if}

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
          <div class="text-meta text-muted-foreground">After working for half a minute or longer.</div>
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
