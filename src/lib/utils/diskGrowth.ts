/** Words for what filled the disk (#589). */
import type { DiskGrowth } from '../models/types';
import { formatBytes } from './format';

/** The span a change was measured over: `this week`, `in 3 days`. */
export function growthSpan(days: number): string {
  if (days <= 1) return 'since yesterday';
  return days >= 6 && days <= 8 ? 'this week' : `in ${days} days`;
}

/** `Xcode DerivedData grew 6 GB this week.`, or `null` when nothing notable did. */
export function growthHeadline(growth: DiskGrowth | null): string | null {
  const most = growth?.grown[0];
  return growth && most ? `${most.name} grew ${formatBytes(most.grown_by)} ${growthSpan(growth.days)}.` : null;
}

/** How free space changed over the same span. */
export function freeSpaceLine(growth: Pick<DiskGrowth, 'days' | 'free_before' | 'free_after'>): string {
  const change = growth.free_after - growth.free_before;
  if (Math.abs(change) < 1_000_000_000) return `Free space is about the same as ${growth.days <= 1 ? 'yesterday' : `${growth.days} days ago`}.`;
  return `${formatBytes(Math.abs(change))} ${change < 0 ? 'less' : 'more'} free than ${growth.days <= 1 ? 'yesterday' : `${growth.days} days ago`}.`;
}
