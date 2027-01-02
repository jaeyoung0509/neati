import type { ScanItem } from '../models/types';
import type { LogoNames } from './toolLogos';

/** What the backend calls the provider of a place the catalog credits to nobody. */
const UNDECLARED_PROVIDER = 'neati';

/** The tool the catalog credits a place to. */
export function declaredProvider(item: ScanItem): string | null {
  const provider = item.cache_metadata?.provider?.trim();
  return provider && provider !== UNDECLARED_PROVIDER ? provider : null;
}

/**
 * Whether the row is one app's folder, which the backend names after that app
 * (#643), and not an entry of the catalog with a name of its own.
 */
export function isAppFolder(item: ScanItem): boolean {
  if (declaredProvider(item)) return false;
  return item.ownership?.confidence === 'inferred' || (!item.ownership?.owner && item.unit?.kind === 'named_subtree');
}

/** Whether an app's folder belongs to a part of macOS. */
export function isOfMacOS(item: ScanItem): boolean {
  return /(?:^|\.)com\.apple\./i.test(item.ownership?.owner ?? '') || /^macOS\b/.test(item.name);
}

/** Whose a cache is, as a person says it: "Orca updater" and "Orca (Code Cache)" are Orca's. */
export function cacheOwner(item: ScanItem): string {
  if (isAppFolder(item)) return item.name.replace(/ \([^()]*\)$/, '').replace(/ (?:updater|helper)$/, '');
  const stated = item.ownership?.confidence === 'declared' ? item.ownership.owner.trim() : '';
  return stated || declaredProvider(item) || item.name;
}

/** What the picture of a cache is looked up by, as `ToolLogo` takes it. */
export interface CacheLogo {
  names: LogoNames;
  app: boolean;
}

export function cacheLogo(item: ScanItem): CacheLogo {
  const owner = item.ownership?.owner;
  if (!isAppFolder(item)) return { names: [declaredProvider(item), item.signature_id, owner, item.name], app: false };
  // The catalog picks these folders by the tool their name starts with: `vite-cache-8f3c`.
  const tool = item.signature_id.startsWith('system.developer_temp') ? owner?.split(/[-_]/)[0] : null;
  return { names: [owner, tool, item.name], app: true };
}
