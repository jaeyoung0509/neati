import { describe, expect, it } from 'vitest';
import { clockValue, secondsUntilClock, timerEndHint, timerLengthLabel } from '../lib/utils/awakeTimer';

const at = (hours: number, minutes: number) => new Date(2027, 0, 2, hours, minutes, 0).getTime();

describe('Keep awake timer (#640)', () => {
  it('says lengths in plain words and ends as a field value', () => {
    expect([2700, 7200, 9000].map(timerLengthLabel)).toEqual(['45 min', '2 h', '2 h 30 min']);
    expect(clockValue(at(8, 5))).toBe('08:05');
  });

  it('takes a clock time that has passed as tomorrow, and ignores an empty one', () => {
    expect(secondsUntilClock('18:30', at(16, 0))).toBe(9000);
    expect(secondsUntilClock('16:00', at(16, 0))).toBe(86400);
    expect(secondsUntilClock('', at(16, 0))).toBeNull();
  });

  it('says before the start when a typed time means tomorrow', () => {
    expect(timerEndHint(9000, at(16, 0))).toBe('in 2 h 30 min');
    expect(timerEndHint(secondsUntilClock('06:00', at(16, 0))!, at(16, 0))).toBe('tomorrow, in 14 h');
  });
});
