<script lang="ts" generics="Value extends string">
  /** One of a few settings, all in view. Native radios keep the arrow keys. */
  interface Props {
    value: Value;
    options: readonly { value: Value; label: string; title?: string }[];
    /** Names the group for assistive technology. */
    label: string;
  }

  let { value = $bindable(), options, label }: Props = $props();
  const name = $props.id();
</script>

<div role="radiogroup" aria-label={label} class="inline-flex items-center gap-0.5 rounded-[10px] bg-foreground/[0.06] p-[3px]">
  {#each options as option (option.value)}
    <label
      title={option.title}
      class="inline-flex h-7 cursor-default items-center rounded-lg px-3 text-meta whitespace-nowrap transition-[background-color,color] duration-fast has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring {value === option.value ? 'bg-card text-foreground shadow-sm dark:bg-foreground/10' : 'text-muted-foreground hover:text-foreground'}"
    >
      <input type="radio" class="sr-only" {name} value={option.value} bind:group={value} />{option.label}
    </label>
  {/each}
</div>
