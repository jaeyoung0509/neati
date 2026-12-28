import type { ScanGapKind, ScanResult } from '../models/types';

const gapLabels: Record<ScanGapKind, string> = {
  full_disk_access: 'macOS did not allow it. Full Disk Access may help',
  permission_denied: 'The files belong to another user or are locked',
  tool_missing: 'The tool that manages it is not installed',
  unsupported_adapter: 'neati cannot check this version yet',
  safety_protected: 'Protected files neati never touches',
  owner_state_unknown: 'neati could not tell whether its app is using it',
  depth_limit: 'Folders nested too deep',
  cancelled: 'The scan stopped before it got there',
  io_error: 'The disk reported a read error',
  unknown: 'Unknown reason. Scanning again may help',
};

/** Backend diagnostics only. These labels never authorize cleanup. */
export function scanInspectionDetails(scan: Pick<ScanResult, 'gaps'>) {
  return (scan.gaps ?? []).filter(gap => gap.count > 0).map(gap => ({
    kind: gap.kind, count: gap.count, label: gapLabels[gap.kind],
  }));
}
