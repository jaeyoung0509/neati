import type { KeptReason } from '../models/types';

const KEPT: Record<KeptReason, string> = {
  changed: 'It changed since neati looked',
  open: 'A program may have it open',
  different: 'Its content is not the same',
  special: 'macOS treats this file specially',
  refused: 'The disk or its permissions did not allow it',
};

export function keptReason(reason: KeptReason): string {
  return KEPT[reason];
}
