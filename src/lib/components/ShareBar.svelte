<script lang="ts" module>
  export interface SharePart {
    id: string;
    bytes: number;
    /** Not part of the action: drawn in grey, still taking its room. */
    off?: boolean;
  }

  /** The tint of the part at `rank`; parts past the fifth share the last one. */
  export function shareTone(rank: number, off = false): string {
    return off ? 'share-off' : `share-${Math.min(rank, 4) + 1}`;
  }
</script>

<script lang="ts">
  /**
   * What a total is made of (#579), largest first. The list below states every
   * amount, so the picture is hidden from assistive technology.
   */
  let { parts, active = null, onhover }: {
    parts: readonly SharePart[];
    active?: string | null;
    onhover?: (id: string | null) => void;
  } = $props();
</script>

{#if parts.length > 0}
  <div class="gauge-groove w-full" role="presentation" aria-hidden="true" onmouseleave={() => onhover?.(null)}>
    {#each parts as part, rank (part.id)}
      <div
        role="presentation"
        class="gauge-solid {shareTone(rank, part.off)} {active !== null && active !== part.id ? 'opacity-35' : ''}"
        style="flex-grow: {part.bytes}"
        onmouseenter={() => onhover?.(part.id)}
      ></div>
    {/each}
  </div>
{/if}

