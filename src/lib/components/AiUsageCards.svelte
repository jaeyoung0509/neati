<script lang="ts">
  import type { AiProviderUsage } from '../models/types';
  import { formatResetDate, formatTimeUntil } from '../utils/format';
  import Button from './Button.svelte';
  import Card from './Card.svelte';
  import ProgressBar from './ProgressBar.svelte';
  import AnimatedValue from './AnimatedValue.svelte';
  import LoadingIndicator from './LoadingIndicator.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import ElapsedTime from './ElapsedTime.svelte';
  import { openRouterWaitHint, type OpenRouterAction } from '../utils/providerSignIn';
  import { resetCreditSummary } from '../utils/quickPanel';

  interface Props {
    providers: readonly AiProviderUsage[];
    isProviderLoading?: (id: string) => boolean;
    /** The OpenRouter sign-in or disconnect in flight, if any. */
    openRouterAction?: { kind: OpenRouterAction; startedAt: number } | null;
    onConnectOpenRouter?: () => void | Promise<void>;
    onDisconnectOpenRouter?: () => void | Promise<void>;
  }

  let {
    providers,
    isProviderLoading = () => false,
    openRouterAction = null,
    onConnectOpenRouter,
    onDisconnectOpenRouter,
  }: Props = $props();

  const compactNumber = new Intl.NumberFormat('en', {
    notation: 'compact',
    maximumFractionDigits: 1,
  });

  function formatTokens(value?: number | null) {
    return value == null ? '—' : compactNumber.format(value);
  }
</script>

<div class="grid grid-cols-1 gap-4 @2xl:grid-cols-2">
  {#each providers as provider (provider.id)}
    {@const loading = isProviderLoading(provider.id)}
    <Card class="flex min-h-[190px] flex-col p-4">
      <div class="flex items-start justify-between gap-3">
        <div class="min-w-0">
          <div class="min-w-0">
            <h3 class="truncate text-body font-semibold">
              {provider.name}{provider.model_identity ? ` · ${provider.model_identity}` : ''}
            </h3>
            <p class="truncate text-caption text-muted-foreground">{provider.auth_label}{provider.subscription?.plan_label ? ` · ${provider.subscription.plan_label}` : ''}</p>
          </div>
        </div>
        {#if loading}
          <span class="inline-flex h-5 shrink-0 items-center gap-1.5 text-caption text-muted-foreground"><LoadingIndicator size="xs" class="text-primary" />Loading</span>
        {:else}
          <span class="shrink-0 text-caption px-2 py-0.5 rounded-md border {provider.connected ? 'status-chip-success text-success' : provider.support === 'local' ? 'status-chip-ai text-ai' : 'border-border text-muted-foreground'}">
            {provider.collection_status && provider.collection_status !== 'fresh'
              ? provider.collection_status === 'signed_out' ? 'Sign-in required' : 'Usage unavailable'
              : provider.connected ? 'Connected' : provider.support === 'manual' ? 'Manual' : 'Available'}
          </span>
        {/if}
      </div>

      {#if loading}
        <div
          class="mt-4 flex-1 space-y-4"
          role="status"
          aria-label={`Loading ${provider.name} usage`}
        >
          <div class="space-y-2">
            <div class="flex items-center justify-between gap-4">
              <span class="h-2.5 w-16 rounded bg-secondary"></span>
              <span class="h-2.5 w-14 rounded bg-secondary"></span>
            </div>
            <div class="h-1.5 w-full rounded-full bg-secondary"></div>
            <div class="ml-auto h-2 w-28 rounded bg-secondary"></div>
          </div>
          <div class="grid grid-cols-3 gap-2 border-t border-border pt-3">
            {#each Array(3) as _}
              <div class="space-y-1.5">
                <div class="mx-auto h-2 w-10 rounded bg-secondary"></div>
                <div class="mx-auto h-3 w-8 rounded bg-secondary"></div>
              </div>
            {/each}
          </div>
          <span class="sr-only">Loading usage metadata…</span>
        </div>
      {:else if provider.windows.length}
        <div class="mt-4 space-y-3">
          {#each provider.windows as usageWindow}
            {@const hasReading = usageWindow.used_percent != null && Number.isFinite(usageWindow.used_percent)}
            <div class="space-y-1.5">
              <div class="flex justify-between gap-3 text-meta">
                <span class="truncate text-muted-foreground">{usageWindow.label}</span>
                <span class="shrink-0 tabular-nums">
                  <AnimatedValue value={!hasReading ? '—' : usageWindow.used_percent! >= 100 ? 'Limit reached' : `${Math.round(usageWindow.used_percent!)}% used`} class={hasReading && usageWindow.used_percent! >= 100 ? 'font-medium text-warning' : ''} />
                </span>
              </div>
              {#if hasReading}
                <ProgressBar value={usageWindow.used_percent!} height="h-1.5" color={usageWindow.used_percent! >= 100 ? 'bg-warning' : 'bg-primary'} />
              {:else}
                <div class="meter-track h-1.5 rounded-full" aria-hidden="true"></div>
              {/if}
              {#if usageWindow.resets_at}
                <p class="text-right text-caption text-muted-foreground" title={formatResetDate(usageWindow.resets_at)}>
                  Resets {formatResetDate(usageWindow.resets_at)}
                  {#if formatTimeUntil(usageWindow.resets_at)}
                    <span> · in {formatTimeUntil(usageWindow.resets_at)}</span>
                  {/if}
                </p>
              {/if}
            </div>
          {/each}
          {#if provider.subscription?.continues_on_credits}
            <p class="text-caption text-muted-foreground">A limit is spent; work continues on credits.</p>
          {/if}
          {#if resetCreditSummary(provider)}
            {@const resets = resetCreditSummary(provider)!}
            <p class="text-caption text-muted-foreground"><span class="font-medium text-foreground">{resets.label}</span> · {resets.description.replace(/^\d+ /, '')}</p>
          {/if}
        </div>
      {:else if provider.summary.local_sessions != null}
        <div class="mt-4 grid grid-cols-2 gap-2">
          <div class="rounded-lg bg-secondary p-2.5">
            <p class="text-caption text-muted-foreground">7d sessions</p>
            <p class="text-title font-semibold tabular-nums"><AnimatedValue value={String(provider.summary.local_sessions ?? '—')} /></p>
          </div>
          <div class="rounded-lg bg-secondary p-2.5">
            <p class="text-caption text-muted-foreground">Local cost</p>
            <p class="text-title font-semibold tabular-nums"><AnimatedValue value={provider.summary.local_cost_usd == null ? '—' : `$${provider.summary.local_cost_usd.toFixed(2)}`} /></p>
          </div>
        </div>
      {:else if provider.id === 'openrouter' && provider.connected}
        <div class="mt-4 grid grid-cols-2 gap-2">
          <div class="rounded-lg bg-secondary p-2.5">
            <p class="text-caption text-muted-foreground">Total usage</p>
            <p class="text-title font-semibold tabular-nums"><AnimatedValue value={provider.summary.usage_usd == null ? '—' : `$${provider.summary.usage_usd.toFixed(2)}`} /></p>
          </div>
          <div class="rounded-lg bg-secondary p-2.5">
            <p class="text-caption text-muted-foreground">Limit remaining</p>
            <p class="text-title font-semibold tabular-nums">
              <AnimatedValue value={provider.summary.limit_remaining_usd == null ? '—' : `$${provider.summary.limit_remaining_usd.toFixed(2)}`} />
            </p>
          </div>
        </div>
      {:else}
        <div class="flex-1 flex items-center py-4">
          <p class="text-meta leading-relaxed text-muted-foreground">{provider.status_message}</p>
        </div>
      {/if}

      {#if !loading && provider.id === 'openrouter' && !provider.connected && onConnectOpenRouter}
        <div class="mt-auto space-y-1.5">
          {#if openRouterAction?.kind === 'connecting'}
            <p class="text-caption text-muted-foreground" data-openrouter-wait>
              <span role="status">Waiting for OpenRouter…</span>
              <ElapsedTime since={openRouterAction.startedAt} />
              <span class="block">{openRouterWaitHint()}</span>
            </p>
          {/if}
          <Button
            variant="outline"
            size="sm"
            class="w-full gap-1.5"
            disabled={openRouterAction !== null}
            aria-busy={openRouterAction?.kind === 'connecting'}
            onclick={onConnectOpenRouter}
          >
            <LoadingActionContent busy={openRouterAction?.kind === 'connecting'} busyLabel="Waiting for browser…" word="working">
              Connect with OpenRouter
            </LoadingActionContent>
          </Button>
        </div>
      {:else if !loading && provider.id === 'openrouter' && provider.connected && onDisconnectOpenRouter}
        <div class="mt-auto space-y-1.5">
          <p class="text-caption text-muted-foreground">
            Disconnecting removes the key from neati. Revoke it in the OpenRouter dashboard to invalidate it everywhere.
          </p>
          <Button
            variant="outline"
            size="sm"
            class="w-full gap-1.5"
            disabled={openRouterAction !== null}
            aria-busy={openRouterAction?.kind === 'disconnecting'}
            onclick={onDisconnectOpenRouter}
          >
            <LoadingActionContent busy={openRouterAction?.kind === 'disconnecting'} busyLabel="Disconnecting…" word="working">
              Disconnect OpenRouter
            </LoadingActionContent>
          </Button>
        </div>
      {/if}

      {#if !loading && provider.id === 'codex' && provider.summary.lifetime_tokens != null}
        <div class="mt-auto pt-4"><div class="grid grid-cols-3 gap-2 border-t border-border pt-3 text-center">
          <div><p class="text-caption text-muted-foreground">Lifetime</p><p class="text-meta font-medium tabular-nums">{formatTokens(provider.summary.lifetime_tokens)}</p></div>
          <div><p class="text-caption text-muted-foreground">Recent 7 days</p><p class="text-meta font-medium tabular-nums">{formatTokens(provider.summary.last_7d_tokens)}</p></div>
          <div><p class="text-caption text-muted-foreground">Streak</p><p class="text-meta font-medium tabular-nums">{provider.summary.current_streak_days ?? '—'}d</p></div>
        </div></div>
      {/if}
    </Card>
  {/each}
</div>
