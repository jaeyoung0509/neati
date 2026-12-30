export interface Tile<T> {
  item: T;
  /** Percent of the whole area. */
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Fills a rectangle with one tile per item, its area the item's share, and
 * keeps the tiles as square as they can be. `items` come largest first.
 */
export function treemap<T>(items: readonly T[], size: (item: T) => number, aspect: number): Tile<T>[] {
  const all = items.filter((item) => size(item) > 0);
  const total = all.reduce((sum, item) => sum + size(item), 0);
  const tiles: Tile<T>[] = [];
  // Works in a box `aspect` wide and 1 high, so "square" means square on screen.
  let left = 0;
  let top = 0;
  let width = aspect;
  let height = 1;
  let at = 0;
  const area = (item: T) => (size(item) / total) * aspect;
  while (at < all.length) {
    const side = Math.min(width, height);
    let row: T[] = [];
    let rowArea = 0;
    let best = Infinity;
    while (at + row.length < all.length) {
      const next = [...row, all[at + row.length]];
      const nextArea = rowArea + area(next[next.length - 1]);
      const depth = nextArea / side;
      const worst = Math.max(...next.map((item) => {
        const length = area(item) / depth;
        return Math.max(depth / length, length / depth);
      }));
      if (worst > best) break;
      row = next;
      rowArea = nextArea;
      best = worst;
    }
    const depth = rowArea / side;
    let along = 0;
    for (const item of row) {
      const length = area(item) / depth;
      const box = width >= height
        ? { x: left, y: top + along, width: depth, height: length }
        : { x: left + along, y: top, width: length, height: depth };
      tiles.push({ item, x: (box.x / aspect) * 100, y: box.y * 100, width: (box.width / aspect) * 100, height: box.height * 100 });
      along += length;
    }
    if (width >= height) { left += depth; width -= depth; } else { top += depth; height -= depth; }
    at += row.length;
  }
  return tiles;
}
