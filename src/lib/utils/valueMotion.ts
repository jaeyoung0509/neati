/**
 * How long a value must have stood still before a change is worth pointing at.
 * Live readings (CPU, memory) change on every poll, well within this, so they
 * update in place instead of twitching (#568).
 */
const SETTLED_MS = 10_000;

/** Values are already rendered by Svelte. This only reveals an occasional change. */
export function createValueMotion(element: HTMLElement, now = () => performance.now()) {
  let previous: string | undefined;
  let lastChange = -Infinity;
  let animation: Animation | undefined;
  const stop = () => { animation?.cancel(); animation = undefined; };
  return {
    update(value: string, allowed: boolean) {
      if (previous === value) {
        if (!allowed) stop();
        return;
      }
      const hadValue = previous !== undefined;
      previous = value;
      stop();
      const timestamp = now();
      const settled = timestamp - lastChange >= SETTLED_MS;
      lastChange = timestamp;
      if (!hadValue || !allowed || !settled || !/\d/.test(value) || !element.animate) return;
      animation = element.animate(
        [
          { transform: 'translateY(2px)', opacity: 0.4 },
          { transform: 'translateY(0)', opacity: 1 },
        ],
        { duration: 180, easing: 'cubic-bezier(0.215, 0.61, 0.355, 1)' },
      );
    },
    stop,
  };
}
