<script lang="ts">
  import ToolDetectionPanel from './ToolDetectionPanel.svelte';
  let expanded = $state(false);
</script>

<details class="surface" ontoggle={(event) => { expanded = event.currentTarget.open; }}>
  <summary class="rounded-xl px-4 py-3 text-body focus-visible:ring-2 focus-visible:ring-ring">
    Supported tools and detection status
  </summary>
  {#if expanded}
    <div class="px-4 pb-4"><ToolDetectionPanel /></div>
  {/if}
</details>
