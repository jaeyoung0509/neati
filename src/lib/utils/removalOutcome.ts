import type { RemovalItemResult, RemovalResult } from '../models/types';
import { countLabel } from './format';

/** "3 items and part of 1 more", in the CLI's words. Null when nothing went. */
export function takenLabel(whole: number, partly: number, one = 'item', many = `${one}s`): string | null {
  if (partly === 0) return whole > 0 ? countLabel(whole, one, many) : null;
  return whole > 0
    ? `${countLabel(whole, one, many)} and part of ${partly} more`
    : `part of ${countLabel(partly, one, many)}`;
}

const isTaken = (item: RemovalItemResult) => item.status === 'success' || item.status === 'partial';
const idsOf = (items: readonly RemovalItemResult[]) => new Set(items.map((item) => item.item_id));

/** What a run took, whole or in part. */
export const takenIds = (result: Pick<RemovalResult, 'items'>): Set<string> => idsOf(result.items.filter(isTaken));

/** What was gone before neati got to it: neither removed nor kept. */
export const goneIds = (items: readonly RemovalItemResult[]): Set<string> => idsOf(items.filter((item) => item.already_gone));

/** What a list made before the run is wrong about now. */
export const outdatedIds = (result: Pick<RemovalResult, 'items'>): Set<string> =>
  idsOf(result.items.filter((item) => isTaken(item) || item.already_gone));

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
  tookSomething: boolean;
  /** Nothing went and something stays, so why is the whole answer. */
  nothingRemoved: boolean;
  /** Distinct reasons, each with how many items it explains. */
  reasons: { message: string; count: number }[];
}

export function removalOutcome(result: RemovalResult, singular: string, plural: string): RemovalOutcome {
  const partlyCount = result.partial_count;
  const keptCount = result.failed_count + result.skipped_count;
  const goneCount = goneIds(result.items).size;
  const taken = takenLabel(result.removed_count, partlyCount, singular, plural);
  const counts = new Map<string, number>();
  for (const item of result.items) {
    if (item.status === 'success' || item.already_gone) continue;
    const message = item.message.trim() || 'No reason was reported.';
    counts.set(message, (counts.get(message) ?? 0) + 1);
  }
  const nothingRemoved = !taken && keptCount > 0;
  const onlyGone = !taken && keptCount === 0 && goneCount > 0;
  const headline = nothingRemoved ? 'Nothing was removed'
    : onlyGone ? `${countLabel(goneCount, singular, plural)} already gone`
      : `Permanently removed ${taken ?? countLabel(0, singular, plural)}`;
  return {
    headline: [headline, keptCount > 0 && `${keptCount} kept`, goneCount > 0 && !onlyGone && `${goneCount} already gone`]
      .filter(Boolean).join(' · '),
    leftCount: partlyCount + keptCount,
    partlyCount,
    tookSomething: taken !== null,
    nothingRemoved,
    reasons: [...counts].map(([message, count]) => ({ message, count })),
  };
}
