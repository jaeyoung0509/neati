import type { DiskMapFolder, DiskMapItem } from '../models/types';

/** Where something is on the ring: parts of the whole turn, and how far out. */
export interface Span {
  from: number;
  to: number;
  level: number;
}

export interface RingPiece extends Span {
  id: string;
  name: string;
  bytes: number;
  /** Which of the ring's colours; null is not one thing of the person's. */
  hue: number | null;
  /** The innermost piece it belongs to, itself for one of those. */
  branch: string;
  /** Null for what is not one item. */
  item: DiskMapItem | null;
}

export const LEVELS = 3;
/** As many as there are colours that can be told apart. */
export const HUES = 8;
/** Narrower than this a piece is a splinter, not a pebble. */
const LEAST_WIDTH = 7;

export const RING_SIZE = 400;
const CENTRE = RING_SIZE / 2;
/** Inner and outer edge of each level. What is past either end has no depth. */
const EDGES = [[82, 82], [86, 130], [134, 167], [171, 195], [197, 197]] as const;
const GAP = 4;
const CORNER = 11;

/** The inner and outer edge at a level, also between two while a ring moves. */
export function edges(level: number): [number, number] {
  const at = Math.min(EDGES.length - 1, Math.max(0, level + 1));
  const below = EDGES[Math.floor(at)];
  const above = EDGES[Math.ceil(at)];
  const share = at - Math.floor(at);
  return [below[0] + (above[0] - below[0]) * share, below[1] + (above[1] - below[1]) * share];
}

/** Whether a part of the whole turn is wide enough to be a piece at a level. */
function fits(part: number, level: number): boolean {
  return part * Math.PI * 2 * edges(level)[0] - GAP >= LEAST_WIDTH;
}

/** A folder as a ring, largest first and clockwise from the top. */
export function ringPieces(folder: DiskMapFolder): RingPiece[] {
  const elsewhere = folder.elsewhere_bytes ?? 0;
  const total = folder.bytes + elsewhere;
  if (total <= 0) return [];
  const pieces: RingPiece[] = [];
  const add = (item: DiskMapItem, from: number, level: number, hue: number, branch: string) => {
    pieces.push({ id: item.id, name: item.name, bytes: item.bytes, from, to: from + item.bytes / total, level, hue, branch, item });
    if (level + 1 >= LEVELS) return;
    let at = from;
    for (const child of item.inside) {
      if (fits(child.bytes / total, level + 1)) add(child, at, level + 1, hue, branch);
      at += child.bytes / total;
    }
  };
  let at = 0;
  let named = 0;
  for (const item of folder.items.slice(0, HUES)) {
    if (!fits(item.bytes / total, 0)) break;
    add(item, at, 0, named, item.id);
    at += item.bytes / total;
    named += 1;
  }
  const smaller = folder.items.slice(named).reduce((sum, item) => sum + item.bytes, folder.rest_bytes);
  for (const [id, name, bytes] of [['smaller', 'Smaller things', smaller], ['elsewhere', 'macOS and more', elsewhere]] as const) {
    if (bytes / total < 0.002) continue;
    pieces.push({ id, name, bytes, from: at, to: at + bytes / total, level: 0, hue: null, branch: id, item: null });
    at += bytes / total;
  }
  return pieces;
}

/** The view opens out of one of its pieces, folds back into one, or is new. */
export type RingStep = { kind: 'into' | 'out'; piece: Span } | { kind: 'new' };

/** How the ring got from one folder to the next. */
export function ringStep(before: { id: string; pieces: RingPiece[] } | null, after: { id: string; pieces: RingPiece[] }): RingStep {
  const into = before?.pieces.find((piece) => piece.id === after.id);
  if (into) return { kind: 'into', piece: into };
  const out = before && after.pieces.find((piece) => piece.id === before.id);
  return out ? { kind: 'out', piece: out } : { kind: 'new' };
}

/** Where a piece is `share` of the way through that step. */
export function spanDuring(piece: Span, step: RingStep, share: number): Span {
  if (share >= 1) return piece;
  let start: Span;
  if (step.kind === 'new') {
    start = { from: 0, to: 0, level: piece.level };
  } else {
    const { from, to, level } = step.piece;
    const width = to - from;
    const place = step.kind === 'into'
      ? (at: number) => from + at * width
      : (at: number) => Math.min(1, Math.max(0, (at - from) / width));
    start = { from: place(piece.from), to: place(piece.to), level: piece.level + (step.kind === 'into' ? level + 1 : -level - 1) };
  }
  const between = (one: number, other: number) => one + (other - one) * share;
  return { from: between(start.from, piece.from), to: between(start.to, piece.to), level: between(start.level, piece.level) };
}

/** A piece's outline: part of a ring with every corner rounded, as pressed clay. */
export function piecePath({ from, to, level }: Span): string {
  const [inner, outer] = edges(level);
  const turn = Math.PI * 2;
  const middle = ((from + to) / 2) * turn;
  // A straight gap: the same width at both edges.
  const half = (radius: number) => Math.max(0, ((to - from) * turn) / 2 - GAP / 2 / radius);
  const thick = outer - inner;
  if (thick < 1 || half(inner) * inner < 0.4) return '';
  // The two corners of an edge must fit side by side on it.
  const corner = Math.min(CORNER, thick / 2.2, (half(inner) * inner) / 1.1);
  const outside = Math.asin(corner / (outer - corner));
  const inside = Math.asin(corner / (inner + corner));
  const point = (angle: number, radius: number) =>
    `${(CENTRE + radius * Math.sin(angle)).toFixed(2)} ${(CENTRE - radius * Math.cos(angle)).toFixed(2)}`;
  const round = `A${corner.toFixed(2)} ${corner.toFixed(2)} 0 0 1`;
  const [a, b] = [middle - half(outer), middle + half(outer)];
  const [c, d] = [middle - half(inner), middle + half(inner)];
  const long = (width: number) => (width > Math.PI ? 1 : 0);
  return [
    `M${point(a + outside, outer)}`,
    `A${outer} ${outer} 0 ${long(b - a - 2 * outside)} 1 ${point(b - outside, outer)}`,
    `${round} ${point(b, (outer - corner) * Math.cos(outside))}`,
    `L${point(d, (inner + corner) * Math.cos(inside))}`,
    `${round} ${point(d - inside, inner)}`,
    `A${inner} ${inner} 0 ${long(d - c - 2 * inside)} 0 ${point(c + inside, inner)}`,
    `${round} ${point(c, (inner + corner) * Math.cos(inside))}`,
    `L${point(a, (outer - corner) * Math.cos(outside))}`,
    `${round} ${point(a + outside, outer)}Z`,
  ].join('');
}

/** Straight away from the middle, for a piece that lifts. */
export function outward({ from, to }: Span, distance: number): { x: number; y: number } {
  const middle = (from + to) * Math.PI;
  return { x: Math.sin(middle) * distance, y: -Math.cos(middle) * distance };
}
