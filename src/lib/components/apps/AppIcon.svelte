<script lang="ts">
  import { appIcon, requestAppIcon, type AppIconSource } from '../../stores/appIcons.svelte';
  import { whenNear } from '../../utils/nearScreen';
  import ToolLogo from '../ToolLogo.svelte';

  /** The icon of one app on a page about apps, or its mark or a tile when it has none to read. */
  let { source, size = 34 }: { source: AppIconSource; size?: number } = $props();
  let icon = $derived(appIcon(source));

  const watch = (node: Element) => whenNear(node, () => void requestAppIcon(source));
</script>

{#if icon}
  <img src={icon} width={size} height={size} alt="" draggable="false" class="shrink-0" />
{:else}
  <!-- Another version of the app is asked for again. -->
  {#key source.key}
    <span {@attach watch} class="inline-flex shrink-0 items-center justify-center" style="width:{size}px;height:{size}px">
      {#if icon === null}<ToolLogo names={[source.name]} app size={Math.round(size * 0.82)} />{/if}
    </span>
  {/key}
{/if}
