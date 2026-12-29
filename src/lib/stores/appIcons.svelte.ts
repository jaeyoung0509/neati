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
 * `null` means there is none to show, so the row keeps its drawn tile.
 */
const icons = new SvelteMap<string, string | null>();

export function appIcon(source: AppIconSource): string | null {
  return icons.get(source.key) ?? null;
}

export async function requestAppIcon(source: AppIconSource): Promise<void> {
  if (icons.has(source.key)) return;
  icons.set(source.key, null);
  // A list read again gives new ids, so a stale one may be asked for later.
  await source.read().then((icon) => icons.set(source.key, icon), () => icons.delete(source.key));
}
