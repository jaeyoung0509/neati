<script lang="ts">
  import type { InstalledApp } from '../../models/types';
  import { appIcon, requestAppIcon } from '../../stores/appIcons.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** The app's own icon; a drawn tile until it is read, or when it has none. */
  let { app, size = 34 }: { app: InstalledApp; size?: number } = $props();
  let icon = $derived(appIcon(app));

  /** Reads the icon once the row is near the screen, so a long list costs nothing. */
  function whenNear(node: HTMLElement) {
    if (typeof IntersectionObserver === 'undefined') {
      void requestAppIcon(app);
      return;
    }
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      void requestAppIcon(app);
    }, { rootMargin: '240px' });
    observer.observe(node);
    return () => observer.disconnect();
  }
</script>

{#if icon}
  <img src={icon} width={size} height={size} alt="" draggable="false" class="shrink-0" />
{:else}
  <span {@attach whenNear} class="inline-flex shrink-0 items-center justify-center" style="width:{size}px;height:{size}px"><ToolLogo names={[app.name]} size={Math.round(size * 0.82)} /></span>
{/if}
