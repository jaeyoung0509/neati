import { beforeAll, describe, expect, it } from 'vitest';
import type { DeveloperArtifact, PlanTargetPreview, ScanItem } from '../lib/models/types';
import { cacheLogo, cacheOwner } from '../lib/utils/cacheOwner';
import { cachePiles } from '../lib/utils/cachePiles';
import { cleanReportView, cleanSource, cleanSources } from '../lib/utils/cleanReport';
import { cleanupGuidance } from '../lib/utils/cleanup';
import { cleanupReviewRows, summarizeCleanupReview } from '../lib/utils/cleanupReview';
import { artifactLogo } from '../lib/utils/developerArtifactKinds';
import { loadMoreToolLogos, loadToolLogos, resolveToolLogo } from '../lib/utils/toolLogos';

beforeAll(async () => { await loadToolLogos(); await loadMoreToolLogos(); });

const MB = 1024 * 1024;
/** A cache as the backend sends it: the folder stays raw in `id`, `path` and `owner`, and only `name` is for people. */
const folder = (owner: string, name: string, mb = 1, extra: Partial<ScanItem> = {}) => ({
  id: `system.intensive.user_app_caches.${owner}`, signature_id: 'system.intensive.user_app_caches', name, category: 'system', risk: 'safe',
  path: `~/Library/Caches/${owner}`, size: { logical: mb * MB, allocated: mb * MB }, quality: 'fresh', exists: true,
  disposition: { eligibility: 'auto_cleanable', cleanable_bytes: mb * MB, reason: null },
  cache_metadata: { provider: 'neati', consequence: '' }, unit: { kind: 'child_namespace' }, ownership: { owner, confidence: 'inferred' },
  ...extra,
}) as unknown as ScanItem;
const orca = folder('com.stablyai.orca', 'Orca', 40);
const updater = folder('com.stablyai.orca.ShipIt', 'Orca updater', 8);
const spotify = folder('com.spotify.client', 'Spotify', 30);
const parsecd = folder('com.apple.parsecd', 'macOS parsecd', 2);
const gradle = folder('Gradle', 'Gradle Caches', 20, {
  signature_id: 'dev.gradle.caches', cache_metadata: { provider: 'Gradle' } as never, ownership: { owner: 'Gradle', confidence: 'declared' },
});
const all = [orca, updater, spotify, parsecd, gradle];

describe('whose a cache is, in every list (#643)', () => {
  it('asks for the icon of an app by the raw folder and its name, and for a tool by the catalog', () => {
    expect(cacheLogo(orca)).toEqual({ names: ['com.stablyai.orca', null, 'Orca'], app: true });
    expect(cacheLogo(gradle)).toEqual({ names: ['Gradle', 'dev.gradle.caches', 'Gradle', 'Gradle Caches'], app: false });
    // Found inside an app's folder, with nobody named for it.
    expect(cacheLogo(folder('', 'Slack (Code Cache)', 1, { ownership: undefined, unit: { kind: 'named_subtree' } as never })).app).toBe(true);
    // An entry of the catalog with a name of its own is no app, whoever it is credited to.
    const trash = folder('', 'Trash', 1, { signature_id: 'system.advisory.trash', ownership: undefined, unit: { kind: 'aggregate_advisory' } as never });
    expect(resolveToolLogo(cacheLogo(trash).names, cacheLogo(trash).app)).toBe('neati-trash');
  });

  it('knows a temporary folder by the tool its name starts with, and no other folder', () => {
    const mark = (signature_id: string) => {
      const { names, app } = cacheLogo(folder('vite-cache-8f3c', 'vite-cache-8f3c', 1, { signature_id }));
      return resolveToolLogo(names, app);
    };
    expect(mark('system.developer_temp')).toBe('vite');
    expect(mark('system.intensive.user_app_caches')).toBeNull();
  });

  it('puts an app and its updater in one heap', () => {
    expect(all.map(cacheOwner)).toEqual(['Orca', 'Orca', 'Spotify', 'macOS parsecd', 'Gradle']);
    expect(cachePiles(all).map(({ id, bytes, app }) => [id, bytes / MB, app])).toEqual([
      ['Orca', 48, true], ['Spotify', 30, true], ['Gradle', 20, false], ['macOS parsecd', 2, true],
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
    expect(rows.find((row) => row.id === orca.id)).toMatchObject({ name: 'Orca', logo: ['com.stablyai.orca', null, 'Orca'], app: true });

    const view = cleanReportView({
      caches: {
        plan_id: 'p', started_at: 1, finished_at: 2, total_reclaimed_bytes: 100 * MB, total_failed_bytes: 0, partial_count: 0, failed_count: 0, skipped_count: 0, actual_disk_free_delta: null,
        items: all.map((item) => ({
          item_id: item.id, name: item.name, path: item.path, status: 'success', success: true, estimated_bytes: item.size.allocated!, bytes_reclaimed: item.size.allocated!,
          failure_reason: null, error_message: null,
        })),
      },
      projects: null, sources: cleanSources(all), projectNames: new Map(),
    });
    expect(view.sentence).toBe('Mostly Orca, Spotify and Gradle.');
    expect(view.removed.map(({ label, app, items }) => [label, !!app, items.length])).toEqual([
      ['Orca', true, 2], ['Spotify', true, 1], ['Gradle', false, 1], ['macOS and other apps', false, 1],
    ]);
  });

  it('leaves what is macOS\'s own in its category', () => {
    expect(cleanSource(parsecd)).toMatchObject({ label: 'macOS and other apps', names: [] });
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
