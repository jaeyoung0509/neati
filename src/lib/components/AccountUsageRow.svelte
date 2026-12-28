<script lang="ts">
  import type { AiProviderUsage, UsageWindow } from '../models/types';
  import { formatTimeUntil } from '../utils/format';
  import { accountName, isSpent, mainWindows, spentModels, usedPercent, windowName, type UsageAccount } from '../utils/usageAccounts';
  import AccountLimits from './AccountLimits.svelte';
  import AnimatedValue from './AnimatedValue.svelte';
  import TickGauge from './TickGauge.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /** One account: its two account-wide limits, and every limit in a card. */
  let { account, provider, loading = false }: { account: UsageAccount; provider: AiProviderUsage; loading?: boolean } = $props();

  let main = $derived(mainWindows(account));
  let spent = $derived(spentModels(account));
  let name = $derived(accountName(account));

  function reading(window: UsageWindow): string {
    const used = usedPercent(window);
    return used === null ? '—' : isSpent(window) ? 'Spent' : `${Math.round(used)}%`;
  }
</script>

<AccountLimits {account} {provider} {loading} class="usage-row w-full py-2">
  <span class="flex min-w-0 items-center gap-3">
    {#if !account.label}<ToolLogo names={[account.toolId, account.toolName]} size={20} />{/if}
    <span class="min-w-0">
      <span class="block truncate text-body">{name}{#if account.plan}<span class="ml-1.5 text-caption text-muted-foreground">{account.plan}</span>{/if}</span>
      {#if spent.length > 0}<span class="block truncate text-caption text-warning">{spent.join(', ')} spent</span>{/if}
      {#if account.subscription?.continues_on_credits}<span class="block truncate text-caption text-muted-foreground">Working on credits</span>{/if}
    </span>
  </span>
  {#if account.windows.length === 0}
    <span class="col-span-2 text-caption text-muted-foreground">{loading ? 'Reading…' : account.message}</span>
  {:else}
    {#each [0, 1] as index}
      {@const window = main[index]}
      <span class="min-w-0">
        {#if window}
          <span class="mb-1.5 flex justify-between gap-2 text-caption text-muted-foreground">
            <span class="truncate">{windowName(window)}</span>
            <span class="tabular-nums {isSpent(window) ? 'text-warning' : 'text-foreground'}">
              {#if isSpent(window) && window.resets_at}back in {formatTimeUntil(window.resets_at)}{:else}<AnimatedValue value={reading(window)} />{/if}
            </span>
          </span>
          <TickGauge value={usedPercent(window)} tone={isSpent(window) ? 'warning' : 'default'} />
        {/if}
      </span>
    {/each}
  {/if}
</AccountLimits>

<style>
  :global(.usage-row) {
    display: grid;
    grid-template-columns: minmax(8.5rem, 1.1fr) minmax(0, 1fr) minmax(0, 1fr);
    align-items: center;
    gap: 4px 22px;
    min-height: 52px;
  }
  @container (max-width: 30rem) { :global(.usage-row) { grid-template-columns: 1fr 1fr; } :global(.usage-row > :first-child) { grid-column: 1 / -1; } }
</style>
