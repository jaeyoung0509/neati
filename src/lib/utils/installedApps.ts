import type { AppRelatedConfidence, InstalledApp, ObservationQuality } from '../models/types';
import { formatBytes, formatTimeAgo } from './format';

export type AppSort = 'size' | 'unused' | 'name';

export const APP_SORTS: readonly { value: AppSort; label: string }[] = [
  { value: 'size', label: 'Largest first' },
  { value: 'unused', label: 'Not opened lately' },
  { value: 'name', label: 'Name' },
];

/**
 * An app macOS has no date for sorts after those with one: no record is not
 * proof that nobody opens it.
 */
export function sortApps(apps: readonly InstalledApp[], by: AppSort): InstalledApp[] {
  const byName = (a: InstalledApp, b: InstalledApp) => a.name.localeCompare(b.name);
  return [...apps].sort((a, b) => {
    if (by === 'name') return byName(a, b);
    if (by === 'size') return b.allocated_size - a.allocated_size || byName(a, b);
    if (a.is_running !== b.is_running) return a.is_running ? 1 : -1;
    return (a.last_opened_at ?? Infinity) - (b.last_opened_at ?? Infinity) || byName(a, b);
  });
}

/** "Opened 3 months ago · Version 1.2" */
export function appFacts(app: InstalledApp): string {
  if (app.is_system_protected) return 'This is neati';
  const use = app.is_running ? 'Open now' : app.last_opened_at ? `Opened ${formatTimeAgo(app.last_opened_at)}` : 'No record of it being opened';
  return app.version ? `${use} · Version ${app.version}` : use;
}

/** A measured size, `≥`-qualified or named unavailable when it is not whole. */
export function observedSize(bytes: number, quality?: ObservationQuality): string {
  if (quality === 'unavailable') return 'Size unavailable';
  return `${quality === 'partial' ? '≥ ' : ''}${formatBytes(bytes)}`;
}

/** What to say about data that is not certainly the app's own. */
export const RELATED_DOUBT: Readonly<Record<AppRelatedConfidence, string | null>> = {
  high: null,
  medium: 'Might belong to it',
  shared: 'Shared with other apps',
};

/** The home folder as `~`, so the telling end of a path stays in view. */
export function shortPath(path: string): string {
  return path.replace(/^\/Users\/[^/]+(?=\/)/, '~');
}

export function relatedKindLabel(kind: string): string {
  const words = kind.replaceAll('_', ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}
