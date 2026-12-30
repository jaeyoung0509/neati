import type { DiskMapFolder, DiskMapProgress } from '../models/types';
import { describeError } from '../utils/errors';
import { tauriCancelDiskMap, tauriGetDiskMap, tauriOpenDiskMapFolder, tauriStartDiskMap } from '../utils/tauri';

/**
 * What fills the disk (#615). The backend keeps the map; this holds the one
 * folder that is open. Nothing is measured until the person asks.
 */
export class DiskMapStore {
  folder = $state<DiskMapFolder | null>(null);
  progress = $state<DiskMapProgress | null>(null);
  measuring = $state(false);
  stopping = $state(false);
  error = $state<string | null>(null);
  /** The latest folder asked for, so a slower answer cannot replace it. */
  private opening = 0;

  async load(): Promise<void> {
    if (this.folder || this.measuring) return;
    const folder = await tauriGetDiskMap().catch(() => null);
    if (!this.folder && !this.measuring) this.folder = folder;
  }

  async measure(): Promise<void> {
    if (this.measuring) return;
    this.measuring = true;
    this.stopping = false;
    this.error = null;
    this.progress = null;
    try {
      const folder = await tauriStartDiskMap((progress) => (this.progress = progress));
      this.opening += 1;
      this.folder = folder;
    } catch (error) {
      // Stopping is the person's own answer, not something that went wrong.
      if (!this.stopping) this.error = describeError(error, 'The disk could not be measured.');
    } finally {
      this.measuring = false;
      this.stopping = false;
      this.progress = null;
    }
  }

  async stop(): Promise<void> {
    if (!this.measuring || this.stopping) return;
    this.stopping = true;
    try {
      await tauriCancelDiskMap();
    } catch (error) {
      this.stopping = false;
      this.error = describeError(error, 'It could not be stopped.');
    }
  }

  async open(id: string): Promise<void> {
    const asked = ++this.opening;
    this.error = null;
    try {
      const folder = await tauriOpenDiskMapFolder(id);
      if (asked === this.opening) this.folder = folder;
    } catch (error) {
      if (asked === this.opening) this.error = describeError(error, 'That folder could not be opened.');
    }
  }
}

export const diskMapStore = new DiskMapStore();
