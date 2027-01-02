import { describe, expect, it } from 'vitest';
import { NO_END, TIMER_MARKS, clockLabel, clockValue, secondsUntilClock, timerLength, timerLengthLabel, timerPosition } from '../lib/utils/awakeTimer';

const at = (hours: number, minutes: number) => new Date(2027, 0, 2, hours, minutes, 0).getTime();

describe('Keep awake timer scale (#640)', () => {
  it('reads every stop back at its own place', () => {
    for (let stop = 0; stop <= NO_END; stop += 1) expect(timerPosition(timerLength(stop))).toBe(stop);
  });

  it('gives each named length the time it says', () => {
    expect(TIMER_MARKS.map(({ stop }) => timerLength(stop))).toEqual([0, 1800, 3600, 7200, 14400, 28800, null]);
  });

  it('moves between stops as time passes, and stays on the scale', () => {
    expect(timerPosition(75 * 60 - 450)).toBe(8.5);
    expect(timerPosition(30 * 3600)).toBe(NO_END - 1);
    expect(timerPosition(0)).toBe(0);
  });

  it('says lengths and ends in plain words', () => {
    expect([2700, 7200, 9000].map(timerLengthLabel)).toEqual(['45 min', '2 h', '2 h 30 min']);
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
