<script lang="ts">
  import { onMount } from 'svelte';
  import type { AgentLeftover } from '../models/types';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import { agentLeftoversStore as leftovers } from '../stores/agentLeftovers.svelte';
  import { LEFTOVER_HOLD_LABELS, leftoverName, stopSummary } from '../utils/agentAftermath';
  import { formatBytes, formatProcessAge } from '../utils/format';
  import Button from './Button.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /** Processes that agent sessions started and left running after they ended (#593). */
  onMount(() => {
    void leftovers.load();
  });

  let summary = $derived(leftovers.result ? stopSummary(leftovers.result) : null);
  let askedBytes = $derived(leftovers.asked?.reduce((sum, item) => sum + item.memory_bytes, 0) ?? 0);
</script>

{#snippet facts(item: AgentLeftover)}
  <ToolLogo names={[leftoverName(item), item.name]} size={20} />
  <div class="min-w-0 flex-1">
    <p class="truncate">{leftoverName(item)}{#if item.folder}<span class="text-muted-foreground">{' '}in {item.folder}</span>{/if}</p>
    <p class="truncate text-meta text-muted-foreground" title={`${item.name} · PID ${item.pid}`}>
      {item.hold ? LEFTOVER_HOLD_LABELS[item.hold] : item.kind === 'probable_mcp_server' ? 'Probably an MCP server' : 'Started by an agent that has ended'} · {formatProcessAge(item.started_at)}{item.process_count > 1 ? ` · ${item.process_count} processes` : ''}
    </p>
  </div>
  <span class="shrink-0 text-muted-foreground tabular-nums">{formatBytes(item.memory_bytes)}</span>
{/snippet}

{#if leftovers.error}<InlineNotice variant="destructive" message={leftovers.error} onDismiss={() => (leftovers.error = null)} />{/if}
{#if summary}<InlineNotice variant={summary.ok ? 'success' : 'warning'} message={summary.text} onDismiss={() => (leftovers.result = null)} />{/if}

{#if leftovers.items.length > 0}
  <section aria-labelledby="leftovers-title">
    <header class="flex items-end justify-between gap-3 border-b border-border pb-2">
      <h2 id="leftovers-title" class="text-title">Left running by agents</h2>
      {#if leftovers.stoppable.length > 1}
        <Button variant="secondary" size="sm" disabled={leftovers.stopping} onclick={() => leftovers.ask(leftovers.stoppable)}>Stop all {leftovers.stoppable.length}…</Button>
      {/if}
    </header>
    <ul class="rows">
      {#each leftovers.items as item (item.pid)}
        <li class="row">
          {@render facts(item)}
          <span class="row-tools w-[84px] justify-end">
            {#if item.id !== null}
              <Button variant="ghost" size="sm" class="danger" disabled={leftovers.stopping} onclick={() => leftovers.ask([item])} aria-label={`Stop ${leftoverName(item)}`}>Stop…</Button>
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if leftovers.asked}
  {@const asked = leftovers.asked}
  <ConfirmDialog
    title={asked.length === 1 ? `Stop ${leftoverName(asked[0])}?` : `Stop ${asked.length} processes?`}
    detail={`This gives back ${formatBytes(askedBytes)} of memory. ${asked.length === 1 ? 'It is' : 'Each is'} asked to exit, never forced.`}
    items={asked.map((item) => ({ id: `${item.pid}`, name: leftoverName(item), detail: `${item.folder ? `${item.folder} · ` : ''}${formatProcessAge(item.started_at)}`, size: formatBytes(item.memory_bytes), logo: item.name }))}
    itemsLabel="Processes this stops"
    confirmLabel="Stop" busy={leftovers.stopping} busyLabel="Stopping…"
    onCancel={() => leftovers.cancel()} onConfirm={() => void leftovers.stop()}
  />
{/if}
