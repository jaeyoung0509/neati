<script lang="ts" module>
  import type { LogoNames } from '../utils/toolLogos';

  /** One thing the question is about, by name. */
  export interface ConfirmItem {
    id: string;
    name: string;
    /** Where it is, or another short fact. Cut on screen, whole on hover. */
    detail?: string;
    size?: string;
    /** Looks up the tool's logo, before the name. */
    logo?: LogoNames | string | null;
    /** It is an app or files of one, so the app's own icon comes first. */
    app?: boolean;
    /** Set when the person can leave this one out. */
    checked?: boolean;
    /** It lies in the item above and goes with it. */
    inside?: boolean;
  }

  /** Something the person has to say before the answer counts. */
  export interface ConfirmConsent {
    id: string;
    label: string;
  }
</script>

<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import type { CrewName } from '../utils/crew';
  import { formatCountdown, ttlRemaining } from '../utils/format';
  import { usePageHeaderSlot } from '../utils/pageHeaderSlot.svelte';
  import { PLAN_EXPIRING_SOON_SECONDS } from '../utils/removalPlan';
  import { observeWhileVisible } from '../utils/visiblePolling';
  import Button from './Button.svelte';
  import Checkbox from './Checkbox.svelte';
  import CrewMember from './CrewMember.svelte';
  import Dialog from './Dialog.svelte';
  import ElapsedTime from './ElapsedTime.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import ToolLogo from './ToolLogo.svelte';
  import VirtualList from './VirtualList.svelte';

  /**
   * The one question neati asks before it does something: a title, one sentence,
   * what it is about, and two buttons. Whoever does the work sits on the card.
   * Leave out `onConfirm` to report a result with a single button.
   */
  interface Props {
    title: string;
    /** One sentence: what happens, and what cannot be undone. */
    detail?: string;
    crew?: CrewName;
    items?: readonly ConfirmItem[];
    itemsLabel?: string;
    onToggle?: (id: string) => void;
    /** Shown beside the title, for a question about one thing. */
    picture?: Snippet;
    consents?: readonly ConfirmConsent[];
    confirmLabel?: string;
    /** Deleting is red; everything else is the plain primary button. */
    tone?: 'default' | 'destructive';
    busy?: boolean;
    busyLabel?: string;
    confirmDisabled?: boolean;
    cancelLabel?: string;
    /** Names Cancel while busy when it can stop the work; without it, Cancel waits. */
    stopLabel?: string;
    error?: string | null;
    /** Unix seconds after which the answer no longer counts. */
    expiresAt?: number;
    onExpiryAction?: () => void;
    size?: 'md' | 'lg';
    onCancel: () => void;
    onConfirm?: () => void;
    returnFocusTarget?: () => HTMLElement | null;
    restoreFocusOnClose?: () => boolean;
    children?: Snippet;
  }

  let {
    title, detail, crew, items = [], itemsLabel = 'What this is about', onToggle, picture, consents = [],
    confirmLabel = 'Continue', tone = 'default', busy = false, busyLabel = 'Working…', confirmDisabled = false,
    cancelLabel = 'Cancel', stopLabel, error = null, expiresAt, onExpiryAction, size = 'md',
    onCancel, onConfirm, returnFocusTarget, restoreFocusOnClose, children,
  }: Props = $props();

  const id = $props.id();
  const slot = usePageHeaderSlot();
  let who = $derived(crew ?? slot?.crew);

  let given = $state<string[]>([]);
  let consented = $derived(consents.every((consent) => given.includes(consent.id)));
  function consent(key: string, on: boolean) {
    given = on ? [...given, key] : given.filter((other) => other !== key);
  }

  let now = $state(Date.now());
  onMount(() => (expiresAt === undefined ? undefined : observeWhileVisible(() => { now = Date.now(); }, 1000)));
  let remaining = $derived(expiresAt === undefined ? Infinity : ttlRemaining(expiresAt, now));
  let expired = $derived(remaining === 0 && !busy);
  // The way on takes the focus once, so a keyboard user is not left on a dead button.
  let announced = false;
  $effect(() => {
    if (!expired || announced) return;
    announced = true;
    void tick().then(() => document.getElementById(`${id}-again`)?.focus());
  });

  let since = $state<number | null>(null);
  $effect(() => { since = busy ? Date.now() : null; });

  const ROW_HEIGHT = 48;

  function cancel() {
    if (!busy || stopLabel) onCancel();
  }
</script>

<Dialog
  onCancel={cancel} {returnFocusTarget} {restoreFocusOnClose} {size} layout="sheet"
  initialFocus={`#${id}-cancel`} aria-labelledby={`${id}-title`} aria-describedby={`${id}-detail`} aria-busy={busy}
>
  {#if who}<CrewMember {who} size={92} active={busy} motion="work" class="confirm-crew" />{/if}

  <div class="min-h-0 flex-1 overflow-y-auto px-6 pt-6">
    <div class="flex items-start gap-4">
      {@render picture?.()}
      <div class="min-w-0 flex-1">
        <h2 id={`${id}-title`} class="text-title text-balance">{title}</h2>
        <p id={`${id}-detail`} class="mt-1.5 text-body text-pretty text-muted-foreground">
          {#if busy}<span role="status">{busyLabel}</span>{#if since !== null}{' '}<ElapsedTime {since} />{/if}{:else}{detail}{/if}
        </p>
      </div>
    </div>

    {#if items.length > 0}
      <!-- A deletion can cover thousands of files. -->
      <VirtualList
        {items} rowHeight={ROW_HEIGHT} initialRows={5} label={itemsLabel} focusable={items.length > 5}
        class="inset-surface mt-4 max-h-[264px] rounded-xl"
      >
        {#snippet row(item)}
          <li class="confirm-row {item.checked === false ? 'text-muted-foreground' : ''}" class:confirm-inside={item.inside}>
            {#if item.checked !== undefined}<Checkbox checked={item.checked} disabled={busy} ariaLabel={`${item.name}, ${item.detail ?? ''}`} onchange={() => onToggle?.(item.id)} />{/if}
            {#if item.logo !== undefined}<ToolLogo names={[item.logo, item.name].flat()} app={item.app} size={22} />{/if}
            <span class="min-w-0 flex-1">
              <span class="block truncate text-body">{item.name}</span>
              {#if item.detail}<span class="block truncate text-caption text-muted-foreground" title={item.detail}>{item.detail}</span>{/if}
            </span>
            {#if item.size}<span class="shrink-0 text-meta tabular-nums text-muted-foreground">{item.size}</span>{/if}
          </li>
        {/snippet}
      </VirtualList>
    {/if}

    {#if children}<div class="mt-4 space-y-3 text-meta">{@render children()}</div>{/if}

    {#if consents.length > 0 && !expired}
      <div class="mt-4 space-y-2.5">
        {#each consents as ask (ask.id)}
          <Checkbox
            checked={given.includes(ask.id)} disabled={busy} ariaLabel={ask.label} label={ask.label}
            class="w-full justify-start! gap-2.5" onchange={(on) => consent(ask.id, on)}
          />
        {/each}
      </div>
    {/if}
    {#if error}<InlineNotice plain variant="destructive" message={error} class="mt-3" />{/if}
    {#if expired}
      <p role="alert" class="mt-4 text-meta">This took a while, so neati has to look again first.</p>
    {:else if remaining <= PLAN_EXPIRING_SOON_SECONDS && !busy}
      <p class="mt-4 text-meta tabular-nums text-muted-foreground">Answer soon: {formatCountdown(remaining)}</p>
    {/if}
  </div>

  <div class="grid shrink-0 auto-cols-fr grid-flow-col gap-2.5 p-6 pt-5">
    <Button id={`${id}-cancel`} variant="secondary" size="lg" disabled={busy && !stopLabel} onclick={cancel}>{busy && stopLabel ? stopLabel : cancelLabel}</Button>
    {#if expired && onExpiryAction}
      <Button id={`${id}-again`} size="lg" onclick={onExpiryAction}>Look again</Button>
    {:else if onConfirm}
      <Button
        variant={tone === 'destructive' ? 'destructive' : 'primary'} size="lg" aria-busy={busy}
        disabled={busy || expired || confirmDisabled || !consented} onclick={onConfirm}
      >
        <LoadingActionContent {busy} {busyLabel} word="working">{confirmLabel}</LoadingActionContent>
      </Button>
    {/if}
  </div>
</Dialog>

<style>
  .confirm-row { display: flex; align-items: center; gap: 0.75rem; height: 48px; padding-inline: 0.875rem; }
  .confirm-row + .confirm-row:not(.confirm-inside) { box-shadow: inset 0 0.5px 0 hsl(var(--border)); }
  /* Starts where the name above it starts, past its logo, with no line between them. */
  .confirm-inside { padding-inline-start: calc(0.875rem + 22px + 0.75rem); }
  /* Sits on the top edge of the card, feet just over it. */
  :global(.confirm-crew) { position: absolute; bottom: calc(100% - 11px); left: 18px; pointer-events: none; }
</style>
