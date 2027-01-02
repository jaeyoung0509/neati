import type { KeptCopy, KeptReason } from '../models/types';

const KEPT: Record<Exclude<KeptReason, 'beside'>, string> = {
  changed: 'It changed since neati looked',
  open: 'A program may have it open',
  different: 'Its content is not the same',
  special: 'macOS treats this file specially',
  refused: 'The disk or its permissions did not allow it',
};

export function keptReason({ reason, other }: Pick<KeptCopy, 'reason' | 'other'>): string {
  // The one case with something for the person to find, so it names the file.
  if (reason === 'beside') return `It was saved or opened just then. Both versions are there; the other one is “${other}”`;
  return KEPT[reason];
}
