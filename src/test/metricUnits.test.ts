import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import AnimatedValue from '../lib/components/AnimatedValue.svelte';

const visibleText = (html: string) => html.replace(/<!--.*?-->|<[^>]+>/g, '');

describe('headline units (#541)', () => {
  it('sets a byte or percent unit apart without changing the text', () => {
    for (const [value, unit] of [['9.7 GB', 'GB'], ['49%', '%'], ['84% used', '% used'], ['512 B', 'B']]) {
      const body = render(AnimatedValue, { props: { value } }).body;
      expect(body).toContain(`<span class="metric-unit">${unit}</span>`);
      expect(visibleText(body)).toBe(value);
    }
  });

  it('leaves values without a trailing unit whole', () => {
    for (const value of ['—', 'Updating usage…', '12', 'Low pressure']) {
      const body = render(AnimatedValue, { props: { value } }).body;
      expect(body).not.toContain('metric-unit');
      expect(visibleText(body)).toBe(value);
    }
  });
});
