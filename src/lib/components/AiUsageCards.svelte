<script lang="ts">
  import type { AiProviderUsage } from '../models/types';
  import { openRouterWaitHint, type OpenRouterAction } from '../utils/providerSignIn';
  import { accountsOf } from '../utils/usageAccounts';
  import AccountUsageRow from './AccountUsageRow.svelte';
  import Button from './Button.svelte';
  import ElapsedTime from './ElapsedTime.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * Every account of every tool, one line each (#579). A tool with several
   * accounts names itself once above them; a tool without a reading says why.
   */
  interface Props {
    providers: readonly AiProviderUsage[];
    /** The page's clock: limits reset while it is open. */
    now: number;
    isProviderLoading?: (id: string) => boolean;
    /** The OpenRouter sign-in or disconnect in flight, if any. */
    openRouterAction?: { kind: OpenRouterAction; startedAt: number } | null;
    onConnectOpenRouter?: () => void | Promise<void>;
    onDisconnectOpenRouter?: () => void | Promise<void>;
  }

  let {
    providers,
    now,
    isProviderLoading = () => false,
    openRouterAction = null,
    onConnectOpenRouter,
    onDisconnectOpenRouter,
  }: Props = $props();

  const hasReading = (provider: AiProviderUsage) =>
    accountsOf(provider).some((account) => account.windows.length > 0)
    || provider.summary.local_sessions != null
    || (provider.id === 'openrouter' && provider.connected);
  // A tool being read keeps its place instead of jumping between the lists.
  let read = $derived(providers.filter((provider) => hasReading(provider) || isProviderLoading(provider.id)));
  let quiet = $derived(providers.filter((provider) => !read.includes(provider)));

  function localLine(provider: AiProviderUsage): string | null {
    const { local_sessions, local_cost_usd, usage_usd, limit_remaining_usd } = provider.summary;
    const parts = [
      local_sessions != null ? `${local_sessions} local ${local_sessions === 1 ? 'session' : 'sessions'} in 7 days` : null,
      local_cost_usd != null ? `$${local_cost_usd.toFixed(2)} local cost` : null,
      usage_usd != null ? `$${usage_usd.toFixed(2)} used` : null,
      limit_remaining_usd != null ? `$${limit_remaining_usd.toFixed(2)} left` : null,
    ].filter(Boolean);
    return parts.length > 0 ? parts.join(' · ') : null;
  }
</script>

{#snippet routerAction(provider: AiProviderUsage)}
  {#if provider.id === 'openrouter' && !isProviderLoading(provider.id)}
    {#if !provider.connected && onConnectOpenRouter}
      <Button variant="outline" size="sm" disabled={openRouterAction !== null} aria-busy={openRouterAction?.kind === 'connecting'} onclick={onConnectOpenRouter}>
        <LoadingActionContent busy={openRouterAction?.kind === 'connecting'} busyLabel="Waiting for browser…" word="working">Connect with OpenRouter</LoadingActionContent>
      </Button>
    {:else if provider.connected && onDisconnectOpenRouter}
      <Button
        variant="ghost"
        size="sm"
        disabled={openRouterAction !== null}
        aria-busy={openRouterAction?.kind === 'disconnecting'}
        title="Removes the key from neati. Revoke it in the OpenRouter dashboard to invalidate it everywhere."
        onclick={onDisconnectOpenRouter}
      >
        <LoadingActionContent busy={openRouterAction?.kind === 'disconnecting'} busyLabel="Disconnecting…" word="working">Disconnect OpenRouter</LoadingActionContent>
      </Button>
    {/if}
  {/if}
{/snippet}

<div class="space-y-6">
  {#if read.length > 0}
    <div class="rise space-y-5">
      {#each read as provider (provider.id)}
        {@const accounts = accountsOf(provider)}
        {@const loading = isProviderLoading(provider.id)}
        <section aria-label={provider.name} data-usage-tool={provider.id}>
          {#if accounts.length > 1}
            <h2 class="flex items-center gap-2.5 border-b border-border pb-2 text-body">
              <ToolLogo names={[provider.id, provider.name]} size={18} />{provider.name}
              <span class="ml-auto text-caption text-muted-foreground">{accounts.length} accounts</span>
            </h2>
          {/if}
          <div class="rows {accounts.length > 1 ? '' : 'border-b border-border'}">
            {#each accounts as account (account.key)}
              {#if account.windows.length > 0 || loading || accounts.length > 1}
                <AccountUsageRow {account} {provider} {now} {loading} />
              {:else}
                <div class="row">
                  <ToolLogo names={[provider.id, provider.name]} size={20} />
                  <p class="min-w-0 flex-1 text-body">{provider.name}
                    <span class="block text-caption text-muted-foreground tabular-nums">{localLine(provider) ?? provider.status_message}</span>
                  </p>
                  {@render routerAction(provider)}
                </div>
              {/if}
            {/each}
          </div>
        </section>
      {/each}
    </div>
  {/if}

  {#if quiet.length > 0}
    <section aria-label="Tools without usage">
      <h2 class="border-b border-border pb-2 text-meta text-muted-foreground">No limits to show</h2>
      <ul class="rows">
        {#each quiet as provider (provider.id)}
          <li class="row">
            <ToolLogo names={[provider.id, provider.name]} size={20} class="opacity-70" />
            <p class="min-w-0 flex-1 text-body">{provider.name}
              <span class="block text-caption text-muted-foreground">{provider.collection_status === 'signed_out' ? `Sign-in required · ${provider.status_message}` : provider.status_message}</span>
              {#if provider.id === 'openrouter' && openRouterAction?.kind === 'connecting'}
                <span class="block text-caption text-muted-foreground" data-openrouter-wait>
                  <span role="status">Waiting for OpenRouter…</span> <ElapsedTime since={openRouterAction.startedAt} />
                  <span class="block">{openRouterWaitHint()}</span>
                </span>
              {/if}
            </p>
            {@render routerAction(provider)}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</div>
