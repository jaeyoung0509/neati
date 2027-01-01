import { describeError } from '../utils/errors';
import { DEFAULT_SHARE_TERMS } from '../utils/fileShare';
import type { FileShareStatus, ShareConfirmation, ShareSelection, ShareTerms } from '../models/types';
import {
  refusalForPreview,
  tauriChooseShareFiles,
  tauriGetFileShareStatus,
  tauriPrepareFileShare,
  tauriStartFileShare,
  tauriStopFileShare,
} from '../utils/tauri';
import { LiveStatusStore } from './liveStatus.svelte';

export type ShareStep = 'idle' | 'choosing' | 'preparing' | 'review' | 'starting' | 'stopping';

/**
 * Sending files from this Mac (#580). The window holds ids the backend gave
 * it: a pick, then one confirmation. It never submits a path, and it reads a
 * running share only while someone looks at it.
 */
export class FileShareStore extends LiveStatusStore<FileShareStatus> {
  step = $state<ShareStep>('idle');
  selection = $state<ShareSelection | null>(null);
  terms = $state<ShareTerms>({ ...DEFAULT_SHARE_TERMS });
  confirmation = $state<ShareConfirmation | null>(null);

  /** The person closed the notice about the last share's end. */
  endDismissed = $state(false);

  protected readonly readFailure = 'Sharing could not be read.';

  /** A share is running, or being started. */
  get live(): boolean {
    return Boolean(this.status?.active || this.status?.starting);
  }

  protected read(): Promise<FileShareStatus> {
    return tauriGetFileShareStatus();
  }

  protected override onLive(): void {
    this.endDismissed = false;
  }

  /** Opens the system dialog. A closed dialog keeps the earlier pick. */
  async choose(): Promise<void> {
    if (this.step !== 'idle') return;
    this.step = 'choosing';
    this.error = null;
    try {
      const selection = await tauriChooseShareFiles();
      if (selection) this.selection = selection;
    } catch (error) {
      this.error = describeError(error, 'The files could not be opened.');
    } finally {
      this.step = 'idle';
    }
  }

  clear(): void {
    if (this.step !== 'idle') return;
    this.selection = null;
    this.error = null;
  }

  /** Asks the backend to freeze the pick and the terms into one confirmation. */
  async review(): Promise<void> {
    if (!this.selection || this.step !== 'idle') return;
    this.step = 'preparing';
    this.error = null;
    try {
      this.confirmation = await tauriPrepareFileShare(this.selection.id, { ...this.terms });
      this.step = 'review';
    } catch (error) {
      this.error = describeError(error, 'The share could not be prepared.');
      this.step = 'idle';
    }
  }

  cancelReview(): void {
    if (this.step !== 'review') return;
    this.step = 'idle';
    this.confirmation = null;
    this.error = null;
  }

  /** Starts exactly what the confirmation shows. */
  async start(includeLikelySecrets: boolean): Promise<void> {
    const confirmation = this.confirmation;
    if (!confirmation || this.step !== 'review') return;
    const refusal = refusalForPreview('Sharing files');
    if (refusal) {
      this.error = refusal;
      return;
    }
    this.step = 'starting';
    this.error = null;
    try {
      const active = await tauriStartFileShare(confirmation.id, includeLikelySecrets);
      this.revision += 1;
      if (this.status) this.status = { ...this.status, active, starting: false, last_end: null };
      this.selection = null;
    } catch (error) {
      this.error = describeError(error, 'The share could not be started.');
    } finally {
      // A confirmation starts once, so a failed start goes back to the pick.
      this.confirmation = null;
      this.step = 'idle';
      await this.refreshAfterChange();
    }
  }

  /** Ends the share, or the start of one. */
  async stop(): Promise<void> {
    if (this.step === 'stopping') return;
    const starting = this.step === 'starting';
    if (!starting) this.step = 'stopping';
    try {
      await tauriStopFileShare();
    } catch (error) {
      this.error = describeError(error, 'The share could not be stopped.');
    } finally {
      // A cancelled start reports through `start` itself.
      if (!starting) {
        this.step = 'idle';
        await this.refreshAfterChange();
      }
    }
  }

  dismissEnd(): void {
    this.endDismissed = true;
  }
}

export const fileShareStore = new FileShareStore();
