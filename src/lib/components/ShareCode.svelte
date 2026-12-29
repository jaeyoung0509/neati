<script lang="ts">
  import { qrModules, qrPath } from '../utils/qr';

  /**
   * The share link as a code a phone's camera opens (#608). Always dark on
   * white with its quiet margin, in both themes, because that is what cameras
   * read. A link too long for a code shows nothing.
   */
  let { url }: { url: string } = $props();

  const MARGIN = 4;
  let modules = $derived(qrModules(url));
  let side = $derived((modules?.length ?? 0) + MARGIN * 2);
</script>

{#if modules}
  <svg
    class="size-44 shrink-0 rounded-lg bg-white"
    viewBox="{-MARGIN} {-MARGIN} {side} {side}"
    shape-rendering="crispEdges"
    role="img"
    aria-label="QR code for the link"
    data-share-code
  >
    <path d={qrPath(modules)} fill="#000" />
  </svg>
{/if}
