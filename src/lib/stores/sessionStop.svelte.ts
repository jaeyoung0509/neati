import type { AgentSession } from '../models/types';
import { describeError } from '../utils/errors';
import { TimedValue } from '../utils/timedValue.svelte';

const FEEDBACK_MS = 5000;

export interface SessionStopPort {
  stop: (sessionId: string, leaseId: string) => Promise<void>;
  /** Windows cannot promise a graceful stop, so the message must not. */
  forcedStop: () => boolean;
}

/** Stops observed agent sessions for one view and says how each stop went. */
export class SessionStopStore {
  private stopping = $state<string[]>([]);
  private readonly message = new TimedValue<string>(FEEDBACK_MS);

  constructor(private readonly port: SessionStopPort) {}

  get feedback(): string | null {
    return this.message.current;
  }

  isStopping(sessionId: string): boolean {
    return this.stopping.includes(sessionId);
  }

  async stop(session: AgentSession): Promise<void> {
    if (!session.can_stop || !session.stop_lease_id || this.isStopping(session.id)) return;
    this.stopping = [...this.stopping, session.id];
    try {
      await this.port.stop(session.id, session.stop_lease_id);
      this.message.show(this.port.forcedStop()
        ? `Requested forced stop for ${session.tool_name}. Windows termination cannot be guaranteed graceful.`
        : `Sent graceful stop (SIGTERM) to ${session.tool_name}.`);
    } catch (cause) {
      this.message.show(`Stop failed: ${describeError(cause)}`);
    } finally {
      this.stopping = this.stopping.filter((id) => id !== session.id);
    }
  }

  dispose() {
    this.message.dispose();
  }
}
