import type { LidWorkSettings, LidWorkState } from '../models/types';
import { describeError } from '../utils/errors';
import { lidWorkAnswer } from '../utils/lidWork';
import { tauriGetLidWork } from '../utils/tauri';
import { awakeStore } from './awake.svelte';
import { settingsStore } from './settings.svelte';

/** Working with the lid closed (#640). The backend judges; this only shows. */
export class LidWorkStore {
  state = $state<LidWorkState | null>(null);
  /** Why the latest reading failed; cleared by the next one. */
  error = $state<string | null>(null);

  get limits(): Required<LidWorkSettings> {
    return { enabled: false, min_battery_percent: 30, max_chip_celsius: 85, needs_internet: true, apps: [], ...settingsStore.settings.lid_work };
  }

  /** What closing the lid does right now; `null` while nobody can say. */
  get answer(): ReturnType<typeof lidWorkAnswer> {
    return this.state && lidWorkAnswer(this.state, this.limits.needs_internet);
  }

  async refresh(): Promise<void> {
    try {
      this.state = await tauriGetLidWork();
      this.error = null;
    } catch (error) {
      this.error = describeError(error) || 'This Mac could not be read.';
    }
  }

  /** Saves, then asks again at once: the backend acts on what was saved, and that can keep this Mac awake. */
  async save(next: LidWorkSettings): Promise<void> {
    if (!(await settingsStore.save({ lid_work: { ...this.limits, ...next } }))) return;
    await this.refresh();
    await awakeStore.refresh();
  }
}

export const lidWorkStore = new LidWorkStore();
