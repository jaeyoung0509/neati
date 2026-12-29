<script lang="ts">
  import { settingsPageStore } from '../../lib/stores/settingsPage.svelte';
  import { onMount, untrack, type Snippet } from 'svelte';
  import { RotateCw } from '@lucide/svelte';
  import { agentActivityStore } from '../../lib/stores/agentActivity.svelte';
  import { usageHeadline } from '../../lib/utils/usageAccounts';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import ProjectsPanel from '../../lib/components/ai-activity/ProjectsPanel.svelte';
  import UsagePanel from '../../lib/components/ai-activity/UsagePanel.svelte';
  import ProjectDetailPanel from './ProjectDetailPanel.svelte';

  interface Props {
    /** Workspaces is its own page under Usage (#606). */
    page?: 'usage' | 'workspaces';
    onNavigateTab?: (tab: string) => void;
    /** The pages that open from Usage, after the accounts. */
    more?: Snippet;
  }

  let { page = 'usage', onNavigateTab, more }: Props = $props();
  let selectedProject = $derived(page === 'workspaces' ? agentActivityStore.selectedProject : null);
  let loading = $derived(page === 'usage' ? usageStore.isLoading : agentActivityStore.isLoading);
  let headline = $derived(usageHeadline(usageStore.providers));

  onMount(() => untrack(() => {
    if (page === 'usage') void usageStore.refreshIfStale();
    // An already observed snapshot is the agent-activity cache.
    else if (!agentActivityStore.snapshot) void agentActivityStore.refresh();
  }));

  function refresh() {
    void (page === 'usage' ? usageStore.refresh(true) : agentActivityStore.refresh(true));
  }
</script>

{#if selectedProject}
  <ProjectDetailPanel project={selectedProject} {onNavigateTab} />
{:else}
  <div class="space-y-6">
    <PageHeader
      title={page === 'usage' ? headline.title : 'Workspaces'}
      subtitle={page === 'usage' ? headline.detail : 'Projects your coding agents worked in on this Mac.'}
    >
      {#snippet actions()}
        <Button
          variant="ghost"
          size="sm"
          motion="paint"
          disabled={loading}
          aria-label={`Refresh ${page}`}
          title={`Refresh ${page}`}
          onclick={refresh}
        >
          <LoadingActionContent busy={loading} busyLabel="Refreshing…">
            <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Refresh
          </LoadingActionContent>
        </Button>
      {/snippet}
    </PageHeader>

    {#if page === 'usage'}
      <UsagePanel />
      {@render more?.()}
    {:else}
      <ProjectsPanel />
    {/if}

    {#if onNavigateTab}
      <p class="text-meta text-muted-foreground">
        Missing a tool?
        <button type="button" class="link" onclick={() => { settingsPageStore.current = 'diagnostics'; onNavigateTab('settings'); }}>
          Check tool detection in Settings → Diagnostics.
        </button>
      </p>
    {/if}
  </div>
{/if}
