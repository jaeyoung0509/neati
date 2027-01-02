import { describeError } from '../utils/errors';
import type { AwakeBehavior, AwakeRule, AwakeState, PowerCondition, SelectedApplication } from '../models/types';
import { awakeSessionRemaining, chosenPower, isAsItCame, rulePower, rulesOfApp } from '../utils/awake';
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

/** A timer that runs, as it should be from now on; no seconds is no end. */
type TimerChange = { seconds: number | null; behavior: AwakeBehavior };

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
  /** When `state` was read. */
  private readAt = $state(0);
  /** What was asked of the running timer and is not confirmed yet: shown at once. */
  asked = $state.raw<TimerChange | null>(null);
  private sending: Promise<void> | null = null;

  /** A timer change is being saved; another one waits for it. */
  get isLoading(): boolean {
    return this.pending !== null;
  }

  /** A timer runs, whatever else keeps this Mac awake beside it. */
  get timerRuns(): boolean {
    return this.state.is_active && this.state.trigger === 'manual';
  }

  /** What is left of the timer. A clock that ticks twice a minute is older than a timer that just started. */
  remaining(nowMs: number): string | null {
    return awakeSessionRemaining(this.state, Math.max(nowMs, this.readAt));
  }

  /** What the next timer starts with: what the last one had (#640). */
  get nextTimer(): { minutes: number | null; behavior: AwakeBehavior } {
    return { minutes: 60, behavior: 'prevent_system_sleep', ...settingsStore.settings.awake_timer };
  }

  async refresh() {
    this.loadPhase = loadStarted(this.loadPhase);
    try {
      this.state = await tauriGetAwakeState();
      this.readAt = Date.now();
      this.loadPhase = 'ready';
      this.readError = null;
    } catch (e) {
      this.readError = describeError(e) || 'What keeps this Mac awake could not be read.';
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

  /** Adds what this Mac stays awake for. It is on at once, and counts like the chosen ones. */
  addRule(rule: Pick<AwakeRule, 'app_name' | 'executable_pattern'> & Partial<AwakeRule>): Promise<boolean> {
    return this.changeRules((rules) => {
      // Two can be added within the same millisecond.
      let number = Date.now();
      while (rules.some(({ id }) => id === `rule.${number}`)) number += 1;
      return [...rules, {
        id: `rule.${number}`,
        requires_process_pattern: null,
        application: null,
        agent_ids: [],
        behavior: 'prevent_system_sleep',
        power_condition: this.powerLikeChosen('ac_power_only'),
        enabled: true,
        ...rule,
      }];
    });
  }

  deleteRule(ruleId: string): Promise<boolean> {
    return this.changeRules((rules) => rules.filter((rule) => rule.id !== ruleId));
  }

  updateRule(next: AwakeRule): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => (rule.id === next.id ? next : rule)));
  }

  /** Switches an app on so that it counts like the chosen ones, and one sentence stays true for all. */
  switchOn(ids: readonly string[], change: (rule: AwakeRule) => AwakeRule = (rule) => rule): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => (ids.includes(rule.id)
      ? { ...change(rule), enabled: true, power_condition: this.powerLikeChosen(rulePower(rule)) }
      : rule)));
  }

  /** The way these were before, for a press that is taken back. */
  putBack(before: readonly AwakeRule[]): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => before.find(({ id }) => id === rule.id) ?? rule));
  }

  switchOff(ids: readonly string[]): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => (ids.includes(rule.id) ? { ...rule, enabled: false } : rule)));
  }

  /** Whether the chosen apps count on battery too: all of them, or only these. */
  setPower(power_condition: PowerCondition, only?: readonly string[]): Promise<boolean> {
    return this.changeRules((rules) => rules.map((rule) => ((only ? only.includes(rule.id) : rule.enabled) ? { ...rule, power_condition } : rule)));
  }

  /**
   * Keeps this Mac awake while an app the person just picked is open. An app
   * that is listed already is switched on instead of being listed twice; one
   * that came with neati is this very app from now on.
   */
  addApplication(app: SelectedApplication): Promise<boolean> {
    const application = { display_name: app.name, executable_name: app.executable_pattern, path: app.path };
    const listed = rulesOfApp(settingsStore.settings.awake_rules, app.path, app.name);
    if (listed.length === 0) return this.addRule({ app_name: app.name, executable_pattern: app.executable_pattern, application });
    const on = listed.filter((rule) => rule.enabled);
    return this.switchOn((on.length > 0 ? on : listed.slice(0, 1)).map(({ id }) => id), (rule) => (isAsItCame(rule) ? { ...rule, application } : rule));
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

  /**
   * Changes the running timer. Quick presses do not wait for each other: each
   * counts on top of the last one, and only what was asked last is sent.
   */
  changeTimer(next: Partial<TimerChange>): Promise<void> {
    const expiresAt = this.state.manual_expires_at ?? null;
    this.asked = {
      seconds: expiresAt === null ? null : Math.max(1, Math.round(expiresAt - Date.now() / 1000)),
      behavior: this.state.behavior ?? this.nextTimer.behavior,
      ...this.asked,
      ...next,
    };
    return (this.sending ??= this.sendAsked());
  }

  private async sendAsked(): Promise<void> {
    while (this.asked) {
      const sent = this.asked;
      await this.setManual(sent.seconds === null ? null : Math.ceil(sent.seconds), sent.behavior);
      if (this.asked === sent) this.asked = null;
    }
    this.sending = null;
  }

  /** Whether the screen stays on: for the running timer, whose end stays, and for the next ones. */
  async setTimerBehavior(behavior: AwakeBehavior): Promise<void> {
    const saved = settingsStore.save({ awake_timer: { ...this.nextTimer, behavior } });
    if (this.timerRuns) await this.changeTimer({ behavior });
    await saved;
  }

  async disableManual() {
    // A change that still saves would start the timer again.
    this.asked = null;
    if (this.sending) await this.sending;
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
