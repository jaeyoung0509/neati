import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { qrModules, qrPath } from '../lib/utils/qr';

const LINK = 'https://quiet-river-demo.trycloudflare.com/s/0123456789abcdef/';

const digest = (text: string) =>
  createHash('sha256')
    .update(qrModules(text)!.map((row) => row.map(Number).join('')).join('\n'))
    .digest('hex')
    .slice(0, 16);

describe('QR codes (#608)', () => {
  // Each was read back by macOS's Vision barcode reader before it was pinned.
  it.each([
    ['neati', 21, 'cd8521be0a37ab0d'],
    [LINK, 33, '20811f89be42a8f2'],
    [LINK.padEnd(122, 'x'), 45, 'b4ed86333001a815'],
    [LINK.padEnd(213, 'x'), 57, '72c2ab39699d4259'],
  ])('draws %s as the code that was read back', (text, side, expected) => {
    expect(qrModules(text)).toHaveLength(side);
    expect(digest(text)).toBe(expected);
  });

  it('refuses a text that does not fit instead of cutting it', () => {
    expect(qrModules('x'.repeat(213))).not.toBeNull();
    expect(qrModules('x'.repeat(214))).toBeNull();
    // Bytes count, not characters.
    expect(qrModules('한'.repeat(72))).toBeNull();
  });

  it('joins neighbouring dark modules into one shape', () => {
    expect(qrPath([[true, true, false], [false, false, true]])).toBe('M0 0h2v1H0zM2 1h1v1H2z');
  });
});
