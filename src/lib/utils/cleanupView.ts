import type { ScanDiscovery, ScanResult } from '../models/types';
import { cleanupAvailability } from './cleanup';
import { scanCompletionNotice } from './cleanupSummary';

export type CleanupFreshness = 'empty' | 'fresh' | 'partial' | 'unavailable' | 'stale' | 'refreshing' | 'failed';

/** Labels describe whether an estimate belongs to a completed, current scan. */
export function cleanupEstimateLabels(freshness: CleanupFreshness, discovery: ScanDiscovery) {
  const current = discovery.status === 'exhausted'
    && (freshness === 'fresh' || freshness === 'partial');
  return {
    current,
    estimateLabel: discovery.status !== 'exhausted' ? 'Found so far'
      : freshness === 'unavailable' ? 'Not measured'
      : freshness === 'partial' ? 'Ready to clean'
      : current ? 'Ready to clean now' : 'Ready at the last scan',
    categoryLabel: current ? 'Ready now'
      : discovery.status !== 'exhausted' ? 'Found so far' : 'At the last scan',
  };
}

/** Presentation of measured facts only; this never makes an item actionable. */
export function cleanupView(scan: ScanResult | null, freshness: CleanupFreshness, discovery: ScanDiscovery, failed: boolean) {
  const items = scan?.categories.flatMap(category => category.items) ?? [];
  const hasMeasuredResults = !!scan && (scan.quality === 'fresh'
    || scan.total_bytes > 0 || items.some(item => item.quality === 'fresh' || item.quality === 'partial'));
  const labels = cleanupEstimateLabels(freshness, discovery);
  const { current } = labels;
  let title = 'Start with a storage scan';
  let description = 'neati looks through application and development caches. Looking does not delete anything.';
  let kind: 'initial' | 'failed' | 'paused' | 'stopped' | 'partial' | 'stale' | 'empty' | 'retained' | 'available' = 'initial';
  if (failed || freshness === 'failed') {
    kind = 'failed'; title = 'The storage scan did not finish';
    description = 'Scan again before you clean.';
  } else if (scan && discovery.status !== 'exhausted') {
    kind = discovery.status;
    title = discovery.status === 'stopped' ? 'The storage scan was stopped' : 'The storage scan is incomplete';
    description = scanCompletionNotice(discovery) ?? title;
  } else if (freshness === 'unavailable' || freshness === 'partial') {
    kind = 'partial'; title = items.length > 0 ? 'Only checked items are shown' : 'Nothing measured yet';
    description = 'neati couldn’t read every location. Scan details says why.';
  } else if (scan && !current) {
    kind = 'stale'; title = 'These results need a fresh scan';
    description = 'Scan again to see what is there now.';
  } else if (scan && items.length === 0) {
    kind = 'empty'; title = 'No caches found';
    description = 'Your tools have not left anything here.';
  } else if (scan && cleanupAvailability(items).ready === 0) {
    kind = 'retained'; title = 'Nothing is ready to clean now';
    description = 'What is left is in use, or its own tool looks after it.';
  } else if (scan) {
    kind = 'available'; title = 'Choose what to clean';
    description = 'Your tools make these again when they need them.';
  }
  return { kind, title, description, items, ...labels, hasMeasuredResults };
}
