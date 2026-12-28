import type { ScanItem } from '../models/types';
import { cleanableBytes } from './cleanup';

/** One tool's caches, as one heap in the cleaning scene. */
export interface Pile {
  id: string;
  /** Names the tool, most telling first; the last one gives a fallback letter. */
  names: readonly (string | null | undefined)[];
  bytes: number;
}

/** What a cache row looks its tool's mark up by. */
export function cacheNames(item: ScanItem): Pile['names'] {
  return [item.cache_metadata?.provider, item.signature_id, item.ownership?.owner, item.name];
}

/** The caches of one tool together, largest first. */
export function cachePiles(items: readonly ScanItem[]): Pile[] {
  const piles = new Map<string, Pile>();
  for (const item of items) {
    const id = item.cache_metadata?.provider?.trim() || item.ownership?.owner?.trim() || item.name;
    const pile = piles.get(id);
    if (pile) pile.bytes += cleanableBytes(item);
    else piles.set(id, { id, names: cacheNames(item), bytes: cleanableBytes(item) });
  }
  return [...piles.values()].sort((a, b) => b.bytes - a.bytes);
}
