/** How far from the screen a row may be when its picture is read. */
const MARGIN = '240px';

const waiting = new WeakMap<Element, () => void>();
let observer: IntersectionObserver | null = null;

function forget(node: Element) {
  waiting.delete(node);
  observer?.unobserve(node);
}

/**
 * Calls `seen` once, when `node` is on the screen or close to it, so that a
 * long list reads only the pictures somebody is about to look at. All lists
 * share one observer. Returns how to stop waiting.
 */
export function whenNear(node: Element, seen: () => void): () => void {
  if (typeof IntersectionObserver === 'undefined') {
    seen();
    return () => {};
  }
  observer ??= new IntersectionObserver((entries) => {
    for (const { target, isIntersecting } of entries) {
      const call = isIntersecting ? waiting.get(target) : undefined;
      if (!call) continue;
      forget(target);
      call();
    }
  }, { rootMargin: MARGIN, scrollMargin: MARGIN });
  waiting.set(node, seen);
  observer.observe(node);
  return () => forget(node);
}
