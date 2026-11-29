import type { Component } from 'svelte';

/**
 * A view whose code is fetched the first time it is opened (#540), so the
 * main window's first screen does not wait for every other view's code.
 *
 * Once loaded, `current` holds the component and a later visit renders it
 * synchronously instead of showing the loading state again. A failed load is
 * not remembered: the next `load()` tries again.
 */
export interface LazyComponent<Props extends Record<string, any>> {
  /** The name the loading and failure states use, as the person reads it. */
  readonly label: string;
  /** The component once its code has loaded. */
  readonly current: Component<Props> | null;
  load(): Promise<Component<Props>>;
}

export function lazyComponent<Props extends Record<string, any>>(
  label: string,
  loader: () => Promise<{ default: Component<Props> }>,
): LazyComponent<Props> {
  let current: Component<Props> | null = null;
  let pending: Promise<Component<Props>> | null = null;
  return {
    label,
    get current() {
      return current;
    },
    load() {
      if (current) return Promise.resolve(current);
      pending ??= loader().then(
        (module) => (current = module.default),
        (error: unknown) => {
          pending = null;
          throw error;
        },
      );
      return pending;
    },
  };
}
