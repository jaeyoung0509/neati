import type { IdenticalGroup, IdenticalReport, IdenticalSearchProgress, SharedOutcome } from '../../models/types';

/** Browser-preview fixtures for identical files (#616). */
export function createIdenticalFilesMock() {
  const group = (id: string, name: string, bytes: number, folders: string[]): IdenticalGroup =>
    ({ id, bytes, saves: bytes * (folders.length - 1), copies: folders.map((folder) => ({ name, folder })) });
  let groups = [
    group('g1', 'whisper-large-v3.gguf', 1_080_000_000, ['~/code/podcast/models', '~/code/subtitles/models', '~/Downloads']),
    group('g2', 'Launch film.mov', 742_000_000, ['~/Movies', '~/Desktop/launch']),
    group('g3', 'next-swc.darwin-arm64.node', 124_000_000, ['~/code/shop/node_modules/@next/swc', '~/code/blog/node_modules/@next/swc', '~/code/docs/node_modules/@next/swc']),
    group('g4', 'seed.sqlite.zip', 38_000_000, ['~/code/shop/fixtures', '~/Documents/backup']),
  ];
  let cancelled = false;
  const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
  return {
    async find(onProgress: (progress: IdenticalSearchProgress) => void): Promise<IdenticalReport> {
      cancelled = false;
      for (let step = 1; step <= 8; step += 1) {
        await wait(170);
        if (cancelled) throw new Error('Stopped. Nothing was changed.');
        onProgress({ files: step * 41_000, bytes: step * 610_000_000 });
      }
      return { groups: groups.map((row) => ({ ...row })), files: 328_000 };
    },
    async cancel(): Promise<void> {
      cancelled = true;
    },
    async share(id: string): Promise<SharedOutcome> {
      await wait(800);
      const found = groups.find((row) => row.id === id);
      if (!found) throw new Error('This list is out of date. Look again.');
      groups = groups.filter((row) => row.id !== id);
      if (id === 'g4') return { shared: 0, saved: 0, kept: [{ copy: found.copies[1], reason: 'open', other: null }] };
      return { shared: found.copies.length - 1, saved: found.saves, kept: [] };
    },
  };
}
