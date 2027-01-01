import { describeError } from '../utils/errors';
import { DEFAULT_SHARE_TERMS } from '../utils/fileShare';
import type { FileInboxStatus, InboxSelection } from '../models/types';
import {
  refusalForPreview,
  tauriChooseInboxFolder,
  tauriGetFileInboxStatus,
  tauriShowReceivedFiles,
  tauriStartFileInbox,
  tauriStopFileInbox,
} from '../utils/tauri';
import { LiveStatusStore } from './liveStatus.svelte';

export type InboxStep = 'idle' | 'choosing' | 'starting' | 'stopping';

/**
 * Receiving files into one folder (#636). The window holds the id of a picked
 * folder and never submits a path.
 */
export class FileInboxStore extends LiveStatusStore<FileInboxStatus> {
  step = $state<InboxStep>('idle');
  selection = $state<InboxSelection | null>(null);
  lifetimeMinutes = $state(DEFAULT_SHARE_TERMS.lifetime_minutes);
  /** The person closed the result of the last inbox. */
  lastDismissed = $state(false);

  protected readonly readFailure = 'Receiving could not be read.';

  get live(): boolean {
    return Boolean(this.status?.active);
  }

  protected read(): Promise<FileInboxStatus> {
    return tauriGetFileInboxStatus();
  }

  protected override onLive(): void {
    this.lastDismissed = false;
  }

  /** Opens the system dialog. A closed dialog keeps the earlier folder. */
  async choose(): Promise<void> {
    await this.during('choosing', 'The folder could not be opened.', async () => {
      this.selection = (await tauriChooseInboxFolder()) ?? this.selection;
    });
  }

  async start(): Promise<void> {
    const selection = this.selection;
    if (!selection || this.step !== 'idle') return;
    const refusal = refusalForPreview('Receiving files');
    if (refusal) {
      this.error = refusal;
      return;
    }
    await this.during('starting', 'Receiving could not be started.', async () => {
      const active = await tauriStartFileInbox(selection.id, this.lifetimeMinutes);
      this.revision += 1;
      if (this.status) this.status = { ...this.status, active, last: null };
      this.selection = null;
    });
    await this.refreshAfterChange();
  }

  async stop(): Promise<void> {
    await this.during('stopping', 'Receiving could not be stopped.', tauriStopFileInbox);
    await this.refreshAfterChange();
  }

  async show(): Promise<void> {
    try {
      await tauriShowReceivedFiles();
    } catch (error) {
      this.error = describeError(error, 'The files could not be shown.');
    }
  }

  private async during(step: InboxStep, failure: string, work: () => Promise<void>): Promise<void> {
    if (this.step !== 'idle') return;
    this.step = step;
    this.error = null;
    try {
      await work();
    } catch (error) {
      this.error = describeError(error, failure);
    } finally {
      this.step = 'idle';
    }
  }
}

export const fileInboxStore = new FileInboxStore();
