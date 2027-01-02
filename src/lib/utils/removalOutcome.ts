import type { RemovalResult } from '../models/types';
import { countLabel } from './format';

/** "3 items and part of 1 more", in the CLI's words. Null when nothing went. */
export function takenLabel(whole: number, partly: number, one = 'item', many = `${one}s`): string | null {
  if (partly === 0) return whole > 0 ? countLabel(whole, one, many) : null;
  return whole > 0
    ? `${countLabel(whole, one, many)} and part of ${partly} more`
    : `part of ${countLabel(partly, one, many)}`;
}

/** What a run took, whole or in part: what a list still says about these is out of date. */
export const takenIds = (result: Pick<RemovalResult, 'items'>): Set<string> => new Set(
  result.items.filter((item) => item.status === 'success' || item.status === 'partial').map((item) => item.item_id),
);

/**
 * How a reviewed removal ended, worded once for every reviewed workflow
 * (#528). When nothing was removed the reasons are the whole answer, so they
 * are shown instead of being folded away.
 */
export interface RemovalOutcome {
  headline: string;
  /** Items that are still there, whole or in part. */
  leftCount: number;
  partlyCount: number;
  nothingRemoved: boolean;
  /** Distinct reasons, each with how many items it explains. */
  reasons: { message: string; count: number }[];
}

export function removalOutcome(result: RemovalResult, singular: string, plural: string): RemovalOutcome {
  const partlyCount = result.partial_count;
  const keptCount = result.failed_count + result.skipped_count;
  const taken = takenLabel(result.removed_count, partlyCount, singular, plural);
  const counts = new Map<string, number>();
  for (const item of result.items) {
    if (item.status === 'success') continue;
    const message = item.message.trim() || 'No reason was reported.';
    counts.set(message, (counts.get(message) ?? 0) + 1);
  }
  const nothingRemoved = !taken && keptCount > 0;
  const headline = nothingRemoved ? 'Nothing was removed' : `Permanently removed ${taken ?? countLabel(0, singular, plural)}`;
  return {
    headline: keptCount > 0 ? `${headline} · ${keptCount} kept` : headline,
    leftCount: partlyCount + keptCount,
    partlyCount,
    nothingRemoved,
    reasons: [...counts].map(([message, count]) => ({ message, count })),
  };
}
