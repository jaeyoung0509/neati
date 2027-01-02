import { readdirSync, readFileSync } from 'node:fs';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
import { countLabel } from '../lib/utils/format';
import { planSizeLabel } from '../lib/utils/removalPlan';
import type { RemovalPlanPreview } from '../lib/models/types';
import { buttonTag, inputTags, isDisabled } from './fixtures/markup';

const T0 = 1_800_000_000_000;

function ask(overrides: Record<string, unknown> = {}) {
  return render(ConfirmDialog, {
    props: {
      title: 'Delete 2 files?', detail: 'This frees 2 MB. Deleting is permanent.', confirmLabel: 'Delete', tone: 'destructive',
      onCancel: () => undefined, onConfirm: () => undefined, ...overrides,
    },
  }).body;
}

// Every question neati asks before it acts is this one dialog (#603).
describe('ConfirmDialog', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(T0);
  });
  afterEach(() => vi.useRealTimers());

  it('asks one question with two answers and names what it is about', () => {
    const body = ask({ items: [{ id: 'a', name: 'movie.mov', detail: '~/Downloads/movie.mov', size: '1 MB' }] });
    expect(body).toMatch(/<h2[^>]*>Delete 2 files\?<\/h2>/);
    expect(body).toContain('Deleting is permanent.');
    expect(body).toContain('title="~/Downloads/movie.mov"');
    expect(isDisabled(buttonTag(body, 'Delete'))).toBe(false);
    expect(isDisabled(buttonTag(body, 'Cancel'))).toBe(false);
    expect(body).not.toContain('Answer soon');
  });

  it('waits while it works, and only a stoppable job keeps a way out', () => {
    const body = ask({ busy: true, busyLabel: 'Deleting…' });
    expect(isDisabled(buttonTag(body, 'Cancel'))).toBe(true);
    expect(body).toMatch(/<button[^>]*aria-busy="true"[^>]*>/);
    expect(body).toContain('role="status"');
    expect(isDisabled(buttonTag(ask({ busy: true, stopLabel: 'Stop' }), 'Stop'))).toBe(false);
  });

  it('does not count an answer until every consent is given', () => {
    const body = ask({ consents: [{ id: 'gone', label: 'I know this cannot be undone' }] });
    expect(body).toContain('I know this cannot be undone');
    expect(isDisabled(buttonTag(body, 'Delete'))).toBe(true);
    expect(isDisabled(buttonTag(body, 'Cancel'))).toBe(false);
  });

  it('says how long the answer counts only near the end, then offers to look again', () => {
    const seconds = Math.floor(T0 / 1000);
    expect(ask({ expiresAt: seconds + 300 })).not.toContain('Answer soon');
    expect(ask({ expiresAt: seconds + 30 })).toContain('Answer soon: 30s remaining');
    const late = ask({ expiresAt: seconds - 1, onExpiryAction: () => undefined });
    expect(late).toContain('role="alert"');
    expect(late).toContain('Look again');
    expect(late).not.toMatch(/<button[^>]*>(?:(?!<\/button>)[\s\S])*?Delete/);
    expect(isDisabled(buttonTag(ask({ expiresAt: seconds - 1 }), 'Delete'))).toBe(true);
  });

  it('lets a person leave out only what may be left out', () => {
    const body = ask({
      picture: createRawSnippet(() => ({ render: () => '<i data-picture></i>' })),
      items: [{ id: 'app', name: 'App' }, { id: 'data', name: 'Caches', detail: '~/Library/Caches/App', checked: false }],
    });
    expect(body).toContain('data-picture');
    expect(inputTags(body, /Caches/).length + (body.match(/role="checkbox"/g)?.length ?? 0)).toBeGreaterThan(0);
    expect(inputTags(body, /^App/)).toEqual([]);
  });

  it('reports a result with a single button', () => {
    const body = ask({ onConfirm: undefined, cancelLabel: 'Done' });
    expect(body.match(/<button/g)).toHaveLength(1);
    expect(body).toContain('Done');
  });

  it('mounts only the rows in view but keeps the height of the whole list', () => {
    const items = Array.from({ length: 10_000 }, (_, index) => ({ id: `${index}`, name: `${index}`, detail: `/p/${index}` }));
    const body = ask({ items });
    expect(body).toContain('title="/p/0"');
    const mounted = body.match(/title="\/p\//g)?.length ?? 0;
    expect(mounted).toBeLessThan(30);
    expect(body).toContain(`height:${(10_000 - mounted) * 48}px`);
  });

  it('is where every view gets its countdown from', () => {
    const views = new URL('../routes/dashboard/', import.meta.url);
    for (const view of readdirSync(views).filter((name) => name.endsWith('.svelte'))) {
      const source = readFileSync(new URL(view, views), 'utf8');
      expect(source, view).not.toContain('formatCountdown(');
      expect(source, view).not.toContain('ttlRemaining(');
    }
  });
});

describe('removal plan wording', () => {
  const plan = (overrides: Partial<RemovalPlanPreview> = {}): RemovalPlanPreview => ({
    id: 'plan-1', item_count: 2, logical_size: 1_000_000, allocated_size: 2_097_152,
    expires_at: 0, size_is_lower_bound: false, left_out: [], ...overrides,
  });

  it('qualifies a lower-bound size and pluralises the count', () => {
    expect(planSizeLabel(plan({ size_is_lower_bound: true }))).toBe('≥ 2 MB');
    expect(planSizeLabel(plan())).toBe('2 MB');
    expect(countLabel(1, 'selected artifact')).toBe('1 selected artifact');
    expect(countLabel(3, 'selected artifact')).toBe('3 selected artifacts');
  });
});
