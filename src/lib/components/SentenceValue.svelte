<script lang="ts">
  /** A word in a sentence that can be changed: underlined, and it opens its choices. */
  interface Props {
    text: string;
    /** What pressing it changes, for assistive technology. */
    label: string;
    open: boolean;
    disabled?: boolean;
    onclick: () => void;
  }

  let { text, label, open, disabled = false, onclick }: Props = $props();
</script>

<button type="button" aria-label={`${text}. ${label}`} aria-expanded={open} {disabled} {onclick}>{text}</button>

<style>
  button {
    display: inline;
    font-weight: 450;
    font-variant-numeric: tabular-nums;
    text-decoration: underline;
    text-decoration-color: hsl(var(--switch));
    text-decoration-thickness: 1.5px;
    text-underline-offset: 0.28em;
    border-radius: 4px;
    transition: color var(--duration-fast);
  }
  button:hover:not(:disabled), button[aria-expanded='true'] { color: hsl(var(--switch)); }
  button:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
</style>
