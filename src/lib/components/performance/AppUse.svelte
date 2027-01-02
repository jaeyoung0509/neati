<script lang="ts">
  import type { Behind } from '../../utils/systemReadings';
  import ToolLogo from '../ToolLogo.svelte';

  /** One app, or one place on the disk, and what it uses. Only spans, so it can stand inside a button. */
  let { name, amount, logo }: Behind = $props();
</script>

<span class="flex h-5 items-center gap-2 text-meta">
  <ToolLogo names={logo ?? [name]} app={!logo} size={16} />
  <span class="min-w-0 flex-1 truncate">{name}</span>
  <span class="shrink-0 tabular-nums text-muted-foreground">{amount}</span>
</span>
