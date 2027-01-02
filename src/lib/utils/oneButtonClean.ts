import type { OneButtonActivity, OneButtonOutcome } from '../models/types';
import { formatBytes } from './format';
import { takenLabel } from './removalOutcome';

/** One line for what the one-button use case is doing right now. */
export function describeOneButtonActivity(activity: OneButtonActivity): string {
  switch (activity.type) {
    case 'scanning':
      return `Checking ${activity.location}…`;
    case 'measuring':
      return `Measuring ${activity.project} · ${activity.kind}…`;
    case 'removing':
      return activity.total > 1
        ? `Removing ${activity.name} · ${activity.index + 1} of ${activity.total}`
        : `Removing ${activity.name}…`;
    case 'checking':
      return `Checking ${activity.source}…`;
  }
}

/** What the Quick Panel says after a Clean (#634). */
export interface OneButtonResult {
  headline: string;
  detail: string;
  /** Each reason once, with the items that are still there for it, whole or in part. */
  kept: { reason: string; names: string[] }[];
  keptCount: number;
}

export function oneButtonResult(outcome: OneButtonOutcome): OneButtonResult {
  const kept: OneButtonResult['kept'] = [];
  for (const { message, name } of outcome.left) {
    const known = kept.find((group) => group.reason === message);
    if (known) known.names.push(name);
    else kept.push({ reason: message, names: [name] });
  }
  const taken = takenLabel(outcome.removed, outcome.left.filter((unit) => unit.status === 'partial').length);
  const keptCount = outcome.left.length;
  if (!taken) return { headline: 'Nothing was removed', detail: keptCount > 0 ? '' : 'It was already gone', kept, keptCount };
  return {
    headline: outcome.reclaimed_bytes > 0 ? `${formatBytes(outcome.reclaimed_bytes)} cleaned up` : 'Cleanup finished',
    detail: `${taken} deleted permanently`,
    kept,
    keptCount,
  };
}
