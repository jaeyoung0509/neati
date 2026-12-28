import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import type { ScanItem, ScanResult } from '../lib/models/types';
import { quickCleanupDetails, quickCleanupUnavailableReason } from '../lib/utils/quickCleanupDetails';
import Dialog from '../lib/components/QuickCleanupDetailsDialog.svelte';

function item(eligibility: NonNullable<ScanItem['disposition']>['eligibility'], bytes = 64): ScanItem {
  return { id: eligibility, signature_id: 'system.fixture', name: 'Fixture cache',
    category: 'system', risk: 'safe', path: '/tmp/neati-fixture',
    size: { logical: bytes, allocated: bytes }, file_count: 1, description: '',
    is_selected: false, last_modified: null, exists: true, quality: 'fresh',
    incomplete_reason: null, disposition: { eligibility, reason: null, cleanable_bytes: bytes },
  };
}
function scan(items: ScanItem[]): ScanResult {
  return { scan_id: 'fixture', valid_for_seconds: 300, started_at: 1, finished_at: 2,
    categories: [{ category: 'system', display_name: 'System', items,
      total_bytes: 128, safe_bytes: 64, rebuild_bytes: 0, manual_bytes: 0 }],
    total_bytes: 128, safe_bytes: 64, rebuild_bytes: 0, manual_bytes: 0,
    quality: 'partial', incomplete_reasons: [],
    gaps: [{ kind: 'permission_denied', count: 2 }],
  };
}

describe('Quick cleanup explanations', () => {
  it('explains reviewed items and settings exclusions without authorizing either', () => {
    expect(quickCleanupUnavailableReason(scan([item('reviewable')]))).toBe('1 item needs review in Clean');
    expect(quickCleanupUnavailableReason(scan([item('auto_cleanable')]))).toBe('Caches excluded by cleanup settings');
    expect(quickCleanupUnavailableReason(scan([item('recent')]))).toBe('Remaining caches are too recent');
  });
  it('keeps reviewable and blocked observations out of automatic counts', () => {
    const details = quickCleanupDetails(scan([item('reviewable'), item('blocked'), item('recent')]), 0);
    expect(details.reviewCount).toBe(1);
    expect(details.excludedAutomaticCount).toBe(0);
    expect(details.blockedCount).toBe(1);
    expect(details.recentCount).toBe(1);
    expect(details.gaps).toEqual([{ kind: 'permission_denied', count: 2,
      label: 'The files belong to another user or are locked' }]);
  });
  it('counts only positive automatic candidates excluded from Quick Clean', () => {
    const inventory = scan([item('auto_cleanable'), item('auto_cleanable'), item('auto_cleanable', 0)]);
    expect(quickCleanupDetails(inventory, 1).excludedAutomaticCount).toBe(1);
  });
  it('explains the restriction and offers Storage and a deliberate rescan', () => {
    const body = render(Dialog, { props: { scan: scan([item('reviewable')]),
      quickEligibleCount: 0, busy: true, onClose() {}, onReview() {}, onRescan() {},
    } }).body;
    expect(body).toContain('No items currently qualify for Quick Clean');
    expect(body).toContain('1 item needs review in Clean');
    expect(body).toContain('The files belong to another user or are locked (2)');
    expect(body).toContain('Open Clean');
    expect(body).toContain('Scan Again');
    expect(body).toContain('disabled');
    expect(body).not.toContain('/tmp/neati-fixture');
  });
});
