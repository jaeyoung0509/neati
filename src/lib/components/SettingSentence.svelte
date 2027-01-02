<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * A setting said as one sentence. Its underlined words (`SentenceValue`)
   * change it: what they open (`ChoiceRow`) stands right under it, and what the
   * setting means right now comes last.
   */
  interface Props {
    /** The name of the setting, for assistive technology. */
    heading: string;
    /** The sentence does not apply right now. */
    off?: boolean;
    children: Snippet;
    /** One switch for the whole sentence. */
    control?: Snippet;
    /** What the pressed word opens. */
    choices?: Snippet;
    /** What it means right now, in one line. */
    line?: Snippet;
  }

  let { heading, off = false, children, control, choices, line }: Props = $props();
  const id = $props.id();
</script>

<section aria-labelledby={id} class="border-t border-border pt-6">
  <h2 {id} class="sr-only">{heading}</h2>
  <div class="flex items-start justify-between gap-10">
    <p class="sentence" class:off>{@render children()}</p>
    {#if control}<div class="flex h-[1.9rem] shrink-0 items-center">{@render control()}</div>{/if}
  </div>
  {#if choices}<div class="pt-2">{@render choices()}</div>{/if}
  {#if line}<div class="pt-1.5 text-meta text-pretty text-muted-foreground">{@render line()}</div>{/if}
</section>

<style>
  .sentence { min-width: 0; font-size: 1.1875rem; line-height: 1.9rem; letter-spacing: -0.01em; text-wrap: pretty; transition: color var(--duration-fast); }
  .off { color: hsl(var(--muted-foreground)); }
</style>
