import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { AgentIntegrationInfo, AgentWait } from '../lib/models/types';

const bridge = vi.hoisted(() => ({
  waits: vi.fn(), show: vi.fn(), tools: vi.fn(), connect: vi.fn(), disconnect: vi.fn(),
  observe: vi.fn(), save: vi.fn(), changed: null as null | (() => void), stopped: vi.fn(),
}));
vi.mock('../lib/utils/tauri', async (original) => ({
  ...(await original<object>()),
  tauriGetAgentWaits: bridge.waits,
  tauriShowAgentWait: bridge.show,
  tauriGetAgentIntegrations: bridge.tools,
  tauriSetupAgentIntegration: bridge.connect,
  tauriRemoveAgentIntegration: bridge.disconnect,
  observeAgentWaits: bridge.observe,
}));

import AgentConnectDialog from '../lib/components/agents/AgentConnectDialog.svelte';
import AgentWaits from '../lib/components/agents/AgentWaits.svelte';
import { AgentWaitsStore, agentWaitsStore } from '../lib/stores/agentWaits.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import { waitFacts, waitSentence } from '../lib/utils/agentWaits';

const wait = (kind: AgentWait['kind'], id = 'claude:1'): AgentWait =>
  ({ id, tool_id: 'claude', tool_name: 'Claude Code', project: 'shop', kind, since: 1000 });
const tool = (tool_id: string, integration_active = false): AgentIntegrationInfo =>
  ({ tool_id, display_name: tool_id, supported: true, installed: true, integration_active, config_path: `~/.${tool_id}`, description: '' });

beforeEach(() => {
  vi.resetAllMocks();
  bridge.waits.mockResolvedValue([wait('approval')]);
  bridge.tools.mockResolvedValue([tool('claude'), tool('codex')]);
  bridge.connect.mockResolvedValue({});
  bridge.observe.mockImplementation(async (onChange: () => void) => {
    bridge.changed = onChange;
    return bridge.stopped;
  });
  vi.spyOn(settingsStore, 'save').mockImplementation(bridge.save);
  agentWaitsStore.waits = [];
  agentWaitsStore.asking = null;
});

describe('Agents that wait (#613)', () => {
  it('says what each one wants', () => {
    expect(waitSentence(wait('approval'))).toBe('Claude Code needs your permission');
    expect(waitSentence(wait('input'))).toBe('Claude Code has a question');
    expect(waitSentence(wait('answered'))).toBe('Claude Code has finished');
    expect(waitFacts(wait('input'), 1010)).toBe('shop · just now');
    expect(waitFacts(wait('input'), 1000 + 190)).toBe('shop · 3 min');
    expect(waitFacts(wait('input'), 1000 + 7300)).toBe('shop · 2 h');
  });

  it('follows the list once for all views and stops with the last one', async () => {
    const store = new AgentWaitsStore();
    const first = store.observe();
    const second = store.observe();
    await vi.waitFor(() => expect(store.waits).toHaveLength(1));
    expect(bridge.observe).toHaveBeenCalledTimes(1);

    bridge.waits.mockResolvedValue([]);
    bridge.changed?.();
    await vi.waitFor(() => expect(store.waits).toHaveLength(0));

    first();
    first();
    expect(bridge.stopped).not.toHaveBeenCalled();
    second();
    expect(bridge.stopped).toHaveBeenCalledTimes(1);
  });

  it('shows nothing until something waits, and a few rows in the panel', () => {
    expect(render(AgentWaits).body).not.toContain('Agents waiting for you');
    agentWaitsStore.waits = ['1', '2', '3', '4', '5'].map((id) => wait('approval', id));
    const body = render(AgentWaits, { props: { compact: true } }).body;
    expect(body.match(/needs your permission/g)).toHaveLength(3);
    expect(body).toContain('2 more');
  });

  it('connects only what was confirmed, and turns notifications on with it', async () => {
    const store = new AgentWaitsStore();
    await store.loadTools();
    expect(store.unconnected.map((one) => one.tool_id)).toEqual(['claude', 'codex']);
    await store.connect();
    expect(bridge.connect).not.toHaveBeenCalled();

    store.ask([store.tools[0]!]);
    await store.connect();
    expect(bridge.connect.mock.calls).toEqual([['claude']]);
    expect(bridge.save.mock.calls[0]?.[0].agent_notifications.enabled).toBe(true);
    expect(store.asking).toBeNull();
  });

  it('keeps the question open with the reason when it fails', async () => {
    const store = new AgentWaitsStore();
    bridge.connect.mockRejectedValue('The settings file is not plain JSON, so neati leaves it alone.');
    store.ask([tool('claude')]);
    await store.connect();
    expect(store.asking).not.toBeNull();
    expect(store.connectError).toContain('leaves it alone');
    expect(bridge.save).not.toHaveBeenCalled();
  });

  it('names the file it changes and what is never read', () => {
    agentWaitsStore.asking = [tool('claude')];
    const claude = render(AgentConnectDialog).body;
    expect(claude).toContain('~/.claude');
    expect(claude).toContain('Your prompts and its answers stay where they are');
    expect(claude).not.toContain('/hooks');
    agentWaitsStore.asking = [tool('codex')];
    expect(render(AgentConnectDialog).body).toContain('/hooks');
  });
});
