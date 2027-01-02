import type { RemovalPlanPreview } from '../models/types';
import { formatBytes, shortNames } from './format';

/** A plan's allocated size, `≥`-qualified when part of it could not be measured. */
export function planSizeLabel(plan: Pick<RemovalPlanPreview, 'allocated_size' | 'size_is_lower_bound'>): string {
  return `${plan.size_is_lower_bound ? '≥ ' : ''}${formatBytes(plan.allocated_size)}`;
}

/** What a plan made from `chosen` really removes, without what it leaves out. */
export function withoutLeftOut<T extends { id: string }>(
  chosen: readonly T[],
  plan: Pick<RemovalPlanPreview, 'left_out'>
): T[] {
  const stays = new Set(plan.left_out.map((item) => item.item_id));
  return chosen.filter((item) => !stays.has(item.id));
}

/**
 * Which chosen folders a question leaves out, and why; null for none. Folders
 * with the same reason share a sentence.
 */
export function leftOutNote(
  chosen: readonly { id: string; project_name: string }[],
  plan: Pick<RemovalPlanPreview, 'left_out'>
): string | null {
  const gone = new Set<string>();
  const stays = new Map<string, Set<string>>();
  for (const { item_id, message, already_gone } of plan.left_out) {
    const name = chosen.find((item) => item.id === item_id)?.project_name ?? 'One folder';
    if (already_gone) gone.add(name);
    else stays.set(message, (stays.get(message) ?? new Set()).add(name));
  }
  const notes = [...stays].map(([message, names]) => `${shortNames([...names])} ${names.size === 1 ? 'stays' : 'stay'}. ${message}`);
  if (gone.size > 0) notes.push(`${shortNames([...gone])} ${gone.size === 1 ? 'is' : 'are'} already gone.`);
  return notes.join(' ') || null;
}

/** A one-shot plan reads as expiring once this many seconds remain. */
export const PLAN_EXPIRING_SOON_SECONDS = 60;
