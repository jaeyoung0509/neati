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
    appearance?: 'segmented' | 'underline';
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
  class="text-muted-foreground max-w-full {appearance === 'underline' ? 'section-tabs flex flex-wrap items-center gap-x-4 border-b border-border' : 'inline-flex items-center gap-1 p-1 rounded-lg border border-border bg-card overflow-x-auto'} {className}"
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
      class="shrink-0 whitespace-nowrap inline-flex h-8 items-center gap-1.5 px-3 rounded-md text-meta font-medium transition-[background-color,color,border-color] duration-fast focus-visible:outline-none {appearance === 'underline' ? 'section-tab' : 'focus-visible:ring-2 focus-visible:ring-ring'} {isSelected
        ? "bg-accent text-foreground font-semibold"
        : "text-muted-foreground hover:text-foreground hover:bg-secondary"}"
    >
      {#if tab.icon}
        <tab.icon size={14} class={isSelected ? "text-foreground" : "text-muted-foreground"} />
      {/if}
      <span class="tab-label" data-label={tab.label}>{tab.label}</span>
      {#if tab.badge !== undefined}
        <span
          class="rounded border border-border px-1 text-caption font-normal text-muted-foreground"
        >
          {tab.badge}
        </span>
      {/if}
    </button>
  {/each}
</div>

<style>
  /* The bold width is always reserved, so selecting a tab moves no neighbour (#568). */
  .tab-label { display: inline-grid; }
  .tab-label::after {
    content: attr(data-label) / '';
    height: 0;
    overflow: hidden;
    visibility: hidden;
    font-weight: 600;
  }
  .section-tabs { row-gap: 4px; }
  .section-tab {
    height: 40px;
    padding: 0 2px;
    border-radius: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    cursor: pointer;
  }
  .section-tab[aria-selected='true'] {
    color: hsl(var(--primary));
    border-bottom-color: hsl(var(--primary));
  }
  .section-tab:focus-visible {
    outline: 2px solid hsl(var(--ring));
    outline-offset: -2px;
    border-radius: var(--radius-sm);
  }
</style>
