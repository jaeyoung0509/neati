import type { CleanFailureReason, CleanItemResult, CleanResult, RemovalResult } from '../models/types';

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
