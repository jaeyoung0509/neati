import type { ScanItem } from '../models/types';
import type { LogoNames } from './toolLogos';

/** What the backend calls the provider of a place the catalog credits to nobody. */
const UNDECLARED_PROVIDER = 'neati';

/** The tool the catalog credits a place to. */
export function declaredProvider(item: ScanItem): string | null {
  const provider = item.cache_metadata?.provider?.trim();
  return provider && provider !== UNDECLARED_PROVIDER ? provider : null;
}

/** The tool a place belongs to, when it or the catalog states one. */
export function cacheTool(item: ScanItem): string | null {
  const stated = item.ownership?.confidence === 'declared' ? item.ownership.owner.trim() : '';
  return stated || declaredProvider(item);
}

/** Whose a cache is, as a person says it: "Orca updater" and "Orca (Code Cache)" are Orca's. */
export function cacheOwner(item: ScanItem): string {
  return cacheTool(item) || item.app || item.name;
}

/** What the picture of a cache is looked up by, as `ToolLogo` takes it. */
export interface CacheLogo {
  names: LogoNames;
  app: boolean;
}

export function cacheLogo(item: ScanItem): CacheLogo {
  const owner = item.ownership?.owner;
  // By the app and not by the row, so that an app and its updater look the same.
  if (item.app) return { names: [owner, item.app], app: true };
  const provider = declaredProvider(item);
  // The catalog picks these folders by the tool their name starts with: `vite-cache-8f3c`.
  const tool = !provider && item.signature_id.startsWith('system.developer_temp') ? owner?.split(/[-_]/)[0] : null;
  return { names: [provider, tool, item.signature_id, owner, item.name], app: false };
}
