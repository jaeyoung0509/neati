import { describe, expect, it } from 'vitest';
import {
  TIMER_LENGTHS, clockLabel, clockValue, nextTimerButton, nextTimerLabel, nextTimerNote, secondsUntilClock, stepTimer, timerLength, timerNumber,
} from '../lib/utils/awakeTimer';

const at = (hours: number, minutes: number) => new Date(2027, 0, 2, hours, minutes, 0).getTime();

describe('Keep awake timer (#640)', () => {
  it('says the time as one number, a started minute counted whole', () => {
    expect([null, 0, 30, 5400, 7141, 28800].map(timerNumber)).toEqual(['∞', '0:00', '0:01', '1:30', '2:00', '8:00']);
  });

  it('takes 15 minutes below an hour, 30 up to three, then whole hours, and the same way back', () => {
    const stops = [15];
    for (let next = stepTimer(stops[0] * 60, 1); next !== null; next = stepTimer(next * 60, 1)) stops.push(next);
    expect(stops.slice(0, 10)).toEqual([15, 30, 45, 60, 90, 120, 150, 180, 240, 300]);
    expect(stops.at(-1)).toBe(24 * 60);
    for (let index = 1; index < stops.length; index += 1) expect(stepTimer(stops[index] * 60, -1)).toBe(stops[index - 1]);
    expect(stepTimer(15 * 60, -1)).toBeNull();
    expect([stepTimer(null, -1), stepTimer(null, 1)]).toEqual([null, null]);
  });

  it('goes from any time left to the next stop', () => {
    expect(stepTimer(59 * 60 + 12, 1)).toBe(90);
    expect(stepTimer(62 * 60, -1)).toBe(60);
    expect(stepTimer(62 * 60, 1)).toBe(90);
    expect(stepTimer(20, 1)).toBe(15);
  });

  it('says a length as people do', () => {
    expect([30, 60, 90, 120, 1440, null].map(timerLength)).toEqual(['30 min', '1 hour', '1 h 30 min', '2 hours', '24 hours', 'No end']);
    expect(TIMER_LENGTHS.map(({ name }) => name)).toEqual(['30 min', '1 hour', '2 hours', '4 hours', '8 hours', 'No end']);
  });

  it('says what the one button elsewhere will start, and what its word leaves out', () => {
    const plain = { minutes: 120, behavior: 'prevent_system_sleep' } as const;
    expect([nextTimerButton(plain), nextTimerLabel(plain), nextTimerNote(plain)]).toEqual(['2 hours', 'Keep this Mac awake for 2 hours', '']);
    const endless = { minutes: null, behavior: 'keep_display_awake' } as const;
    expect([nextTimerButton(endless), nextTimerLabel(endless), nextTimerNote(endless)]).toEqual([
      'Start', 'Keep this Mac and its screen on until you stop it', 'Until you stop it · Screen stays on',
    ]);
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
