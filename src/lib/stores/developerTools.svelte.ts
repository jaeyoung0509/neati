import type { ClaudeVersion, RustToolchain, ToolReport, ToolUpdate, UnneededTools } from '../models/types';
import { describeError } from '../utils/errors';
import {
  tauriCheckDeveloperTools,
  tauriGetClaudeVersions,
  tauriGetRustToolchains,
  tauriRemoveClaudeVersion,
  tauriRemoveRustToolchain,
  tauriRemoveUnneededTools,
  tauriUpgradeDeveloperTool,
} from '../utils/tauri';

/** The one question open on the page, with exactly what it is about. */
export type ToolQuestion =
  | { kind: 'update'; tools: ToolUpdate[] }
  | { kind: 'unneeded'; list: UnneededTools }
  | { kind: 'toolchain'; toolchain: RustToolchain }
  | { kind: 'claude'; versions: ClaudeVersion[] };

/**
 * Command-line tools and Rust toolchains (#614). Homebrew is asked only when
 * the person presses the button. Several updates run one after another, so
 * each has its own result and the rest can be stopped.
 */
export class DeveloperToolsStore {
  report = $state<ToolReport | null>(null);
  /** Unix seconds of the last answer. */
  checkedAt = $state<number | null>(null);
  checking = $state(false);
  error = $state<string | null>(null);

  toolchains = $state<RustToolchain[] | null>(null);
  toolchainsError = $state<string | null>(null);

  /** Claude Code's versions, newest first (#635). */
  claudeVersions = $state<ClaudeVersion[]>([]);

  asked = $state<ToolQuestion | null>(null);
  askedError = $state<string | null>(null);
  removing = $state(false);

  /** The tool Homebrew is replacing right now, and where it is in the row. */
  updating = $state<{ tool: ToolUpdate; at: number; of: number } | null>(null);
  stopping = $state(false);
  updated = $state(0);
  failures = $state<Record<string, string>>({});

  get busy(): boolean {
    return this.checking || this.updating !== null || this.removing;
  }

  async check(): Promise<void> {
    if (this.busy) return;
    this.checking = true;
    this.error = null;
    try {
      this.report = await tauriCheckDeveloperTools();
      this.checkedAt = Math.floor(Date.now() / 1000);
      this.updated = 0;
      this.failures = {};
    } catch (error) {
      this.error = describeError(error, 'Your tools could not be checked.');
    } finally {
      this.checking = false;
    }
  }

  async loadToolchains(): Promise<void> {
    try {
      this.toolchains = await tauriGetRustToolchains();
      this.toolchainsError = null;
    } catch (error) {
      this.toolchainsError = describeError(error, 'The Rust toolchains could not be read.');
    }
  }

  /** Without an answer the section stays away: nothing else depends on it. */
  async loadClaudeVersions(): Promise<void> {
    try {
      this.claudeVersions = await tauriGetClaudeVersions();
    } catch {
      this.claudeVersions = [];
    }
  }

  ask(question: ToolQuestion): void {
    if (this.busy) return;
    this.askedError = null;
    this.asked = question;
  }

  dismiss(): void {
    if (!this.removing) this.asked = null;
  }

  async confirm(): Promise<void> {
    const question = this.asked;
    if (!question || this.busy) return;
    if (question.kind === 'update') {
      this.asked = null;
      await this.update(question.tools);
      return;
    }
    this.removing = true;
    this.askedError = null;
    try {
      if (question.kind === 'unneeded') {
        const unneeded = await tauriRemoveUnneededTools(question.list.id);
        if (this.report) this.report = { ...this.report, unneeded };
      } else if (question.kind === 'claude') {
        for (const { id } of question.versions) {
          await tauriRemoveClaudeVersion(id);
          this.claudeVersions = this.claudeVersions.filter((row) => row.id !== id);
          // What is gone leaves the question, so a retry asks for the rest.
          this.asked = { kind: 'claude', versions: question.versions.filter((row) => this.claudeVersions.some((left) => left.id === row.id)) };
        }
      } else {
        await tauriRemoveRustToolchain(question.toolchain.id);
        this.toolchains = (this.toolchains ?? []).filter((row) => row.id !== question.toolchain.id);
      }
      this.asked = null;
    } catch (error) {
      this.askedError = describeError(error, 'It was not removed.');
    } finally {
      this.removing = false;
    }
  }

  /** The tool being replaced is finished; the ones after it stay as they are. */
  stop(): void {
    this.stopping = true;
  }

  private async update(tools: ToolUpdate[]): Promise<void> {
    this.stopping = false;
    this.updated = 0;
    this.failures = {};
    for (const [index, tool] of tools.entries()) {
      if (this.stopping) break;
      this.updating = { tool, at: index + 1, of: tools.length };
      try {
        await tauriUpgradeDeveloperTool(tool.id);
        this.updated += 1;
        if (this.report) this.report = { ...this.report, updates: this.report.updates.filter((row) => row.id !== tool.id) };
      } catch (error) {
        this.failures = { ...this.failures, [tool.id]: describeError(error, 'It was not updated.') };
      }
    }
    this.updating = null;
    this.stopping = false;
  }
}

export const developerToolsStore = new DeveloperToolsStore();
