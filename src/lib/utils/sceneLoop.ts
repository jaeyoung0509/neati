import { observeMotion } from './motionVisibility';

/** About 30 pictures a second: clay animation, and half the work of every frame. */
const FRAME_MS = 32;

/**
 * Draws a scene while it is on screen and motion is allowed, and stops for good
 * when `draw` says there is nothing left to move. The time given to `draw` only
 * passes while the scene is running.
 */
export function runScene(node: Element, draw: (seconds: number) => boolean): { wake: () => void; stop: () => void } {
  let frame = 0;
  let allowed = false;
  let asleep = false;
  let clock = 0;
  let drawnAt = 0;

  const step = (at: number) => {
    frame = requestAnimationFrame(step);
    if (at - drawnAt < FRAME_MS) return;
    // A pause (a hidden window) is not time the scene lived through.
    clock += Math.min(100, at - drawnAt) / 1000;
    drawnAt = at;
    if (!draw(clock)) { asleep = true; settle(); }
  };
  const settle = () => {
    const run = allowed && !asleep;
    if (run && !frame) { drawnAt = performance.now(); frame = requestAnimationFrame(step); }
    if (!run && frame) { cancelAnimationFrame(frame); frame = 0; }
  };
  const dispose = observeMotion(node, (next) => { allowed = next; settle(); });
  return {
    wake: () => { asleep = false; settle(); },
    stop: () => { asleep = true; settle(); dispose(); },
  };
}

export const clamp01 = (value: number) => Math.max(0, Math.min(1, value));
export const mix = (from: number, to: number, share: number) => from + (to - from) * clamp01(share);
export const smooth = (share: number) => { const t = clamp01(share); return t * t * (3 - 2 * t); };
/** A fixed scatter, so a pile looks the same every time it is drawn. */
export const scatter = (n: number) => { const x = Math.sin(n * 127.1 + 3.7) * 43758.5; return x - Math.floor(x); };
