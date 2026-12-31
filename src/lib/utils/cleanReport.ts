import type { Category, CleanItemResult, CleanResult, DeveloperArtifact, ScanItem } from '../models/types';
import { diskFreeChange, groupByReason, wasAlreadyGone, type ProjectCleanOutcome } from './cleanResult';
import { developerArtifactKindLabel } from './developerArtifactKinds';
import { countLabel, formatBytes } from './format';
import { removalOutcome } from './removalOutcome';

/**
 * Whose cache a target was. A result carries no tool, and the scan after a
 * clean replaces the items that do, so this is frozen before the run.
 */
export interface CleanSource {
  /** Names the group on its own. */
  label: string;
  /** Names it inside a sentence. */
  phrase: string;
  /** What its mark is looked up by; empty when it is no tool and has none. */
  names: readonly (string | null | undefined)[];
}

/** One finished Clean: caches, project build output, or both (#547). */
export interface CleanReport {
  caches: CleanResult | null;
  projects: ProjectCleanOutcome | null;
  sources: ReadonlyMap<string, CleanSource>;
  /** The project folders the run was asked to remove, by id. */
  projectNames: ReadonlyMap<string, string>;
}

/** What the catalog calls an entry that names no tool. */
const UNDECLARED_PROVIDER = 'neati';

const CATEGORY_SOURCE: Record<Category, Omit<CleanSource, 'names'>> = {
  ai: { label: 'AI tools', phrase: 'AI tools' },
  developer: { label: 'Other developer tools', phrase: 'other developer tools' },
  container: { label: 'Containers', phrase: 'container leftovers' },
  model: { label: 'Local models', phrase: 'local models' },
  system: { label: 'macOS and other apps', phrase: 'other apps' },
};
const UNKNOWN_SOURCE: CleanSource = { label: 'Other caches', phrase: 'other caches', names: [] };

/**
 * Only a tool the backend names is named. An owner inferred from a folder name
 * (`com.apple.parsecd`) says little to a person and goes to its category.
 */
export function cleanSource(item: ScanItem): CleanSource {
  const declared = item.ownership?.confidence === 'declared' ? item.ownership.owner.trim() : '';
  const provider = item.cache_metadata?.provider?.trim() ?? '';
  // The Docker adapter reports these itself, without a catalog provider.
  const docker = item.unit?.kind === 'container_resource' ? 'Docker' : '';
  const tool = declared || (provider === UNDECLARED_PROVIDER ? '' : provider) || docker;
  if (tool) return { label: tool, phrase: tool, names: [provider, item.signature_id, tool] };
  const category = CATEGORY_SOURCE[item.category];
  return category ? { ...category, names: [] } : UNKNOWN_SOURCE;
}

export const cleanSources = (items: readonly ScanItem[]): Map<string, CleanSource> =>
  new Map(items.map((item) => [item.id, cleanSource(item)]));

export const projectNames = (items: readonly DeveloperArtifact[]): Map<string, string> =>
  new Map(items.map((item) => [item.id, `${item.project_name} · ${developerArtifactKindLabel(item.kind)}`]));

export interface RemovedGroup {
  label: string;
  names: CleanSource['names'];
  bytes: number;
  /** The measurement is a lower bound. */
  atLeast: boolean;
  /** `bytes` is 0 when a removal was not measured, null when only the group's total is. */
  items: { id: string; name: string; bytes: number | null; note: string | null }[];
}

export interface KeptReason {
  reason: string;
  names: string[];
  details: { id: string; text: string }[];
}

export interface CleanReportView {
  /** Removed bytes for the headline; null when the headline is words. */
  removedBytes: number | null;
  /** The headline when there is no amount; null keeps the page's own. */
  headline: string | null;
  sentence: string;
  removed: RemovedGroup[];
  keptCount: number;
  kept: KeptReason[];
  /** Files stayed inside targets that otherwise finished. */
  leftFiles: boolean;
  goneCount: number;
  freeChange: number | null;
  /** The whole result in one breath, for assistive technology. */
  announcement: string;
}

const list = (parts: readonly string[]): string =>
  parts.length < 2 ? (parts[0] ?? '') : `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`;

/** `Chrome, Slack and 3 more`. */
export function shortNames(names: readonly string[], limit = 3): string {
  return names.length <= limit ? list(names) : list([...names.slice(0, limit - 1), `${names.length - limit + 1} more`]);
}

const isGone = (item: CleanItemResult) => wasAlreadyGone(item);
const isKept = (item: CleanItemResult) => !isGone(item) && !(item.success && item.status === 'success');
/** A partly cleaned target removed something too, so it counts in both places. */
const isRemoved = (item: CleanItemResult) => item.bytes_reclaimed > 0 || (item.success && item.status === 'success');

function cacheGroups(report: CleanReport): (RemovedGroup & { phrase: string })[] {
  const groups = new Map<string, RemovedGroup & { phrase: string }>();
  for (const item of (report.caches?.items ?? []).filter(isRemoved)) {
    const source = report.sources.get(item.item_id) ?? UNKNOWN_SOURCE;
    const group = groups.get(source.label) ?? { ...source, bytes: 0, atLeast: false, items: [] };
    group.bytes += item.bytes_reclaimed;
    group.items.push({
      id: item.item_id,
      name: item.name,
      bytes: item.bytes_reclaimed,
      note: isKept(item) ? null : item.error_message || null,
    });
    groups.set(source.label, group);
  }
  for (const group of groups.values()) group.items.sort((a, b) => (b.bytes ?? 0) - (a.bytes ?? 0));
  return [...groups.values()].sort((a, b) => b.bytes - a.bytes);
}

/** "Mostly" is a claim: the named groups must hold more than half of it. */
function mostly(groups: readonly { phrase: string; bytes: number; names: CleanSource['names'] }[], total: number): string {
  if (total <= 0 || groups.length === 0) return '';
  // "From other caches" would say nothing.
  if (groups.length === 1) return groups[0].names.length > 0 ? `From ${groups[0].phrase}.` : '';
  const large = groups.filter((group) => group.bytes >= total * 0.1).slice(0, 3);
  const share = large.reduce((sum, group) => sum + group.bytes, 0);
  if (share > total / 2) return `Mostly ${list(large.map((group) => group.phrase))}.`;
  return `The largest was ${groups[0].phrase}.`;
}

/** How a finished Clean reads: the amount, what it mostly was, and what stayed (#628). */
export function cleanReportView(report: CleanReport): CleanReportView {
  const items = report.caches?.items ?? [];
  const removal = report.projects?.removal ?? null;
  const cacheBytes = report.caches?.total_reclaimed_bytes ?? 0;
  const projectBytes = removal?.removed_allocated_size ?? 0;
  const bytes = cacheBytes + projectBytes;
  const groups = cacheGroups(report);

  const removed: RemovedGroup[] = groups.map(({ label, names, bytes, atLeast, items }) => ({ label, names, bytes, atLeast, items }));
  if (removal && removal.removed_count > 0) {
    removed.push({
      label: 'Project build output',
      names: [],
      bytes: projectBytes,
      atLeast: !!removal.size_is_lower_bound,
      items: removal.items.filter((item) => item.success)
        .map((item) => ({ id: item.item_id, name: report.projectNames.get(item.item_id) ?? 'Project folder', bytes: null, note: null })),
    });
    removed.sort((a, b) => b.bytes - a.bytes);
  }

  const keptItems = items.filter(isKept);
  const kept: KeptReason[] = groupByReason(keptItems, 'It could not be fully removed.').map((group) => ({
    reason: group.reason,
    names: group.items.map((item) => item.name),
    details: group.details.map((detail) => ({ id: detail.id, text: `${detail.name}: ${detail.message}` })),
  }));
  // Caches and projects can stay for the same reason, which is stated once.
  const keep = (reason: string, names: string[]) => {
    const known = kept.find((group) => group.reason === reason);
    if (known) known.names.push(...names);
    else kept.push({ reason, names, details: [] });
  };
  if (removal) {
    for (const { message } of removalOutcome(removal, 'project folder', 'project folders').reasons) {
      const same = removal.items.filter((item) => !item.success && (item.message.trim() || 'No reason was reported.') === message);
      keep(message, same.map((item) => report.projectNames.get(item.item_id) ?? 'Project folder'));
    }
  }
  if (report.projects?.error) {
    keep(report.projects.error, [...report.projectNames.values()]);
  }
  const keptProjects = removal ? removal.failed_count + removal.skipped_count
    : report.projects?.error ? Math.max(1, report.projectNames.size) : 0;
  const keptCount = keptItems.length + keptProjects;
  const goneCount = items.filter(isGone).length;

  let headline: string | null = null;
  let sentence = '';
  if (bytes > 0) {
    const projectAmount = `${removal?.size_is_lower_bound ? 'at least ' : ''}${formatBytes(projectBytes)}`;
    sentence = cacheBytes > 0 && projectBytes > 0
      ? `${formatBytes(cacheBytes)} of caches and ${projectAmount} of project build output.`
      : projectBytes > 0
        ? `Build output from ${countLabel(removal?.removed_count ?? 0, 'project folder')}.`
        : mostly(groups, cacheBytes);
  } else if (removed.length > 0) {
    headline = 'Cleanup finished';
    sentence = 'neati could not measure how much was removed.';
  } else if (!report.caches) {
    // Nothing ran to an end, so the page keeps its own headline over the reason.
    headline = null;
  } else if (keptCount === 0 && goneCount > 0) {
    headline = 'Already gone';
    sentence = 'These were removed before neati got to them.';
  } else {
    headline = 'Nothing was removed';
    sentence = keptCount > 0 ? 'The reason is below.' : '';
  }

  const keptSentence = keptCount > 0 ? `${countLabel(keptCount, 'item was', 'items were')} not fully removed.` : '';
  return {
    removedBytes: bytes > 0 ? bytes : null,
    headline,
    sentence,
    removed,
    keptCount,
    kept,
    leftFiles: items.some((item) => !isKept(item) && !isGone(item) && !!item.error_message),
    goneCount,
    freeChange: report.caches ? diskFreeChange(report.caches) : null,
    announcement: [bytes > 0 ? `${formatBytes(bytes)} permanently removed.` : headline ? `${headline}.` : '', sentence, keptSentence]
      .filter(Boolean).join(' '),
  };
}

/** The rows shown at once; the rest share one row, so forty targets stay short. */
export function shownGroups(groups: readonly RemovedGroup[], limit = 5): RemovedGroup[] {
  if (groups.length <= limit + 1) return [...groups];
  const rest = groups.slice(limit);
  return [...groups.slice(0, limit), {
    label: 'Everything else',
    names: [],
    bytes: rest.reduce((sum, group) => sum + group.bytes, 0),
    atLeast: rest.some((group) => group.atLeast),
    items: rest.flatMap((group) => group.items).sort((a, b) => (b.bytes ?? 0) - (a.bytes ?? 0)),
  }];
}
