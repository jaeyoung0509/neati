import type { OneButtonActivity, OneButtonOutcome } from '../models/types';
import { countLabel, formatBytes } from './format';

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
  /** Each reason once, with the items it kept. */
  kept: { reason: string; names: string[] }[];
  keptCount: number;
}

export function oneButtonResult(outcome: OneButtonOutcome): OneButtonResult {
  const kept: OneButtonResult['kept'] = [];
  for (const { message, name } of outcome.failed) {
    const known = kept.find((group) => group.reason === message);
    if (known) known.names.push(name);
    else kept.push({ reason: message, names: [name] });
  }
  return {
    headline: outcome.removed > 0 ? `${formatBytes(outcome.reclaimed_bytes)} cleaned up` : 'Nothing was removed',
    detail: outcome.removed > 0
      ? `${countLabel(outcome.removed, 'item')} deleted permanently`
      : outcome.skipped > 0 ? `${countLabel(outcome.skipped, 'item was', 'items were')} already gone` : '',
    kept,
    keptCount: outcome.failed.length,
  };
}
