import type {
  AgentSessionInventory,
  AgentSessionProject,
  AgentSessionSummary,
  KeptSession,
  SessionBundlePreview,
  SessionDeleteOutcome,
  SessionDeletePreview,
  SessionExportOutcome,
  SessionExportPreview,
  SessionImportOutcome,
  SessionKeepOutcome,
  SessionRemap,
} from '../../models/types';

/** A fixed clock so the preview renders the same dates every time. */
const NOW = 1_795_515_072;
const HOUR = 3_600;
const DAY = 24 * HOUR;
const EXPIRED = 'This review expired or was already used. Prepare it again.';

function session(
  key: string,
  overrides: Partial<AgentSessionSummary> & Pick<AgentSessionSummary, 'tool' | 'session_id'>
): AgentSessionSummary {
  return {
    key,
    cwd: null,
    title: null,
    started_at: NOW - 3 * HOUR,
    last_activity_at: NOW - HOUR,
    dates_from_records: true,
    size_bytes: 1_048_576,
    file_count: 1,
    archived: false,
    issue: null,
    deleted_after: null,
    kept: null,
    ...overrides,
  };
}

function project(key: string, cwd: string, folder: AgentSessionProject['folder'], sessions: AgentSessionSummary[]): AgentSessionProject {
  return {
    key,
    cwd,
    display_name: cwd.split('/').filter(Boolean).pop() ?? cwd,
    folder,
    total_bytes: sessions.reduce((sum, entry) => sum + entry.size_bytes, 0),
    last_activity_at: Math.max(...sessions.map((entry) => entry.last_activity_at ?? 0)),
    sessions,
  };
}

/** The session whose preview export reports a likely secret. */
export const MOCK_SESSION_WITH_FINDING = 'c0ffee0000000002';

/** Browser-preview fixture: two projects, one of them gone from this Mac. */
export function createAgentSessionsMock() {
  const app = '/Users/mock/code/neati';
  const gone = '/Users/mock/code/old-prototype';
  const projects: AgentSessionProject[] = [
    project('p-neati', app, 'present', [
      session('c0ffee0000000001', {
        tool: 'claude',
        session_id: '0b5c7e2a-1111-4c3e-9a1b-2c3d4e5f6a7b',
        cwd: app,
        title: 'Add a Sessions tab to the AI section',
        size_bytes: 48_234_496,
        file_count: 87,
        deleted_after: NOW + 29 * DAY,
        kept: 'current',
      }),
      session('c0ffee0000000004', {
        tool: 'claude',
        session_id: '4a1c9d3e-6666-4c3e-9a1b-2c3d4e5f6a7b',
        cwd: app,
        title: 'Why the menu bar icon disappears after sleep',
        last_activity_at: NOW - 27 * DAY,
        size_bytes: 9_437_184,
        file_count: 4,
        deleted_after: NOW + 3 * DAY,
      }),
      session(MOCK_SESSION_WITH_FINDING, {
        tool: 'codex',
        session_id: '019a0000-2222-7abc-8def-0123456789ab',
        cwd: app,
        title: 'Wire the release workflow to the signing key',
        last_activity_at: NOW - 5 * HOUR,
        size_bytes: 4_493_189,
      }),
    ]),
    project('p-gone', gone, 'missing', [
      session('c0ffee0000000003', {
        tool: 'codex',
        session_id: '019a0000-3333-7abc-8def-0123456789ab',
        cwd: gone,
        title: null,
        last_activity_at: NOW - 30 * 24 * HOUR,
        dates_from_records: false,
        size_bytes: 20_688,
        archived: true,
      }),
    ]),
  ];
  const all = projects.flatMap((entry) => entry.sessions);
  let copies: KeptSession[] = [
    {
      id: 'claude-c0ffee0000000009-1.neati-sessions',
      tool: 'claude',
      title: 'Plan the storage scanner rewrite',
      cwd: app,
      last_activity_at: NOW - 64 * DAY,
      kept_at: NOW - 60 * DAY,
      bytes: 1_992_294,
      original_present: false,
    },
  ];
  const deletions = new Map<string, string>();
  const exports = new Map<string, SessionExportPreview>();
  const imports = new Map<string, SessionBundlePreview>();
  let counter = 0;
  const nextId = () => `00000000-0000-4000-8000-${String(++counter).padStart(12, '0')}`;

  return {
    async inventory(): Promise<AgentSessionInventory> {
      return {
        observed_at: NOW,
        projects: structuredClone(projects),
        tools: (['claude', 'codex'] as const).map((tool) => {
          const sessions = all.filter((entry) => entry.tool === tool);
          return {
            tool,
            present: true,
            sessions: sessions.length,
            files: sessions.reduce((sum, entry) => sum + entry.file_count, 0),
            bytes: sessions.reduce((sum, entry) => sum + entry.size_bytes, 0),
            retention: tool === 'claude' ? { days: 30, source: 'default' as const } : { days: null, source: 'not_documented' as const },
          };
        }),
        kept_copies: structuredClone(copies),
        truncated: false,
        cancelled: false,
        incomplete_reasons: [],
      };
    },

    async keep(keys: string[]): Promise<SessionKeepOutcome> {
      const chosen = all.filter((entry) => keys.includes(entry.key));
      const fresh = chosen.filter((entry) => entry.kept !== 'current');
      for (const entry of fresh) {
        entry.kept = 'current';
        copies = [
          {
            id: `${entry.tool}-${entry.key}-${entry.last_activity_at}.neati-sessions`,
            tool: entry.tool,
            title: entry.title,
            cwd: entry.cwd,
            last_activity_at: entry.last_activity_at ?? NOW,
            kept_at: NOW,
            bytes: Math.round(entry.size_bytes / 8),
            original_present: true,
          },
          ...copies,
        ];
      }
      return {
        kept: fresh.length,
        already_kept: chosen.length - fresh.length,
        bytes: fresh.reduce((sum, entry) => sum + Math.round(entry.size_bytes / 8), 0),
        failed: [],
      };
    },

    async openKept(id: string): Promise<SessionBundlePreview> {
      const copy = copies.find((entry) => entry.id === id);
      if (!copy) throw new Error("That copy is no longer in neati's folder.");
      const cwd = copy.cwd ?? '';
      const preview: SessionBundlePreview = {
        id: nextId(),
        name: copy.id,
        neati_version: '0.3.162',
        sessions: [{ tool: copy.tool, session_id: 'restored', original_cwd: cwd, files: 1, bytes: copy.bytes * 8, existing_files: 0, other_folder: null }],
        projects: [{ original_cwd: cwd, folder: 'present', sessions: 1 }],
      };
      imports.set(preview.id, preview);
      return preview;
    },

    async prepareDelete(key: string): Promise<SessionDeletePreview> {
      const entry = all.find((candidate) => candidate.key === key);
      if (!entry) throw new Error(`${key} is not a session in the current inventory. Nothing was changed.`);
      const id = nextId();
      deletions.set(id, key);
      return {
        id,
        key,
        tool: entry.tool,
        session_id: entry.session_id,
        title: entry.title,
        cwd: entry.cwd,
        last_activity_at: entry.last_activity_at,
        files: entry.file_count,
        bytes: entry.size_bytes,
        kept: entry.kept,
      };
    },

    async deleteSession(previewId: string): Promise<SessionDeleteOutcome> {
      const key = deletions.get(previewId);
      const entry = all.find((candidate) => candidate.key === key);
      if (!key || !entry) throw new Error(EXPIRED);
      deletions.delete(previewId);
      return { files: entry.file_count, bytes: entry.size_bytes };
    },

    async prepareExport(keys: string[]): Promise<SessionExportPreview> {
      if (keys.length === 0) throw new Error('Choose at least one session.');
      const chosen = keys.map((key) => {
        const found = all.find((entry) => entry.key === key);
        if (!found) throw new Error(`${key} is not a session in the current inventory. Nothing was changed.`);
        return found;
      });
      const preview: SessionExportPreview = {
        id: nextId(),
        sessions: chosen.length,
        files: chosen.reduce((sum, entry) => sum + entry.file_count, 0),
        bytes: chosen.reduce((sum, entry) => sum + entry.size_bytes, 0),
        findings: keys.includes(MOCK_SESSION_WITH_FINDING) ? [{ kind: 'anthropic_key', count: 1 }] : [],
      };
      exports.set(preview.id, preview);
      return preview;
    },

    async exportBundle(previewId: string, allowSecrets: boolean): Promise<SessionExportOutcome | null> {
      const preview = exports.get(previewId);
      if (!preview) throw new Error(EXPIRED);
      if (preview.findings.length > 0 && !allowSecrets) {
        throw new Error('Likely secrets were found. Confirm that the bundle may include them.');
      }
      exports.delete(previewId);
      return {
        path: '/Users/mock/Desktop/agent-sessions.neati-sessions',
        sessions: preview.sessions,
        files: preview.files,
        bytes: preview.bytes,
        archive_bytes: Math.round(preview.bytes / 8),
        findings: preview.findings,
      };
    },

    async openBundle(): Promise<SessionBundlePreview | null> {
      const preview: SessionBundlePreview = {
        id: nextId(),
        name: 'agent-sessions.neati-sessions',
        neati_version: '0.3.135',
        sessions: [
          {
            tool: 'claude',
            session_id: '7d1e0000-4444-4c3e-9a1b-2c3d4e5f6a7b',
            original_cwd: '/Users/teammate/code/api',
            files: 3,
            bytes: 2_097_152,
            existing_files: 0,
            other_folder: null,
          },
          {
            tool: 'codex',
            session_id: '019a0000-5555-7abc-8def-0123456789ab',
            original_cwd: app,
            files: 1,
            bytes: 524_288,
            existing_files: 1,
            other_folder: null,
          },
        ],
        projects: [
          { original_cwd: '/Users/teammate/code/api', folder: 'missing', sessions: 1 },
          { original_cwd: app, folder: 'present', sessions: 1 },
        ],
      };
      imports.set(preview.id, preview);
      return preview;
    },

    async pickProjectFolder(): Promise<string | null> {
      return '/Users/mock/code/api';
    },

    async importBundle(previewId: string, remaps: SessionRemap[]): Promise<SessionImportOutcome> {
      const preview = imports.get(previewId);
      if (!preview) throw new Error(EXPIRED);
      imports.delete(previewId);
      const kept = preview.sessions.filter((entry) => entry.existing_files > 0);
      return {
        sessions: preview.sessions.filter((entry) => entry.existing_files < entry.files).length,
        written_files: preview.sessions.reduce((sum, entry) => sum + entry.files - entry.existing_files, 0),
        kept_existing: kept.map((entry) => `${entry.tool}/sessions/${entry.session_id}.jsonl`),
        rewritten_files: remaps.length > 0 ? 2 : 0,
      };
    },
  };
}
