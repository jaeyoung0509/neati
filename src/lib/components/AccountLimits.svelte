<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import { Popover } from 'bits-ui';
  import type { AiProviderUsage, UsageWindow } from '../models/types';
  import { formatResetDate, formatTimeUntil } from '../utils/format';
  import { resetCreditSummary } from '../utils/quickPanel';
  import { accountName, isSpent, usedPercent, wholePercent, windowName, type UsageAccount } from '../utils/usageAccounts';
  import TickGauge from './TickGauge.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * Every limit of one account, in a card that opens on pointing, focusing or
   * pressing its short form. The main window and the Quick Panel share it.
   */
  interface Props {
    account: UsageAccount;
    provider: AiProviderUsage;
    /** The clock of the page or panel it is on. */
    now: number;
    loading?: boolean;
    disabled?: boolean;
    /** The short form's class. */
    class?: string;
    /** The card's class: the Quick Panel gives it the panel's own ground. */
    cardClass?: string;
    children: Snippet;
    /** What can be done with the account, under its limits. */
    actions?: Snippet;
  }

  let { account, provider, now, loading = false, disabled = false, class: className = '', cardClass = '', children, actions }: Props = $props();

  const OPEN_AFTER_MS = 140;
  const CLOSE_AFTER_MS = 120;

  let open = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let name = $derived(accountName(account));
  // Free resets belong to one subscription, so each account states its own.
  let resets = $derived(resetCreditSummary({ ...provider, subscription: account.subscription }, Math.floor(now / 1000)));
  let isDefault = $derived(account.key.endsWith(':default'));

  const compact = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 });

  function plan(next: boolean, delay: number) {
    clearTimeout(timer);
    timer = setTimeout(() => { open = next; }, delay);
  }
  onDestroy(() => clearTimeout(timer));

  const words = (window: UsageWindow, unknown: string, spent: string) => {
    const used = wholePercent(window, now);
    return used === null ? unknown : isSpent(window, now) ? spent : `${used}% used`;
  };
  let spoken = $derived(
    account.windows.length === 0
      ? `${name}, ${account.message}`
      : `${account.label ? `${account.toolName} ${name}` : name}, ${account.windows.map((window) => `${windowName(window)} ${words(window, 'unknown', 'spent')}`).join(', ')}${resets ? `, ${resets.label}` : ''}`
  );
</script>

<Popover.Root bind:open>
  <Popover.Trigger
    class="rounded-lg text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-default {className}"
    aria-label={spoken}
    aria-busy={loading}
    disabled={disabled || (account.windows.length === 0 && !actions)}
    onpointerenter={(event) => { if (event.pointerType === 'mouse') plan(true, OPEN_AFTER_MS); }}
    onpointerleave={() => plan(false, CLOSE_AFTER_MS)}
  >
    {@render children()}
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content
      side="bottom"
      align="end"
      sideOffset={4}
      collisionPadding={12}
      trapFocus={false}
      onOpenAutoFocus={(event) => event.preventDefault()}
      onCloseAutoFocus={(event) => event.preventDefault()}
      onpointerenter={() => clearTimeout(timer)}
      onpointerleave={() => plan(false, CLOSE_AFTER_MS)}
      class="enter-menu overlay-surface z-50 w-80 max-w-[calc(100vw-24px)] origin-(--bits-popover-content-transform-origin) rounded-xl! p-4 outline-none {cardClass}"
      aria-label={`${account.toolName} ${account.label ?? ''} limits`}
    >
      <p class="flex items-center gap-2 text-body">
        <ToolLogo names={[account.toolId, account.toolName]} size={18} />
        <span class="min-w-0 truncate">{account.label ? `${account.toolName} · ${name}` : name}</span>
        {#if account.plan}<span class="ml-auto shrink-0 text-caption text-muted-foreground">{account.plan}</span>{/if}
      </p>
      {#if account.windows.length === 0}<p class="mt-2 text-meta text-muted-foreground">{account.message}</p>{/if}
      <dl class="mt-3 space-y-3 empty:hidden">
        {#each account.windows as window (window.label)}
          <div>
            <dt class="flex justify-between gap-2 text-meta">
              <span class="truncate">{windowName(window)}</span>
              <span class="tabular-nums {isSpent(window, now) ? 'text-warning' : ''}">{words(window, 'No reading', 'Spent')}</span>
            </dt>
            <dd class="mt-1.5">
              <TickGauge value={usedPercent(window, now)} tone={isSpent(window, now) ? 'warning' : 'default'} />
              {#if window.resets_at}
                {@const passed = window.resets_at * 1000 <= now}
                <p class="mt-1 text-caption text-muted-foreground">{passed ? 'Was due to reset' : 'Resets'} {formatResetDate(window.resets_at)}{passed ? '' : ` · in ${formatTimeUntil(window.resets_at, now)}`}</p>
              {/if}
            </dd>
          </div>
        {/each}
      </dl>
      {#if account.subscription?.continues_on_credits}<p class="mt-3 text-caption text-muted-foreground">A limit is spent; work continues on credits.</p>{/if}
      {#if resets}<p class="mt-3 text-caption text-muted-foreground"><span class="text-foreground">{resets.label}</span> · {resets.description.replace(/^\d+ /, '')}</p>{/if}
      {#if isDefault && provider.summary.lifetime_tokens != null}
        <dl class="mt-3 grid grid-cols-3 gap-2 border-t border-border pt-3 text-caption">
          <div><dt class="text-muted-foreground">Lifetime</dt><dd class="tabular-nums">{compact.format(provider.summary.lifetime_tokens)}</dd></div>
          <div><dt class="text-muted-foreground">Last 7 days</dt><dd class="tabular-nums">{provider.summary.last_7d_tokens == null ? '—' : compact.format(provider.summary.last_7d_tokens)}</dd></div>
          <div><dt class="text-muted-foreground">Streak</dt><dd class="tabular-nums">{provider.summary.current_streak_days ?? '—'}d</dd></div>
        </dl>
      {/if}
      {#if actions}<div class="mt-3 flex items-center gap-1 border-t border-border pt-2.5">{@render actions()}</div>{/if}
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
