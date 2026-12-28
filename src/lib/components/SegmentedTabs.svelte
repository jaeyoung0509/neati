<script lang="ts">
  import type { IconComponent } from '../models/icons';
  import { handleSegmentedTabKeydown } from '../utils/segmentedTabs';

  interface TabItem {
    id: string;
    label: string;
    icon?: IconComponent;
    badge?: string | number;
    /** A closed tab stays visible and names why in `title`. */
    disabled?: boolean;
    title?: string;
  }

  interface Props {
    tabs: readonly TabItem[];
    activeTab: string;
    onSelect: (id: string) => void;
    ariaLabel?: string;
    panelId?: string;
    class?: string;
    /** `title` sits in the page's top band: plain words, no box. */
    appearance?: 'segmented' | 'title';
  }

  let {
    tabs,
    activeTab,
    onSelect,
    ariaLabel = "Navigation sections",
    panelId,
    class: className = "",
    appearance = 'segmented',
  }: Props = $props();

  const instanceId = $props.id();
  let tablist: HTMLDivElement;

</script>

<div
  bind:this={tablist}
  role="tablist"
  aria-label={ariaLabel}
  class="text-muted-foreground max-w-full {appearance === 'title' ? 'flex items-center gap-x-1 overflow-x-auto' : 'inline-flex items-center gap-0.5 rounded-[10px] bg-foreground/[0.06] p-[3px] overflow-x-auto'} {className}"
>
  {#each tabs as tab, index (tab.id)}
    {@const isSelected = activeTab === tab.id}
    <button
      type="button"
      id={instanceId + "-" + tab.id}
      role="tab"
      aria-selected={isSelected}
      aria-controls={panelId}
      tabindex={isSelected ? 0 : -1}
      disabled={tab.disabled}
      title={tab.title}
      onclick={() => onSelect(tab.id)}
      onkeydown={(event) => handleSegmentedTabKeydown(event, index, tabs, tablist, onSelect)}
      class="shrink-0 whitespace-nowrap inline-flex items-center gap-1.5 transition-[background-color,color,border-color] duration-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {appearance === 'title' ? 'h-7 rounded-lg px-2 text-body' : 'h-7 rounded-lg px-3 text-meta'} {isSelected
        ? `text-foreground ${appearance === 'segmented' ? 'bg-card shadow-sm dark:bg-foreground/10' : ''}`
        : appearance === 'title' ? 'text-muted-foreground hover:text-foreground' : 'text-muted-foreground hover:text-foreground'}"
    >
      {#if tab.icon}
        <tab.icon size={14} class={isSelected ? "text-foreground" : "text-muted-foreground"} />
      {/if}
      <span>{tab.label}</span>
      {#if tab.badge !== undefined}
        <span
          class="rounded-full bg-foreground/[0.06] px-1.5 text-caption font-medium tracking-normal text-muted-foreground"
        >
          {tab.badge}
        </span>
      {/if}
    </button>
  {/each}
</div>
