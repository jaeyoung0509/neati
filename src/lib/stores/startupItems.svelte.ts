import type { StartupInventory, StartupItem } from '../models/types';
import { describeError } from '../utils/errors';
import { loadFailed, loadStarted, type LoadPhase } from '../utils/loadPhase';
import { isOn } from '../utils/startupItems';
import {
  tauriGetStartupItems,
  tauriRemoveStartupLeftover,
  tauriRevealStartupItem,
  tauriSetStartupItemEnabled,
} from '../utils/tauri';

/** Something to tell the person after a change, and whether System Settings has the answer. */
export interface StartupNote {
  message: string;
  inSystemSettings: boolean;
}

/** What opens at login (#611), read when the page opens or the person asks. */
export class StartupItemsStore {
  inventory = $state<StartupInventory | null>(null);
  phase = $state<LoadPhase>('idle');
  reading = $state(false);
  error = $state<string | null>(null);
  note = $state<StartupNote | null>(null);
  /** The switch being moved, and where the person put it. */
  changing = $state<{ id: string; on: boolean } | null>(null);
  /** The leftover being asked about, frozen when it was chosen. */
  asked = $state<StartupItem | null>(null);
  removing = $state(false);
  removeError = $state<string | null>(null);

  async load(): Promise<void> {
    if (this.reading || this.changing || this.removing) return;
    this.reading = true;
    this.error = null;
    this.phase = loadStarted(this.phase);
    try {
      this.inventory = await tauriGetStartupItems();
      this.phase = 'ready';
    } catch (error) {
      this.error = describeError(error, 'neati could not read what opens at login.');
      this.phase = loadFailed(this.phase);
    } finally {
      this.reading = false;
    }
  }

  /** Where a switch stands: where the person put it while macOS answers. */
  shownOn(item: StartupItem): boolean {
    return this.changing?.id === item.id ? this.changing.on : isOn(item);
  }

  async setEnabled(item: StartupItem, on: boolean): Promise<void> {
    if (this.changing || this.reading) return;
    this.changing = { id: item.id, on };
    this.error = null;
    this.note = null;
    try {
      const now = await tauriSetStartupItemEnabled(item.id, on);
      if (this.inventory) {
        this.inventory = { ...this.inventory, items: this.inventory.items.map((row) => (row.id === now.id ? now : row)) };
      }
      if (now.state === 'unknown') {
        this.note = { message: `macOS did not say whether ${item.name} is on now. Refresh to look again.`, inSystemSettings: false };
      } else if (on && !isOn(now)) {
        this.note = { message: `macOS is still keeping ${item.name} off. System Settings can allow it.`, inSystemSettings: true };
      } else if (!on && isOn(now)) {
        this.note = { message: `${item.name} is still running, but it will not open at the next login.`, inSystemSettings: false };
      }
    } catch (error) {
      this.error = describeError(error, 'Nothing was changed.');
    } finally {
      this.changing = null;
    }
  }

  askToRemove(item: StartupItem): void {
    this.removeError = null;
    this.note = null;
    this.asked = item;
  }

  dismiss(): void {
    if (this.removing) return;
    this.asked = null;
    this.removeError = null;
  }

  async remove(): Promise<void> {
    const item = this.asked;
    if (!item || this.removing) return;
    this.removing = true;
    this.removeError = null;
    try {
      await tauriRemoveStartupLeftover(item.id);
      if (this.inventory) {
        this.inventory = { ...this.inventory, items: this.inventory.items.filter((row) => row.id !== item.id) };
      }
      this.asked = null;
    } catch (error) {
      this.removeError = describeError(error, 'The leftover was not removed.');
    } finally {
      this.removing = false;
    }
  }

  async reveal(item: StartupItem): Promise<void> {
    this.error = null;
    try {
      await tauriRevealStartupItem(item.id);
    } catch (error) {
      this.error = describeError(error, 'It could not be shown.');
    }
  }
}

export const startupItemsStore = new StartupItemsStore();
