<script lang="ts">
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import { onDestroy } from 'svelte';
  import { ArrowLeft, FolderOpen, RotateCw, Terminal } from '@lucide/svelte';
  import type { ProjectContext } from '../../lib/models/types';
  import { agentActivityStore } from '../../lib/stores/agentActivity.svelte';
  import { SessionStopStore } from '../../lib/stores/sessionStop.svelte';
  import { attentionBadge, evidenceBadge, sessionDuration, statusBadge } from '../../lib/utils/agentSessionLabels';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { tauriShowInFileManager } from '../../lib/utils/tauri';
  import Badge from '../../lib/components/Badge.svelte';
  import Button from '../../lib/components/Button.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';

  interface Props {
    project: ProjectContext;
    onBack: () => void;
    onNavigateTab?: (tab: string) => void;
  }

  let { project, onBack, onNavigateTab }: Props = $props();
  let isWindows = $derived(platformCapabilitiesStore.capabilities?.platform === 'windows');
  const stops = new SessionStopStore({
    stop: (sessionId, leaseId) => agentActivityStore.stopSession(sessionId, leaseId),
    forcedStop: () => isWindows,
  });
  onDestroy(() => stops.dispose());
  let revealError = $state<string | null>(null);

  let facts = $derived([
    project.identity.branch ?? (project.identity.is_detached ? 'No branch' : null),
    project.identity.is_worktree ? 'Worktree' : null,
    project.identity.is_dirty ? 'Uncommitted changes' : null,
    project.identity.display_path,
  ].filter(Boolean).join(' · '));

  function handleShowInFileManager(path: string) {
    revealError = null;
    void runReveal(() => tauriShowInFileManager(path), (message) => (revealError = message));
  }

  function handleOpenInTerminal() {
    void agentActivityStore.openProjectInTerminal(project.identity.id);
  }
</script>

<div class="space-y-6">
  <PageHeader title={project.identity.display_name} subtitle={facts} working={project.sessions.length > 0}>
    {#snippet actions()}
      <Button variant="ghost" size="sm" onclick={onBack} aria-label="Back to Projects"><ArrowLeft size={14} strokeWidth={1.6} aria-hidden="true" />Back</Button>
      <Button variant="ghost" size="sm" disabled={agentActivityStore.isLoading} onclick={() => agentActivityStore.refresh(true)} aria-label="Refresh project activity">
        <LoadingActionContent busy={agentActivityStore.isLoading} busyLabel="Refreshing…"><RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Refresh</LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if stops.feedback}<InlineNotice variant="info" message={stops.feedback} />{/if}
  {#if revealError}<InlineNotice variant="destructive" message={revealError} />{/if}

  <div class="flex flex-wrap gap-2">
    <Button variant="secondary" size="sm" onclick={handleOpenInTerminal}><Terminal size={14} strokeWidth={1.6} aria-hidden="true" />Open in Terminal</Button>
    <Button variant="ghost" size="sm" disabled={!canReveal()} title={canReveal() ? undefined : revealUnavailableReason()} onclick={() => handleShowInFileManager(project.identity.display_path)}>
      <FolderOpen size={14} strokeWidth={1.6} aria-hidden="true" />{platformContextStore.revealLabel}
    </Button>
  </div>

  <section aria-labelledby="project-sessions">
    <h2 id="project-sessions" class="border-b border-border pb-2.5 text-title">Agents working here</h2>
    {#if project.sessions.length === 0}
      <p class="py-6 text-meta text-muted-foreground">No agent is running in this project.</p>
    {:else}
      <ul class="rows">
        {#each project.sessions as session (session.id)}
          {@const status = statusBadge(session.status)}
          {@const evidence = evidenceBadge(session.evidence)}
          {@const attention = attentionBadge(session.attention_reason)}
          <li class="row">
            <ToolLogo names={[session.tool_name]} size={22} />
            <div class="min-w-0 flex-1">
              <p class="flex flex-wrap items-center gap-x-3"><span>{session.tool_name}</span><Badge variant={status.variant}>{status.label}</Badge>{#if attention}<Badge variant={attention.variant}>{attention.label}</Badge>{/if}</p>
              <p class="truncate text-meta text-muted-foreground" title={session.detail}>{sessionDuration(session.elapsed_seconds)} · {session.cpu_percent?.toFixed(1) ?? '0.0'}% CPU · {evidence.label}</p>
            </div>
            <span class="shrink-0 text-muted-foreground tabular-nums">{formatBytes(session.memory_bytes)}</span>
            <span class="row-tools w-[84px] justify-end">
              {#if session.can_stop}
                <Button variant="ghost" size="sm" class="danger" disabled={stops.isStopping(session.id)} onclick={() => stops.stop(session)} title={isWindows ? 'Ends the agent by force' : 'Asks the agent to exit'} aria-label={`Stop ${session.tool_name}`}>
                  <LoadingActionContent busy={stops.isStopping(session.id)} busyLabel="" word="working">Stop</LoadingActionContent>
                </Button>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if project.dev_ports.length > 0 || project.artifact_size_bytes}
    <section class="rows border-y border-border" aria-label="What it left behind">
      {#if project.dev_ports.length > 0}
        <div class="row">
          <p class="min-w-0 flex-1">{project.dev_ports.length === 1 ? 'A port' : `${project.dev_ports.length} ports`} in use<span class="block text-meta text-muted-foreground tabular-nums">{project.dev_ports.join(', ')}</span></p>
          {#if onNavigateTab}<Button variant="ghost" size="sm" onclick={() => onNavigateTab?.('development_servers')}>Open Ports</Button>{/if}
        </div>
      {/if}
      {#if project.artifact_size_bytes}
        <div class="row">
          <p class="min-w-0 flex-1">{formatBytes(project.artifact_size_bytes)} of build output<span class="block text-meta text-muted-foreground">Dependencies, build caches and test output</span></p>
          {#if onNavigateTab}<Button variant="ghost" size="sm" onclick={() => onNavigateTab?.('developer-artifacts')}>Open Projects</Button>{/if}
        </div>
      {/if}
    </section>
  {/if}
</div>
