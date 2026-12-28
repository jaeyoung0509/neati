<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { AgentSession } from '../../models/types';
  import { agentActivityStore } from '../../stores/agentActivity.svelte';
  import { SessionStopStore } from '../../stores/sessionStop.svelte';
  import { attentionBadge, evidenceBadge, sessionDuration, statusBadge } from '../../utils/agentSessionLabels';
  import { platformCapabilitiesStore } from '../../stores/platformCapabilities.svelte';
  import { formatBytes } from '../../utils/format';
  import Badge from '../Badge.svelte';
  import Button from '../Button.svelte';
  import EmptyState from '../EmptyState.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import ToolLogo from '../ToolLogo.svelte';
  import LoadingState from '../LoadingState.svelte';

  let snapshot = $derived(agentActivityStore.snapshot);
  let isWindows = $derived(platformCapabilitiesStore.capabilities?.platform === 'windows');
  const stops = new SessionStopStore({
    stop: (sessionId, leaseId) => agentActivityStore.stopSession(sessionId, leaseId),
    forcedStop: () => isWindows,
  });
  onDestroy(() => stops.dispose());

  function selectProject(id: string) {
    agentActivityStore.selectProject(id);
  }
</script>

{#snippet sessionRow(session: AgentSession, stoppable: boolean)}
  {@const status = statusBadge(session.status)}
  {@const evidence = evidenceBadge(session.evidence)}
  {@const attention = attentionBadge(session.attention_reason)}
  <li class="row">
    <ToolLogo names={[session.tool_name]} size={20} />
    <div class="min-w-0 flex-1">
      <p class="flex flex-wrap items-center gap-x-3">
        {session.tool_name}
        <Badge variant={status.variant}>{status.label}</Badge>
        <Badge variant={evidence.variant}>{evidence.label}</Badge>
        {#if attention}<Badge variant={attention.variant}>{attention.label}</Badge>{/if}
      </p>
      <p class="truncate text-meta text-muted-foreground">{session.detail}</p>
    </div>
    <span class="shrink-0 text-meta tabular-nums text-muted-foreground">{sessionDuration(session.elapsed_seconds)}</span>
    {#if stoppable && session.can_stop}
      <span class="row-tools">
        <Button
          variant="ghost"
          size="sm"
          class="danger"
          disabled={stops.isStopping(session.id)}
          onclick={() => stops.stop(session)}
          title={isWindows ? 'Request forced stop of agent process (Windows)' : 'Send graceful SIGTERM to agent process'}
        >{stops.isStopping(session.id) ? 'Stopping…' : 'Stop'}</Button>
      </span>
    {/if}
  </li>
{/snippet}

<div
  id="ai-activity-panel-projects"
  role="tabpanel"
  aria-labelledby="ai-activity-tab-projects"
  tabindex="0"
  class="space-y-6 outline-none focus-visible:ring-1 focus-visible:ring-ring"
>
  {#if agentActivityStore.error}
    <InlineNotice variant="destructive" title="Projects could not be refreshed" message={`${snapshot ? 'The last reading is still shown. ' : ''}${agentActivityStore.error}`} />
  {/if}

  {#if !snapshot && agentActivityStore.isLoading}
    <LoadingState message="Looking for running agents…" />
  {:else if snapshot}
    {#if snapshot.partial_errors.length > 0}
      <InlineNotice variant="warning" title="Some of this is missing" message={snapshot.partial_errors.join(' · ')} />
    {/if}

    {#if snapshot.projects.length === 0 && snapshot.unassigned_sessions.length === 0}
      <EmptyState
        title="No active agent sessions"
        description="Start Claude Code, Codex, Cursor, Grok, Copilot, Antigravity or OpenCode inside a project. neati looks at local processes only and never reads prompts, transcripts or credentials."
      />
    {:else}
      <p class="text-meta text-muted-foreground" aria-label="Project activity summary">
        {snapshot.projects.length} {snapshot.projects.length === 1 ? 'project' : 'projects'} · {agentActivityStore.activeSessionCount} {agentActivityStore.activeSessionCount === 1 ? 'session' : 'sessions'} running{agentActivityStore.attentionSessionCount > 0 ? ` · ${agentActivityStore.attentionSessionCount} waiting for you` : ''}{snapshot.quality === 'fresh' ? '' : ` · ${snapshot.quality} reading`}
      </p>
      <div class="space-y-7" role="region" aria-label="Canonical projects">
        {#each snapshot.projects as project (project.identity.id)}
          <section>
            <button
              type="button"
              class="block w-full rounded-md border-b border-border pb-2.5 text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              aria-label={`Open project ${project.identity.display_name}`}
              onclick={() => selectProject(project.identity.id)}
            >
              <span class="flex flex-wrap items-baseline gap-x-3">
                <span class="text-title">{project.identity.display_name}</span>
                {#if project.identity.branch}<span class="text-meta text-muted-foreground">{project.identity.branch}</span>{/if}
                {#if project.identity.is_worktree}<Badge variant="outline">Worktree</Badge>{/if}
                {#if project.identity.is_detached}<Badge variant="warning">Detached</Badge>{/if}
                {#if project.identity.is_dirty}<Badge variant="warning">Modified</Badge>{/if}
              </span>
              <span class="block truncate text-meta text-muted-foreground">
                {project.identity.display_path || project.identity.location_hint}{project.dev_ports.length > 0 ? ` · ${project.dev_ports.map((port) => `:${port}`).join(', ')}` : ''}{project.artifact_size_bytes ? ` · ${formatBytes(project.artifact_size_bytes)}` : ''}
              </span>
            </button>
            {#if project.sessions.length > 0}
              <ul class="rows">{#each project.sessions as session (session.id)}{@render sessionRow(session, false)}{/each}</ul>
            {/if}
          </section>
        {/each}
      </div>
    {/if}

    {#if snapshot.unassigned_sessions.length > 0}
      <section aria-labelledby="unassigned-heading">
        <h3 id="unassigned-heading" class="text-title">Without a project</h3>
        <p class="pb-2.5 text-meta text-muted-foreground">These are verified agents, but neati could not tell which repository they work in.</p>
        <ul class="rows border-y border-border">{#each snapshot.unassigned_sessions as session (session.id)}{@render sessionRow(session, true)}{/each}</ul>
      </section>
    {/if}
  {:else}
    <EmptyState title="Not read yet" description="Projects and running agents appear after the first refresh." />
  {/if}

  {#if stops.feedback}<p role="status" class="text-meta">{stops.feedback}</p>{/if}
</div>
