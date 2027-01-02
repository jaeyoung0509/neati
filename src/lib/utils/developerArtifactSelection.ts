import type { DeveloperArtifact } from '../models/types';

// Display selection only. The backend independently binds and authorizes scope.
function pathKey(path: string): string {
  const normalized = path.replace(/\\/g, '/').replace(/\/+$/, '');
  return /^[a-z]:\//i.test(normalized) || normalized.startsWith('//')
    ? normalized.toLowerCase()
    : normalized;
}

/** Whether `path` is `folder` or lies in it. */
export function isInFolder(path: string, folder: string): boolean {
  const key = pathKey(path);
  const within = pathKey(folder);
  return key === within || key.startsWith(`${within}/`);
}

export function artifactPathsOverlap(left: string, right: string): boolean {
  return isInFolder(left, right) || isInFolder(right, left);
}

export function toggleArtifactSelection(selected: string[], item: DeveloperArtifact, items: DeveloperArtifact[]): string[] {
  if (selected.includes(item.id)) return selected.filter(id => id !== item.id);
  return [...selected.filter(id => {
    const other = items.find(candidate => candidate.id === id);
    return !other || !artifactPathsOverlap(item.path, other.path);
  }), item.id];
}

export function nonOverlappingArtifactIds(items: DeveloperArtifact[]): string[] {
  const selected: DeveloperArtifact[] = [];
  for (const item of [...items].sort((a, b) => pathKey(a.path).length - pathKey(b.path).length)) {
    if (!selected.some(other => artifactPathsOverlap(item.path, other.path))) selected.push(item);
  }
  return selected.map(item => item.id);
}

export function remainingArtifactScopes(items: DeveloperArtifact[], movedIds: ReadonlySet<string>): DeveloperArtifact[] {
  const movedPaths = items.filter(item => movedIds.has(item.id)).map(item => item.path);
  return items.filter(item => !movedPaths.some(path => artifactPathsOverlap(item.path, path)));
}
