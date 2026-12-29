import { SvelteMap } from 'svelte/reactivity';
import type { InstalledApp } from '../models/types';
import { tauriGetAppIcon } from '../utils/tauri';

/**
 * The icon each app ships, read once per version while neati is open (#604).
 * `null` means there is none to show, so the row keeps its drawn tile.
 */
const icons = new SvelteMap<string, string | null>();

const keyOf = (app: InstalledApp) => `${app.display_path}@${app.version ?? ''}`;

export function appIcon(app: InstalledApp): string | null {
  return icons.get(keyOf(app)) ?? null;
}

export async function requestAppIcon(app: InstalledApp): Promise<void> {
  const key = keyOf(app);
  if (icons.has(key)) return;
  icons.set(key, null);
  // A list read again gives new ids, so a stale one may be asked for later.
  await tauriGetAppIcon(app.id).then((icon) => icons.set(key, icon), () => icons.delete(key));
}
