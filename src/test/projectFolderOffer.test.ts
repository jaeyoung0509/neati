import { describe, expect, it, vi } from 'vitest';
import type { DeveloperWorkspaceSuggestion } from '../lib/models/types';
import { ProjectFolderOfferStore } from '../lib/stores/projectFolderOffer.svelte';

const suggestion = { path: '/Users/mock/code', display_path: '~/code' } as DeveloperWorkspaceSuggestion;

function offer(overrides: Record<string, unknown> = {}) {
  const port = {
    suggest: vi.fn(async () => [suggestion]),
    add: vi.fn(async (path: string) => ({ id: 'w1', path })),
    remember: vi.fn(async () => true),
    check: vi.fn(),
    ...overrides,
  };
  return { port, store: new ProjectFolderOfferStore(port as never) };
}

describe('the offered project folder (#597)', () => {
  it('looks once however many pages show it, and saves nothing by itself', async () => {
    const { port, store } = offer();
    await Promise.all([store.load(), store.load()]);
    expect(port.suggest).toHaveBeenCalledOnce();
    expect(store.suggestion).toEqual(suggestion);
    expect(port.remember).not.toHaveBeenCalled();
    expect(port.check).not.toHaveBeenCalled();
  });

  it('saves the folder the backend confirmed, then checks it', async () => {
    const { port, store } = offer();
    await store.load();
    await store.accept();
    expect(port.remember).toHaveBeenCalledWith('/Users/mock/code');
    expect(port.check).toHaveBeenCalledOnce();
    expect(store.suggestion).toBeNull();
  });

  it('keeps the offer and says why when the folder was not saved', async () => {
    const refused = offer({ add: vi.fn(async () => { throw new Error('no longer a suggestion'); }) });
    await refused.store.load();
    await refused.store.accept();
    expect(refused.store.error).toContain('no longer a suggestion');
    expect(refused.store.suggestion).toEqual(suggestion);
    expect(refused.port.check).not.toHaveBeenCalled();

    const unsaved = offer({ remember: vi.fn(async () => false) });
    await unsaved.store.load();
    await unsaved.store.accept();
    expect(unsaved.store.error).toBeTruthy();
    expect(unsaved.port.check).not.toHaveBeenCalled();
  });

  it('looks again after a lookup that failed', async () => {
    const suggest = vi.fn().mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce([suggestion]);
    const { store } = offer({ suggest });
    await store.load();
    expect(store.suggestion).toBeNull();
    await store.load();
    expect(store.suggestion).toEqual(suggestion);
  });
});
