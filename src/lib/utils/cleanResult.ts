import type { CleanFailureReason, CleanItemResult, CleanResult, RemovalResult } from '../models/types';

export type CleanOutcome = 'success' | 'partial' | 'failed';

/**
 * Derives the aggregate cleanup state from the native result so every surface
 * presents a total failure or partial cleanup honestly.
 *
 * The three answers mean:
 * - `success`: the run removed every target the plan authorized.
 * - `partial`: the run removed less than that — a target failed, a target was
 *   only partly removed, or any target was skipped.
 * - `failed`: no target was reached at all, or every target failed.
 *
 * A skipped target is neither a failure nor a success: it was not removed and
 * nothing about it went wrong, so it never counts as a failure, and it never
 * lets a run with an untouched target claim a clean success.
 *
 * The backend's own counts win when the payload carries them: it is the side
 * that knows which targets did not fully clean, and it counts a partial target
 * even when its message is missing. The item inspection below stays as the
 * fallback for a payload recorded before those counts existed.
 */
export function cleanOutcome(
  result: Pick<CleanResult, 'items'> &
    Partial<Pick<CleanResult, 'partial_count' | 'failed_count' | 'skipped_count'>>
): CleanOutcome {
  if (result.items.length === 0) return 'failed';

  const skippedCount =
    result.skipped_count ?? result.items.filter((item) => item.status === 'skipped').length;
  const failedCount =
    result.failed_count ??
    result.items.filter((item) => item.status !== 'skipped' && (!item.success || item.status === 'failed'))
      .length;
  const partialCount =
    result.partial_count ??
    result.items.filter(
      (item) =>
        item.status !== 'skipped' &&
        (item.status === 'partial' ||
          (item.success && item.error_message != null && item.error_message.length > 0))
    ).length;

  if (failedCount === result.items.length) return 'failed';
  if (failedCount > 0 || partialCount > 0 || skippedCount > 0) return 'partial';
  return 'success';
}

/** Mutation channels are independent; a provider can report both in one outcome. */
export function cleanItemAmounts(item: { bytes_reclaimed: number; moved_to_trash_bytes?: number }) {
  return { removed: Math.max(0, item.bytes_reclaimed), moved: Math.max(0, item.moved_to_trash_bytes ?? 0) };
}

/** A target that was gone before the run: nothing was kept and nothing failed (#574). */
export function wasAlreadyGone(item: Pick<CleanItemResult, 'status' | 'failure_reason'>): boolean {
  return item.status === 'skipped' && item.failure_reason === 'not_found';
}

/**
 * What a person needs to know about a target that was not fully removed. The
 * backend's own message names files and OS errors, so it belongs in the details;
 * a reason without a sentence here keeps that message as its explanation.
 */
const REASON_TEXT: Partial<Record<CleanFailureReason, string>> = {
  in_use: 'In use right now. Close the app and clean again.',
  permission_denied: 'macOS did not allow neati to remove some files.',
  changed_since_scan: 'Changed after the scan. Scan again to clean it.',
  blacklisted: 'Protected files were left in place.',
  structured_store: 'Holds app data or settings, so it was left in place.',
  unknown: 'Some files could not be removed.',
};

export interface KeptGroup {
  reason: string;
  items: CleanItemResult[];
  /** Exact backend messages, when `reason` is a summary of them. */
  details: { id: string; name: string; message: string }[];
}

/** Targets that share a reason read as one entry instead of repeating it. */
export function groupByReason(items: CleanItemResult[], fallback: string): KeptGroup[] {
  const groups = new Map<string, KeptGroup>();
  for (const item of items) {
    const summary = item.failure_reason
      ? REASON_TEXT[item.failure_reason] ?? (item.status === 'partial' ? REASON_TEXT.unknown : undefined)
      : undefined;
    const reason = summary ?? (item.error_message || fallback);
    const group = groups.get(reason) ?? { reason, items: [], details: [] };
    group.items.push(item);
    if (summary && item.error_message) {
      group.details.push({ id: item.item_id, name: item.name, message: item.error_message });
    }
    groups.set(reason, group);
  }
  return [...groups.values()];
}

/** A disk reading is independent of cleanup, and may be zero or negative. */
export function diskFreeChange(result: Pick<CleanResult, 'actual_disk_free_delta'>): number | null {
  return result.actual_disk_free_delta != null && Number.isFinite(result.actual_disk_free_delta)
    ? result.actual_disk_free_delta : null;
}

/** What happened to the project build output that ran with a cache clean (#547). */
export interface ProjectCleanOutcome {
  removal: RemovalResult | null;
  /** Why nothing was attempted or finished, when there is no result. */
  error: string | null;
}

/**
 * One verdict for a clean that covered caches and project output: a success
 * only when both halves removed everything they were asked to.
 */
export function combinedCleanOutcome(
  caches: Parameters<typeof cleanOutcome>[0],
  projects: ProjectCleanOutcome | null
): CleanOutcome {
  const cacheOutcome = cleanOutcome(caches);
  if (!projects) return cacheOutcome;
  const removed = projects.removal?.removed_count ?? 0;
  const kept = projects.removal ? projects.removal.failed_count + projects.removal.skipped_count : 1;
  if (cacheOutcome === 'failed') return removed > 0 ? 'partial' : 'failed';
  return kept > 0 ? 'partial' : cacheOutcome;
}
