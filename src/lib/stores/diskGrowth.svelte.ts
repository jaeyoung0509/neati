import type { DiskGrowth } from '../models/types';
import { tauriGetDiskGrowth } from '../utils/tauri';

/**
 * What grew since about a week ago (#589). The backend writes the record when
 * a complete scan ends, so one read per scan is enough and nothing polls.
 */
export class DiskGrowthStore {
  growth = $state<DiskGrowth | null>(null);
  private readFor: string | null = null;

  /** Reads the record once for each scan; `null` is the state before any scan. */
  async load(scanId: string | null): Promise<void> {
    const key = scanId ?? 'none';
    if (this.readFor === key) return;
    this.readFor = key;
    try {
      const growth = await tauriGetDiskGrowth();
      if (this.readFor === key) this.growth = growth;
    } catch {
      // The line is extra information; without it the page is still complete.
      if (this.readFor === key) this.readFor = null;
    }
  }
}

export const diskGrowthStore = new DiskGrowthStore();
