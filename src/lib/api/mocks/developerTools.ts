import type { ClaudeVersion, RustToolchain, ToolReport, ToolUpdate, UnneededTools } from '../../models/types';

/** Browser-preview fixtures for command-line tools and Rust toolchains (#614). */
export function createDeveloperToolsMock() {
  const update = (name: string, installed: string, newer: string, asked_for = true): ToolUpdate =>
    ({ id: `tool-${name}`, name, installed, newer, asked_for });
  let updates: ToolUpdate[] = [
    update('awscli', '2.27.4', '2.33.1'), update('ffmpeg', '7.1.1', '8.0.1'), update('gh', '2.72.0', '2.85.0'),
    update('just', '1.40.0', '1.46.0'), update('node', '24.1.0', '25.3.0'), update('ripgrep', '14.1.1', '15.1.0'),
    update('abseil', '20240116.2', '20260817.0', false), update('openssl@3', '3.5.0', '3.6.0', false), update('sqlite', '3.49.2', '3.51.1', false),
  ];
  let unneeded: UnneededTools | null = { id: 'unneeded-1', tools: [{ name: 'python@3.9', bytes: 71_000_000 }, { name: 'icu4c@74', bytes: 78_400_000 }] };
  let toolchains: RustToolchain[] = [
    { id: 'rust-stable', name: 'stable-aarch64-apple-darwin', bytes: 2_121_175_040, used_by: { kind: 'default' } },
    { id: 'rust-1.95', name: '1.95.0-aarch64-apple-darwin', bytes: 1_436_069_888, used_by: { kind: 'project', name: 'neati' } },
    { id: 'rust-1.94', name: '1.94.0-aarch64-apple-darwin', bytes: 525_225_984, used_by: { kind: 'free' } },
    { id: 'rust-solana', name: '1.89.0-sbpf-solana-v1.52', bytes: 0, used_by: { kind: 'linked' } },
  ];
  let claude: ClaudeVersion[] = [
    { id: 'claude-346', version: '2.1.346', bytes: 319_537_152, used_by: 'current' },
    { id: 'claude-326', version: '2.1.326', bytes: 353_038_336, used_by: 'running' },
    { id: 'claude-204', version: '2.1.204', bytes: 241_172_480, used_by: 'free' },
    { id: 'claude-037', version: '2.0.37', bytes: 161_865_728, used_by: 'free' },
  ];
  const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
  return {
    async check(): Promise<ToolReport> {
      await wait(900);
      return { homebrew: true, refreshed: true, updates: [...updates], pinned: 1, unneeded };
    },
    async upgrade(id: string): Promise<string> {
      await wait(1100);
      const tool = updates.find((row) => row.id === id);
      if (!tool) throw new Error('This list is out of date. Check again.');
      if (tool.name === 'node') throw new Error('Homebrew stopped: SHA-256 mismatch');
      updates = updates.filter((row) => row.id !== id);
      return tool.newer;
    },
    async removeUnneeded(id: string): Promise<UnneededTools | null> {
      await wait(700);
      if (unneeded?.id !== id) throw new Error('This list is out of date. Check again.');
      unneeded = null;
      return null;
    },
    async toolchains(): Promise<RustToolchain[]> {
      return toolchains.map((row) => ({ ...row }));
    },
    async removeToolchain(id: string): Promise<void> {
      await wait(700);
      toolchains = toolchains.filter((row) => row.id !== id);
    },
    async claudeVersions(): Promise<ClaudeVersion[]> {
      return claude.map((row) => ({ ...row }));
    },
    async removeClaudeVersion(id: string): Promise<void> {
      await wait(500);
      claude = claude.filter((row) => row.id !== id);
    },
  };
}
