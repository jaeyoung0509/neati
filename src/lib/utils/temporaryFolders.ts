import type { TemporaryContentKind, TemporaryRemovalOption, TemporaryStorageItem, TemporaryUsageState } from '../models/types';
import { formatTimeAgo } from './format';

const USE: Record<TemporaryUsageState, string> = {
  in_use: 'In use now',
  no_use_detected: 'No program is using it',
  unable_to_determine: 'Might be in use',
};

const CONTENTS: Record<TemporaryContentKind, string | null> = {
  build_output: 'build output',
  source_checkout: 'source code',
  git_metadata: 'Git data',
  browser_or_session_data: 'browser data',
  unknown: null,
};

/** "Claude Code · 3 days ago · Might be in use · Has source code and Git data" */
export function temporaryFacts(item: TemporaryStorageItem): string {
  const contents = item.contents.map((kind) => CONTENTS[kind]).filter((kind) => kind !== null);
  return [
    item.agent,
    item.newest_activity ? formatTimeAgo(item.newest_activity) : null,
    USE[item.usage.state],
    contents.length > 0 ? `Has ${new Intl.ListFormat('en').format(contents)}` : null,
  ].filter(Boolean).join(' · ');
}

export const folderName = (path: string): string => path.split('/').filter(Boolean).at(-1) ?? path;

export const wholeFolder = (item: TemporaryStorageItem): TemporaryRemovalOption | undefined =>
  item.options.find((option) => option.mode === 'whole_folder');

/** What can be deleted, what stays for a reason, and what could not be read. */
export function groupTemporaryItems(items: readonly TemporaryStorageItem[]) {
  const deletable: TemporaryStorageItem[] = [];
  const staying: TemporaryStorageItem[] = [];
  const unread: TemporaryStorageItem[] = [];
  for (const item of items) {
    if (item.options.some((option) => !option.blocked_reason)) deletable.push(item);
    else if (item.allocated_bytes) staying.push(item);
    else unread.push(item);
  }
  return { deletable, staying, unread };
}

/** The name and tool a chosen folder goes by on the page, for the question about it. */
export function plannedFolder(items: readonly TemporaryStorageItem[], chosen: readonly TemporaryRemovalOption[], optionId: string) {
  const item = items.find((candidate) => candidate.options.some((option) => option.id === optionId));
  const option = chosen.find((candidate) => candidate.id === optionId);
  const name = item?.name ?? folderName(option?.path ?? '');
  return { name: option?.mode === 'generated_subtree' ? `Build output in ${name}` : name, logo: item?.agent };
}
