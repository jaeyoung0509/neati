import { describe, expect, it } from 'vitest';
import { clockLabel, clockValue, secondsUntilClock, stepTimer, timerNumber } from '../lib/utils/awakeTimer';

const at = (hours: number, minutes: number) => new Date(2027, 0, 2, hours, minutes, 0).getTime();
const HOUR = 3600;

describe('Keep awake timer (#640)', () => {
  it('says the time as one number, a started minute counted whole', () => {
    expect([null, 0, 30, 5400, 7141, 28800].map(timerNumber)).toEqual(['∞', '0:00', '0:01', '1:30', '2:00', '8:00']);
  });

  it('takes small steps for short times and larger ones for long, the same way back', () => {
    const up = [900];
    while (up.at(-1)! < 24 * HOUR) up.push(stepTimer(up.at(-1)!, 1));
    expect(up.length).toBeLessThan(40);
    for (let index = 1; index < up.length; index += 1) expect(stepTimer(up[index], -1)).toBe(up[index - 1]);
    expect(stepTimer(900, -1)).toBe(900);
    expect(stepTimer(24 * HOUR, 1)).toBe(24 * HOUR);
  });

  it('says when it ends, and that tomorrow is tomorrow', () => {
    expect(clockLabel(at(18, 30), at(16, 0))).toMatch(/^6:30\sPM$/);
    expect(clockLabel(at(30, 30), at(16, 0))).toMatch(/^6:30\sAM tomorrow$/);
    expect(clockValue(at(8, 5))).toBe('08:05');
  });

  it('takes a clock time that has passed as tomorrow, and ignores an empty one', () => {
    expect(secondsUntilClock('18:30', at(16, 0))).toBe(9000);
    expect(secondsUntilClock('16:00', at(16, 0))).toBe(86400);
    expect(secondsUntilClock('', at(16, 0))).toBeNull();
  });
});
