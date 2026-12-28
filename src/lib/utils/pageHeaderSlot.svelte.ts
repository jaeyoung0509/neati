import { getContext, setContext, type Snippet } from 'svelte';
import type { CrewName } from './crew';

/**
 * The band above a page (#579). It holds the section's tabs, and a view hands
 * its own quiet actions to it so the page starts with its headline.
 */
export class PageHeaderSlot {
  /** Whether the shell is showing the title row for the open view. */
  active = $state(false);
  /** Who works in the open section; stands beside the page's headline. */
  crew = $state<CrewName | undefined>(undefined);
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
