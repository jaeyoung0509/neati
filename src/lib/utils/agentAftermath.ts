/** Words for what agents leave behind: processes and finished tasks (#591, #593). */
import type { AgentLeftover, AgentLeftoverStop, LeftoverHold, TaskFinishOutcome } from '../models/types';
import { formatBytes } from './format';

/** Why neati only shows a leftover. */
export const LEFTOVER_HOLD_LABELS: Record<LeftoverHold, string> = {
  agent_session: 'An agent is still running in it',
  session_may_be_running: 'Its session may still be open',
  terminal: 'It is open in a terminal',
  application: 'It is an app; quit it yourself',
  protected: 'neati never stops this process',
};

/** What it runs, in the words its owner would use: `vite`, not `node`. */
export function leftoverName(item: Pick<AgentLeftover, 'name' | 'runs'>): string {
  return item.runs ?? item.name;
}

function count(amount: number, one: string, many = `${one}s`): string {
  return `${amount} ${amount === 1 ? one : many}`;
}

/** The result of stopping, as one line. */
export function stopSummary(result: readonly AgentLeftoverStop[]): { ok: boolean; text: string } {
  const ended = result.filter((stop) => stop.state === 'stopped' || stop.state === 'already_gone').length;
  const rest = result.filter((stop) => stop.state !== 'stopped' && stop.state !== 'already_gone');
  if (rest.length === 0) return { ok: true, text: `${count(ended, 'process', 'processes')} stopped.` };
  const reasons = rest.map((stop) => (stop.state === 'changed' ? `PID ${stop.pid} changed, so it was left alone.` : `PID ${stop.pid}: ${stop.message ?? 'it did not stop.'}`));
  return { ok: false, text: [ended > 0 ? `${count(ended, 'process', 'processes')} stopped.` : '', ...reasons].filter(Boolean).join(' ') };
}

/** Everything one finish did, as one line. */
export function finishSummary(outcome: TaskFinishOutcome): string {
  const parts = [];
  if (outcome.stopped.length > 0) parts.push(stopSummary(outcome.stopped).text);
  if (outcome.kept) parts.push(`${count(outcome.kept.kept + outcome.kept.already_kept, 'session')} kept.`);
  if (outcome.folder_removed) parts.push(`The folder is gone: ${formatBytes(outcome.removed_bytes)}. Its branch stays.`);
  if (outcome.problem) parts.push(outcome.problem);
  return parts.join(' ');
}
