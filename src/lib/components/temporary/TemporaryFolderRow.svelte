<script lang="ts">
  import type { TemporaryStorageItem } from '../../models/types';
  import { formatBytes } from '../../utils/format';
  import { folderName, temporaryFacts, wholeFolder } from '../../utils/temporaryFolders';
  import Checkbox from '../Checkbox.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** One temporary folder. A row without `onChoose` only says why it stays. */
  interface Props {
    item: TemporaryStorageItem;
    selectedIds?: readonly string[];
    disabled?: boolean;
    onChoose?: (optionId: string, checked: boolean) => void;
  }

  let { item, selectedIds = [], disabled = false, onChoose }: Props = $props();

  let whole = $derived(wholeFolder(item));
  let generated = $derived(item.options.filter((option) => option.mode === 'generated_subtree' && !option.blocked_reason));
</script>

<li class="py-1" aria-label={item.name}>
  <div class="row">
    {#if onChoose && whole}
      <Checkbox class="h-8 w-6 shrink-0" checked={selectedIds.includes(whole.id)} disabled={disabled || !!whole.blocked_reason} onchange={(checked) => onChoose(whole.id, checked)} ariaLabel={`Delete all of ${item.name}`} />
    {/if}
    {#if item.agent}<ToolLogo names={[item.agent]} size={20} />{/if}
    <span class="min-w-0 flex-1" title={item.path}>
      <span class="block truncate text-body">{item.name}</span>
      <span class="block text-caption text-muted-foreground">
        {onChoose ? temporaryFacts(item) : whole?.blocked_reason}
      </span>
    </span>
    <span class="shrink-0 text-body tabular-nums">
      {#if item.allocated_bytes === null}<span class="text-caption text-muted-foreground">Size unknown</span>
      {:else}{#if item.partial}<span class="text-caption text-muted-foreground">at least </span>{/if}{formatBytes(item.allocated_bytes)}{/if}
    </span>
  </div>
  {#if onChoose}
    {#each generated as option (option.id)}
      <div class="row min-h-9! pl-9 text-meta">
        <Checkbox class="h-7 w-6 shrink-0" checked={selectedIds.includes(option.id)} {disabled} onchange={(checked) => onChoose(option.id, checked)} ariaLabel={`Delete only ${folderName(option.path)} in ${item.name}`} />
        <span class="min-w-0 flex-1">Only {folderName(option.path)}, which your tools build again</span>
        <span class="shrink-0 tabular-nums">{option.allocated_bytes === null ? '' : formatBytes(option.allocated_bytes)}</span>
      </div>
    {/each}
    <details class="pl-9 text-caption text-muted-foreground">
      <summary>Where it is</summary>
      <p class="mt-1 break-all">{item.path}</p>
      <ul>{#each item.usage.evidence as evidence}<li class="break-words">{evidence}</li>{/each}</ul>
      <p>{item.usage.limitation}</p>
    </details>
  {/if}
</li>
