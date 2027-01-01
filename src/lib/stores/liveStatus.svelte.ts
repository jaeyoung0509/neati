import { describeError } from '../utils/errors';
import { loadFailed, loadStarted, type LoadPhase } from '../utils/loadPhase';
import { observeWhileVisible } from '../utils/visiblePolling';

/** How often a visible view re-reads something that is running. */
export const LIVE_POLL_MS = 2_000;

/**
 * The state of something the backend runs on its own, such as a share (#580)
 * or an inbox (#636): read once when a view opens, and again only while it runs
 * and someone looks.
 */
export abstract class LiveStatusStore<Status> {
  status = $state<Status | null>(null);
  phase = $state<LoadPhase>('idle');
  error = $state<string | null>(null);

  private viewers = 0;
  private stopPolling: (() => void) | null = null;
  private reading = false;
  /** Set by every change, so an answer read before it is dropped. */
  protected revision = 0;

  abstract get live(): boolean;
  protected abstract read(): Promise<Status>;
  protected abstract readonly readFailure: string;
  /** Runs whenever the status was read while it is live. */
  protected onLive(): void {}

  /** Reads now, and again while it runs, until the returned call. */
  observe(): () => void {
    this.viewers += 1;
    void this.refresh();
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.viewers -= 1;
      this.syncPolling();
    };
  }

  private syncPolling(): void {
    if (this.live) this.onLive();
    const wanted = this.viewers > 0 && this.live;
    if (wanted && !this.stopPolling) {
      this.stopPolling = observeWhileVisible(() => void this.refresh(), LIVE_POLL_MS);
    } else if (!wanted && this.stopPolling) {
      this.stopPolling();
      this.stopPolling = null;
    }
  }

  async refresh(): Promise<void> {
    if (this.reading) return;
    this.reading = true;
    this.phase = loadStarted(this.phase);
    const revision = this.revision;
    try {
      const status = await this.read();
      if (revision === this.revision) this.status = status;
      this.phase = 'ready';
    } catch (error) {
      this.error = describeError(error, this.readFailure);
      this.phase = loadFailed(this.phase);
    } finally {
      this.reading = false;
      this.syncPolling();
    }
  }

  /** Reads after a change, even when a poll is already on its way. */
  protected async refreshAfterChange(): Promise<void> {
    this.revision += 1;
    const revision = this.revision;
    try {
      const status = await this.read();
      if (revision === this.revision) this.status = status;
    } catch (error) {
      this.error = describeError(error, this.readFailure);
    }
    this.syncPolling();
  }
}
