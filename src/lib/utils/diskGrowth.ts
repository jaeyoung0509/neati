/** Words for what filled the disk (#589). */
import type { DiskGrowth } from '../models/types';
import { formatBytes } from './format';
import type { Behind } from './systemReadings';

/** The places that grew most, or `null` when nothing did. */
export function grownPlaces(growth: DiskGrowth | null, most: number): Behind[] | null {
  if (!growth?.grown.length) return null;
  return growth.grown.slice(0, most).map((place) => ({
    name: place.name, amount: `+${formatBytes(place.grown_by)}`, logo: [place.signature_id, place.name],
  }));
}

/** The span a change was measured over: `this week`, `in 3 days`. */
export function growthSpan(days: number): string {
  if (days <= 1) return 'since yesterday';
  return days >= 6 && days <= 8 ? 'this week' : `in ${days} days`;
}

/** How free space changed over the same span. */
export function freeSpaceLine(growth: Pick<DiskGrowth, 'days' | 'free_before' | 'free_after'>): string {
  const change = growth.free_after - growth.free_before;
  if (Math.abs(change) < 1_000_000_000) return `Free space is about the same as ${growth.days <= 1 ? 'yesterday' : `${growth.days} days ago`}.`;
  return `${formatBytes(Math.abs(change))} ${change < 0 ? 'less' : 'more'} free than ${growth.days <= 1 ? 'yesterday' : `${growth.days} days ago`}.`;
}
