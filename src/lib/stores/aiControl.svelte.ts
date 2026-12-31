import { describeError } from '../utils/errors';
import type {
  AiControlCenterSnapshot,
  AiControlPreferences,
  BackgroundLoopHealth,
  DashboardRoute,
  RecommendationPreview,
} from '../models/types';
import {
  tauriConsumeAiRecommendationPreview,
  tauriDismissAiSafetyFinding,
  tauriGetAiControlCenter,
  tauriGetAiControlGitDiff,
  tauriGetAiRuntimeHealth,
  tauriPreviewAiRecommendation,
  tauriRunAiSafetyScan,
  tauriSaveAiControlPreferences,
} from '../utils/tauri';
import { observeWhileVisible } from '../utils/visiblePolling';
import { settingsStore } from './settings.svelte';

const RUNTIME_HEALTH_INTERVAL_MS = 5_000;

export type ControlSetting = 'autopilot' | 'budget' | 'manual';

export class AiControlStore {
  snapshot = $state<AiControlCenterSnapshot | null>(null);
  runtimeHealth = $state<BackgroundLoopHealth | null>(null);
  preview = $state<RecommendationPreview | null>(null);
  gitDiff = $state<string | null>(null);
  isLoading = $state(false);
  isScanning = $state(false);
  /** The setting being saved. */
  saving = $state<ControlSetting | null>(null);
  error = $state<string | null>(null);
  private runtimeHealthRefresh: Promise<void> | null = null;
  private runtimeHealthSubscribers = 0;
  private stopRuntimeHealthPolling: (() => void) | null = null;

  async refresh(force = false) {
    if (this.isLoading) return;
    this.isLoading = true;
    try {
      this.snapshot = await tauriGetAiControlCenter(force);
      this.runtimeHealth = this.snapshot.runtime_health;
      this.error = null;
    } catch (error) {
      this.error = describeError(error, 'AI Control Center is unavailable.');
    } finally {
      this.isLoading = false;
    }
  }

  async refreshRuntimeHealth(): Promise<void> {
    if (this.runtimeHealthRefresh) return this.runtimeHealthRefresh;
    this.runtimeHealthRefresh = (async () => {
      this.runtimeHealth = await tauriGetAiRuntimeHealth();
    })();
    try {
      await this.runtimeHealthRefresh;
    } finally {
      this.runtimeHealthRefresh = null;
    }
  }

  /** Polls only while at least one Control Center view is mounted. */
  observeRuntimeHealth(intervalMs = RUNTIME_HEALTH_INTERVAL_MS): () => void {
    this.runtimeHealthSubscribers++;
    if (this.runtimeHealthSubscribers === 1) {
      const tick = () => {
        // Keep the last known record if the lightweight read itself fails;
        // polling must not create an unhandled rejection or hide the snapshot.
        void this.refreshRuntimeHealth().catch(() => {});
      };
      this.stopRuntimeHealthPolling = observeWhileVisible(tick, intervalMs);
    }

    let disposed = false;
    return () => {
      if (disposed) return;
      disposed = true;
      if (--this.runtimeHealthSubscribers === 0) {
        this.stopRuntimeHealthPolling?.();
        this.stopRuntimeHealthPolling = null;
      }
    };
  }

  /** Runs what a button asked for, and says so on the page when it fails. */
  private async attempt(work: () => Promise<void>, failed: string): Promise<boolean> {
    this.error = null;
    try {
      await work();
      return true;
    } catch (error) {
      this.error = describeError(error, failed);
      return false;
    }
  }

  /**
   * One save at a time: each rebuilds the snapshot and reloads settings, so a
   * second click would race the first (#491).
   */
  async savePreferences(preferences: AiControlPreferences, setting: ControlSetting): Promise<boolean> {
    if (this.saving) return false;
    this.saving = setting;
    try {
      return await this.attempt(async () => {
        await tauriSaveAiControlPreferences(preferences);
        await this.refresh(true);
        await settingsStore.load(true);
      }, 'That could not be saved.');
    } finally {
      this.saving = null;
    }
  }

  async scanSafety() {
    if (this.isScanning) return;
    this.isScanning = true;
    try {
      const safety = await tauriRunAiSafetyScan();
      if (this.snapshot) {
        this.snapshot = {
          ...this.snapshot,
          safety,
          quick_summary: {
            ...this.snapshot.quick_summary,
            safety_findings: safety.findings.filter((f) => !f.dismissed).length,
          },
        };
      }
      this.error = null;
    } catch (error) {
      this.error = describeError(error, 'Safety inspection failed.');
    } finally {
      this.isScanning = false;
    }
  }

  async dismissFinding(findingId: string): Promise<boolean> {
    return this.attempt(async () => {
      await tauriDismissAiSafetyFinding(findingId);
      if (!this.snapshot) return;
      const findings = this.snapshot.safety.findings.map((finding) =>
        finding.id === findingId ? { ...finding, dismissed: true } : finding
      );
      this.snapshot = {
        ...this.snapshot,
        safety: { ...this.snapshot.safety, findings },
        quick_summary: {
          ...this.snapshot.quick_summary,
          safety_findings: findings.filter((finding) => !finding.dismissed).length,
        },
      };
    }, 'That could not be dismissed.');
  }

  async createPreview(recommendationId: string): Promise<boolean> {
    return this.attempt(async () => {
      this.preview = await tauriPreviewAiRecommendation(recommendationId);
    }, 'That suggestion could not be opened.');
  }

  async consumePreview(): Promise<DashboardRoute | null> {
    const preview = this.preview;
    if (!preview) return null;
    this.preview = null;
    let destination: DashboardRoute | null = null;
    await this.attempt(async () => {
      destination = (await tauriConsumeAiRecommendationPreview(preview.id)).destination;
    }, 'That suggestion could not be opened.');
    return destination;
  }

  async loadGitDiff(projectId: string): Promise<boolean> {
    return this.attempt(async () => {
      this.gitDiff = await tauriGetAiControlGitDiff(projectId);
    }, 'The changes could not be read.');
  }

  clearGitDiff() {
    this.gitDiff = null;
  }
}

export const aiControlStore = new AiControlStore();
