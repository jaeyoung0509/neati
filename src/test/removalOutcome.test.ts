import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import type { RemovalResult } from '../lib/models/types';
import RemovalOutcomeCard from '../lib/components/RemovalOutcomeCard.svelte';
import { outdatedIds, removalOutcome, takenIds, takenLabel } from '../lib/utils/removalOutcome';

const kept = 'Skipped because a running process has files open in this folder.';

function result(removed: number, reasons: string[]): RemovalResult {
  return {
    removed_count: removed,
    partial_count: 0,
    failed_count: 0,
    skipped_count: reasons.length,
    removed_allocated_size: removed * 1024,
    items: [
      ...Array.from({ length: removed }, (_, index) => ({ item_id: `ok-${index}`, status: 'success' as const, message: 'Removed' })),
      ...reasons.map((message, index) => ({ item_id: `kept-${index}`, status: 'skipped' as const, message })),
    ],
    size_is_lower_bound: false,
  };
}

describe('reviewed removal outcome (#528)', () => {
  it('leads with why when nothing was removed', () => {
    const rendered = render(RemovalOutcomeCard, {
      props: { result: result(0, [kept]), singular: 'artifact', plural: 'artifacts' },
    });
    expect(rendered.body).toContain('Nothing was removed · 1 kept');
    expect(rendered.body).toContain('Why nothing was removed:');
    expect(rendered.body).toContain(kept);
    expect(rendered.body).not.toContain('<details');
    expect(rendered.body).not.toContain('Permanently removed 0');
  });

  it('folds the reasons away when something was removed', () => {
    const rendered = render(RemovalOutcomeCard, {
      props: { result: result(2, [kept]), singular: 'artifact', plural: 'artifacts' },
    });
    expect(rendered.body).toContain('Permanently removed 2 artifacts · 1 kept');
    expect(rendered.body).toContain('<details');
    expect(rendered.body).toContain('Why one was kept');
  });

  it('counts a repeated reason once', () => {
    const outcome = removalOutcome(result(0, [kept, kept, 'Skipped because the workspace changed after review.']), 'item', 'items');
    expect(outcome.reasons).toEqual([
      { message: kept, count: 2 },
      { message: 'Skipped because the workspace changed after review.', count: 1 },
    ]);
  });

  it('never counts a part as a whole item', () => {
    expect([[0, 0], [1, 0], [0, 1], [3, 2]].map(([whole, partly]) => takenLabel(whole, partly)))
      .toEqual([null, '1 item', 'part of 1 item', '3 items and part of 2 more']);
    const stopped: RemovalResult = {
      ...result(1, [kept]),
      partial_count: 1,
      size_is_lower_bound: true,
    };
    stopped.items.push({ item_id: 'half', status: 'partial', message: 'It stopped midway.' });
    expect(removalOutcome(stopped, 'app', 'apps')).toMatchObject({
      headline: 'Permanently removed 1 app and part of 1 more · 1 kept',
      leftCount: 2,
      nothingRemoved: false,
    });
    // A list drops the half one too: its size there is no longer true.
    expect([...takenIds(stopped)]).toEqual(['ok-0', 'half']);
    const body = render(RemovalOutcomeCard, { props: { result: stopped, singular: 'app', plural: 'apps' } }).body;
    expect(body).toContain('Why 2 were not fully removed');
    expect(body).toContain('It stopped midway.');
  });

  it('a run that only took a part still removed something', () => {
    const half: RemovalResult = {
      ...result(0, []),
      partial_count: 1,
      items: [{ item_id: 'half', status: 'partial', message: 'It stopped midway.' }],
    };
    expect(removalOutcome(half, 'folder', 'folders')).toMatchObject({
      headline: 'Permanently removed part of 1 folder',
      nothingRemoved: false,
    });
  });

  it('reports a clean run without a kept clause', () => {
    expect(removalOutcome(result(1, []), 'item', 'items').headline).toBe('Permanently removed 1 item');
  });

  it('says of what was gone before that it is gone, not that it was kept', () => {
    const gone = (id: string) => ({ item_id: id, status: 'skipped' as const, message: 'It was already gone.', already_gone: true });
    const some = result(2, [kept]);
    some.items.push(gone('g1'));
    expect(removalOutcome(some, 'folder', 'folders')).toMatchObject({
      headline: 'Permanently removed 2 folders · 1 kept · 1 already gone', leftCount: 1, reasons: [{ message: kept, count: 1 }],
    });
    expect([...takenIds(some)]).toEqual(['ok-0', 'ok-1']);
    expect([...outdatedIds(some)], 'a list must not offer it again').toEqual(['ok-0', 'ok-1', 'g1']);

    const only = { ...result(0, []), items: [gone('g1'), gone('g2')] };
    const { body } = render(RemovalOutcomeCard, { props: { result: only, singular: 'folder', plural: 'folders' } });
    expect(body).toContain('2 folders already gone');
    expect(body).not.toMatch(/kept|removed|Why/);
  });
});
