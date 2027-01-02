import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  TIMER_LENGTHS, clockLabel, clockValue, nextHours, nextTimerButton, nextTimerLabel, nextTimerNote, readClock, secondsUntilClock, stepTimer, timerLength, timerNumber,
} from '../lib/utils/awakeTimer';

const at = (hours: number, minutes: number) => new Date(2027, 0, 2, hours, minutes, 0).getTime();

describe('Keep awake timer (#640)', () => {
  afterEach(() => vi.unstubAllEnvs());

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
    expect(clockLabel(at(24, 0), at(20, 0))).toBe('midnight');
    expect([clockLabel(at(12, 0), at(8, 0)), clockLabel(at(36, 0), at(20, 0))]).toEqual(['noon', 'noon tomorrow']);
  });

  it('offers the next whole hours, and one that comes twice only once', () => {
    const hours = (now: number) => nextHours(now).map(({ id, name }) => `${id} ${name.replace(/\s/, ' ')}`);
    expect(hours(at(20, 44))).toEqual(['21:00 9 PM', '22:00 10 PM', '23:00 11 PM', '00:00 Midnight', '01:00 1 AM']);
    expect(hours(at(20, 45))[0]).toBe('22:00 10 PM');
    expect(hours(at(10, 0))).toEqual(['11:00 11 AM', '12:00 Noon', '13:00 1 PM', '14:00 2 PM', '15:00 3 PM']);
    vi.stubEnv('TZ', 'America/New_York');
    expect(hours(new Date(2027, 10, 6, 22, 30).getTime())).toEqual(['23:00 11 PM', '00:00 Midnight', '01:00 1 AM', '02:00 2 AM', '03:00 3 AM']);
    expect(hours(new Date(2027, 2, 13, 22, 30).getTime())).toEqual(['23:00 11 PM', '00:00 Midnight', '01:00 1 AM', '03:00 3 AM', '04:00 4 AM']);
  });

  it('reads a clock time as people type it, and takes the one that comes next', () => {
    const read = (now: number, ...texts: string[]) => texts.map((text) => readClock(text, now));
    expect(read(at(20, 44), '11:30', '1130', '11.30', ' 11 ', '11:', '730', '7:30', '12', '12:15')).toEqual([
      '23:30', '23:30', '23:30', '23:00', '23:00', '07:30', '07:30', '00:00', '00:15',
    ]);
    expect(read(at(9, 0), '11:30', '7', '12', '900', '9:01')).toEqual(['11:30', '19:00', '12:00', '21:00', '09:01']);
    // Said in full, it is not guessed.
    expect(read(at(20, 44), '11:30 am', '9p', '9 P.M.', '12 am', '12pm', '0:30', '23:30', '14')).toEqual([
      '11:30', '21:00', '21:00', '00:00', '12:00', '00:30', '23:30', '14:00',
    ]);
    expect(read(at(20, 44), '', 'soon', '7:3', '11:60', '24', '13 pm', '0 am', '12345', '7 x', '7 m')).toEqual(Array(10).fill(null));
  });

  it('takes a clock time that has passed as tomorrow, and ignores an empty one', () => {
    expect(secondsUntilClock('18:30', at(16, 0))).toBe(9000);
    expect(secondsUntilClock('16:00', at(16, 0))).toBe(86400);
    expect(secondsUntilClock('', at(16, 0))).toBeNull();
  });
});
