<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * A setting said as one sentence. Its underlined words (`SentenceValue`)
   * change it, and what they open stands right under it.
   */
  interface Props {
    /** The name of the setting, for assistive technology. */
    heading: string;
    /** The sentence does not apply right now. */
    off?: boolean;
    children: Snippet;
    /** One switch for the whole sentence. */
    control?: Snippet;
    /** What it means right now, in one line. */
    line?: Snippet;
    panel?: Snippet;
  }

  let { heading, off = false, children, control, line, panel }: Props = $props();
  const id = $props.id();
</script>

<section aria-labelledby={id} class="border-t border-border pt-6">
  <h2 {id} class="sr-only">{heading}</h2>
  <div class="flex items-start justify-between gap-10">
    <div class="min-w-0">
      <p class="sentence" class:off>{@render children()}</p>
      {#if line}<div class="pt-1.5 text-meta text-pretty text-muted-foreground">{@render line()}</div>{/if}
    </div>
    {#if control}<div class="flex h-[1.9rem] shrink-0 items-center">{@render control()}</div>{/if}
  </div>
  {#if panel}<div class="enter-reveal pt-5">{@render panel()}</div>{/if}
</section>

<style>
  .sentence { font-size: 1.1875rem; line-height: 1.9rem; letter-spacing: -0.01em; text-wrap: pretty; transition: color var(--duration-fast); }
  .off { color: hsl(var(--muted-foreground)); }
</style>
