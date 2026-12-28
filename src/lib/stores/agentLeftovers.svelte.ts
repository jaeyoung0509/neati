import type { AgentLeftover, AgentLeftoverStop } from '../models/types';
import { describeError } from '../utils/errors';
import { refusalForPreview, tauriListAgentLeftovers, tauriStopAgentLeftovers } from '../utils/tauri';

/**
 * Processes that ended agent sessions left running (#593). The backend decides
 * what is a leftover and what may be stopped; this store submits only the
 * one-shot ids of what the person was asked about.
 */
export class AgentLeftoversStore {
  items = $state<AgentLeftover[]>([]);
  loading = $state(false);
  hasLoaded = $state(false);
  error = $state<string | null>(null);
  /** What the open question names, frozen when it was asked. */
  asked = $state<AgentLeftover[] | null>(null);
  stopping = $state(false);
  result = $state<AgentLeftoverStop[] | null>(null);

  get stoppable(): AgentLeftover[] {
    return this.items.filter((item) => item.id !== null);
  }

  get held(): AgentLeftover[] {
    return this.items.filter((item) => item.id === null);
  }

  async load(): Promise<void> {
    if (this.loading) return;
    this.loading = true;
    try {
      this.items = await tauriListAgentLeftovers();
      this.error = null;
    } catch (error) {
      this.error = describeError(error, 'Leftover processes could not be listed.');
    } finally {
      this.loading = false;
      this.hasLoaded = true;
    }
  }

  ask(items: AgentLeftover[]): void {
    if (items.length === 0 || this.stopping) return;
    this.result = null;
    this.asked = [...items];
  }

  cancel(): void {
    if (!this.stopping) this.asked = null;
  }

  async stop(): Promise<void> {
    const ids = this.asked?.flatMap((item) => item.id ?? []) ?? [];
    if (ids.length === 0 || this.stopping) return;
    this.error = refusalForPreview('Stopping a process');
    if (this.error) {
      this.asked = null;
      return;
    }
    this.stopping = true;
    try {
      this.result = await tauriStopAgentLeftovers(ids);
      await this.load();
    } catch (error) {
      this.error = describeError(error, 'Nothing was stopped.');
    } finally {
      this.stopping = false;
      this.asked = null;
    }
  }
}

export const agentLeftoversStore = new AgentLeftoversStore();
