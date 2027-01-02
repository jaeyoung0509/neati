import type { RemovalPlanPreview } from '../models/types';
import { countLabel, formatBytes } from './format';

/** A plan's allocated size, `≥`-qualified when part of it could not be measured. */
export function planSizeLabel(plan: Pick<RemovalPlanPreview, 'allocated_size' | 'size_is_lower_bound'>): string {
  return `${plan.size_is_lower_bound ? '≥ ' : ''}${formatBytes(plan.allocated_size)}`;
}

/** What a plan made from `chosen` really removes: a changed item stays. */
export function withoutLeftOut<T extends { id: string }>(
  chosen: readonly T[],
  plan: Pick<RemovalPlanPreview, 'left_out'>
): T[] {
  const stays = new Set(plan.left_out.map((item) => item.item_id));
  return chosen.filter((item) => !stays.has(item.id));
}

/** Which chosen folders a question leaves out, and why; null for none. */
export function leftOutNote(
  chosen: readonly { id: string; project_name: string }[],
  plan: Pick<RemovalPlanPreview, 'left_out'>
): string | null {
  const [first, ...others] = plan.left_out;
  if (!first) return null;
  const name = chosen.find((item) => item.id === first.item_id)?.project_name ?? 'One folder';
  const rest = others.length > 0 ? ` So ${others.length === 1 ? 'does' : 'do'} ${countLabel(others.length, 'other folder')}.` : '';
  return `${name} stays. ${first.message}${rest}`;
}

/** A one-shot plan reads as expiring once this many seconds remain. */
export const PLAN_EXPIRING_SOON_SECONDS = 60;
