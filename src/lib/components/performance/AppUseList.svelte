<script lang="ts">
  import ToolLogo from '../ToolLogo.svelte';

  /** Apps and what each one uses, most first. The names stand beside the logos. */
  interface Props {
    apps: readonly { name: string; amount: string }[];
    label: string;
    class?: string;
  }

  let { apps, label, class: className = '' }: Props = $props();
</script>

<ul class="space-y-2 {className}" aria-label={label}>
  {#each apps as app (app.name)}
    <li class="flex items-center gap-2.5 text-meta">
      <ToolLogo names={[app.name]} size={18} />
      <span class="min-w-0 flex-1 truncate">{app.name}</span>
      <span class="shrink-0 tabular-nums text-muted-foreground">{app.amount}</span>
    </li>
  {/each}
</ul>
