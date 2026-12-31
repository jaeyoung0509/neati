<script lang="ts">
  import type { Snippet } from 'svelte';
  import { LinkPreview } from 'bits-ui';

  /**
   * A reading that opens its page when pressed, and says what is behind it in
   * a card when pointed at or focused. Without a card it is only the button.
   */
  interface Props {
    /** What the button says to someone who cannot see the gauge. */
    label: string;
    /** The card's own name. */
    cardLabel?: string;
    title?: string;
    onclick: () => void;
    children: Snippet;
    card?: Snippet;
  }

  let { label, cardLabel, title, onclick, children, card }: Props = $props();

  const OPEN_AFTER_MS = 140;
  const CLOSE_AFTER_MS = 120;
</script>

<LinkPreview.Root openDelay={OPEN_AFTER_MS} closeDelay={CLOSE_AFTER_MS} disabled={!card}>
  <LinkPreview.Trigger>
    {#snippet child({ props })}
      <button {...(card ? props : {})} type="button" class="reading" aria-label={label} {title} {onclick}>
        {@render children()}
      </button>
    {/snippet}
  </LinkPreview.Trigger>
  {#if card}
    <LinkPreview.Portal>
      <LinkPreview.Content
        side="top"
        align="center"
        sideOffset={8}
        collisionPadding={12}
        class="enter-menu overlay-surface z-50 w-72 max-w-[calc(100vw-24px)] origin-(--bits-link-preview-content-transform-origin) rounded-xl! p-4 outline-none"
        aria-label={cardLabel}
      >
        {@render card()}
      </LinkPreview.Content>
    </LinkPreview.Portal>
  {/if}
</LinkPreview.Root>

<style>
  .reading { display: block; width: 100%; min-width: 0; padding-block: 4px; border-radius: 6px; text-align: left; }
  .reading:focus-visible { outline: 2px solid hsl(var(--ring)); outline-offset: 4px; }
</style>
