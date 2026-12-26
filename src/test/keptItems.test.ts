import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import CleanResultModal from '../lib/components/CleanResultModal.svelte';
import type { CleanItemResult, CleanResult } from '../lib/models/types';
import { cleanOutcome, groupByReason } from '../lib/utils/cleanResult';

const item = (id: string, extra: Partial<CleanItemResult>): CleanItemResult => ({
  item_id: id, name: `Cache ${id}`, path: `/tmp/${id}`, status: 'success', success: true,
  estimated_bytes: 1024, bytes_reclaimed: 1024, moved_to_trash_bytes: 0,
  failure_reason: null, error_message: null, ...extra,
});
const run = (items: CleanItemResult[], counts: Partial<CleanResult> = {}): CleanResult => ({
  plan_id: 'plan', started_at: 1, finished_at: 2, total_reclaimed_bytes: 1024, total_failed_bytes: 0,
  partial_count: 0, failed_count: 0, skipped_count: 0, items, actual_disk_free_delta: 0, ...counts,
} as CleanResult);
const body = (result: CleanResult) =>
  render(CleanResultModal, { props: { result, onClose: () => undefined } }).body.replace(/<!--.*?-->/g, '');

describe('what a clean kept (#574)', () => {
  it('reads a target that was already gone as done', () => {
    const result = run([
      item('a', {}),
      item('go', { status: 'skipped', success: false, bytes_reclaimed: 0, failure_reason: 'not_found', error_message: 'Already gone' }),
    ]);
    expect(cleanOutcome(result)).toBe('success');
    const text = body(result);
    expect(text).toContain('Cleanup complete');
    expect(text).toContain('1 item was already gone.');
    expect(text).not.toContain('skipped');
  });

  it('does not claim everything is gone when a finished target kept files', () => {
    const text = body(run([item('a', { error_message: '4 protected, recent or already gone entries were left alone' })]));
    expect(text).toContain('Cleanup complete');
    expect(text).toContain('Files that apps still need were left in place');
    expect(text).not.toContain('Everything you selected was permanently removed');
  });

  it('states a shared reason once and folds the paths away', () => {
    const busy = (id: string) => item(id, {
      status: 'partial', failure_reason: 'in_use', error_message: `1 file(s) could not be removed: /Users/me/${id}: is in use`,
    });
    const groups = groupByReason([busy('a'), busy('b')], 'fallback');
    expect(groups).toHaveLength(1);
    expect(groups[0].details).toHaveLength(2);
    const text = body(run([busy('a'), busy('b')], { partial_count: 2 }));
    expect(text.split('In use right now.')).toHaveLength(2);
    const [beforeDetails] = text.split('<details');
    expect(beforeDetails).not.toContain('/Users/me/');
  });

  it('keeps a backend sentence that has no summary', () => {
    const [group] = groupByReason([item('a', {
      status: 'skipped', success: false, failure_reason: 'safety_boundary', error_message: 'The owner could not be verified.',
    })], 'fallback');
    expect(group).toMatchObject({ reason: 'The owner could not be verified.', details: [] });
  });
});
