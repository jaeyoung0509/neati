import type { AppUpdate, AppUpdateReport } from '../models/types';
import { describeError } from '../utils/errors';
import { tauriCheckAppUpdates, tauriOpenAppUpdate, tauriUpgradeApp } from '../utils/tauri';

/**
 * Newer versions of the other apps on this Mac (#610). A check runs only when
 * the person asks for one, and its answer stays while neati is open. The
 * backend owns what an update may do; this store passes back the id and the
 * version it was shown.
 */
export class AppUpdatesStore {
  report = $state<AppUpdateReport | null>(null);
  /** Unix seconds of the last answer. */
  checkedAt = $state<number | null>(null);
  checking = $state(false);
  error = $state<string | null>(null);

  /** The update being asked about, frozen when it was chosen. */
  asked = $state<AppUpdate | null>(null);
  /** The app Homebrew is replacing right now. */
  upgrading = $state<AppUpdate | null>(null);
  upgradeError = $state<string | null>(null);
  updated = $state<AppUpdate | null>(null);

  async check(): Promise<void> {
    if (this.checking || this.upgrading) return;
    this.checking = true;
    this.error = null;
    try {
      this.report = await tauriCheckAppUpdates();
      this.checkedAt = Math.floor(Date.now() / 1000);
      this.updated = null;
    } catch (error) {
      this.error = describeError(error, 'Updates could not be checked.');
    } finally {
      this.checking = false;
    }
  }

  ask(app: AppUpdate): void {
    if (this.upgrading || this.checking) return;
    this.upgradeError = null;
    this.updated = null;
    this.asked = app;
  }

  dismiss(): void {
    if (this.upgrading) return;
    this.asked = null;
    this.upgradeError = null;
  }

  async upgrade(): Promise<void> {
    const app = this.asked;
    if (!app || app.status.kind !== 'available' || this.upgrading) return;
    this.upgrading = app;
    this.upgradeError = null;
    try {
      const { app: now, problem } = await tauriUpgradeApp(app.id, app.status.version);
      if (this.report) {
        this.report = { ...this.report, apps: this.report.apps.map((row) => (row.id === app.id ? now : row)) };
      }
      // Without the offered version the question stays, as long as it can be asked again.
      const stays = problem !== null && now.status.kind === 'available';
      this.asked = stays ? now : null;
      if (problem === null) this.updated = now;
      else if (stays) this.upgradeError = problem;
      else this.error = problem;
    } catch (error) {
      this.upgradeError = describeError(error, 'The app was not updated.');
    } finally {
      this.upgrading = null;
    }
  }

  async open(app: AppUpdate): Promise<void> {
    this.error = null;
    try {
      await tauriOpenAppUpdate(app.id);
    } catch (error) {
      this.error = describeError(error, 'It could not be opened.');
    }
  }
}

export const appUpdatesStore = new AppUpdatesStore();
