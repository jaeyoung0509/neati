<script lang="ts">
  import { onMount } from 'svelte';
  import type { InstalledApp } from '../../models/types';
  import { appIcon, requestAppIcon } from '../../stores/appIcons.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** The app's own icon; a drawn tile until it is read, or when it has none. */
  let { app, size = 34 }: { app: InstalledApp; size?: number } = $props();
  onMount(() => { void requestAppIcon(app); });
  let icon = $derived(appIcon(app));
</script>

{#if icon}
  <img src={icon} width={size} height={size} alt="" draggable="false" class="shrink-0" />
{:else}
  <span class="inline-flex shrink-0 items-center justify-center" style="width:{size}px;height:{size}px"><ToolLogo names={[app.name]} size={Math.round(size * 0.82)} /></span>
{/if}
