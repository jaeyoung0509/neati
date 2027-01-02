import { describeError } from '../utils/errors';
import type { AwakeBehavior, AwakeRule, AwakeState, PowerCondition, SelectedApplication } from '../models/types';
import { chosenPower, rulePower } from '../utils/awake';
import {
  tauriDisableManualAwake,
  tauriGetAwakeState,
  tauriSetManualAwake,
} from '../utils/tauri';
import { settingsStore } from './settings.svelte';
import { loadFailed, loadStarted, type LoadPhase } from '../utils/loadPhase';

/** The one timer change in flight; the state changes only after the backend confirms it. */
export type AwakeChange =
  | { kind: 'manual'; durationSecs: number | null }
  | { kind: 'stop-manual' };

export class AwakeStore {
  state = $state<AwakeState>({
    is_active: false,
    behavior: null,
    trigger: null,
    active_process_name: null,
    active_rule_id: null,
    manual_expires_at: null,
    active_rules_count: 0,
    power_source: 'unknown',
    last_error: null,
    lid_ready: false,
    rule_evaluations: [],
    evaluation_health: {
      status: 'healthy',
      last_completed_at: null,
      last_failed_at: null,
      last_failure_reason: null,
    },
  });
  /** Until the first state read answers, "Normal sleep is active" is not a result (#491). */
  loadPhase = $state<LoadPhase>('idle');
  pending = $state<AwakeChange | null>(null);
  /** Why the last manual change failed; cleared when the next one starts. */
  error = $state<string | null>(null);
  /** Why the latest state read failed; cleared by the next successful read. */
  readError = $state<string | null>(null);

  /** A timer change is being saved; another one waits for it. */
  get isLoading(): boolean {
    return this.pending !== null;
  }

  /** A timer runs, whatever else keeps this Mac awake beside it. */
  get timerRuns(): boolean {
    return this.state.is_active && this.state.trigger === 'manual';
  }

  /** What the next timer starts with: what the last one had (#640). */
  get nextTimer(): { minutes: number | null; behavior: AwakeBehavior } {
    return { minutes: 60, behavior: 'prevent_system_sleep', ...settingsStore.settings.awake_timer };
  }

  async refresh() {
    this.loadPhase = loadStarted(this.loadPhase);
    try {
      this.state = await tauriGetAwakeState();
      this.loadPhase = 'ready';
      this.readError = null;
    } catch (e) {
      this.readError = describeError(e) || 'Keep Awake state could not be read.';
      this.loadPhase = loadFailed(this.loadPhase);
    }
  }

  /**
   * Runs one timer change at a time. A second request while one is saving is
   * ignored (`null`) instead of racing the first, so a double click on Start
   * cannot start twice.
   */
  private async change<T>(change: AwakeChange, work: () => Promise<T>): Promise<T | null> {
    if (this.pending) return null;
    this.pending = change;
    try {
      return await work();
    } finally {
      this.pending = null;
    }
  }

  /**
   * Rules are settings: they hold a change at once and save in order, each on
   * top of the last, so quick presses on several apps all count.
   */
  private async changeRules(change: (rules: AwakeRule[]) => AwakeRule[]): Promise<boolean> {
    const rules = change(settingsStore.settings.awake_rules);
    const saved = await settingsStore.save({ awake_rules: rules as typeof settingsStore.settings.awake_rules });
    if (saved) await this.refresh();
    return saved;
  }

  toggleRule(ruleId: string): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => (rule.id === ruleId ? { ...rule, enabled: !rule.enabled } : rule)));
  }

  addRule(rule: AwakeRule): Promise<boolean> {
    return this.changeRules((rules) => [...rules, rule]);
  }

  deleteRule(ruleId: string): Promise<boolean> {
    return this.changeRules((rules) => rules.filter((rule) => rule.id !== ruleId));
  }

  updateRule(next: AwakeRule): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => (rule.id === next.id ? next : rule)));
  }

  /** Switches an app on so that it counts like the chosen ones, and one sentence stays true for all. */
  switchOn(rule: AwakeRule): Promise<boolean> {
    return this.updateRule({ ...rule, enabled: true, power_condition: this.powerLikeChosen(rulePower(rule)) });
  }

  /** Whether every chosen app counts on battery too. */
  setPower(power_condition: PowerCondition): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => (rule.enabled ? { ...rule, power_condition } : rule)));
  }

  /**
   * Keeps this Mac awake while an app the person just picked is open. It is on
   * at once, and plugged in only unless the chosen ones count on battery too;
   * an app that is already listed is turned on instead of being listed twice.
   */
  addApplication(app: SelectedApplication): Promise<boolean> {
    const rules = settingsStore.settings.awake_rules;
    const listed = rules.find((rule) => rule.application?.path === app.path);
    if (listed) return this.switchOn(listed);
    // Two apps can be picked within the same millisecond.
    let number = Date.now();
    while (rules.some((rule) => rule.id === `rule.${number}`)) number += 1;
    return this.addRule({
      id: `rule.${number}`,
      app_name: app.name,
      executable_pattern: app.executable_pattern,
      requires_process_pattern: null,
      application: { display_name: app.name, executable_name: app.executable_pattern, path: app.path },
      agent_ids: [],
      behavior: 'prevent_system_sleep',
      power_condition: this.powerLikeChosen('ac_power_only'),
      enabled: true,
    });
  }

  private powerLikeChosen(own: PowerCondition): PowerCondition {
    const shared = chosenPower(settingsStore.settings.awake_rules);
    return shared === null || shared === 'mixed' ? own : shared;
  }

  /** Starts the timer or changes the running one. Why it failed is in `error`. */
  async setManual(durationSecs: number | null, behavior: AwakeBehavior = 'prevent_system_sleep'): Promise<boolean> {
    const done = await this.change({ kind: 'manual', durationSecs }, async () => {
      this.error = null;
      try {
        await tauriSetManualAwake(durationSecs, behavior);
        await this.refresh();
        return true;
      } catch (e) {
        this.error = describeError(e) || 'The timer could not be set.';
        return false;
      }
    });
    return done ?? false;
  }

  /** Starts a timer, by default like the last one, and remembers a new length. */
  async startTimer(minutes: number | null = this.nextTimer.minutes): Promise<boolean> {
    const { behavior } = this.nextTimer;
    if (!(await this.setManual(minutes === null ? null : minutes * 60, behavior))) return false;
    if (minutes !== this.nextTimer.minutes) await settingsStore.save({ awake_timer: { ...this.nextTimer, minutes } });
    return true;
  }

  /** Whether the screen stays on: for the running timer, whose end stays, and for the next ones. */
  async setTimerBehavior(behavior: AwakeBehavior): Promise<void> {
    const saved = settingsStore.save({ awake_timer: { ...this.nextTimer, behavior } });
    if (this.timerRuns) {
      const expiresAt = this.state.manual_expires_at ?? null;
      await this.setManual(expiresAt === null ? null : Math.max(1, Math.round(expiresAt - Date.now() / 1000)), behavior);
    }
    await saved;
  }

  async disableManual() {
    await this.change({ kind: 'stop-manual' }, async () => {
      this.error = null;
      try {
        await tauriDisableManualAwake();
        await this.refresh();
      } catch (e) {
        this.error = describeError(e) || null;
      }
    });
  }
}

export const awakeStore = new AwakeStore();
