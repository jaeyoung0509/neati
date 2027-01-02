<script lang="ts">
  import type { Snippet } from 'svelte';
  import { LinkPreview } from 'bits-ui';
  import type { Behind } from '../../utils/systemReadings';
  import AppUse from './AppUse.svelte';
  import AppUseList from './AppUseList.svelte';

  /**
   * A gauge with the first app behind it on the line below. Pointed at or
   * focused, that line grows into the list: the card starts on it, in the same
   * column, so nothing moves and the gauge stays in view. It is wider only for
   * a name that does not fit. Pressing any of it opens the page.
   */
  interface Props {
    /** What the gauge says, for someone who cannot see it. */
    label: string;
    /** What pressing it does. */
    action: string;
    title?: string;
    onclick: () => void;
    /** What is behind the reading, most first. `null` while it is not known. */
    apps: readonly Behind[] | null;
    appsLabel: string;
    /** Said on the line when the list is empty. */
    none?: string;
    /** The gauge. */
    children: Snippet;
    /** Said under the list. */
    note?: Snippet;
  }

  let { label, action, title, onclick, apps, appsLabel, none, children, note }: Props = $props();

  const OPEN_AFTER_MS = 140;
  const CLOSE_AFTER_MS = 120;
  /** The card's padding beside the column, and from its top edge to the line. */
  const CARD_PADDING = 14;
  const CARD_TOP = 8;
  /** The line (20) and the button's own padding under it (4). */
  const LINE_FROM_BOTTOM = 24;

  let first = $derived(apps?.[0]);
  let spoken = $derived([label, first && `${first.name} ${first.amount}`, action].filter(Boolean).join(', '));
  let hasCard = $derived(apps !== null && (apps.length > 1 || note !== undefined));
</script>

<LinkPreview.Root openDelay={OPEN_AFTER_MS} closeDelay={CLOSE_AFTER_MS} disabled={!hasCard}>
  <LinkPreview.Trigger>
    {#snippet child({ props })}
      <button {...(hasCard ? props : {})} type="button" class="reading" aria-label={spoken} {title} {onclick}>
        {@render children()}
        <span class="mt-2.5 block h-5 text-meta text-muted-foreground">
          {#if first}<span class="block text-foreground"><AppUse {...first} /></span>{:else if apps && none}{none}{/if}
        </span>
      </button>
    {/snippet}
  </LinkPreview.Trigger>
  {#if hasCard && apps}
    <LinkPreview.Portal>
      <LinkPreview.Content
        side="bottom"
        align="start"
        alignOffset={-CARD_PADDING}
        sideOffset={-(LINE_FROM_BOTTOM + CARD_TOP)}
        collisionPadding={8}
        class="enter-grow overlay-surface z-50 data-[side=top]:enter-fade data-[side=top]:[translate:0_-40px] rounded-xl! outline-none"
        style="width: max-content; min-width: calc(var(--bits-link-preview-anchor-width) + {CARD_PADDING * 2}px); max-width: 22rem; padding: {CARD_TOP}px {CARD_PADDING}px {CARD_PADDING}px"
        aria-label={appsLabel}
        {onclick}
      >
        {#if apps.length > 0}<AppUseList label={appsLabel} {apps} />
        {:else if none}<p class="h-5 text-meta text-muted-foreground">{none}</p>{/if}
        {#if note}<div class="mt-3 border-t border-border pt-2.5 text-caption text-muted-foreground">{@render note()}</div>{/if}
      </LinkPreview.Content>
    </LinkPreview.Portal>
  {/if}
</LinkPreview.Root>

<style>
  .reading { display: block; width: 100%; min-width: 0; padding-block: 4px; border-radius: 6px; text-align: left; }
  .reading:focus-visible { outline: 2px solid hsl(var(--ring)); outline-offset: 4px; }
</style>
