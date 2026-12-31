<script lang="ts">
  import ToolLogo from '../ToolLogo.svelte';

  /** One app and what it uses. Only spans, so it can stand inside a button. */
  interface Props {
    name: string;
    amount: string;
  }

  let { name, amount }: Props = $props();
</script>

<span class="flex h-5 items-center gap-2 text-meta">
  <ToolLogo names={[name]} size={16} />
  <span class="min-w-0 flex-1 truncate">{name}</span>
  <span class="shrink-0 tabular-nums text-muted-foreground">{amount}</span>
</span>
