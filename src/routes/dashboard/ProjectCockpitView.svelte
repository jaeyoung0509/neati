<script lang="ts">
  import { settingsPageStore } from '../../lib/stores/settingsPage.svelte';
  import { onMount } from 'svelte';
  import { RotateCw } from '@lucide/svelte';
  import { agentActivityStore } from '../../lib/stores/agentActivity.svelte';
  import { usageHeadline } from '../../lib/utils/usageAccounts';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import ProjectsPanel from '../../lib/components/ai-activity/ProjectsPanel.svelte';
  import UsagePanel from '../../lib/components/ai-activity/UsagePanel.svelte';
  import {
    AI_ACTIVITY_TAB_ORDER,
    nextAiActivityTab,
    type AiActivitySubTab,
  } from '../../lib/utils/aiActivityTabs';
  import ProjectDetailPanel from './ProjectDetailPanel.svelte';

  interface Props {
    onNavigateTab?: (tab: string) => void;
  }

  const tabLabels: Record<AiActivitySubTab, string> = {
    usage: 'Usage',
    projects: 'Workspaces',
  };

  let { onNavigateTab }: Props = $props();
  let activeSubTab = $state<AiActivitySubTab>('usage');
  let isMounted = $state(false);
  let selectedProject = $derived(agentActivityStore.selectedProject);
  let selectedProjectIntent = $derived(agentActivityStore.selectedProjectId !== null);
  let visibleSubTab = $derived<AiActivitySubTab>(
    selectedProject || selectedProjectIntent ? 'projects' : activeSubTab
  );
  let activeTabLabel = $derived(tabLabels[visibleSubTab]);
  let activeTabLoading = $derived(
    visibleSubTab === 'usage'
      ? usageStore.isLoading
      : agentActivityStore.isLoading
  );

  let headline = $derived(usageHeadline(usageStore.providers));

  const loadedTabs = new Set<AiActivitySubTab>();
  const loadingTabs = new Set<AiActivitySubTab>();

  onMount(() => {
    isMounted = true;
    void loadTab(visibleSubTab);
    return () => {
      isMounted = false;
    };
  });

  $effect(() => {
    const tab = visibleSubTab;
    if (isMounted) void loadTab(tab);
  });

  async function loadTab(tab: AiActivitySubTab) {
    if (loadedTabs.has(tab) || loadingTabs.has(tab)) return;
    loadingTabs.add(tab);

    try {
      if (tab === 'usage') {
        await usageStore.refreshIfStale();
      } else {
        // An already observed snapshot is the agent-activity cache. Refresh only on first load.
        if (!agentActivityStore.snapshot) await agentActivityStore.refresh();
      }
      loadedTabs.add(tab);
    } finally {
      loadingTabs.delete(tab);
    }
  }

  async function handleRefreshActive() {
    const tab = visibleSubTab;
    if (tab === 'usage') {
      await usageStore.refresh(true);
    } else {
      await agentActivityStore.refresh(true);
    }
  }

  function tabId(tab: AiActivitySubTab) {
    return `ai-activity-tab-${tab}`;
  }

  function panelId(tab: AiActivitySubTab) {
    return `ai-activity-panel-${tab}`;
  }

  function selectSubTab(tab: AiActivitySubTab) {
    if (tab !== 'projects' && (selectedProject || selectedProjectIntent)) {
      agentActivityStore.selectProject(null);
    }
    activeSubTab = tab;
  }

  function handleTabKeydown(event: KeyboardEvent, currentTab: AiActivitySubTab) {
    const nextTab = nextAiActivityTab(currentTab, event.key);
    if (!nextTab) return;

    event.preventDefault();
    selectSubTab(nextTab);
    queueMicrotask(() => document.getElementById(tabId(nextTab))?.focus());
  }

  function handleBackToProjects() {
    agentActivityStore.selectProject(null);
    activeSubTab = 'projects';
  }
</script>

<div class="space-y-6">
  <PageHeader
    title={visibleSubTab === 'usage' ? headline.title : 'Workspaces'}
    subtitle={visibleSubTab === 'usage' ? headline.detail : 'Projects your coding agents worked in on this Mac.'}
  >
    {#snippet actions()}
      <Button
        variant="ghost"
        size="sm"
        motion="paint"
        disabled={activeTabLoading}
        aria-label={`Refresh ${activeTabLabel.toLowerCase()}`}
        title={`Refresh ${activeTabLabel.toLowerCase()}`}
        onclick={handleRefreshActive}
      >
        <LoadingActionContent busy={activeTabLoading} busyLabel="Refreshing…">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Refresh
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  <div
    role="tablist"
    aria-orientation="horizontal"
    aria-label="AI Activity sections"
    class="inline-flex max-w-full items-center gap-0.5 overflow-x-auto rounded-[10px] bg-foreground/[0.06] p-[3px]"
  >
    {#each AI_ACTIVITY_TAB_ORDER as tab}
      {@const isSelected = visibleSubTab === tab}
      <button
        type="button"
        id={tabId(tab)}
        role="tab"
        aria-selected={isSelected}
        aria-controls={panelId(tab)}
        tabindex={isSelected ? 0 : -1}
        class="h-7 shrink-0 rounded-lg px-3 text-meta transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {isSelected
          ? 'bg-card text-foreground shadow-sm dark:bg-foreground/10'
          : 'text-muted-foreground hover:text-foreground'}"
        onclick={() => selectSubTab(tab)}
        onkeydown={(event) => handleTabKeydown(event, tab)}
      >
        {tabLabels[tab]}
      </button>
    {/each}
  </div>

  {#if selectedProject}
    <div
      id="ai-activity-panel-projects"
      role="tabpanel"
      aria-labelledby="ai-activity-tab-projects"
      tabindex="0"
      class="outline-none focus-visible:ring-1 focus-visible:ring-ring"
    >
      <ProjectDetailPanel
        project={selectedProject}
        onBack={handleBackToProjects}
        onNavigateTab={onNavigateTab}
      />
    </div>
  {:else if visibleSubTab === 'usage'}
    <UsagePanel />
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
