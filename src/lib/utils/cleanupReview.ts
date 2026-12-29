import type { DeveloperArtifact, PlanTargetPreview, ScanItem } from '../models/types';
import { developerArtifactKindLabel } from './developerArtifactKinds';
import { formatBytes } from './format';

export function summarizeCleanupReview(targets: readonly PlanTargetPreview[], items: ScanItem[] = []) {
  const byId = new Map(items.map(item => [item.id, item]));
  const groups = new Map<string, {
    label: string; consequence: string; mode: PlanTargetPreview['mode'];
    targets: PlanTargetPreview[]; bytes: number; unestimated: number;
  }>();
  for (const target of targets) {
    const item = byId.get(target.item_id);
    const label = item?.cache_metadata?.provider?.trim()
      || item?.ownership?.owner?.trim() || 'Other selected items';
    const consequence = item?.cache_metadata?.consequence?.trim() || '';
    // Presentation only: never infer the execution mode from risk or a path.
    const key = JSON.stringify([label, consequence, target.mode, target.risk]);
    const group = groups.get(key) ?? {
      label, consequence, mode: target.mode, targets: [], bytes: 0, unestimated: 0,
    };
    group.targets.push(target);
    group.bytes += target.expected_bytes;
    group.unestimated += Number(target.expected_bytes === 0);
    groups.set(key, group);
  }
  const values = [...groups.values()].sort((a, b) => b.bytes - a.bytes);
  return {
    groups: values,
    unestimated: values.reduce((sum, group) => sum + group.unestimated, 0),
    deletedBytes: values.filter(group => group.mode === 'permanent_delete').reduce((sum, group) => sum + group.bytes, 0),
    trashBytes: values.filter(group => group.mode === 'trash').reduce((sum, group) => sum + group.bytes, 0),
  };
}

/** Every item one confirmation covers, largest first, each by its name and place. */
export function cleanupReviewRows(
  targets: readonly PlanTargetPreview[], items: readonly ScanItem[], projects: readonly DeveloperArtifact[], trashLabel: string,
) {
  const byId = new Map(items.map((item) => [item.id, item]));
  return [
    ...targets.map((target) => {
      const item = byId.get(target.item_id);
      return {
        id: target.item_id, name: target.name, bytes: target.expected_bytes,
        detail: target.mode === 'trash' ? `Moves to ${trashLabel} · ${target.path}` : target.path,
        size: target.expected_bytes > 0 ? formatBytes(target.expected_bytes) : 'No size yet',
        logo: item?.cache_metadata?.provider ?? item?.ownership?.owner ?? null,
      };
    }),
    ...projects.map((item) => ({
      id: item.id, name: `${item.project_name} · ${developerArtifactKindLabel(item.kind)}`, bytes: item.allocated_bytes,
      detail: item.path, size: formatBytes(item.allocated_bytes), logo: developerArtifactKindLabel(item.kind),
    })),
  ].sort((a, b) => b.bytes - a.bytes);
}
