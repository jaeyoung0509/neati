import type { AgentIntegrationInfo, AgentWait } from '../models/types';
import { describeError } from '../utils/errors';
import {
  observeAgentWaits,
  tauriGetAgentIntegrations,
  tauriGetAgentWaits,
  tauriRemoveAgentIntegration,
  tauriSetupAgentIntegration,
  tauriShowAgentWait,
} from '../utils/tauri';
import { observeWhileVisible } from '../utils/visiblePolling';
import { settingsStore } from './settings.svelte';

/** While something waits, how often to see whether it still does. */
const RECHECK_MS = 10_000;

/** Agents that wait for the person, and connecting the tools that say so (#613). */
export class AgentWaitsStore {
  waits = $state<AgentWait[]>([]);
  tools = $state<AgentIntegrationInfo[]>([]);
  error = $state<string | null>(null);
  /** The tools a dialog asks about, while it is open. */
  asking = $state<AgentIntegrationInfo[] | null>(null);
  connecting = $state(false);
  connectError = $state<string | null>(null);

  private watchers = 0;
  private stop: (() => void) | null = null;

  /** Tools that can tell neati they wait. */
  get connectable(): AgentIntegrationInfo[] {
    return this.tools.filter((tool) => tool.supported && tool.installed);
  }

  get unconnected(): AgentIntegrationInfo[] {
    return this.connectable.filter((tool) => !tool.integration_active);
  }

  /**
   * Follows the list while a view shows it. The backend says when an agent
   * starts to wait; only the end of a wait can pass without a word, so the
   * timer asks nothing while the list is empty.
   */
  observe(): () => void {
    this.watchers += 1;
    if (this.watchers === 1) this.start();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.watchers -= 1;
      if (this.watchers > 0) return;
      this.stop?.();
      this.stop = null;
    };
  }

  private start() {
    let ended = false;
    let unlisten: (() => void) | null = null;
    void this.refresh();
    void observeAgentWaits(() => void this.refresh()).then((stop) => {
      if (ended) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    const stopTimer = observeWhileVisible(() => { if (this.waits.length > 0) void this.refresh(); }, RECHECK_MS);
    this.stop = () => {
      ended = true;
      unlisten?.();
      stopTimer();
    };
  }

  async refresh(): Promise<void> {
    try {
      this.waits = await tauriGetAgentWaits();
    } catch {
      // A list that cannot be read is no reason to interrupt anyone.
      this.waits = [];
    }
  }

  async loadTools(): Promise<void> {
    try {
      this.tools = await tauriGetAgentIntegrations();
      this.error = null;
    } catch (error) {
      this.error = describeError(error, 'Your agents’ settings could not be read.');
    }
  }

  async show(wait: AgentWait): Promise<void> {
    this.error = null;
    try {
      await tauriShowAgentWait(wait.id);
    } catch (error) {
      this.error = describeError(error, 'Its window could not be opened.');
      await this.refresh();
    }
  }

  ask(tools: AgentIntegrationInfo[]) {
    this.connectError = null;
    this.asking = tools;
  }

  /** Connects what was asked about, and turns the notifications on with it. */
  async connect(): Promise<void> {
    const tools = this.asking;
    if (!tools || this.connecting) return;
    this.connecting = true;
    this.connectError = null;
    try {
      for (const tool of tools) await tauriSetupAgentIntegration(tool.tool_id);
      const notifications = settingsStore.settings.agent_notifications;
      if (notifications && !notifications.enabled) {
        await settingsStore.save({ agent_notifications: { ...notifications, enabled: true } });
      }
      this.asking = null;
    } catch (error) {
      this.connectError = describeError(error, 'It could not be connected.');
    } finally {
      this.connecting = false;
      await this.loadTools();
      await this.refresh();
    }
  }

  async disconnect(tool: AgentIntegrationInfo): Promise<void> {
    if (this.connecting) return;
    this.connecting = true;
    try {
      await tauriRemoveAgentIntegration(tool.tool_id);
      await this.loadTools();
    } catch (error) {
      this.error = describeError(error, 'It could not be disconnected.');
    } finally {
      this.connecting = false;
    }
  }
}

export const agentWaitsStore = new AgentWaitsStore();
