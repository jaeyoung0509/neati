<script lang="ts" generics="Id extends string | number | null">
  import { onMount, type Snippet } from 'svelte';
  import type { OpenRow } from '../utils/openRow.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * The one way to set something in a sentence (#640): plain words in a row,
   * the chosen ones in a soft clay tint, and one line that helps to choose. A
   * single choice closes the row at once. Arrow keys move between the choices
   * without choosing, because a choice counts as soon as it is made.
   */
  interface Props {
    /** What is chosen here, for assistive technology. */
    label: string;
    choices: readonly { id: Id; name: string; logo?: string }[];
    chosen: readonly Id[];
    /** Several can be chosen, so the row stays open. */
    several?: boolean;
    /** Stays open after a single choice too; read once the choice is made. */
    stays?: boolean;
    disabled?: boolean;
    /** The sentence it opens under; without one it is always there. */
    row?: OpenRow;
    /** In the middle, under a centred sentence. */
    centered?: boolean;
    help?: string;
    onchoose: (id: Id) => void;
    /** What follows the choices, such as another way to choose. */
    children?: Snippet;
    /** What follows the help: a way to settings few people need. */
    further?: Snippet;
  }

  let { label, choices, chosen, several = false, stays = false, disabled = false, row, centered = false, help, onchoose, children, further }: Props = $props();
  const helpId = $props.id();
  let element: HTMLDivElement;
  /** One of a single choice is in the Tab order, like every group of radio buttons. */
  let reached = $state<Id>();
  let inTabOrder = $derived((choices.find(({ id }) => id === reached) ?? choices.find(({ id }) => chosen.includes(id)) ?? choices[0])?.id);

  onMount(() => row?.entered(element));

  function choose(id: Id) {
    onchoose(id);
    if (!several && !stays) row?.close();
  }

  function move(event: KeyboardEvent & { currentTarget: HTMLButtonElement }) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const buttons = [...element.querySelectorAll<HTMLButtonElement>('[aria-checked]')];
    const at = buttons.indexOf(event.currentTarget);
    const to = { ArrowRight: at + 1, ArrowDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1, Home: 0, End: buttons.length - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    buttons[(to + buttons.length) % buttons.length].focus();
  }
</script>

<div class:enter-reveal={row} class:text-center={centered}>
  <div bind:this={element} class="choices" class:centered role={several ? 'group' : 'radiogroup'} aria-label={label} aria-describedby={help ? helpId : undefined}>
    {#each choices as choice (choice.id)}
      <button
        type="button"
        class="choice"
        role={several ? 'checkbox' : 'radio'}
        aria-checked={chosen.includes(choice.id)}
        tabindex={several || choice.id === inTabOrder ? 0 : -1}
        {disabled}
        onclick={() => choose(choice.id)}
        onfocus={() => (reached = choice.id)}
        onkeydown={move}
      >
        {#if choice.logo}<ToolLogo names={[choice.logo]} size={14} />{/if}{choice.name}
      </button>
    {/each}
    {@render children?.()}
  </div>
  {#if help}<p class="pt-1.5 text-meta text-pretty text-muted-foreground"><span id={helpId}>{help}</span> {@render further?.()}</p>{/if}
</div>

<style>
  /* The words line up with the sentence above; only a tint reaches past it. */
  .choices { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; margin-inline: -0.7rem; scroll-margin-block: 2.75rem; }
  .centered { justify-content: center; margin-inline: 0; }
  .choice {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    height: 2rem;
    padding: 0 0.7rem;
    border-radius: 999px;
    transition: background-color var(--duration-fast);
  }
  .choice:hover:not(:disabled) { background: hsl(var(--switch) / 0.07); }
  .choice[aria-checked='true'] { background: hsl(var(--switch) / 0.14); }
  .choice:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .choice:disabled { opacity: 0.6; }
</style>
