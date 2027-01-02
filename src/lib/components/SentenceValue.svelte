<script lang="ts" generics="Name extends string">
  import type { OpenRow } from '../utils/openRow.svelte';

  /** A word in a sentence that can be changed: underlined, and it opens its choices. */
  interface Props {
    row: OpenRow<Name>;
    /** The choices it opens. */
    name: Name;
    text: string;
    /** What pressing it changes, for assistive technology. */
    label: string;
    /** The comma or full stop behind it, which never starts a line of its own. */
    then?: string;
  }

  let { row, name, text, label, then = '' }: Props = $props();
</script>

<!-- A button is a box of its own in the line. A long text wraps inside it, so what follows the text is in there as well. -->
<button type="button" aria-label={`${text}. ${label}`} aria-expanded={row.name === name} onclick={(event) => row.press(name, event)}><span class="word">{text}</span>{#if then}<span aria-hidden="true">{then}</span>{/if}</button>

<style>
  button { text-align: start; border-radius: 4px; }
  .word {
    font-weight: 450;
    font-variant-numeric: tabular-nums;
    text-decoration: underline;
    text-decoration-color: hsl(var(--switch));
    text-decoration-thickness: 1.5px;
    text-underline-offset: 0.28em;
    transition: color var(--duration-fast);
  }
  button:hover .word, button[aria-expanded='true'] .word { color: hsl(var(--switch)); }
  button:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
</style>
