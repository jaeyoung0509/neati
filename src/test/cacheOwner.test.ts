import { beforeAll, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import CleanupGuidanceList from '../lib/components/CleanupGuidanceList.svelte';
import CacheRow from '../lib/components/clean/CacheRow.svelte';
import type { DeveloperArtifact, PlanTargetPreview, ScanItem, ScanResult } from '../lib/models/types';
import { cacheLogo, cacheOwner } from '../lib/utils/cacheOwner';
import { cachePiles } from '../lib/utils/cachePiles';
import { cleanReportView, cleanSource, cleanSources } from '../lib/utils/cleanReport';
import { cleanupGuidance, sharedNames } from '../lib/utils/cleanup';
import { cleanupReviewRows, summarizeCleanupReview } from '../lib/utils/cleanupReview';
import { artifactLogo } from '../lib/utils/developerArtifactKinds';
import { loadMoreToolLogos, loadToolLogos, resolveToolLogo } from '../lib/utils/toolLogos';

beforeAll(async () => { await loadToolLogos(); await loadMoreToolLogos(); });

const MB = 1024 * 1024;
/** A cache as the backend sends it: the folder stays raw in `id`, `path` and `owner`, and only `name` and `app` are for people. */
const folder = (owner: string, name: string, mb = 1, extra: Partial<ScanItem> = {}) => ({
  id: `system.intensive.user_app_caches.${owner}`, signature_id: 'system.intensive.user_app_caches', name, category: 'system', risk: 'safe',
  path: `~/Library/Caches/${owner}`, size: { logical: mb * MB, allocated: mb * MB }, quality: 'fresh', exists: true,
  disposition: { eligibility: 'auto_cleanable', cleanable_bytes: mb * MB, reason: null },
  cache_metadata: { provider: 'neati', consequence: '' }, unit: { kind: 'child_namespace' }, ownership: { owner, confidence: 'inferred' },
  ...extra,
}) as unknown as ScanItem;
const orca = folder('com.stablyai.orca', 'Orca', 40, { app: 'Orca' });
const updater = folder('com.stablyai.orca.ShipIt', 'Orca updater', 8, { app: 'Orca' });
const spotify = folder('com.spotify.client', 'Spotify', 30, { app: 'Spotify' });
const parsecd = folder('com.apple.parsecd', 'macOS parsecd', 2);
const gradle = folder('Gradle', 'Gradle Caches', 20, {
  signature_id: 'dev.gradle.caches', cache_metadata: { provider: 'Gradle' } as never, ownership: { owner: 'Gradle', confidence: 'declared' },
});
const all = [orca, updater, spotify, parsecd, gradle];
const markOf = (item: ScanItem) => resolveToolLogo(cacheLogo(item).names, cacheLogo(item).app);

/** What the last clean says after it removed all of `items`. */
const reportOf = (items: ScanItem[]) => cleanReportView({
  caches: {
    plan_id: 'p', started_at: 1, finished_at: 2, total_reclaimed_bytes: items.reduce((sum, item) => sum + item.size.allocated!, 0), total_failed_bytes: 0,
    partial_count: 0, failed_count: 0, skipped_count: 0, actual_disk_free_delta: null,
    items: items.map((item) => ({
      item_id: item.id, name: item.name, path: item.path, status: 'success', success: true, estimated_bytes: item.size.allocated!, bytes_reclaimed: item.size.allocated!,
      failure_reason: null, error_message: null,
    })),
  },
  projects: null, sources: cleanSources(items), projectNames: new Map(),
});

describe('whose a cache is, in every list (#643)', () => {
  it('asks for the icon of an app by the raw folder and its name, and for a tool by the catalog', () => {
    expect(cacheLogo(orca)).toEqual({ names: ['com.stablyai.orca', 'Orca'], app: true });
    expect(cacheLogo(updater)).toEqual({ names: ['com.stablyai.orca.ShipIt', 'Orca'], app: true });
    expect(cacheLogo(gradle)).toEqual({ names: ['Gradle', null, 'dev.gradle.caches', 'Gradle', 'Gradle Caches'], app: false });
    // Found inside an app's folder, with nobody stated for it.
    const inside = folder('', 'Slack (Code Cache)', 1, { ownership: undefined, app: 'Slack' });
    expect([cacheOwner(inside), markOf(inside)]).toEqual(['Slack', 'slack']);
    // A row that could not be read to its end is still that app's.
    expect(cacheOwner(folder('com.stablyai.orca', 'Orca (scan incomplete)', 1, { app: 'Orca' }))).toBe('Orca');
    // An entry of the catalog with a name of its own.
    expect(markOf(folder('', 'Trash', 1, { signature_id: 'system.advisory.trash', ownership: undefined }))).toBe('neati-trash');
  });

  it('knows a temporary folder by the tool its name starts with, and no other folder', () => {
    const mark = (signature_id: string) => markOf(folder('vite-cache-8f3c', 'vite-cache-8f3c', 1, { signature_id }));
    expect(mark('system.developer_temp')).toBe('vite');
    expect(mark('system.intensive.user_app_caches')).toBe('neati-apps');
  });

  it('takes no log, crash report or folder of macOS for an app', () => {
    const dump = '0b8f6f0e-2f7c-4a8e-9d39-0a5d3c6f2b11.dmp';
    const rows = [
      // The catalog says which app these places are from, and they keep its mark.
      [folder('20261220T101530', '20261220T101530', 1, { signature_id: 'system.vscode.session_logs' }), 'vscode'],
      [folder(dump, dump, 1, { signature_id: 'system.arc.completed_crash_reports' }), 'arc'],
      [folder(dump, dump, 1, { signature_id: 'system.brave.completed_crash_reports' }), 'brave'],
      // A tool that is known by the name of its folder.
      [folder('typescript', 'typescript'), 'typescript'],
      [folder('GeoServices', 'GeoServices'), 'neati-apps'],
      [folder('com.apple.DeviceCheck', 'macOS DeviceCheck'), 'apple'],
      [parsecd, 'apple'],
    ] as const;
    expect(rows.map(([item]) => markOf(item))).toEqual(rows.map(([, mark]) => mark));
    for (const [item] of rows) expect(cleanSource(item), item.name).toMatchObject({ label: 'macOS and other apps', names: [] });
  });

  it('puts an app and its updater in one heap', () => {
    expect(all.map(cacheOwner)).toEqual(['Orca', 'Orca', 'Spotify', 'macOS parsecd', 'Gradle']);
    expect(cachePiles(all).map(({ id, bytes, app }) => [id, bytes / MB, app])).toEqual([
      ['Orca', 48, true], ['Spotify', 30, true], ['Gradle', 20, false], ['macOS parsecd', 2, false],
    ]);
  });

  it('says the app and not its folder where a cache is held, reviewed and reported', () => {
    expect(cleanupGuidance(updater).owner).toBe('Orca');
    const targets = all.map((item) => ({
      item_id: item.id, name: item.name, path: item.path, mode: 'permanent_delete', expected_bytes: 1, risk: 'safe', requires_confirmation: false,
    })) as PlanTargetPreview[];
    expect(summarizeCleanupReview(targets, all).groups.map((group) => [group.label, group.targets.length]))
      .toEqual([['Orca', 2], ['Spotify', 1], ['macOS parsecd', 1], ['Gradle', 1]]);
    const rows = cleanupReviewRows(targets, all, []);
    expect(rows.find((row) => row.id === orca.id)).toMatchObject({ name: 'Orca', logo: ['com.stablyai.orca', 'Orca'], app: true });

    const view = reportOf(all);
    expect(view.sentence).toBe('Mostly Orca, Spotify and Gradle.');
    expect(view.removed.map(({ label, app, items }) => [label, !!app, items.length])).toEqual([
      ['Orca', true, 2], ['Spotify', true, 1], ['Gradle', false, 1], ['macOS and other apps', false, 1],
    ]);
  });

});

describe('two folders of one app can be told apart (#643)', () => {
  const logs = folder('com.stablyai.orca', 'Orca', 3, {
    app: 'Orca', id: 'system.intensive.application_logs.com.stablyai.orca', signature_id: 'system.intensive.application_logs',
    path: '/Users/someone/Library/Logs/com.stablyai.orca', description: 'Logs no app is writing to.', quality: 'unavailable',
  });
  const rows = [orca, logs, spotify];

  it('knows the names that more than one row has', () => {
    expect([...sharedNames(rows)]).toEqual(['Orca']);
    expect([...sharedNames([...rows, orca, updater])]).toEqual(['Orca']);
    expect(sharedNames(all).size).toBe(0);
  });

  it('shows where such a row is, in words that do not name the person', () => {
    const { body } = render(CacheRow, { props: { item: logs, placed: true } });
    expect(body.replaceAll(/ title="[^"]*"/g, '')).toContain('~/Library/Logs/com.stablyai.orca');
    expect(body).toContain('Select Orca in ~/Library/Logs/com.stablyai.orca, 3 MB');
    expect(body).not.toContain('Logs no app is writing to.');
    expect(render(CacheRow, { props: { item: logs } }).body).toContain('Logs no app is writing to.');
  });

  it('says it in the details of a scan and in the report of a clean', () => {
    const scan = { categories: [{ category: 'system', items: [{ ...orca, quality: 'unavailable' }, logs, { ...spotify, quality: 'unavailable' }] }] } as unknown as ScanResult;
    const { body } = render(CleanupGuidanceList, { props: { scan, open: true } });
    expect(body).toContain('~/Library/Logs/com.stablyai.orca');
    expect(body).toContain('~/Library/Caches/com.stablyai.orca');
    expect(body).not.toContain('~/Library/Caches/com.spotify.client');
    expect(reportOf(rows).removed.map(({ label, items }) => [label, items.map(({ note }) => note)])).toEqual([
      ['Orca', ['~/Library/Caches/com.stablyai.orca', '~/Library/Logs/com.stablyai.orca']], ['Spotify', [null]],
    ]);
  });
});

describe('a project folder shows the mark of its tool (#643)', () => {
  it('goes by the kind, and by the language when the kind names no tool', () => {
    const mark = (kind: string, ecosystem: string) => resolveToolLogo(artifactLogo({ kind, ecosystem } as DeveloperArtifact));
    expect(mark('c_make_build', 'cpp')).toBe('cmake');
    expect(mark('cargo_stale_units', 'rust')).toBe('rust');
    expect(mark('metals_cache', 'scala')).toBe('scala');
  });
});
