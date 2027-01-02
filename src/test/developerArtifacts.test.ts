import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { render } from 'svelte/server';
import DeveloperArtifactsView from '../routes/dashboard/DeveloperArtifactsView.svelte';
import { mockStorageApi } from '../lib/api/mocks/storage';
import { artifactPathsOverlap, nonOverlappingArtifactIds, remainingArtifactScopes, toggleArtifactSelection } from '../lib/utils/developerArtifactSelection';
import { frameworkArtifactFixtures } from '../lib/api/mocks/frameworkArtifacts';
import { setPreviewPlatform } from '../lib/api/mocks/previewPlatform';
import type { DeveloperArtifact, DeveloperArtifactScanResult } from '../lib/models/types';
import { artifactQuestionRows } from '../lib/utils/developerArtifactKinds';

describe('developer artifact review workflow', () => {
  it('keeps framework mutation unavailable in Windows and Linux preview fixtures', async () => {
    try {
      for (const platform of ['windows', 'linux'] as const) {
        setPreviewPlatform(platform);
        const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-myproject'], () => undefined);
        const whole = result.items.find(item => item.id === 'whole-next_output')!;
        const child = result.items.find(item => item.id === 'whole-child-next_output')!;
        expect(whole.status).toBe('observation_only');
        expect(child.status).toBe('safety_blocked');
        await expect(mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [whole.id], false)).rejects.toThrow('unavailable');
        await expect(mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [child.id], false)).rejects.toThrow('safety checks');
      }
    } finally { setPreviewPlatform('macos'); }
  });
  it('exposes whole default and custom observed scopes with exact manual plan accounting', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-myproject'], () => undefined);
    const whole = result.items.find(item => item.id === 'whole-next_output')!;
    const child = result.items.find(item => item.id === 'whole-child-next_output')!;
    const custom = result.items.find(item => item.id === 'custom-next-output')!;
    expect(whole.selected_by_default).toBe(false);
    expect(whole.status).toBe('complete');
    await expect(mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [whole.id], false)).resolves.toMatchObject({ allocated_size: whole.allocated_bytes, item_count: 1 });
    await expect(mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [whole.id, child.id], false)).rejects.toThrow('overlap');
    await expect(mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [custom.id], false)).rejects.toThrow('unavailable');
    const body = render(DeveloperArtifactsView, { props: { initialResult: { ...result, items: [whole, child, custom] } } }).body;
    expect(body).toContain('generated/site');
    expect(body).toContain('Shown only');
    expect(body).toContain('choose the whole folder or one part');
    expect(body).not.toContain('checked');
  });

  it('replaces a selected parent with its child and keeps unrelated sibling names', () => {
    const [parent, child] = frameworkArtifactFixtures;
    const sibling = { ...child, id: 'sibling', path: `${parent.path}-authored` };
    expect(toggleArtifactSelection([parent.id, sibling.id], child, [parent, child, sibling])).toEqual([sibling.id, child.id]);
    expect(toggleArtifactSelection([child.id, sibling.id], parent, [parent, child, sibling])).toEqual([sibling.id, parent.id]);
    expect(new Set(nonOverlappingArtifactIds([child, parent, sibling]))).toEqual(new Set([parent.id, sibling.id]));
    expect(artifactPathsOverlap('C:\\workspace\\.next', 'c:/WORKSPACE/.next/cache/webpack')).toBe(true);
    expect(artifactPathsOverlap('/fixture/.next', '/fixture/.next-authored')).toBe(false);
    expect(artifactPathsOverlap('/fixture/Case', '/fixture/case/child')).toBe(false);
    expect(remainingArtifactScopes([parent, child, sibling], new Set([child.id]))).toEqual([sibling]);
    expect(remainingArtifactScopes([parent, child, sibling], new Set([parent.id]))).toEqual([sibling]);
    expect(remainingArtifactScopes([parent, child, sibling], new Set())).toEqual([parent, child, sibling]);
  });
  it('streams marker-backed candidates with empty default selection', async () => {
    const events: string[] = [];
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-myproject'], (event) => {
      events.push(event.type);
    });

    expect(events).toContain('artifact_found');
    expect(result.items.length).toBeGreaterThan(0);
    // Only complete, verified compiler build output is preselected (#494).
    const buildOutputs = new Set(['cargo_target', 'gradle_build']);
    expect(
      result.items.every(
        (item) =>
          item.selected_by_default ===
          (buildOutputs.has(item.kind) && item.status === 'complete' && item.ownership.state === 'verified_generated')
      )
    ).toBe(true);
    expect(result.items.some((item) => item.selected_by_default)).toBe(true);
    expect(result.items.some((item) => item.ecosystem === 'rust')).toBe(true);
  });

  it('allows measurement-incomplete candidates only through explicit selection', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(
      ['workspace-myproject', 'workspace-work'],
      () => undefined
    );
    const incomplete = result.items.find((item) => item.status === 'measurement_incomplete');
    expect(incomplete).toBeDefined();
    await expect(
      mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [incomplete!.id], false)
    ).resolves.toMatchObject({ item_count: 1 });
  });

  it('keeps safety-blocked candidates out of cleanup plans', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-work'], () => undefined);
    const blocked = result.items.find((item) => item.status === 'safety_blocked');
    expect(blocked).toBeDefined();
    await expect(
      mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [blocked!.id], false)
    ).rejects.toThrow('safety checks');
  });

  it('keeps framework observations visible and unavailable for cleanup', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-work'], () => undefined);
    const observations = result.items.filter((item) => item.status === 'observation_only');
    expect(observations.map((item) => item.kind).sort()).toEqual(['next_output', 'svelte_kit_output']);
    expect(observations.every((item) => !item.selected_by_default && item.logical_bytes > 0)).toBe(true);
    for (const item of observations) {
      await expect(mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [item.id], false)).rejects.toThrow('cleanup is unavailable');
    }
    const rendered = render(DeveloperArtifactsView, { props: { initialResult: result } });
    expect(rendered.body).toContain('SvelteKit output');
    expect(rendered.body).toContain('Next.js output');
    expect(rendered.body).toContain('Shown only');
    expect(rendered.body).not.toContain('only · source stays');
  });

  it('refuses incomplete ownership independently from a partial byte measurement', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-work'], () => undefined);
    const blocked = result.items.find((item) => item.status === 'safety_blocked')!;
    expect(blocked.ownership).toMatchObject({ state: 'incomplete', reason: 'unreadable_metadata' });
    expect(blocked.logical_bytes).toBeGreaterThan(0);
    const forgedStatus = { ...blocked, status: 'measurement_incomplete' as const };
    const rendered = render(DeveloperArtifactsView, { props: { initialResult: { ...result, items: [forgedStatus] } } });
    expect(rendered.body).toContain('disabled');
    expect(rendered.body).toContain('Partly measured');
  });

  it('selects only the supported generated framework children while their parents stay observed', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-work'], () => undefined);
    const children = result.items.filter(item => item.kind === 'svelte_kit_types' || item.kind === 'next_webpack_cache');
    expect(children).toHaveLength(2);
    expect(children.every(item => item.status === 'complete' && !item.selected_by_default)).toBe(true);
    for (const child of children) {
      const preview = await mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [child.id], false);
      expect(preview).toMatchObject({ item_count: 1, allocated_size: child.allocated_bytes });
    }
    const body = render(DeveloperArtifactsView, { props: { initialResult: result } }).body;
    expect(body).toContain('Next.js Webpack build cache'); expect(body).toContain('SvelteKit generated types');
    expect(body).toContain('parent deployment and offline output stay');
    expect(body).toContain('Shown only');
  });

  it('rejects forged artifact IDs even when a valid ID is also selected', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-myproject'], () => undefined);
    const valid = result.items.find((item) => item.status === 'complete');
    expect(valid).toBeDefined();
    await expect(
      mockStorageApi.prepareDeveloperArtifactCleanup(result.scan_id, [valid!.id, 'forged-artifact'], false)
    ).rejects.toThrow('inventory changed');
  });

  it('scans the whole user scope without manually adding project folders', async () => {
    const workspace = await mockStorageApi.registerDeveloperHomeWorkspace();
    const result = await mockStorageApi.startDeveloperArtifactScan([workspace.id], () => undefined);

    expect(workspace.name).toBe('This Computer');
    expect(result.items.length).toBeGreaterThan(3);
    expect(result.items.every((item) => item.workspace_id === workspace.id)).toBe(true);
    expect(result.items.some((item) => item.ecosystem === 'kotlin')).toBe(true);
  });

  it('asks for the projects folder first, and nothing else, until there is one (#548)', () => {
    const body = render(DeveloperArtifactsView).body;
    // Saved folders are still being read here, so the page asks nothing yet.
    expect(body).toMatch(/<h1[^>]*>(?:<!--.*?-->)*Projects(?:<!--.*?-->)*<\/h1>/);
    const source = readFileSync(resolve('src/routes/dashboard/DeveloperArtifactsView.svelte'), 'utf8');
    expect(source).toContain('Where do you keep your projects?');
    expect(source).toContain('Nothing is deleted until you review it.');
    // Preselection exists since #494; the old "nothing selected" badge was untrue.
    expect(body).not.toContain('nothing selected by default');
    expect(body).not.toContain('Incomplete · blocked');
  });

  it('says what is preselected, supported and out of scope once folders are scanned', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(['workspace-myproject'], () => undefined);
    const body = render(DeveloperArtifactsView, { props: { initialResult: result } }).body;
    expect(body).toContain('Idle build output is selected for you. neati asks before it takes any file of yours.');
    expect(body).toContain('System, password and media folders are never scanned.');
  });

  it('says that nothing is there only after looking everywhere', () => {
    const nothing: DeveloperArtifactScanResult = {
      scan_id: 'scan', items: [], discovered_count: 0, measured_count: 0, skipped_entries: 0,
      cancelled: false, truncated: false, uninspected: [],
    };
    const page = (result: DeveloperArtifactScanResult) => render(DeveloperArtifactsView, { props: { initialResult: result } }).body;
    expect(page(nothing)).toContain('Nothing to rebuild here');
    const refused = { path: '/p/x', name: 'x', reason: 'permission_denied' as const, retryable: true };
    for (const [partial, title] of [
      [{ cancelled: true }, 'The scan stopped early'],
      [{ uninspected: [refused] }, 'Nothing found where neati could look'],
    ] as const) {
      const body = page({ ...nothing, ...partial, uninspected: [...('uninspected' in partial ? partial.uninspected : [])] });
      expect(body).toContain(title);
      expect(body).not.toContain('Nothing to rebuild here');
    }
  });

  it('lists every file of yours that goes along, under its folder', () => {
    const other_files = ['notes.md', 'keys/api.txt', 'plan.md', 'draft.md'];
    const folder = { id: 'a', project_name: 'app', path: '/p/app/target', kind: 'cargo_target', status: 'complete', allocated_bytes: 1024 ** 2 };
    const rows = artifactQuestionRows([
      { ...folder, other_files },
      { ...folder, id: 'b', project_name: 'site', status: 'measurement_incomplete', other_files: null },
    ] as unknown as DeveloperArtifact[]);
    expect(rows.map((row) => row.name)).toEqual(['app', ...other_files, 'site']);
    expect(rows.filter((row) => row.inside).map((row) => row.name)).toEqual(other_files);
    expect(new Set(rows.map((row) => row.id)).size).toBe(rows.length);
    expect(rows.at(-1)?.size).toBe('≥ 1 MB');
  });

  it('aligns artifact sizes and keeps evidence behind a disclosure', async () => {
    const result = await mockStorageApi.startDeveloperArtifactScan(
      ['workspace-myproject'],
      () => undefined
    );
    const rendered = render(DeveloperArtifactsView, {
      props: { initialResult: result },
    });

    expect(rendered.body).toContain('developer-artifact-list');
    expect(rendered.body).toContain('developer-artifact-row');
    // Every size ends its row in one right-aligned, fixed-width-digit column.
    expect(rendered.body.match(/shrink-0 text-right tabular-nums/g)).toHaveLength(result.items.length);
    expect(rendered.body).toContain('<details');
    expect(rendered.body).toContain('Where it is and how to rebuild');
  });

  it('reports the gated Downloads folder as uninspected in the whole-home preview', async () => {
    const workspace = await mockStorageApi.registerDeveloperHomeWorkspace();
    const events: string[] = [];
    const result = await mockStorageApi.startDeveloperArtifactScan([workspace.id], (event) => {
      events.push(event.type === 'uninspected' ? `uninspected:${event.name}` : event.type);
    });

    expect(result.uninspected).toMatchObject([
      { name: 'Downloads', path: '/Users/mock/Downloads', reason: 'permission_denied', retryable: true },
    ]);
    expect(result.skipped_entries).toBeGreaterThan(0);
    expect(events).toContain('uninspected:Downloads');
  });

  it('renders a refused folder notice with its reason and an actionable rescan', () => {
    const rendered = render(DeveloperArtifactsView, {
      props: {
        initialResult: {
          scan_id: 'mock-developer-scan-downloads',
          items: [],
          discovered_count: 0,
          measured_count: 0,
          skipped_entries: 1,
          cancelled: false,
          truncated: false,
          uninspected: [
            {
              path: '/Users/mock/Downloads',
              name: 'Downloads',
              reason: 'permission_denied',
              retryable: true,
            },
          ],
        },
      },
    });

    expect(rendered.body).toContain('role="status"');
    expect(rendered.body).toContain('data-testid="developer-artifact-uninspected-notice"');
    expect(rendered.body).toContain('Downloads');
    expect(rendered.body).toContain('/Users/mock/Downloads');
    expect(rendered.body).toContain('The system did not let neati look inside.');
    expect(rendered.body).toContain('Needs permission');
    expect(rendered.body).toContain('System Settings');
    expect(rendered.body).toContain('Files and Folders');
    expect(rendered.body).toContain('Scan again');
    expect(rendered.body).toContain('1 folder could not be checked');
    expect(rendered.body).toContain('missing from this list');
  });

  it('omits the permission guidance for an unreadable folder that a retry cannot include', () => {
    const rendered = render(DeveloperArtifactsView, {
      props: {
        initialResult: {
          scan_id: 'mock-developer-scan-unreadable',
          items: [],
          discovered_count: 0,
          measured_count: 0,
          skipped_entries: 1,
          cancelled: false,
          truncated: false,
          uninspected: [
            {
              path: '/Users/mock/work/broken',
              name: 'broken',
              reason: 'unreadable',
              retryable: false,
            },
          ],
        },
      },
    });

    expect(rendered.body).toContain('data-testid="developer-artifact-uninspected-notice"');
    expect(rendered.body).toContain('neati could not read this folder.');
    expect(rendered.body).toContain('Unreadable');
    expect(rendered.body).not.toContain('System Settings');
    expect(rendered.body).not.toContain('Permission refused');
  });
});
