<script lang="ts">
  import { cleanReportStore } from '../../stores/cleanReport.svelte';
  import { shownGroups } from '../../utils/cleanReport';
  import { countLabel, formatBytes, shortNames } from '../../utils/format';
  import StatusMark from '../StatusMark.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /**
   * What the last Clean did, on the page that shows it (#628). The headline
   * says how much; this says what stayed and why, and folds the rest away.
   * `lead` is for a page whose headline is its own name.
   */
  let { lead = false }: { lead?: boolean } = $props();

  let view = $derived(cleanReportStore.view);
  let groups = $derived(shownGroups(view?.removed ?? []));
  const focusRing = 'rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
</script>

{#if view}
  <section class="enter-reveal space-y-3 text-body" aria-label="Last cleanup" data-clean-report>
    {#if lead && (view.removedBytes !== null || view.headline)}
      <div>
        <h2 class="text-title tabular-nums">{view.removedBytes !== null ? `${formatBytes(view.removedBytes)} cleaned up` : view.headline}</h2>
        {#if view.sentence}<p class="text-muted-foreground">{view.sentence}</p>{/if}
      </div>
    {/if}

    {#if view.keptCount > 0}
      <div class="rows border-y border-border" data-clean-kept>
        <p class="py-2.5"><StatusMark class="mr-2" />{countLabel(view.keptCount, 'item was', 'items were')} not fully removed</p>
        {#each view.kept as group (group.reason)}
          <div class="py-2.5">
            <p class="break-words">{group.reason}</p>
            {#if group.names.length > 0}<p class="text-meta break-words text-muted-foreground">{shortNames(group.names)}</p>{/if}
            {#if group.details.length > 0 || group.names.length > 3}
              <details class="mt-1 text-meta text-muted-foreground">
                <summary class="{focusRing} w-fit pr-2">Details</summary>
                <ul class="mt-1 space-y-1">
                  {#each group.details as detail (detail.id)}<li class="break-all">{detail.text}</li>
                  {:else}{#each group.names as name, index (index)}<li class="break-words">{name}</li>{/each}{/each}
                </ul>
              </details>
            {/if}
          </div>
        {/each}
      </div>
    {/if}

    {#if groups.length > 0}
      <details data-clean-removed>
        <summary class="{focusRing} w-fit pr-2 text-muted-foreground hover:text-foreground">What was removed</summary>
        <p class="mt-1.5 text-meta text-muted-foreground">Permanently removed. Nothing went to the Trash.</p>
        <div class="rows mt-2 border-y border-border">
          {#each groups as group (group.label)}
            <details>
              <summary class="{focusRing} flex min-h-11 items-center gap-3 py-1.5 before:shrink-0">
                {#if group.names.length > 0}<ToolLogo names={group.names} app={group.app} size={20} />{:else}<span class="w-5 shrink-0"></span>{/if}
                <span class="min-w-0 flex-1 truncate">{group.label}</span>
                <span class="shrink-0 text-meta tabular-nums text-muted-foreground">{countLabel(group.items.length, 'item')}</span>
                <span class="w-24 shrink-0 text-right tabular-nums">{group.bytes > 0 ? `${group.atLeast ? '≥ ' : ''}${formatBytes(group.bytes)}` : 'Not measured'}</span>
              </summary>
              <ul class="space-y-1.5 pt-0.5 pb-3 pl-16 text-meta text-muted-foreground">
                {#each group.items as item (item.id)}
                  <li>
                    <span class="flex items-baseline justify-between gap-3">
                      <span class="min-w-0 break-words">{item.name}</span>
                      {#if item.bytes !== null}<span class="shrink-0 tabular-nums">{item.bytes > 0 ? formatBytes(item.bytes) : 'Not measured'}</span>{/if}
                    </span>
                    {#if item.note}<span class="block text-caption">{item.note}</span>{/if}
                  </li>
                {/each}
              </ul>
            </details>
          {/each}
        </div>
        <div class="mt-2 space-y-1 text-meta text-muted-foreground">
          {#if view.leftFiles}<p>Some files inside these were left alone. Open a row to see where.</p>{/if}
          {#if view.goneCount > 0}<p>{countLabel(view.goneCount, 'item was', 'items were')} already gone.</p>{/if}
          {#if view.freeChange !== null}
            <p>Free space on this Mac changed by {view.freeChange > 0 ? '+' : view.freeChange < 0 ? '−' : ''}{formatBytes(Math.abs(view.freeChange))} while caches were cleaned. Other activity affects this too.</p>
          {/if}
        </div>
      </details>
    {/if}
  </section>
{/if}
