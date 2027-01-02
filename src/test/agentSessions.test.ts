import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import { readFileSync } from 'node:fs';
import AgentSessionsView from '../routes/dashboard/AgentSessionsView.svelte';
import { mockApi } from '../lib/api/mock';
import { nativeApi } from '../lib/api/native';
import { MOCK_SESSION_WITH_FINDING } from '../lib/api/mocks/agentSessions';
import { agentSessionsStore } from '../lib/stores/agentSessions.svelte';
import { SECTIONS, dashboardStage, sectionForRoute, sectionTabForRoute } from '../lib/utils/dashboardNavigation';
import {
  SECRET_KIND_LABELS,
  bundleSummary,
  findingLines,
  folderStateLabel,
  movedFolder,
  sessionIssueLabel,
  sessionLabel,
} from '../lib/utils/agentSessions';
import type { AgentSessionInventory, SecretKind } from '../lib/models/types';

const SESSION_COMMANDS = [
  'getAgentSessions',
  'prepareSessionExport',
  'exportSessionBundle',
  'openSessionBundle',
  'pickSessionProjectFolder',
  'importSessionBundle',
  'cancelSessionOperation',
] as const;

function reset() {
  agentSessionsStore.inventory = null;
  agentSessionsStore.phase = 'idle';
  agentSessionsStore.error = null;
  agentSessionsStore.selected = [];
  agentSessionsStore.exportStep = 'idle';
  agentSessionsStore.exportPreview = null;
  agentSessionsStore.importStep = 'idle';
  agentSessionsStore.bundle = null;
}

afterEach(reset);

describe('folders of an imported session', () => {
  it('goes along with the nearest folder somebody chose, whatever the order', () => {
    const chosen = { '/old/app': '/new/app', '/old/': '/moved' };
    const reversed = Object.fromEntries(Object.entries(chosen).reverse());
    for (const remaps of [chosen, reversed]) {
      expect(movedFolder('/old/app', remaps)).toEqual({ to: '/new/app', along: null });
      expect(movedFolder('/old/app/api', remaps)).toEqual({ to: '/new/app/api', along: '/old/app' });
      expect(movedFolder('/old/site', remaps)).toEqual({ to: '/moved/site', along: '/old' });
      expect(movedFolder('/older', remaps)).toBeNull();
    }
    expect(movedFolder('/old/app', {})).toBeNull();
  });
});

describe('Sessions navigation (#508)', () => {
  it('is a Beta tab beside Worktrees, not a sidebar entry', () => {
    const section = sectionForRoute('sessions');
    expect(section.id).toBe('worktrees');
    expect(section.routes.map((entry) => entry.label)).toEqual(['Worktrees', 'Sessions']);
    expect(sectionTabForRoute('sessions')).toBe('sessions');
    expect(dashboardStage('sessions')).toBe('beta');
  });
});

describe('Sessions preview API (#508, #509)', () => {
  it('serves every session command in both bridges', () => {
    for (const command of SESSION_COMMANDS) {
      expect(typeof nativeApi[command], command).toBe('function');
      expect(typeof mockApi[command], command).toBe('function');
    }
  });

  it('lists projects with an orphan and per-tool totals', async () => {
    const inventory = await mockApi.getAgentSessions();
    expect(inventory.projects.map((project) => project.folder)).toEqual(['present', 'missing']);
    expect(inventory.tools.map((tool) => tool.tool)).toEqual(['claude', 'codex']);
    const sessions = inventory.projects.flatMap((project) => project.sessions);
    expect(inventory.tools.reduce((sum, tool) => sum + tool.sessions, 0)).toBe(sessions.length);
    for (const project of inventory.projects) {
      expect(project.total_bytes).toBe(project.sessions.reduce((sum, entry) => sum + entry.size_bytes, 0));
    }
  });

  it('requires confirmation for findings and holds each preview once', async () => {
    const preview = await mockApi.prepareSessionExport([MOCK_SESSION_WITH_FINDING]);
    expect(preview.findings).toEqual([{ kind: 'anthropic_key', count: 1 }]);
    await expect(mockApi.exportSessionBundle(preview.id, false)).rejects.toThrow('Likely secrets');
    const outcome = await mockApi.exportSessionBundle(preview.id, true);
    expect(outcome?.sessions).toBe(1);
    await expect(mockApi.exportSessionBundle(preview.id, true)).rejects.toThrow('expired');
    await expect(mockApi.prepareSessionExport([])).rejects.toThrow('at least one');
    await expect(mockApi.prepareSessionExport(['nope'])).rejects.toThrow('Nothing was changed');

    const bundle = await mockApi.openSessionBundle();
    expect(bundle?.projects.some((project) => project.folder === 'missing')).toBe(true);
    const folder = await mockApi.pickSessionProjectFolder();
    const imported = await mockApi.importSessionBundle(bundle!.id, [{ from: '/Users/teammate/code/api', to: folder! }]);
    expect(imported.kept_existing).toHaveLength(1);
    expect(imported.written_files).toBeGreaterThan(0);
    await expect(mockApi.importSessionBundle(bundle!.id, [])).rejects.toThrow('expired');
  });

  it('refuses to write a bundle while showing preview data', async () => {
    await agentSessionsStore.load();
    const key = agentSessionsStore.inventory!.projects[0].sessions[0].key;
    agentSessionsStore.setSelected([key], true);
    await agentSessionsStore.prepareExport();
    expect(agentSessionsStore.exportStep).toBe('review');
    await agentSessionsStore.exportBundle(false);
    expect(agentSessionsStore.exportError).toContain('preview data');
    expect(agentSessionsStore.exportResult).toBeNull();
  });
});

describe('Sessions copy', () => {
  it('names every secret kind and shows counts, never values', () => {
    const kinds: SecretKind[] = [
      'private_key',
      'anthropic_key',
      'openai_style_key',
      'github_token',
      'github_fine_grained_token',
      'aws_access_key',
      'slack_token',
    ];
    expect(Object.keys(SECRET_KIND_LABELS).sort()).toEqual([...kinds].sort());
    expect(findingLines([{ kind: 'github_token', count: 2 }])).toEqual(['2 × GitHub token (ghp_)']);
  });

  it('reads folder states, issues and sizes plainly', () => {
    expect(folderStateLabel('missing')).toBe('Folder gone');
    expect(folderStateLabel('present')).toBeNull();
    expect(sessionIssueLabel(null)).toBeNull();
    expect(sessionIssueLabel('not_read')).toContain('read limit');
    expect(bundleSummary(1, 3, 2048)).toBe('1 session · 3 files · 2 KB');
    expect(sessionLabel(null, '0b5c7e2a-1111')).toBe('Session 0b5c7e2a');
  });
});

describe('Sessions view', () => {
  it('waits for the first answer instead of showing an empty list', () => {
    const body = render(AgentSessionsView).body;
    expect(body).toContain('Reading agent sessions');
    expect(body).not.toContain('No sessions yet');
  });

  it('groups sessions by project, flags a missing folder and labels every checkbox', async () => {
    const inventory: AgentSessionInventory = await mockApi.getAgentSessions();
    agentSessionsStore.inventory = inventory;
    agentSessionsStore.phase = 'ready';
    const body = render(AgentSessionsView).body;
    expect(body).toMatch(/<h1[^>]*>(?:<!--.*?-->)*1 session goes this week(?:<!--.*?-->)*<\/h1>/);
    expect(body).toContain('Goes in 3 days');
    expect(body).toContain('Only in neati');
    expect(body).toContain('aria-label="Delete Add a Sessions tab to the AI section"');
    expect(body).toContain('Folder gone');
    expect(body).toContain('old-prototype');
    expect(body).toContain('aria-label="Select every session in neati"');
    expect(body).toContain('aria-label="Select Add a Sessions tab to the AI section"');
    expect(body).toContain('Import bundle…');
    expect(body).toContain('Read sessions again');
    expect(body).toContain('Archived');
  });

  it('shows the newest sessions of a long project and every one that goes soon', async () => {
    const inventory = structuredClone(await mockApi.getAgentSessions());
    const project = inventory.projects[0];
    const base = project.sessions[0];
    project.sessions = Array.from({ length: 12 }, (_, row) => ({
      ...base, key: `long-${row}`, title: `Session number ${row}.`, kept: null,
      deleted_after: row === 11 ? inventory.observed_at + 86_400 : null,
    }));
    inventory.projects = [project];
    agentSessionsStore.inventory = inventory;
    agentSessionsStore.phase = 'ready';
    const body = render(AgentSessionsView).body;
    expect(body).toContain('Session number 7.');
    expect(body).not.toContain('Session number 8.');
    expect(body).toContain('Session number 11.');
    expect(body.replace(/<!--.*?-->/g, '')).toContain('Show 3 older');
  });

  it('names a home without session folders', () => {
    agentSessionsStore.inventory = {
      observed_at: 1,
      projects: [],
      tools: [
        { tool: 'claude', present: false, sessions: 0, files: 0, bytes: 0, retention: { days: 30, source: 'default' } },
        { tool: 'codex', present: false, sessions: 0, files: 0, bytes: 0, retention: { days: null, source: 'not_documented' } },
      ],
      kept_copies: [],
      truncated: false,
      cancelled: false,
      incomplete_reasons: [],
    };
    agentSessionsStore.phase = 'ready';
    expect(render(AgentSessionsView).body).toContain('No session folders found');
  });
});
