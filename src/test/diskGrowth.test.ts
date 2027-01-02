import { afterEach, describe, expect, it, vi } from 'vitest';
import * as tauri from '../lib/utils/tauri';
import { DiskGrowthStore } from '../lib/stores/diskGrowth.svelte';
import { freeSpaceLine, grownPlaces, growthSpan } from '../lib/utils/diskGrowth';
import { loadToolLogos, resolveToolLogo } from '../lib/utils/toolLogos';
import type { DiskGrowth } from '../lib/models/types';

const growth: DiskGrowth = {
  since: 1, until: 2, days: 7, free_before: 50e9, free_after: 30e9,
  grown: [{ signature_id: 'ai.codex.databases', name: 'Codex logs and history', description: '', bytes: 20e9, grown_by: 12e9 }],
};

afterEach(() => vi.restoreAllMocks());

describe('Disk growth (#589)', () => {
  it('says the real span', () => {
    expect(growthSpan(7)).toBe('this week');
    expect(growthSpan(1)).toBe('since yesterday');
    expect(growthSpan(20)).toBe('in 20 days');
  });

  it('states free space both ways', () => {
    expect(freeSpaceLine(growth)).toContain('less free than 7 days ago');
    expect(freeSpaceLine({ days: 1, free_before: 1e9, free_after: 9e9 })).toContain('more free than yesterday');
    expect(freeSpaceLine({ days: 3, free_before: 9e9, free_after: 9e9 })).toContain('about the same');
  });

  it('names the places that grew most, each with what its picture is looked up by', async () => {
    const place = growth.grown[0];
    expect(grownPlaces({ ...growth, grown: [place, place, place] }, 2)).toHaveLength(2);
    const [codex] = grownPlaces(growth, 5)!;
    expect(codex).toMatchObject({ name: 'Codex logs and history', amount: '+11.2 GB' });
    await loadToolLogos();
    // It is a place and no app, so the sentence it is called by still finds its tool.
    expect(resolveToolLogo(codex.logo!)).toBe('codex');
    expect(grownPlaces({ ...growth, grown: [] }, 5)).toBeNull();
    expect(grownPlaces(null, 5)).toBeNull();
  });

  it('reads the record once for each scan and again after a failure', async () => {
    const read = vi.spyOn(tauri, 'tauriGetDiskGrowth').mockRejectedValueOnce(new Error('no')).mockResolvedValue(growth);
    const store = new DiskGrowthStore();
    await store.load('one');
    await store.load('one');
    await store.load('one');
    expect(read).toHaveBeenCalledTimes(2);
    await store.load('two');
    expect(read).toHaveBeenCalledTimes(3);
    expect(store.growth).toEqual(growth);
  });
});
