import { describeError } from '../utils/errors';
import type { BatteryMetrics, CpuMetrics } from '../models/types';
import { tauriGetBatteryMetrics, tauriGetCpuMetrics } from '../utils/tauri';
import { CPU_HISTORY_EXPECTED_INTERVAL_MS, recentCpuSamples, type CpuSample } from '../utils/cpuHistory';
import { SharedSubscription } from '../utils/sharedSubscription';
import { observeWhileVisible } from '../utils/visiblePolling';
export type { CpuSample } from '../utils/cpuHistory';

export class SystemMetricsStore {
  cpu = $state<CpuMetrics | null>(null);
  battery = $state<BatteryMetrics | null>(null);
  /** Real samples only: nothing is interpolated across a gap. */
  cpuHistory = $state<CpuSample[]>([]);
  /** Advances only with the existing foreground refresh, never a chart timer. */
  cpuHistoryEndAt = $state(Date.now());
  cpuError = $state<string | null>(null);
  batteryError = $state<string | null>(null);

  private readonly polling = new SharedSubscription((intervalMs: number, batteryIntervalMs: number) => {
    let nextBatteryAt = 0;
    return observeWhileVisible(() => {
      void this.refreshCpu();
      if (Date.now() < nextBatteryAt) return;
      nextBatteryAt = Date.now() + batteryIntervalMs;
      void this.refreshBattery();
    }, intervalMs);
  });
  private getCpuFn: typeof tauriGetCpuMetrics;
  private getBatteryFn: typeof tauriGetBatteryMetrics;

  constructor(
    getCpuFn: typeof tauriGetCpuMetrics = tauriGetCpuMetrics,
    getBatteryFn: typeof tauriGetBatteryMetrics = tauriGetBatteryMetrics
  ) {
    this.getCpuFn = getCpuFn;
    this.getBatteryFn = getBatteryFn;
  }
  private cpuRequest: Promise<void> | null = null;
  private batteryRequest: Promise<void> | null = null;

  async refresh(): Promise<void> {
    await Promise.all([this.refreshCpu(), this.refreshBattery()]);
  }

  refreshCpu(): Promise<void> {
    if (this.cpuRequest) return this.cpuRequest;
    this.cpuRequest = this.loadCpu().finally(() => {
      this.cpuRequest = null;
    });
    return this.cpuRequest;
  }

  private async loadCpu(): Promise<void> {
    this.expireHistory();
    try {
      const metrics = await this.getCpuFn();
      this.cpu = metrics;
      this.cpuError = null;
      if (
        metrics.state === 'fresh' &&
        metrics.usage_percent != null &&
        metrics.sampled_at != null
      ) {
        this.recordSample({ at: metrics.sampled_at, percent: metrics.usage_percent });
      }
    } catch (error) {
      this.cpuError = describeError(error);
      if (this.cpu) this.cpu = { ...this.cpu, state: 'failed', reason: this.cpuError };
    } finally {
      this.expireHistory();
    }
  }

  private expireHistory(): void {
    this.cpuHistoryEndAt = Date.now();
    this.cpuHistory = recentCpuSamples(this.cpuHistory, this.cpuHistoryEndAt);
  }

  refreshBattery(): Promise<void> {
    if (this.batteryRequest) return this.batteryRequest;
    this.batteryRequest = this.loadBattery().finally(() => {
      this.batteryRequest = null;
    });
    return this.batteryRequest;
  }

  private async loadBattery(): Promise<void> {
    try {
      this.battery = await this.getBatteryFn();
      this.batteryError = null;
    } catch (error) {
      this.batteryError = describeError(error);
    }
  }

  /**
   * Appends one observed sample. A repeated reading (same timestamp) is a
   * refresh of the same fact and does not extend the history.
   */
  private recordSample(sample: CpuSample): void {
    const last = this.cpuHistory[this.cpuHistory.length - 1];
    if (last && last.at >= sample.at) {
      return;
    }
    this.cpuHistory = recentCpuSamples([...this.cpuHistory, sample], Date.now());
  }

  /**
   * Reference-counted polling: Overview, Performance, and the Quick Panel share
   * one timer per window, and the timer stops when the last visible consumer
   * leaves. Nothing polls in a hidden window.
   *
   * CPU follows the foreground cadence. Battery charges far more slowly, so it
   * is read on the first tick and then once per `batteryIntervalMs` instead of
   * re-probing the power source at the CPU rate.
   */
  observePolling(intervalMs = CPU_HISTORY_EXPECTED_INTERVAL_MS, batteryIntervalMs = 30_000): () => void {
    return this.polling.hold(intervalMs, batteryIntervalMs);
  }

  get isPolling(): boolean {
    return this.polling.active;
  }

  reset(): void {
    this.cpu = null;
    this.battery = null;
    this.cpuHistory = [];
    this.cpuHistoryEndAt = Date.now();
    this.cpuError = null;
    this.batteryError = null;
    this.cpuRequest = null;
    this.batteryRequest = null;
  }
}

export const systemMetricsStore = new SystemMetricsStore();
