<script lang="ts">
  import { projectCleanupStore as store } from '../../stores/projectCleanup.svelte';
  import { artifactLogo, developerArtifactKindLabel } from '../../utils/developerArtifactKinds';
  import { formatBytes } from '../../utils/format';
  import Checkbox from '../Checkbox.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** Which project folders "Clean everything" includes (#494). */
  let { disabled = false }: { disabled?: boolean } = $props();
  let selected = $derived(new Set(store.selectedIds));
</script>

<details data-project-folder-choice>
  <summary class="w-fit cursor-pointer rounded-sm text-meta text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
    Choose project folders ({store.selectedItems.length} of {store.items.length})
  </summary>
  <ul class="rows mt-2" aria-label="Project build output">
    {#each store.items as item (item.id)}
      {@const kind = developerArtifactKindLabel(item.kind)}
      <li class="row">
        <Checkbox
          class="h-8 w-6 shrink-0"
          checked={selected.has(item.id)}
          {disabled}
          onchange={(checked) => store.toggle(item.id, checked)}
          ariaLabel={`Select ${item.project_name} ${kind}`}
        />
        <ToolLogo names={artifactLogo(item)} size={20} />
        <span class="min-w-0 flex-1" title={item.path}>
          <span class="block truncate text-body">{item.project_name}</span>
          <span class="block truncate text-caption text-muted-foreground">{kind} · rebuilt by the next build</span>
        </span>
        <span class="shrink-0 text-body tabular-nums">{formatBytes(item.allocated_bytes)}</span>
      </li>
    {/each}
  </ul>
</details>
