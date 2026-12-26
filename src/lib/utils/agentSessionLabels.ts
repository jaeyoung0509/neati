import type { AgentActivityStatus, AgentEvidence, AttentionReason } from '../models/types';

/** How an observed agent session reads, wherever it is listed. */
export function evidenceBadge(evidence: AgentEvidence) {
  if (evidence === 'vendor_confirmed' || evidence === 'vendor_event' || evidence === 'vendor_protocol') {
    return { label: 'Vendor confirmed', variant: 'success' as const };
  }
  if (evidence === 'heuristic') {
    return { label: 'Heuristic', variant: 'warning' as const };
  }
  return { label: 'Process observed', variant: 'secondary' as const };
}

export function statusBadge(status: AgentActivityStatus) {
  switch (status) {
    case 'working':
    case 'active':
      return { label: 'Working', variant: 'success' as const };
    case 'waiting_for_user':
    case 'waiting':
      return { label: 'Waiting for User', variant: 'warning' as const };
    case 'starting':
      return { label: 'Starting', variant: 'secondary' as const };
    case 'idle':
      return { label: 'Idle', variant: 'secondary' as const };
    case 'possibly_inactive':
      return { label: 'Possibly Inactive', variant: 'warning' as const };
    case 'exited':
    case 'finished':
      return { label: 'Exited', variant: 'outline' as const };
    default:
      return { label: 'Unknown', variant: 'outline' as const };
  }
}

export function attentionBadge(reason: AttentionReason | null) {
  if (!reason) return null;
  switch (reason) {
    case 'approval':
      return { label: 'Approval Needed', variant: 'destructive' as const };
    case 'input':
      return { label: 'Input Needed', variant: 'warning' as const };
    case 'turn_complete':
      return { label: 'Turn Complete', variant: 'success' as const };
    case 'inactivity':
      return { label: 'Possibly Inactive', variant: 'warning' as const };
  }
}

export function sessionDuration(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours > 0 ? `${hours}h ${minutes}m` : `${Math.max(minutes, 1)}m`;
}
