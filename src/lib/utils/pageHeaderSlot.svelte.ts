import { getContext, setContext, type Snippet } from 'svelte';

/**
 * The window's title row (#579). A section's tabs are its page title, so a
 * view hands its actions to that row instead of drawing a second heading.
 */
export class PageHeaderSlot {
  /** Whether the shell is showing the title row for the open view. */
  active = $state(false);
  actions = $state.raw<Snippet | undefined>(undefined);
  #owner: object | undefined;

  /**
   * Shows `actions` until the returned release. The owner is a plain field: a
   * teardown reads the state from before the update that destroyed it, so
   * comparing `actions` there would clear what the next view just set.
   */
  show(actions: Snippet | undefined): () => void {
    const owner = {};
    this.#owner = owner;
    this.actions = actions;
    return () => { if (this.#owner === owner) this.actions = undefined; };
  }
}

const KEY = Symbol('page-header-slot');

export function providePageHeaderSlot(): PageHeaderSlot {
  return setContext(KEY, new PageHeaderSlot());
}

export function usePageHeaderSlot(): PageHeaderSlot | undefined {
  return getContext<PageHeaderSlot | undefined>(KEY);
}
