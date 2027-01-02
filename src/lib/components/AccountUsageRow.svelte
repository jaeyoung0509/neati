<script lang="ts">
  import type { AiProviderUsage, UsageWindow } from '../models/types';
  import { accountName, isSpent, mainWindows, spentModels, spentWindowWords, usedPercent, wholePercent, windowName, type UsageAccount } from '../utils/usageAccounts';
  import { tauriAiAccountCommand, tauriOpenAiAccount } from '../utils/tauri';
  import { describeError } from '../utils/errors';
  import AccountLimits from './AccountLimits.svelte';
  import AnimatedValue from './AnimatedValue.svelte';
  import Button from './Button.svelte';
  import TickGauge from './TickGauge.svelte';
  import ToolLogo from './ToolLogo.svelte';

  interface Props {
    account: UsageAccount;
    provider: AiProviderUsage;
    /** The page's clock, so that a limit resets here when it does elsewhere. */
    now: number;
    loading?: boolean;
  }

  /** One account: its two account-wide limits, and every limit in a card. */
  let { account, provider, now, loading = false }: Props = $props();

  let main = $derived(mainWindows(account, now));
  let spent = $derived(spentModels(account, now));
  let name = $derived(accountName(account));

  // Only these two keep one folder per account (#590).
  let opens = $derived(provider.id === 'claude' || provider.id === 'codex');
  let accountId = $derived(account.key.endsWith(':default') ? null : account.key.slice(account.key.indexOf(':') + 1));
  let note = $state<string | null>(null);

  async function act(work: () => Promise<string>) {
    try {
      note = await work();
    } catch (error) {
      note = describeError(error, 'The account could not be opened.');
    }
  }

  const open = () => act(async () => {
    await tauriOpenAiAccount(provider.id, accountId);
    return 'Opened in Terminal';
  });

  const copy = () => act(async () => {
    await navigator.clipboard.writeText(await tauriAiAccountCommand(provider.id, accountId));
    return 'Command copied';
  });

  function reading(window: UsageWindow): string {
    const used = wholePercent(window, now);
    return used === null ? '—' : isSpent(window, now) ? spentWindowWords(account, window, now) : `${used}%`;
  }
</script>

{#snippet actions()}
  <Button variant="secondary" size="xs" onclick={() => void open()}>Open in Terminal</Button>
  <Button variant="ghost" size="xs" onclick={() => void copy()}>Copy command</Button>
  {#if note}<span class="min-w-0 truncate pl-1 text-caption text-muted-foreground" role="status" title={note}>{note}</span>{/if}
{/snippet}

<AccountLimits {account} {provider} {now} {loading} actions={opens ? actions : undefined} class="usage-row w-full py-2">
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
            <span class="tabular-nums {isSpent(window, now) ? 'text-warning' : 'text-foreground'}">
              {#if isSpent(window, now)}{reading(window)}{:else}<AnimatedValue value={reading(window)} />{/if}
            </span>
          </span>
          <TickGauge value={usedPercent(window, now)} tone={isSpent(window, now) ? 'warning' : 'default'} />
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
