/**
 * A QR code for one link (#608), drawn here so the link never leaves the
 * window. Byte mode at error-correction level M, sizes 1 to 10: up to 213
 * bytes, and a share link is about half of that.
 *
 * Follows ISO/IEC 18004. The test decodes nothing itself; it pins codes that
 * were read back with macOS's own barcode reader.
 */

/** Per size, from 1: all codewords, error-correction codewords per block, blocks. */
const SIZES: readonly (readonly [total: number, correction: number, blocks: number])[] = [
  [26, 10, 1],
  [44, 16, 1],
  [70, 26, 1],
  [100, 18, 2],
  [134, 24, 2],
  [172, 16, 4],
  [196, 18, 4],
  [242, 22, 4],
  [292, 22, 5],
  [346, 26, 5],
];

const MASKS: readonly ((x: number, y: number) => boolean)[] = [
  (x, y) => (x + y) % 2 === 0,
  (_, y) => y % 2 === 0,
  (x) => x % 3 === 0,
  (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

type Grid = boolean[][];

/** Rows of dark (`true`) and light modules, or `null` when `text` is too long. */
export function qrModules(text: string): Grid | null {
  const bytes = new TextEncoder().encode(text);
  const version = SIZES.findIndex(([total, correction, blocks], index) => {
    const lengthBits = index + 1 < 10 ? 8 : 16;
    return bytes.length * 8 + 4 + lengthBits <= (total - correction * blocks) * 8;
  }) + 1;
  if (version === 0) return null;

  const { grid, fixed } = frame(version);
  place(grid, fixed, interleave(dataCodewords(bytes, version), version));

  let best: { grid: Grid; penalty: number } | null = null;
  for (const [mask, flips] of MASKS.entries()) {
    const masked = grid.map((row, y) => row.map((dark, x) => dark !== (!fixed[y][x] && flips(x, y))));
    drawFormat(masked, mask);
    const score = penalty(masked);
    if (!best || score < best.penalty) best = { grid: masked, penalty: score };
  }
  return best?.grid ?? null;
}

/** The dark modules as one SVG path, one unit to a module. */
export function qrPath(modules: Grid): string {
  let path = '';
  for (const [y, row] of modules.entries()) {
    for (let x = 0; x < row.length; x += 1) {
      if (!row[x]) continue;
      const start = x;
      while (row[x + 1]) x += 1;
      path += `M${start} ${y}h${x - start + 1}v1H${start}z`;
    }
  }
  return path;
}

function dataCodewords(bytes: Uint8Array, version: number): number[] {
  const [total, correction, blocks] = SIZES[version - 1];
  const capacity = total - correction * blocks;
  const bits: number[] = [];
  const push = (value: number, length: number) => {
    for (let bit = length - 1; bit >= 0; bit -= 1) bits.push((value >> bit) & 1);
  };
  push(0b0100, 4);
  push(bytes.length, version < 10 ? 8 : 16);
  for (const byte of bytes) push(byte, 8);
  push(0, Math.min(4, capacity * 8 - bits.length));
  while (bits.length % 8 !== 0) bits.push(0);

  const words: number[] = [];
  for (let at = 0; at < bits.length; at += 8) words.push(parseInt(bits.slice(at, at + 8).join(''), 2));
  for (let pad = 0xec; words.length < capacity; pad ^= 0xec ^ 0x11) words.push(pad);
  return words;
}

/** Splits the data into blocks, adds each block's correction, and weaves them. */
function interleave(data: readonly number[], version: number): number[] {
  const [, correction, count] = SIZES[version - 1];
  const short = Math.floor(data.length / count);
  const longer = data.length % count;
  const divisor = generator(correction);
  const blocks: number[][] = [];
  for (let index = 0, at = 0; index < count; index += 1) {
    const length = short + (index >= count - longer ? 1 : 0);
    blocks.push(data.slice(at, at + length));
    at += length;
  }
  const checks = blocks.map((block) => remainder(block, divisor));
  const woven: number[] = [];
  for (let at = 0; at <= short; at += 1) for (const block of blocks) if (at < block.length) woven.push(block[at]);
  for (let at = 0; at < correction; at += 1) for (const check of checks) woven.push(check[at]);
  return woven;
}

/** Multiplication in GF(2^8) modulo x^8 + x^4 + x^3 + x^2 + 1. */
function multiply(a: number, b: number): number {
  let product = 0;
  for (let bit = 7; bit >= 0; bit -= 1) {
    product = (product << 1) ^ ((product >> 7) * 0x11d);
    product ^= ((b >> bit) & 1) * a;
  }
  return product;
}

/** The Reed–Solomon generator of `degree`, without its leading 1. */
function generator(degree: number): number[] {
  const terms = new Array<number>(degree).fill(0);
  terms[degree - 1] = 1;
  let root = 1;
  for (let step = 0; step < degree; step += 1) {
    for (let at = 0; at < degree; at += 1) terms[at] = multiply(terms[at], root) ^ (terms[at + 1] ?? 0);
    root = multiply(root, 2);
  }
  return terms;
}

function remainder(block: readonly number[], divisor: readonly number[]): number[] {
  const rest = new Array<number>(divisor.length).fill(0);
  for (const word of block) {
    const factor = word ^ (rest.shift() ?? 0);
    rest.push(0);
    for (const [at, term] of divisor.entries()) rest[at] ^= multiply(term, factor);
  }
  return rest;
}

/** Everything whose place does not depend on the text, and which cells those are. */
function frame(version: number): { grid: Grid; fixed: Grid } {
  const size = 17 + version * 4;
  const blank = (): Grid => Array.from({ length: size }, () => new Array<boolean>(size).fill(false));
  const grid = blank();
  const fixed = blank();
  const set = (x: number, y: number, dark: boolean) => {
    if (x < 0 || y < 0 || x >= size || y >= size) return;
    grid[y][x] = dark;
    fixed[y][x] = true;
  };

  for (let at = 0; at < size; at += 1) {
    set(6, at, at % 2 === 0);
    set(at, 6, at % 2 === 0);
  }
  for (const [cx, cy] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
    for (let dy = -4; dy <= 4; dy += 1) {
      for (let dx = -4; dx <= 4; dx += 1) {
        const ring = Math.max(Math.abs(dx), Math.abs(dy));
        set(cx + dx, cy + dy, ring !== 2 && ring !== 4);
      }
    }
  }
  const last = size - 7;
  const centres = version === 1 ? [] : version < 7 ? [6, last] : [6, (6 + last) / 2, last];
  for (const cy of centres) {
    for (const cx of centres) {
      if ((cx === 6 && cy === 6) || (cx === 6 && cy === last) || (cx === last && cy === 6)) continue;
      for (let dy = -2; dy <= 2; dy += 1) {
        for (let dx = -2; dx <= 2; dx += 1) set(cx + dx, cy + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
      }
    }
  }
  if (version >= 7) {
    let rest = version;
    for (let step = 0; step < 12; step += 1) rest = (rest << 1) ^ ((rest >> 11) * 0x1f25);
    const bits = (version << 12) | rest;
    for (let at = 0; at < 18; at += 1) {
      const dark = ((bits >> at) & 1) === 1;
      const far = size - 11 + (at % 3);
      const near = Math.floor(at / 3);
      set(far, near, dark);
      set(near, far, dark);
    }
  }
  // Reserve the format bits; each mask writes its own.
  for (const [x, y] of formatCells(size).flat()) set(x, y, false);
  set(8, size - 8, true);
  return { grid, fixed };
}

/** Both copies of the 15 format bits, lowest bit first. */
function formatCells(size: number): [number, number][][] {
  const first: [number, number][] = [];
  const second: [number, number][] = [];
  for (let bit = 0; bit < 15; bit += 1) {
    if (bit < 6) first.push([8, bit]);
    else if (bit < 8) first.push([8, bit + 1]);
    else if (bit === 8) first.push([7, 8]);
    else first.push([14 - bit, 8]);
    second.push(bit < 8 ? [size - 1 - bit, 8] : [8, size - 15 + bit]);
  }
  return [first, second];
}

function drawFormat(grid: Grid, mask: number): void {
  // Level M is 00, so the data is the mask alone.
  let rest = mask;
  for (let step = 0; step < 10; step += 1) rest = (rest << 1) ^ ((rest >> 9) * 0x537);
  const bits = ((mask << 10) | rest) ^ 0x5412;
  for (const copy of formatCells(grid.length)) {
    for (const [bit, [x, y]] of copy.entries()) grid[y][x] = ((bits >> bit) & 1) === 1;
  }
}

/** Two columns at a time from the right, up and down in turn. */
function place(grid: Grid, fixed: Grid, words: readonly number[]): void {
  const size = grid.length;
  let bit = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    const upward = ((right + 1) & 2) === 0;
    for (let step = 0; step < size; step += 1) {
      const y = upward ? size - 1 - step : step;
      for (const x of [right, right - 1]) {
        if (fixed[y][x] || bit >= words.length * 8) continue;
        grid[y][x] = ((words[bit >> 3] >> (7 - (bit & 7))) & 1) === 1;
        bit += 1;
      }
    }
  }
}

/** How hard a code is to read; the standard's four rules. */
function penalty(grid: Grid): number {
  const size = grid.length;
  let score = 0;
  const lines = [...grid, ...grid.map((_, x) => grid.map((row) => row[x]))];
  for (const line of lines) {
    const text = line.map((dark) => (dark ? '1' : '0')).join('');
    for (const run of text.match(/0{5,}|1{5,}/g) ?? []) score += run.length - 2;
    for (let at = 0; at + 11 <= size; at += 1) {
      const part = text.slice(at, at + 11);
      if (part === '10111010000' || part === '00001011101') score += 40;
    }
  }
  for (let y = 0; y + 1 < size; y += 1) {
    for (let x = 0; x + 1 < size; x += 1) {
      const dark = grid[y][x];
      if (dark === grid[y][x + 1] && dark === grid[y + 1][x] && dark === grid[y + 1][x + 1]) score += 3;
    }
  }
  const darkShare = (grid.flat().filter(Boolean).length * 100) / (size * size);
  return score + Math.floor(Math.abs(darkShare - 50) / 5) * 10;
}
