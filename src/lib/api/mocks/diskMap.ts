import type { DiskMapFolder, DiskMapItem, DiskMapProgress, DiskEntryKind, KnownPlace } from '../../models/types';

interface Fixture {
  name: string;
  gb: number;
  known?: KnownPlace;
  kind?: DiskEntryKind;
  inside?: Fixture[];
}

const MAC: Fixture = {
  name: 'This Mac', gb: 9, inside: [
      { name: 'Library', gb: 3, inside: [
        { name: 'Containers', gb: 4, known: 'app_data', inside: [{ name: 'com.docker.docker', gb: 38, known: 'docker', inside: [{ name: 'Docker.raw', gb: 38, kind: 'file' }] }] },
        { name: 'Caches', gb: 2.1, known: 'caches', inside: [{ name: 'Google', gb: 4.4 }, { name: 'pnpm', gb: 3.2 }] },
        { name: 'Developer', gb: 1.2, known: 'xcode', inside: [{ name: 'CoreSimulator', gb: 8.4 }, { name: 'Xcode', gb: 4.4 }] },
        { name: 'Application Support', gb: 3.1, known: 'app_data', inside: [{ name: 'Slack', gb: 4.6 }, { name: 'Code', gb: 4.3 }] },
        { name: 'Messages', gb: 6.2, known: 'messages' },
      ] },
      { name: 'code', gb: 2, inside: [
        { name: 'storefront', gb: 0.6, inside: [{ name: 'node_modules', gb: 3.1, known: 'project_packages' }, { name: 'design', gb: 1.2 }] },
        { name: 'neati', gb: 1, inside: [{ name: 'target', gb: 18 }] },
      ] },
      { name: '.ollama', gb: 0.4, known: 'models', inside: [{ name: 'models', gb: 0, inside: [{ name: 'qwen3', gb: 9.2, kind: 'file' }, { name: 'llama3.2', gb: 6.4, kind: 'file' }] }] },
      { name: 'Movies', gb: 4, inside: [{ name: 'Trip.fcpbundle', gb: 11, kind: 'package' }, { name: 'talk.mov', gb: 5.4, kind: 'file' }] },
      { name: '.rustup', gb: 4.3, known: 'rust_toolchains' },
      { name: '.cargo', gb: 3.6, known: 'tool_caches' },
      { name: '.Trash', gb: 2.1, known: 'trash' },
      { name: '.codex', gb: 1.4, known: 'agent_sessions' },
    { name: 'Applications', gb: 6, known: 'apps', inside: [{ name: 'Xcode.app', gb: 12, kind: 'package' }, { name: 'Docker.app', gb: 2.1, kind: 'package' }] },
    { name: 'Homebrew', gb: 6.1, known: 'homebrew' },
    { name: 'Swap', gb: 4, known: 'swap_files' },
    { name: 'System data', gb: 3.4 },
  ],
};
const GB = 1_000_000_000;
const total = (row: Fixture): number => row.gb + (row.inside ?? []).reduce((sum, child) => sum + total(child), 0);

/** Browser-preview fixtures for the disk map (#615). Ids are index trails. */
export function createDiskMapMock() {
  let measured = false;
  let cancelled = false;
  const items = (at: Fixture, id: string, levels: number): DiskMapItem[] => (at.inside ?? [])
    .map((child, index) => ({ id: `${id}/${index}`, name: child.name, kind: child.kind ?? ('folder' as const), bytes: total(child) * GB, known: child.known ?? null, opens: !!child.inside, inside: levels > 0 ? items(child, `${id}/${index}`, levels - 1) : [] }))
    .sort((left, right) => right.bytes - left.bytes);
  const folder = (id: string): DiskMapFolder => {
    const trail = [{ id: 'mac', name: MAC.name }];
    let at = MAC;
    for (const index of id.split('/').slice(1)) {
      const next = at.inside?.[Number(index)];
      if (!next) throw new Error('This map is out of date. Measure again.');
      trail.push({ id: `${trail[trail.length - 1].id}/${index}`, name: next.name });
      at = next;
    }
    return {
      trail,
      bytes: total(at) * GB,
      known: at.known ?? null,
      items: items(at, id, 2),
      rest_bytes: at.gb * GB,
      unread: id === 'mac' ? 3 : 0,
      elsewhere_bytes: id === 'mac' ? 24 * GB : null,
      measured_at: Math.floor(Date.now() / 1000) - 5,
    };
  };
  return {
    async get(): Promise<DiskMapFolder | null> {
      return measured ? folder('mac') : null;
    },
    async start(onProgress: (progress: DiskMapProgress) => void): Promise<DiskMapFolder> {
      cancelled = false;
      for (let step = 1; step <= 10; step += 1) {
        await new Promise((resolve) => setTimeout(resolve, 180));
        if (cancelled) throw new Error('Stopped. Nothing was changed.');
        onProgress({ files: step * 171_000, bytes: Math.round((total(MAC) * GB * step) / 10) });
      }
      measured = true;
      return folder('mac');
    },
    async cancel(): Promise<void> {
      cancelled = true;
    },
    async open(id: string): Promise<DiskMapFolder> {
      return folder(id);
    },
    async reveal(_id: string): Promise<void> {},
  };
}
