<script lang="ts" generics="Props extends Record<string, any>">
  import type { Component, Snippet } from 'svelte';
  import type { LazyComponent } from '../utils/lazyComponent';
  import { describeError } from '../utils/errors';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingState from './LoadingState.svelte';

  /**
   * Renders a view whose code loads on first use (#540). The caller passes the
   * view's props through the snippet, so they stay type-checked. A view that
   * already loaded renders on the first frame; until then the shared
   * `LoadingState` names the view, and a failed load offers a retry.
   */
  let { view, label, children }: {
    view: LazyComponent<Props>;
    /** Overrides the view's own name, e.g. a category's display name. */
    label?: string;
    children: Snippet<[Component<Props>]>;
  } = $props();

  let name = $derived(label ?? view.label);

  // `view.current` is a plain cache; this counter re-reads it after a load.
  let settled = $state(0);
  // Raw, so `failure.view` stays the caller's object rather than a proxy and
  // the identity check below holds.
  let failure = $state.raw<{ view: LazyComponent<Props>; message: string } | null>(null);
  let loaded = $derived.by(() => {
    void settled;
    return view.current;
  });
  let failed = $derived(failure?.view === view ? failure.message : null);

  // Only a view that kept the person waiting enters on its own; one that was
  // ready enters with its page.
  let waited = $state(false);

  function load(target: LazyComponent<Props>) {
    failure = null;
    waited = true;
    target.load().then(
      () => settled++,
      (error: unknown) => {
        failure = { view: target, message: describeError(error, 'The view could not be loaded.') };
      },
    );
  }

  $effect(() => {
    if (!view.current) load(view);
  });
</script>

{#if loaded}
  <div class={waited ? 'enter-page' : undefined}>{@render children(loaded)}</div>
{:else if failed}
  <InlineNotice
    variant="destructive"
    title={`Could not open ${name}`}
    message={failed}
    actionLabel="Retry"
    onAction={() => load(view)}
  />
{:else}
  <LoadingState class="enter-late" message={`Opening ${name}…`} />
{/if}
