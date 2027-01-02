import { describeError } from '../utils/errors';
import type { UpdateCheck } from '../models/types';
import { tauriCheckForUpdate, tauriInstallUpdate } from '../utils/tauri';

export type UpdatePhase = 'idle' | 'checking' | 'installing';

/** Older than this, a found update is checked again before it is installed: the backend forgets it after 30 minutes. */
const RECHECK_AFTER_MS = 25 * 60_000;

/**
 * Update state for the main window. Every check is started by the person or by
 * their opt-in launch check; nothing here runs on a timer. The backend owns
 * which checked update may be installed, so this store only remembers what it
 * was told and passes the shown version back.
 */
export class UpdateStore {
  phase = $state<UpdatePhase>('idle');
  /** When the current phase began, for its elapsed time (#491); `null` while idle. */
  phaseStartedAt = $state<number | null>(null);
  result = $state<UpdateCheck | null>(null);
  error = $state('');
  private launchCheckStarted = false;
  /** When the update the backend holds was checked; `null` when it holds none. */
  private checkedAt: number | null = null;

  constructor(
    private readonly check = tauriCheckForUpdate,
    private readonly install = tauriInstallUpdate,
  ) {}

  get available(): Extract<UpdateCheck, { status: 'available' }> | null {
    return this.result?.status === 'available' ? this.result : null;
  }

  async checkNow(): Promise<void> {
    if (this.phase !== 'idle') return;
    this.enter('checking');
    this.error = '';
    this.checkedAt = null;
    try {
      this.result = await this.check();
      if (this.available) this.checkedAt = Date.now();
    } catch (cause) {
      this.result = { status: 'failed', message: describeError(cause) };
    } finally {
      this.enter('idle');
    }
  }

  /** Runs at most once per window lifetime, and only when the person opted in. */
  async checkOnLaunch(enabled: boolean): Promise<void> {
    if (!enabled || this.launchCheckStarted) return;
    this.launchCheckStarted = true;
    await this.checkNow();
  }

  /**
   * On success the app restarts, so only failure returns here. The backend
   * installs a checked update once, and the sidebar can show a found one for
   * hours (#598), so after a failed try or a long wait it is checked again. If
   * a newer release appeared meanwhile, the person decides about that one; if
   * the check fails, the update stays and can be tried again.
   */
  async installAvailable(): Promise<void> {
    const update = this.available;
    if (!update || this.phase !== 'idle') return;
    if (this.checkedAt === null || Date.now() - this.checkedAt > RECHECK_AFTER_MS) {
      await this.checkNow();
      if (this.result?.status === 'failed') {
        this.error = this.result.message;
        this.result = update;
        return;
      }
      if (this.available?.version !== update.version) return;
    }
    this.checkedAt = null;
    this.enter('installing');
    this.error = '';
    try {
      await this.install(update.version);
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.enter('idle');
    }
  }

  private enter(phase: UpdatePhase) {
    this.phase = phase;
    this.phaseStartedAt = phase === 'idle' ? null : Date.now();
  }
}

export const updateStore = new UpdateStore();
