import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import CleanReport from '../lib/components/clean/CleanReport.svelte';
import { cleanReportStore } from '../lib/stores/cleanReport.svelte';
import type { CleanItemResult, CleanResult, RemovalResult, ScanItem } from '../lib/models/types';
import { cleanReportView, cleanSource, shownGroups, type CleanReport as Report } from '../lib/utils/cleanReport';
import { shortNames } from '../lib/utils/format';
import { groupByReason } from '../lib/utils/cleanResult';
import { oneButtonResult } from '../lib/utils/oneButtonClean';

const MB = 1024 * 1024;
const item = (id: string, extra: Partial<CleanItemResult> = {}): CleanItemResult => ({
  item_id: id, name: `Cache ${id}`, path: `/tmp/${id}`, status: 'success', success: true,
  estimated_bytes: MB, bytes_reclaimed: MB, failure_reason: null, error_message: null, ...extra,
});
const gone = (id: string) =>
  item(id, { status: 'skipped', success: false, bytes_reclaimed: 0, failure_reason: 'not_found', error_message: 'Already gone' });
const busy = (id: string) =>
  item(id, { status: 'partial', failure_reason: 'in_use', error_message: `1 file(s) could not be removed: /Users/me/${id}: is in use` });
const run = (items: CleanItemResult[], extra: Partial<CleanResult> = {}): CleanResult => ({
  plan_id: 'plan', started_at: 1, finished_at: 2, total_failed_bytes: 0,
  total_reclaimed_bytes: items.reduce((sum, entry) => sum + entry.bytes_reclaimed, 0),
  partial_count: 0, failed_count: 0, skipped_count: 0, items, actual_disk_free_delta: null, ...extra,
});
const removal = (kept: string[], extra: Partial<RemovalResult> = {}): RemovalResult => ({
  removed_count: 1, partial_count: 0, failed_count: 0, skipped_count: kept.length, removed_allocated_size: 30 * MB, size_is_lower_bound: false,
  items: [
    { item_id: 'p1', status: 'success', message: 'Removed' },
    ...kept.map((message, i) => ({ item_id: `k${i}`, status: 'skipped' as const, message })),
  ],
  ...extra,
});
const tools = (names: Record<string, string>) =>
  new Map(Object.entries(names).map(([id, label]) => [id, { label, phrase: label, names: [label] }]));
const report = (extra: Partial<Report>): Report =>
  ({ caches: null, projects: null, sources: new Map(), projectNames: new Map(), ...extra });

afterEach(() => cleanReportStore.clear());

/** What is on the page, and what waits behind a disclosure. */
function page(value: Report): { shown: string; all: string } {
  cleanReportStore.show(value);
  const html = render(CleanReport, { props: { lead: true } }).body.replace(/<!--.*?-->/g, '');
  const words = (part: string) => part.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim();
  return { shown: words(html.split('<details')[0]), all: words(html) };
}

describe('what a clean says at first sight (#628)', () => {
  it('gives the amount and the tools that held most of it, not forty rows', () => {
    const many = Array.from({ length: 38 }, (_, index) => item(`s${index}`, { name: `com.apple.agent${index}`, bytes_reclaimed: 1024 }));
    const { shown, all } = page(report({
      caches: run([item('d', { bytes_reclaimed: 620 * MB }), item('g', { bytes_reclaimed: 230 * MB }), ...many]),
      sources: tools({ d: 'Docker', g: 'Go' }),
    }));
    expect(shown).toBe('850 MB cleaned up Mostly Docker and Go.');
    expect(all).toContain('Permanently removed. Nothing went to the Trash.');
    expect(all).toContain('Docker 1 item 620 MB');
    // The names are recorded nowhere else, so every one can still be found.
    expect(all).toContain('com.apple.agent37');
  });

  it('says mostly only when it is more than half', () => {
    const ids = Array.from({ length: 20 }, (_, index) => `i${index}`);
    const even = report({ caches: run(ids.map((id) => item(id))), sources: tools(Object.fromEntries(ids.map((id) => [id, `Tool ${id}`]))) });
    expect(cleanReportView(even).sentence).toBe('The largest was Tool i0.');
    expect(cleanReportView(report({ caches: run([item('a')]), sources: tools({ a: 'npm' }) })).sentence).toBe('From npm.');
  });

  it('keeps removed bytes and the free-space reading apart, and the reading folded', () => {
    const { shown, all } = page(report({ caches: run([item('a')], { actual_disk_free_delta: -4096 }) }));
    expect(shown).not.toContain('Free space');
    expect(all).toContain('Free space on this Mac changed by −4 KB while caches were cleaned.');
  });

  it('counts caches and project build output together, each with its share', () => {
    const view = cleanReportView(report({
      caches: run([item('a', { bytes_reclaimed: 5 * MB })]), projects: { removal: removal([]), error: null },
      projectNames: new Map([['p1', 'clean1 · Cargo target']]),
    }));
    expect(view.removedBytes).toBe(35 * MB);
    expect(view.sentence).toBe('5 MB of caches and 30 MB of project build output.');
    expect(view.removed[0]).toMatchObject({ label: 'Project build output', items: [{ name: 'clean1 · Cargo target' }] });
    const low = cleanReportView(report({ caches: run([item('a')]), projects: { removal: removal([], { size_is_lower_bound: true }), error: null } }));
    expect(low.sentence).toContain('at least 30 MB');
  });
});

describe('what a clean kept (#574, #628)', () => {
  it('shows each reason once on the page and folds the paths away', () => {
    expect(groupByReason([busy('a'), busy('b')], 'fallback')).toHaveLength(1);
    const { shown, all } = page(report({ caches: run([busy('a'), busy('b')], { partial_count: 2 }) }));
    expect(shown).toContain('2 items were not fully removed');
    expect(shown.split('In use right now.')).toHaveLength(2);
    expect(shown).toContain('Cache a and Cache b');
    expect(shown).not.toContain('/Users/me/');
    expect(all).toContain('/Users/me/a');
  });

  it('keeps a backend sentence that has no summary', () => {
    const [group] = groupByReason([item('a', {
      status: 'skipped', success: false, failure_reason: 'safety_boundary', error_message: 'The owner could not be verified.',
    })], 'fallback');
    expect(group).toMatchObject({ reason: 'The owner could not be verified.', details: [] });
  });

  it('names the reason a project folder stayed, and one that never started', () => {
    const reason = 'Skipped because a running process has files open in this folder.';
    const { shown } = page(report({
      caches: run([item('a')]), projects: { removal: removal([reason]), error: null }, projectNames: new Map([['k0', 'api · Cargo target']]),
    }));
    expect(shown).toContain('1 item was not fully removed');
    expect(shown).toContain(`${reason} api · Cargo target`);
    const refused = cleanReportView(report({ caches: run([item('a')]), projects: { removal: null, error: 'The plan expired.' }, projectNames: new Map([['p1', 'a'], ['p2', 'b']]) }));
    expect(refused).toMatchObject({ keptCount: 2, kept: [{ reason: 'The plan expired.' }] });
  });

  it('counts a project folder that only half went in both places', () => {
    const view = cleanReportView(report({
      caches: run([]),
      projects: {
        removal: removal([], {
          removed_count: 0, partial_count: 1, removed_allocated_size: 30 * MB, size_is_lower_bound: true,
          items: [{ item_id: 'k0', status: 'partial', message: 'It stopped midway.' }],
        }),
        error: null,
      },
      projectNames: new Map([['k0', 'api · Cargo target']]),
    }));
    expect(view.sentence).toBe('Build output from part of 1 project folder.');
    expect(view.removed[0].items).toMatchObject([{ name: 'api · Cargo target' }]);
    expect(view.kept).toEqual([{ reason: 'It stopped midway.', names: ['api · Cargo target'], details: [] }]);
    expect(view.keptCount).toBe(1);
  });

  it('counts a run the way the Quick Panel and the terminal do', () => {
    // One cache went, one went in part; one project went, one was left alone.
    const home = cleanReportView(report({
      caches: run([item('a'), busy('b')], { partial_count: 1 }),
      projects: { removal: removal(['A build is using it.']), error: null },
      projectNames: new Map([['p1', 'web'], ['k0', 'api']]),
    }));
    const quick = oneButtonResult({
      reclaimed_bytes: 32 * MB, removed: 2,
      left: [
        { reference: 'b', name: 'Cache b', status: 'partial', message: 'Stopped.' },
        { reference: 'k0', name: 'api', status: 'skipped', message: 'A build is using it.' },
      ],
    });
    expect([home.keptCount, home.removedBytes]).toEqual([quick.keptCount, 32 * MB]);
    expect(home.kept.flatMap((group) => group.names)).toEqual(quick.kept.flatMap((group) => group.names));
    expect(quick.detail).toBe('2 items and part of 1 more deleted permanently');
  });

  it('states a reason once when a cache and a project share it', () => {
    const view = cleanReportView(report({
      caches: run([item('a', { status: 'failed', success: false, bytes_reclaimed: 0, error_message: 'Stopped.' })]),
      projects: { removal: removal(['Stopped.']), error: null }, projectNames: new Map([['k0', 'api']]),
    }));
    expect(view.kept).toEqual([{ reason: 'Stopped.', names: ['Cache a', 'api'], details: [] }]);
    expect(view.keptCount).toBe(2);
  });

  it('never words a failure as a success', () => {
    const failed = cleanReportView(report({ caches: run([item('a', { status: 'failed', success: false, bytes_reclaimed: 0, failure_reason: 'permission_denied' })]) }));
    expect(failed).toMatchObject({ removedBytes: null, headline: 'Nothing was removed', keptCount: 1, removed: [] });
    expect(failed.announcement).toBe('Nothing was removed. The reason is below. 1 item was not fully removed.');
  });

  it('reads targets that were already gone as neither removed nor failed', () => {
    expect(cleanReportView(report({ caches: run([gone('a')]) }))).toMatchObject({ headline: 'Already gone', keptCount: 0, goneCount: 1 });
    const { shown, all } = page(report({ caches: run([item('a'), gone('b')]) }));
    expect(shown).not.toContain('not fully removed');
    expect(all).toContain('1 item was already gone.');
  });

  it('reads project folders that were already gone the same way', () => {
    const missing = { item_id: 'g', status: 'skipped' as const, message: 'It was already gone.', already_gone: true };
    const some = removal(['It changed.']);
    some.items.push(missing);
    const names = new Map([['p1', 'web'], ['k0', 'api'], ['g', 'old']]);
    expect(cleanReportView(report({ caches: run([gone('b')]), projects: { removal: some, error: null }, projectNames: names })))
      .toMatchObject({ keptCount: 1, kept: [{ reason: 'It changed.', names: ['api'] }], goneCount: 2 });
    // A run of project folders alone says so too.
    const only = removal([], { removed_count: 0, removed_allocated_size: 0, items: [missing] });
    expect(cleanReportView(report({ projects: { removal: only, error: null }, projectNames: names })))
      .toMatchObject({ headline: 'Already gone', removed: [], keptCount: 0, goneCount: 1 });
    const stayed = removal(['It changed.'], { removed_count: 0, removed_allocated_size: 0, items: [{ item_id: 'k0', status: 'skipped', message: 'It changed.' }] });
    expect(cleanReportView(report({ projects: { removal: stayed, error: null }, projectNames: names })).headline).toBe('Nothing was removed');
  });

  it('says that files stayed inside a finished target, with the backend note beside it', () => {
    const note = '4 protected, recent or already gone entries were left alone';
    const { shown, all } = page(report({ caches: run([item('a', { error_message: note })]) }));
    expect(shown).not.toContain('not fully removed');
    expect(all).toContain('Some files inside these were left alone.');
    expect(all).toContain(note);
  });

  it('does not invent an amount for work nobody measured', () => {
    const { shown, all } = page(report({ caches: run([item('a', { bytes_reclaimed: 0 })]) }));
    expect(shown).toBe('Cleanup finished neati could not measure how much was removed.');
    expect(all).toContain('Not measured');
  });
});

describe('whose caches they were (#628)', () => {
  const scanned = (extra: object) => ({
    id: 'x', signature_id: 'system.user_caches', name: 'com.apple.parsecd', category: 'system',
    ownership: { owner: '', confidence: 'unknown' }, cache_metadata: { provider: 'neati' }, ...extra,
  }) as unknown as ScanItem;

  it('names only a tool the backend names', () => {
    expect(cleanSource(scanned({ ownership: { owner: 'Gradle', confidence: 'declared' } })).label).toBe('Gradle');
    expect(cleanSource(scanned({ cache_metadata: { provider: 'Clang' } })).label).toBe('Clang');
    expect(cleanSource(scanned({ category: 'container', cache_metadata: { provider: '' }, unit: { kind: 'container_resource' } })).label).toBe('Docker');
    // An owner read off a folder name is not a name people know.
    expect(cleanSource(scanned({ ownership: { owner: 'com.apple.parsecd', confidence: 'inferred' } })).label).toBe('macOS and other apps');
  });

  it('keeps the list short and loses nothing', () => {
    const groups = Array.from({ length: 9 }, (_, index) => ({ label: `T${index}`, names: [], bytes: 9 - index, atLeast: false, items: [{ id: `${index}`, name: 'n', bytes: 1, note: null }] }));
    const shown = shownGroups(groups);
    expect(shown.map((group) => group.label)).toEqual(['T0', 'T1', 'T2', 'T3', 'T4', 'Everything else']);
    expect(shown[5]).toMatchObject({ bytes: 10, items: { length: 4 } });
    // One leftover row would only rename a tool to "Everything else".
    expect(shownGroups(groups.slice(0, 6))).toHaveLength(6);
    expect(shortNames(['a', 'b', 'c', 'd', 'e'])).toBe('a, b and 3 more');
  });
});
