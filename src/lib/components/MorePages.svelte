<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
  import { pagesListedUnder } from '../utils/dashboardNavigation';

  /**
   * The pages that open from a tab, one plain line each: the name and what it
   * is for. They stay out of the tab strip because few people need them daily.
   */
  interface Props {
    /** The tab route the pages belong to. */
    tab: string;
    /** Says how the pages relate to the list above them. */
    heading?: string;
    onOpen: (route: string) => void;
    /** Why a page cannot open here, when it cannot. */
    closedReason: (route: string) => string | undefined;
  }

  let { tab, heading, onOpen, closedReason }: Props = $props();
  let pages = $derived(pagesListedUnder(tab));
</script>

{#if pages.length > 0}
  <nav aria-label="More pages">
    {#if heading}<h2 class="pb-2 text-meta text-muted-foreground">{heading}</h2>{/if}
    <div class="rows border-y border-border">
      {#each pages as page (page.route)}
        {@const reason = closedReason(page.route)}
        <button
          type="button"
          class="row group w-full rounded-md text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-45"
          data-page={page.route}
          disabled={!!reason}
          onclick={() => onOpen(page.route)}
        >
          <span class="min-w-0 flex-1">
            <span class="block text-body">{page.label}</span>
            <span class="block text-meta text-muted-foreground">{reason ?? page.note}</span>
          </span>
          <ChevronRight size={16} strokeWidth={1.6} class="shrink-0 text-muted-foreground transition-transform duration-fast group-hover:translate-x-0.5" aria-hidden="true" />
        </button>
      {/each}
    </div>
  </nav>
{/if}
