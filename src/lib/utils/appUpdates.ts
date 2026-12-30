import type { AppUpdate } from '../models/types';

/** Words and groups for app updates (#610). The backend decides what is newer. */

export interface AppUpdateGroups {
  available: AppUpdate[];
  /** Another updater looks after these, or nothing could be compared. */
  appStore: AppUpdate[];
  current: AppUpdate[];
  unclear: AppUpdate[];
}

export function groupAppUpdates(apps: readonly AppUpdate[]): AppUpdateGroups {
  const groups: AppUpdateGroups = { available: [], appStore: [], current: [], unclear: [] };
  for (const app of apps) {
    if (app.status.kind === 'available') groups.available.push(app);
    else if (app.source === 'app_store') groups.appStore.push(app);
    // macOS and neati have their own place to update.
    else if (app.status.kind === 'elsewhere') continue;
    else if (app.status.kind === 'current') groups.current.push(app);
    else groups.unclear.push(app);
  }
  return groups;
}

/** Why there is no plain answer for an app. */
export function unclearReason(app: AppUpdate): string {
  if (app.status.kind === 'needs_newer_macos') return `${app.status.version} needs macOS ${app.status.macos}`;
  if (app.status.kind !== 'unclear') return '';
  switch (app.status.doubt) {
    case 'no_source': return 'Nobody publishes its version where neati can look';
    case 'unreachable': return 'Its developer did not answer';
    case 'different_numbers': return 'Its versions are numbered in different ways';
    case 'no_version': return 'The app does not say which version it is';
  }
}
