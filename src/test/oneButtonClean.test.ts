import { describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import QuickCleanKept from '../lib/components/QuickCleanKept.svelte';
import { OneButtonCleanStore } from '../lib/stores/oneButtonClean.svelte';
import { describeOneButtonActivity, oneButtonResult } from '../lib/utils/oneButtonClean';
import * as tauri from '../lib/utils/tauri';
import type { OneButtonPreview } from '../lib/models/types';

const allowed = () => null;

function preview(id: string, bytes = 2048): OneButtonPreview {
  return {
    id,
    items: [{ reference: 'system.npm.cache', source: 'cache', name: 'npm cache', kind: 'developer', path: '/Users/me/.npm/_cacache', bytes }],
    total_bytes: bytes,
    cache_bytes: bytes,
    project_bytes: 0,
    worktree_bytes: 0,
    review_items: 0,
    review_bytes: 0,
    project_folders: 0,
  };
}

describe('one-button Clean through the backend use case (#500)', () => {
  it('shows the backend preview, including build output, with its activity', async () => {
    const store = new OneButtonCleanStore(allowed);
    await store.refresh();
    expect(store.phase).toBe('ready');
    expect(store.preview?.project_bytes).toBeGreaterThan(0);
    expect(store.totalBytes).toBe(store.preview?.total_bytes);
    expect(store.itemCount).toBe(store.preview?.items.length);
  });

  it('asks for one preview per scan until the panel hides or a clean finishes', async () => {
    const ask = vi.spyOn(tauri, 'tauriPreviewOneButtonClean').mockImplementation(async () => preview('p'));
    const execute = vi.spyOn(tauri, 'tauriExecuteOneButtonClean').mockResolvedValue({
      reclaimed_bytes: 1, removed: 1, left: [],
    });
    const store = new OneButtonCleanStore(allowed);
    await store.previewScan('scan-1');
    await store.previewScan('scan-1');
    expect(ask).toHaveBeenCalledTimes(1);
    store.reset();
    await store.previewScan('scan-1');
    expect(ask).toHaveBeenCalledTimes(2);
    await store.clean();
    await store.previewScan('scan-1');
    expect(ask).toHaveBeenCalledTimes(3);
    ask.mockRestore();
    execute.mockRestore();
  });

  it('submits only the preview id, once, and drops it before the work starts', async () => {
    const execute = vi.spyOn(tauri, 'tauriExecuteOneButtonClean').mockResolvedValue({
      reclaimed_bytes: 2048, removed: 1, left: [],
    });
    const store = new OneButtonCleanStore(allowed);
    store.preview = preview('00000000-0000-4000-8000-0000000000aa');
    store.phase = 'ready';
    const [first, second] = await Promise.all([store.clean(), store.clean()]);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute.mock.calls[0][0]).toBe('00000000-0000-4000-8000-0000000000aa');
    expect(first?.removed).toBe(1);
    expect(second).toBeNull();
    expect(store.preview).toBeNull();
    execute.mockRestore();
  });

  it('never deletes from the browser preview', async () => {
    const execute = vi.spyOn(tauri, 'tauriExecuteOneButtonClean');
    const store = new OneButtonCleanStore();
    store.preview = preview('00000000-0000-4000-8000-0000000000bb');
    store.phase = 'ready';
    expect(await store.clean()).toBeNull();
    expect(execute).not.toHaveBeenCalled();
    expect(store.error).toBeTruthy();
    execute.mockRestore();
  });

  it('reports a refused execution without keeping the spent id', async () => {
    const execute = vi.spyOn(tauri, 'tauriExecuteOneButtonClean').mockRejectedValue(
      new Error('This preview is no longer current. Check again before cleaning.')
    );
    const store = new OneButtonCleanStore(allowed);
    store.preview = preview('00000000-0000-4000-8000-0000000000cc');
    store.phase = 'ready';
    expect(await store.clean()).toBeNull();
    expect(store.phase).toBe('error');
    expect(store.error).toContain('no longer current');
    expect(store.preview).toBeNull();
    execute.mockRestore();
  });

  it('names the current step and the result honestly', () => {
    expect(describeOneButtonActivity({ type: 'removing', name: 'npm cache', index: 2, total: 5 }))
      .toBe('Removing npm cache · 3 of 5');
    expect(describeOneButtonActivity({ type: 'measuring', project: 'app', kind: 'Rust build output' }))
      .toBe('Measuring app · Rust build output…');
    expect(oneButtonResult({ reclaimed_bytes: 3 * 1024 * 1024, removed: 2, left: [] }))
      .toEqual({ headline: '3 MB cleaned up', detail: '2 items deleted permanently', kept: [], keptCount: 0 });
    // What was gone before the run is in no list.
    expect(oneButtonResult({ reclaimed_bytes: 0, removed: 0, left: [] }))
      .toMatchObject({ headline: 'Nothing was removed', detail: 'It was already gone' });
  });

  it('counts a part as a part and names it with what stayed', () => {
    const result = oneButtonResult({
      reclaimed_bytes: 1024 * 1024, removed: 1,
      left: [
        { reference: 'half', name: 'npm cache', status: 'partial', message: 'Some of it is locked.' },
        { reference: 'kept', name: 'app · target', status: 'skipped', message: 'A build is using it.' },
      ],
    });
    expect(result).toMatchObject({
      headline: '1 MB cleaned up', detail: '1 item and part of 1 more deleted permanently', keptCount: 2,
    });
    // How much went is not always known. That is not "0 B", and not nothing.
    expect(oneButtonResult({
      reclaimed_bytes: 0, removed: 0,
      left: [{ reference: 'half', name: 'app · target', status: 'partial', message: 'It stopped midway.' }],
    })).toMatchObject({ headline: 'Cleanup finished', detail: 'part of 1 item deleted permanently', keptCount: 1 });
  });

  it('states each reason once and never words a failure as a success', () => {
    const failure = (name: string, message: string) => ({ reference: name, name, status: 'failed' as const, message });
    const result = oneButtonResult({
      reclaimed_bytes: 0, removed: 0,
      left: [failure('npm', 'In use'), failure('Xcode', 'Not allowed'), failure('bun', 'In use')],
    });
    expect(result).toMatchObject({ headline: 'Nothing was removed', detail: '', keptCount: 3 });
    expect(result.kept).toEqual([{ reason: 'In use', names: ['npm', 'bun'] }, { reason: 'Not allowed', names: ['Xcode'] }]);
    const body = render(QuickCleanKept, { props: { result } }).body;
    expect(body).toContain('3 items were not fully removed');
    expect(body).toContain('npm and bun');
    expect(body.match(/In use/g)).toHaveLength(1);
  });

  it('forgets the last result when the next Clean starts', async () => {
    const execute = vi.spyOn(tauri, 'tauriExecuteOneButtonClean').mockRejectedValue(new Error('no'));
    const store = new OneButtonCleanStore(allowed);
    store.outcome = { reclaimed_bytes: 1, removed: 1, left: [] };
    store.preview = preview('00000000-0000-4000-8000-0000000000dd');
    store.phase = 'ready';
    await store.clean();
    expect(store.outcome).toBeNull();
    execute.mockRestore();
  });
});
