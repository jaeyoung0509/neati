/** The preview's scan, its plan and its cleanup. */
import type {
  Category,
  CategoryResult,
  CleanEvent,
  OneButtonActivity,
  OneButtonOutcome,
  OneButtonPreview,
  CleanItemResult,
  CleanResult,
  PlanPreview,
  CleanupQuitPreview,
  CleanupHistoryEntry,
  PublishedScan,
  ScanDiscovery,
  ScanEvent,
  ScanItem,
  ScanResult,
} from '../../models/types';
import { createOneButtonCleanMock } from './oneButtonClean';
import { cleanableBytes, isAutoCleanable, isCleanable, observedBytes } from '../../utils/cleanup';

/** Every eligibility state, in the order an aggregate reports its buckets. */
const ELIGIBILITY_ORDER = [
  'auto_cleanable',
  'reviewable',
  'recent',
  'policy_gated',
  'advisory',
  'blocked',
] as const;

/**
 * The eligibility breakdown an aggregate carries, summed from the very items
 * the fixture reports, so the buckets and the rows can never disagree.
 */
function eligibilityFor(items: ScanItem[]): NonNullable<CategoryResult['eligibility']> {
  return {
    buckets: ELIGIBILITY_ORDER.map((eligibility) => {
      const matching = items.filter(
        (item) => (item.disposition?.eligibility ?? 'blocked') === eligibility
      );
      return {
        eligibility,
        observed_bytes: matching.reduce((acc, item) => acc + observedBytes(item), 0),
        cleanable_bytes: matching.reduce((acc, item) => acc + cleanableBytes(item), 0),
        items: matching.length,
      };
    }),
  };
}

/** Folders in Library/Caches, whose they are, and what the backend calls them. */
const APP_CACHES: readonly (readonly [folder: string, app: string, name: string, mb: number])[] = [
  ['com.stablyai.orca', 'Orca', 'Orca', 1_140],
  ['com.spotify.client', 'Spotify', 'Spotify', 905],
  ['com.example.paperboat', 'Paperboat', 'Paperboat', 610],
  ['com.stablyai.orca.ShipIt', 'Orca', 'Orca updater', 236],
  ['us.zoom.xos', 'Zoom', 'Zoom', 128],
  ['com.apple.Music', 'Music', 'Music', 74],
];
const APP_CACHE_BYTES = APP_CACHES.reduce((sum, [, , , mb]) => sum + mb * 1024 * 1024, 0);

let lastMockScan: (PublishedScan & { discovery: ScanDiscovery }) | null = null;

/** The preview scan a `cancelScan` call can still stop. */
let activeMockScanId: string | null = null;
let mockScanCancelled = false;

/**
 * What a stopped preview scan reports: only the categories the walk had
 * reached, and — as natively — the durable reason it is incomplete and the
 * `cancelled` flag. The preview must never state a tree the walk never read.
 */
function cancelledMockScan(scanId: string, reached: CategoryResult[]): ScanResult {
  const total = (pick: (category: CategoryResult) => number) =>
    reached.reduce((sum, category) => sum + pick(category), 0);
  return {
    scan_id: scanId,
    valid_for_seconds: 300,
    started_at: Math.floor(Date.now() / 1000) - 1,
    finished_at: Math.floor(Date.now() / 1000),
    categories: reached,
    total_bytes: total((category) => category.total_bytes),
    cleanable_bytes: total((category) => category.cleanable_bytes ?? 0),
    safe_bytes: total((category) => category.safe_bytes),
    rebuild_bytes: total((category) => category.rebuild_bytes),
    manual_bytes: total((category) => category.manual_bytes),
    quality: 'partial',
    incomplete_reasons: ['Scan was cancelled before completion'],
    gaps: [{ kind: 'cancelled', count: 1 }],
    skipped_entry_count: total((category) => category.skipped_entry_count ?? 0),
    incomplete_item_count: total((category) => category.incomplete_item_count ?? 0),
    eligibility: eligibilityFor(reached.flatMap((category) => category.items as ScanItem[])),
    suppressed_duplicate_count: 0,
    suppressed_duplicate_bytes: 0,
    suppressed_overlap_count: 0,
    suppressed_overlap_bytes: 0,
    ambiguous_overlap_count: 0,
    ambiguous_overlap_bytes: 0,
    cancelled: true,
  };
}

// The ready caches are the mock scan's; the module itself holds no rule.
const oneButtonCleanMock = createOneButtonCleanMock(() =>
  (lastMockScan?.result.categories ?? [])
    .flatMap((category) => category.items)
    .filter((item) => isAutoCleanable(item) && cleanableBytes(item) > 0)
);

export const cleanupMock = {
  async startScan(
    onEvent: (event: ScanEvent) => void,
    _categories?: Category[]
  ): Promise<PublishedScan> {
    return new Promise((resolve) => {
      const scanId = 'mock-scan-' + Date.now();
      activeMockScanId = scanId;
      mockScanCancelled = false;
      onEvent({ type: 'Started', scan_id: scanId });
      // The categories the walk has finished, so a stopped scan reports what it
      // read instead of the whole tree.
      const reached: Category[] = [];

      setTimeout(() => {
        if (mockScanCancelled) return;
        reached.push('ai');
        // The walk names the root it is reading before it reports what is in
        // it, so the preview states the same progress the backend streams.
        onEvent({ type: 'CategoryStarted', category: 'ai' });
        onEvent({
          type: 'RootStarted',
          category: 'ai',
          signature_id: 'ai.cursor.cache',
          name: 'Cursor Editor Cache',
          root: '~/Library/Caches/Cursor',
        });

        onEvent({
          type: 'ItemFound',
          item: {
            id: 'ai.cursor.cache',
            signature_id: 'ai.cursor.cache',
            name: 'Cursor Editor Cache',
            category: 'ai',
            risk: 'safe',
            path: '~/Library/Caches/Cursor',
            size: { logical: 2.1 * 1024 * 1024 * 1024, allocated: 2.1 * 1024 * 1024 * 1024 },
            file_count: 3200,
            description: 'Compiled code and page data Cursor makes again when it opens.',
            cache_metadata: { provider: 'Cursor', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 2.1 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({
          type: 'ItemFound',
          item: {
            id: 'ai.claude.logs',
            signature_id: 'ai.claude.logs',
            name: 'Claude Code Logs',
            category: 'ai',
            risk: 'safe',
            path: '~/.claude/logs',
            size: { logical: 1.1 * 1024 * 1024 * 1024, allocated: 1.1 * 1024 * 1024 * 1024 },
            file_count: 140,
            description: 'Logs from Claude Code and its MCP servers.',
            cache_metadata: { provider: 'Claude Code', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 1.1 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({ type: 'CategoryFinished', category: 'ai', bytes: 3.2 * 1024 * 1024 * 1024, item_count: 2 });
      }, 150);

      setTimeout(() => {
        if (mockScanCancelled) return;
        reached.push('developer');
        onEvent({ type: 'CategoryStarted', category: 'developer' });
        onEvent({
          type: 'RootStarted',
          category: 'developer',
          signature_id: 'dev.go.build',
          name: 'Go Build Cache',
          root: '~/Library/Caches/go-build',
        });

        onEvent({
          type: 'ItemFound',
          item: {
            id: 'dev.go.build',
            signature_id: 'dev.go.build',
            name: 'Go Build Cache',
            category: 'developer',
            risk: 'safe',
            path: '~/Library/Caches/go-build',
            size: { logical: 3.1 * 1024 * 1024 * 1024, allocated: 3.1 * 1024 * 1024 * 1024 },
            file_count: 12000,
            description: 'Compiled packages. The next Go build compiles them again.',
            cache_metadata: { provider: 'Go', management_mode: 'neati', artifact_kind: 'build_artifact', consequence: 'Packages will compile again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 3.1 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({
          type: 'ItemFound',
          item: {
            id: 'dev.cargo.registry.cache',
            signature_id: 'dev.cargo.registry.cache',
            name: 'Cargo Registry Cache',
            category: 'developer',
            risk: 'rebuild',
            path: '~/.cargo/registry/cache',
            size: { logical: 2.0 * 1024 * 1024 * 1024, allocated: 2.0 * 1024 * 1024 * 1024 },
            file_count: 850,
            description: 'Crate downloads. Cargo fetches them again when a build needs them.',
            cache_metadata: { provider: 'Cargo', management_mode: 'neati', artifact_kind: 'download_cache', consequence: 'Crates will download again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 2.0 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({ type: 'CategoryFinished', category: 'developer', bytes: 5.1 * 1024 * 1024 * 1024, item_count: 2 });
      }, 300);

      setTimeout(() => {
        // A scan stopped by cancellation still finishes: what follows states
        // what it read instead of the tree it never walked.
        const cancelled = mockScanCancelled;
        const intensiveBytes = 1.4 * 1024 * 1024 * 1024;
        const blockedBytes = 198.6 * 1024 * 1024;
        const recentBytes = 640 * 1024 * 1024;
        const namespaceRoot = '~/Library/Caches';
        const intensiveItem: ScanItem = {
          id: 'system.intensive.user_app_caches.com.apple.python',
          signature_id: 'system.intensive.user_app_caches',
          name: 'Python (macOS)',
          category: 'system',
          risk: 'safe',
          path: '~/Library/Caches/com.apple.python',
          size: { logical: intensiveBytes, allocated: intensiveBytes },
          file_count: 2400,
          description: 'Files the app makes or downloads again.',
          cache_metadata: { provider: 'neati', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'approximate' },
          disposition: {
            eligibility: 'auto_cleanable',
            cleanable_bytes: intensiveBytes,
            reason: null,
          },
          unit: {
            kind: 'child_namespace',
            root: namespaceRoot,
            path: '~/Library/Caches/com.apple.python',
          },
          ownership: { owner: 'com.apple.python', confidence: 'inferred' },
          app: 'Python (macOS)',
          entry_kind: 'directory',
          gate: 'open',
          is_selected: true,
          last_modified: Math.floor(Date.now() / 1000) - 8 * 86400,
          exists: true,
          quality: 'fresh',
        };
        const blockedItem: ScanItem = {
          id: 'system.intensive.user_app_caches.mock-bundled',
          signature_id: 'system.intensive.user_app_caches',
          name: 'Bundled Cache',
          category: 'system',
          risk: 'safe',
          path: '~/Library/Caches/com.example.bundled-cache',
          size: { logical: blockedBytes, allocated: blockedBytes },
          file_count: 0,
          description: 'An embedded application bundle is protected regardless of age.',
          cache_metadata: {
            provider: 'neati',
            management_mode: 'neati',
            artifact_kind: 'temporary',
            consequence: '',
            size_semantics: 'informational',
            last_used_confidence: 'approximate',
          },
          disposition: {
            eligibility: 'blocked',
            cleanable_bytes: null,
            reason:
              'Protected application bundle encountered in ~/Library/Caches/com.example.bundled-cache/nested/Tool.app',
          },
          unit: {
            kind: 'child_namespace',
            root: namespaceRoot,
            path: '~/Library/Caches/com.example.bundled-cache',
          },
          ownership: { owner: 'com.example.bundled-cache', confidence: 'inferred' },
          app: 'Bundled Cache',
          structured_state: 'application_bundle',
          entry_kind: 'directory',
          gate: 'open',
          is_selected: false,
          last_modified: Math.floor(Date.now() / 1000) - 9 * 86400,
          exists: true,
          quality: 'unavailable',
          incomplete_reason:
            'Protected application bundle encountered in ~/Library/Caches/com.example.bundled-cache/nested/Tool.app',
          skipped_entry_count: 1,
        };
        // A broad temporary-workspace hint: discovered and measured, but kept
        // advisory because prefix and age do not prove ownership. It stays
        // visible without enabling the opt-in broader scan.
        const recentItem: ScanItem = {
          id: 'system.developer_temp.0.vite-cache-8f3c',
          signature_id: 'system.developer_temp',
          name: 'vite-cache-8f3c',
          category: 'system',
          risk: 'safe',
          path: '$TMPDIR/vite-cache-8f3c',
          size: { logical: recentBytes, allocated: recentBytes },
          file_count: 410,
          description: 'Developer-tool temporary workspace requiring review',
          cache_metadata: { provider: 'neati', management_mode: 'advisory', artifact_kind: 'temporary', consequence: '', size_semantics: 'informational', last_used_confidence: 'approximate' },
          disposition: {
            eligibility: 'advisory',
            cleanable_bytes: null,
            reason:
              'Temporary developer workspace requires review in Developer Artifacts',
          },
          unit: {
            kind: 'child_namespace',
            root: '$TMPDIR',
            path: '$TMPDIR/vite-cache-8f3c',
          },
          ownership: { owner: 'vite-cache-8f3c', confidence: 'inferred' },
          age: {
            min_age_days: 3,
            newest_modified: Math.floor(Date.now() / 1000) - 2 * 86400,
            satisfied: false,
          },
          entry_kind: 'directory',
          gate: 'open',
          is_selected: false,
          last_modified: Math.floor(Date.now() / 1000) - 2 * 86400,
          exists: true,
          quality: 'fresh',
        };
        const appCaches: ScanItem[] = APP_CACHES.map(([folder, app, name, mb]) => ({
          ...intensiveItem,
          id: `system.intensive.user_app_caches.${folder}`,
          name,
          path: `~/Library/Caches/${folder}`,
          size: { logical: mb * 1024 * 1024, allocated: mb * 1024 * 1024 },
          file_count: mb * 3,
          disposition: { eligibility: 'auto_cleanable', cleanable_bytes: mb * 1024 * 1024, reason: null },
          unit: { kind: 'child_namespace', root: namespaceRoot, path: `~/Library/Caches/${folder}` },
          ownership: { owner: folder, confidence: 'inferred' },
          app,
        }));
        const systemItems: ScanItem[] = [recentItem, intensiveItem, ...appCaches, blockedItem];
        const systemCategory: ScanResult['categories'][number] = {
          category: 'system',
          display_name: 'System',
          items: systemItems,
          // Detected bytes retain the age-gated and blocked observations while
          // cleanable and Safe buckets contain only actionable bytes.
          total_bytes: recentBytes + intensiveBytes + APP_CACHE_BYTES + blockedBytes,
          cleanable_bytes: intensiveBytes + APP_CACHE_BYTES,
          safe_bytes: intensiveBytes + APP_CACHE_BYTES,
          rebuild_bytes: 0,
          manual_bytes: 0,
          skipped_entry_count: 1,
          incomplete_item_count: 1,
          quality: 'partial',
          eligibility: eligibilityFor(systemItems),
          suppressed_duplicate_count: 0,
          suppressed_duplicate_bytes: 0,
          suppressed_overlap_count: 0,
          suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
        };

        if (!cancelled) {
          onEvent({ type: 'CategoryStarted', category: 'system' });
          onEvent({
            type: 'RootStarted',
            category: 'system',
            signature_id: 'system.intensive.user_app_caches',
            name: 'Application Caches',
            root: '~/Library/Caches',
          });

          for (const item of systemItems) {
            onEvent({ type: 'ItemFound', item });
          }
          onEvent({
            type: 'CategoryFinished',
            category: 'system',
            bytes: systemCategory.total_bytes,
            item_count: systemItems.length,
          });
        }

        const aiItems: ScanItem[] = [
          {
            id: 'ai.cursor.cache',
            signature_id: 'ai.cursor.cache',
            name: 'Cursor Editor Cache',
            category: 'ai',
            risk: 'safe',
            path: '~/Library/Caches/Cursor',
            size: { logical: 2.1 * 1024 * 1024 * 1024, allocated: 2.1 * 1024 * 1024 * 1024 },
            file_count: 3200,
            description: 'Compiled code and page data Cursor makes again when it opens.',
            // The listed row carries what the progress event carried: the real
            // scan result states the same facts the streamed item did, and the
            // preview must not be a thinner shape than the backend's.
            cache_metadata: { provider: 'Cursor', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/Library/Caches/Cursor', path: '~/Library/Caches/Cursor' },
            ownership: { owner: 'Cursor', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 2.1 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
          {
            id: 'ai.claude.logs',
            signature_id: 'ai.claude.logs',
            name: 'Claude Code Logs',
            category: 'ai',
            risk: 'safe',
            path: '~/.claude/logs',
            size: { logical: 1.1 * 1024 * 1024 * 1024, allocated: 1.1 * 1024 * 1024 * 1024 },
            file_count: 140,
            description: 'Logs from Claude Code and its MCP servers.',
            cache_metadata: { provider: 'Claude Code', management_mode: 'neati', artifact_kind: 'log', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/.claude/logs', path: '~/.claude/logs' },
            ownership: { owner: 'Claude Code', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 1.1 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
        ];
        const developerItems: ScanItem[] = [
          {
            id: 'dev.go.build',
            signature_id: 'dev.go.build',
            name: 'Go Build Cache',
            category: 'developer',
            risk: 'safe',
            path: '~/Library/Caches/go-build',
            size: { logical: 3.1 * 1024 * 1024 * 1024, allocated: 3.1 * 1024 * 1024 * 1024 },
            file_count: 12000,
            description: 'Compiled packages. The next Go build compiles them again.',
            cache_metadata: { provider: 'Go', management_mode: 'neati', artifact_kind: 'build_artifact', consequence: 'Packages will compile again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/Library/Caches/go-build', path: '~/Library/Caches/go-build' },
            ownership: { owner: 'Go toolchain', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 3.1 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
          {
            id: 'dev.cargo.registry.cache',
            signature_id: 'dev.cargo.registry.cache',
            name: 'Cargo Registry Cache',
            category: 'developer',
            risk: 'rebuild',
            path: '~/.cargo/registry/cache',
            size: { logical: 2.0 * 1024 * 1024 * 1024, allocated: 2.0 * 1024 * 1024 * 1024 },
            file_count: 850,
            description: 'Crate downloads. Cargo fetches them again when a build needs them.',
            cache_metadata: { provider: 'Cargo', management_mode: 'neati', artifact_kind: 'download_cache', consequence: 'Crates will download again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/.cargo/registry/cache', path: '~/.cargo/registry/cache' },
            ownership: { owner: 'Cargo', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 2.0 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
        ];
        const categories: ScanResult['categories'] = [
          {
            category: 'ai',
            display_name: 'AI Tools',
            items: aiItems,
            total_bytes: 3.2 * 1024 * 1024 * 1024,
            cleanable_bytes: 3.2 * 1024 * 1024 * 1024,
            safe_bytes: 3.2 * 1024 * 1024 * 1024,
            rebuild_bytes: 0,
            manual_bytes: 0,
            skipped_entry_count: 0,
            incomplete_item_count: 0,
            quality: 'fresh',
            eligibility: eligibilityFor(aiItems),
            suppressed_duplicate_count: 0,
            suppressed_duplicate_bytes: 0,
            suppressed_overlap_count: 0,
            suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
          },
          {
            category: 'developer',
            display_name: 'Developer',
            items: developerItems,
            total_bytes: 5.1 * 1024 * 1024 * 1024,
            cleanable_bytes: 5.1 * 1024 * 1024 * 1024,
            safe_bytes: 3.1 * 1024 * 1024 * 1024,
            rebuild_bytes: 2.0 * 1024 * 1024 * 1024,
            manual_bytes: 0,
            skipped_entry_count: 0,
            incomplete_item_count: 0,
            quality: 'fresh',
            eligibility: eligibilityFor(developerItems),
            suppressed_duplicate_count: 0,
            suppressed_duplicate_bytes: 0,
            suppressed_overlap_count: 0,
            suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
          },
          systemCategory,
        ];
        if (cancelled) {
          const stopped = cancelledMockScan(
            scanId,
            categories.filter((category) => reached.includes(category.category))
          );
          activeMockScanId = null;
          lastMockScan = { result: stopped, discovery: { status: 'stopped', reason: 'Scan was cancelled.' } };
          onEvent({ type: 'Finished', result: stopped });
          resolve(lastMockScan);
          return;
        }

        const result: ScanResult = {
          scan_id: scanId,
          valid_for_seconds: 300,
          started_at: Math.floor(Date.now() / 1000) - 1,
          finished_at: Math.floor(Date.now() / 1000),
          categories,
          total_bytes: 8.3 * 1024 * 1024 * 1024 + recentBytes + intensiveBytes + APP_CACHE_BYTES + blockedBytes,
          cleanable_bytes: 8.3 * 1024 * 1024 * 1024 + intensiveBytes + APP_CACHE_BYTES,
          safe_bytes: 6.3 * 1024 * 1024 * 1024 + intensiveBytes + APP_CACHE_BYTES,
          rebuild_bytes: 2.0 * 1024 * 1024 * 1024,
          manual_bytes: 0,
          skipped_entry_count: 1,
          incomplete_item_count: 1,
          // The real response always states the scan's observation quality and
          // the durable reasons behind it; the preview states them too so a
          // partial scan is presented the same way it is natively.
          quality: 'partial',
          incomplete_reasons: [
            'Protected application bundle encountered in ~/Library/Caches/com.example.bundled-cache/nested/Tool.app',
          ],
          gaps: [{ kind: 'io_error', count: 1 }],
          // The preview states the same completion contract as the backend:
          // this scan ran to the end, so it was not cancelled.
          cancelled: false,
          // Buckets sum to `total_bytes` over the observed column: what the scan
          // found, and how much of it the current policy would reclaim.
          eligibility: eligibilityFor(
            categories.flatMap((category) => category.items as ScanItem[])
          ),
          suppressed_duplicate_count: 0,
          suppressed_duplicate_bytes: 0,
          suppressed_overlap_count: 0,
          suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
        };

        activeMockScanId = null;
        lastMockScan = { result, discovery: { status: 'exhausted' } };
        onEvent({ type: 'Finished', result });
        resolve(lastMockScan);
      }, 450);
    });
  },

  async resumeScan(
    _onEvent: (event: ScanEvent) => void,
    _scanId: string,
    _continuationId: string
  ): Promise<PublishedScan> {
    throw new Error('The preview scan has no retained continuation. Start a new scan.');
  },

  async cancelScan(scanId: string): Promise<void> {
    // Cancelling a scan that already finished is not an error: the result is
    // what states whether it was cancelled, so an id that is not running the
    // preview scan is a no-op.
    if (activeMockScanId === scanId) mockScanCancelled = true;
  },

  async getLastScan(): Promise<PublishedScan | null> {
    return lastMockScan;
  },

  async previewCleanupQuit(scanId: string, itemIds: string[]): Promise<CleanupQuitPreview> {
    return { scan_id: scanId, apps: itemIds.length ? [{ name: 'Google Chrome', lease_id: 'mock-lease-cleanup-chrome', item_ids: itemIds }] : [], unavailable: [] };
  },

  async createPlan(_scanId: string, items: ScanItem[]): Promise<PlanPreview> {
    if (items.length === 0 || items.some((item) => !isCleanable(item))) {
      throw new Error('Selected item is not eligible for cleanup');
    }
    const bytesFor = (item: ScanItem) => cleanableBytes(item);
    return {
      id: 'mock-plan-1',
      targets: items.map((i) => ({
        item_id: i.id,
        name: i.name,
        path: i.path,
        mode: 'permanent_delete',
        requires_confirmation: i.requires_confirmation ?? false,
        expected_bytes: bytesFor(i),
        risk: i.risk,
      })),
      refused: [],
      expected_reclaim_bytes: items.reduce((acc, i) => acc + bytesFor(i), 0),
      requires_confirmation: items.some((i) => i.requires_confirmation ?? false),
      risk: {
        safe_count: items.filter((i) => i.risk === 'safe').length,
        rebuild_count: items.filter((i) => i.risk === 'rebuild').length,
        manual_count: items.filter((i) => i.risk === 'manual').length,
        safe_bytes: items
          .filter((i) => i.risk === 'safe')
          .reduce((acc, i) => acc + bytesFor(i), 0),
        rebuild_bytes: items
          .filter((i) => i.risk === 'rebuild')
          .reduce((acc, i) => acc + bytesFor(i), 0),
        manual_bytes: items
          .filter((i) => i.risk === 'manual')
          .reduce((acc, i) => acc + bytesFor(i), 0),
      },
      expires_at: Math.floor(Date.now() / 1000) + 300,
      mode: 'permanent_delete',
    };
  },

  async executeClean(
    plan: PlanPreview,
    confirmed: boolean,
    onEvent: (event: CleanEvent) => void
  ): Promise<CleanResult> {
    if (plan.requires_confirmation && !confirmed) {
      throw new Error('This cleanup requires explicit confirmation');
    }
    return new Promise((resolve) => {
      onEvent({
        type: 'Started',
        plan_id: plan.id,
        total_targets: plan.targets.length,
        expected_bytes: plan.expected_reclaim_bytes,
      });

      const items: CleanItemResult[] = [];
      const reclaimedBytes = plan.expected_reclaim_bytes;
      plan.targets.forEach((t, i) => {
        setTimeout(() => {
          onEvent({
            type: 'ItemStarted',
            item_id: t.item_id,
            name: t.name,
            index: i + 1,
            total: plan.targets.length,
          });

          setTimeout(() => {
            onEvent({
              type: 'ItemFinished',
              item_id: t.item_id,
              name: t.name,
              status: 'success',
              success: true,
              reclaimed_bytes: t.expected_bytes,
              error: null,
            });
            items.push({
              item_id: t.item_id,
              name: t.name,
              path: '',
              status: 'success',
              success: true,
              estimated_bytes: t.expected_bytes,
              bytes_reclaimed: t.expected_bytes,
              failure_reason: null,
              error_message: null,
            });

            if (items.length === plan.targets.length) {
              const res: CleanResult = {
                plan_id: plan.id,
                started_at: plan.expires_at - 300,
                finished_at: Math.floor(Date.now() / 1000),
                total_reclaimed_bytes: reclaimedBytes,
                total_failed_bytes: 0,
                partial_count: 0,
                failed_count: 0,
                skipped_count: 0,
                items,
                actual_disk_free_delta: reclaimedBytes,
              };
              onEvent({ type: 'Finished', result: res });
              resolve(res);
            }
          }, 100);
        }, i * 200);
      });
    });
  },

  async previewOneButtonClean(
    onEvent: (event: OneButtonActivity) => void
  ): Promise<OneButtonPreview> {
    return oneButtonCleanMock.preview(onEvent);
  },

  async executeOneButtonClean(
    previewId: string,
    onEvent: (event: OneButtonActivity) => void
  ): Promise<OneButtonOutcome> {
    return oneButtonCleanMock.execute(previewId, onEvent);
  },

  async getCleanupHistory(): Promise<CleanupHistoryEntry[]> {
    return [
      { finished_at: 1795300000, item_count: 6, removed_bytes: 4_812_000_000, partial_count: 0, failed_count: 0, skipped_count: 0 },
      { finished_at: 1794900000, item_count: 3, removed_bytes: 912_400_000, partial_count: 1, failed_count: 0, skipped_count: 1 },
      { finished_at: 1794300000, item_count: 9, removed_bytes: 12_300_000_000, partial_count: 0, failed_count: 2, skipped_count: 0 },
    ];
  },
};
