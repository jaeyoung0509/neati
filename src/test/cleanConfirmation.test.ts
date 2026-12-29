import { readFileSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { CleanResult, DeveloperArtifact, PlanPreview, RemovalResult } from '../lib/models/types';
import CleanupReviewDialog from '../lib/components/CleanupReviewDialog.svelte';
import CleanResultModal from '../lib/components/CleanResultModal.svelte';
import { combinedCleanOutcome } from '../lib/utils/cleanResult';
import { handleSegmentedTabKeydown } from '../lib/utils/segmentedTabs';

const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');
const MB = 1024 * 1024;

const plan = {
  id: 'plan', mode: 'permanent_delete',
  targets: [{ item_id: 'npm', name: 'npm cache', path: '/caches/npm', expected_bytes: 5 * MB, mode: 'permanent_delete', risk: 'safe' }],
} as unknown as PlanPreview;
const project = {
  id: 'p1', project_name: 'clean1', kind: 'cargo_target', path: '/work/clean1/target', allocated_bytes: 30 * MB,
} as unknown as DeveloperArtifact;
const caches = {
  plan_id: 'plan', started_at: 1, finished_at: 2, total_reclaimed_bytes: 5 * MB, total_failed_bytes: 0,
  partial_count: 0, failed_count: 0, skipped_count: 0, actual_disk_free_delta: null,
  items: [{ item_id: 'npm', name: 'npm cache', path: '/caches/npm', status: 'success', success: true, bytes_reclaimed: 5 * MB, failure_reason: null, error_message: null }],
} as unknown as CleanResult;
const removal = (kept: string[]): RemovalResult => ({
  removed_count: 1, failed_count: 0, skipped_count: kept.length, removed_allocated_size: 30 * MB,
  items: [{ item_id: 'p1', success: true, message: 'Removed' }, ...kept.map((message, i) => ({ item_id: `k${i}`, success: false, message }))],
});

describe('Clean names everything it deletes (#547)', () => {
  it('lists project build output, its path and one total in the confirmation', () => {
    const body = text(render(CleanupReviewDialog, { props: { plan, projects: [project], onCancel() {}, onConfirm() {} } }).body);
    expect(body).toContain('Delete 2 items?');
    expect(body).toContain('This frees about 35 MB.');
    expect(body).toContain('clean1 ·');
    expect(body).toContain('/work/clean1/target');
    expect(body).toContain('Deleting is permanent, so nothing goes to the recoverable-delete location.');
    expect(body).toContain('build project output again');
  });

  it('says nothing about projects when none are part of the plan', () => {
    const body = text(render(CleanupReviewDialog, { props: { plan, onCancel() {}, onConfirm() {} } }).body);
    expect(body).toContain('Delete 1 item?');
    expect(body).not.toContain('project output');
  });

  it('reports caches and projects in one result, with the backend reason for what stayed', () => {
    const reason = 'Skipped because a running process has files open in this folder.';
    const body = text(render(CleanResultModal, { props: { result: caches, projects: { removal: removal([reason]), error: null }, onClose() {} } }).body);
    expect(body).toContain('Some items were kept');
    expect(body).toContain('35 MB');
    expect(body).toContain('Caches 5 MB · Projects 30 MB');
    expect(body).toContain(reason);
  });

  it('is a success only when both halves removed everything', () => {
    expect(combinedCleanOutcome(caches, null)).toBe('success');
    expect(combinedCleanOutcome(caches, { removal: removal([]), error: null })).toBe('success');
    expect(combinedCleanOutcome(caches, { removal: removal(['in use']), error: null })).toBe('partial');
    expect(combinedCleanOutcome(caches, { removal: null, error: 'expired' })).toBe('partial');
  });
});

describe('keyboard access (#548)', () => {
  it('steps over disabled tabs', () => {
    const onSelect = vi.fn();
    const press = (key: string, index: number) => handleSegmentedTabKeydown(
      { key, preventDefault() {} } as KeyboardEvent, index,
      [{ id: 'a' }, { id: 'b', disabled: true }, { id: 'c' }], null, onSelect);
    press('ArrowRight', 0); press('ArrowLeft', 0); press('End', 0);
    expect(onSelect.mock.calls.map(([id]) => id)).toEqual(['c', 'c', 'c']);
  });

  it('gives surfaces that own their box-shadow an outline for focus', () => {
    // An unlayered box-shadow hides Tailwind's shadow-based ring.
    const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
    for (const selector of ['.neati-action:focus-visible', '.liquid-sidebar button:focus-visible']) {
      expect(css.split(selector)[1]?.split('}')[0]).toContain('outline: 2px solid hsl(var(--ring))');
    }
  });
});
