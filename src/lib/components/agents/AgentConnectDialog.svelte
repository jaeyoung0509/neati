<script lang="ts">
  import { agentWaitsStore as store } from '../../stores/agentWaits.svelte';
  import ConfirmDialog from '../ConfirmDialog.svelte';

  /** Asks before neati adds its line to an agent's own settings (#613). */
  let names = $derived((store.asking ?? []).map((tool) => tool.display_name).join(' and '));
  let codex = $derived(store.asking?.some((tool) => tool.tool_id === 'codex') ?? false);
</script>

{#if store.asking}
  <ConfirmDialog
    crew="tally"
    title={`Hear from ${names}?`}
    detail="neati adds one command to the settings below. It says when an agent asks, finishes or starts, and in which folder. Your prompts and its answers stay where they are."
    items={store.asking.map((tool) => ({ id: tool.tool_id, name: tool.display_name, detail: tool.config_path ?? undefined, logo: tool.tool_id }))}
    itemsLabel="Settings neati adds to"
    confirmLabel="Connect"
    busy={store.connecting}
    busyLabel="Connecting…"
    error={store.connectError}
    onCancel={() => (store.asking = null)}
    onConfirm={() => void store.connect()}
  >
    <p class="mt-3 text-meta text-muted-foreground">
      Sessions that are already open join after a restart.{#if codex}{' '}Codex asks you once to trust the command: type <code>/hooks</code> in it.{/if} You can disconnect in Settings.
    </p>
  </ConfirmDialog>
{/if}
