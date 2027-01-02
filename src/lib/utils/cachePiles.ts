import type { ScanItem } from '../models/types';
import { cacheLogo, cacheOwner, type CacheLogo } from './cacheOwner';
import { cleanableBytes } from './cleanup';

/** The caches of one tool or app, as one heap in the cleaning scene. */
export interface Pile extends CacheLogo {
  id: string;
  bytes: number;
}

/** The caches of one tool or app together, largest first. */
export function cachePiles(items: readonly ScanItem[]): Pile[] {
  const piles = new Map<string, Pile>();
  for (const item of items) {
    const id = cacheOwner(item);
    const pile = piles.get(id);
    if (pile) pile.bytes += cleanableBytes(item);
    else piles.set(id, { id, ...cacheLogo(item), bytes: cleanableBytes(item) });
  }
  return [...piles.values()].sort((a, b) => b.bytes - a.bytes);
}
