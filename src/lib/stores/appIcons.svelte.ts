import { SvelteMap } from 'svelte/reactivity';
import type { AppUpdate, InstalledApp } from '../models/types';
import { tauriGetAppIcon, tauriGetAppUpdateIcon } from '../utils/tauri';

/** One app's icon: what it is kept under and how it is read. */
export interface AppIconSource {
  key: string;
  name: string;
  read: () => Promise<string | null>;
}

export function installedAppIcon(app: InstalledApp): AppIconSource {
  return { key: `${app.display_path}@${app.version ?? ''}`, name: app.name, read: () => tauriGetAppIcon(app.id) };
}

export function appUpdateIcon(app: AppUpdate): AppIconSource {
  return { key: `${app.name}@${app.installed_version ?? ''}`, name: app.name, read: () => tauriGetAppUpdateIcon(app.id) };
}

/**
 * The icon each app ships, read once per version while neati is open (#604).
 * `null` means there is none to show, so the row falls back to its mark.
 */
const icons = new SvelteMap<string, string | null>();
const asked = new Set<string>();

/** `undefined` until it is read. */
export function appIcon(source: AppIconSource): string | null | undefined {
  return icons.get(source.key);
}

export async function requestAppIcon(source: AppIconSource): Promise<void> {
  if (asked.has(source.key)) return;
  asked.add(source.key);
  // An id from an older list finds nothing; the row then looks its app up by name.
  icons.set(source.key, await source.read().catch(() => null));
}
