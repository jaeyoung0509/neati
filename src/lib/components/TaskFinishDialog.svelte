<script lang="ts">
  import { taskFinishStore as finish } from '../stores/taskFinish.svelte';
  import { leftoverName } from '../utils/agentAftermath';
  import { sessionLabel } from '../utils/agentSessions';
  import { formatBytes } from '../utils/format';
  import Button from './Button.svelte';
  import Checkbox from './Checkbox.svelte';
  import Dialog from './Dialog.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';

  /** One question that ends a task: its processes, its sessions, its folder (#591). */
  let { onFinished }: { onFinished: () => void } = $props();

  let preview = $derived(finish.preview);
  let effective = $derived(finish.effective);

  function names(values: string[]): string {
    const shown = values.slice(0, 3).join(', ');
    return values.length > 3 ? `${shown} and ${values.length - 3} more` : shown;
  }

  async function run() {
    if (await finish.finish()) onFinished();
  }
</script>

{#snippet step(on: boolean, possible: boolean, key: 'stop_leftovers' | 'keep_sessions' | 'remove_folder', title: string, detail: string)}
  <label class="row {possible ? 'cursor-pointer' : 'text-muted-foreground'}">
    <Checkbox checked={on} disabled={!possible || finish.finishing} ariaLabel={title} onchange={(value) => (finish.choice = { ...finish.choice, [key]: value })} />
    <span class="min-w-0 flex-1">
      <span class="block text-body">{title}</span>
      <span class="block text-meta text-muted-foreground">{detail}</span>
    </span>
  </label>
{/snippet}

{#if finish.worktree}
  {@const worktree = finish.worktree}
  <Dialog onCancel={() => finish.close()} size="md" initialFocus="#finish-cancel" aria-labelledby="finish-title" aria-busy={!preview && !finish.error} class="space-y-4">
    <div>
      <h2 id="finish-title" class="text-title">Finish {worktree.name}?</h2>
      <p class="mt-1 text-meta text-muted-foreground">{worktree.branch ? `The branch ${worktree.branch} and its commits stay.` : 'Its commits stay in the repository.'}</p>
    </div>

    {#if preview}
      <div class="rows border-y border-border">
        {#if finish.canStop}
          {@render step(effective.stop_leftovers, true, 'stop_leftovers', `Stop ${preview.leftovers.length === 1 ? 'a process' : `${preview.leftovers.length} processes`} left running`, names(preview.leftovers.map(leftoverName)))}
        {/if}
        {#if finish.canKeep}
          {@render step(effective.keep_sessions, true, 'keep_sessions', `Keep a copy of ${preview.sessions.length === 1 ? 'its session' : `${preview.sessions.length} sessions`}`, names(preview.sessions.map((entry) => sessionLabel(entry.title, entry.session_id))))}
        {/if}
        {@render step(
          effective.remove_folder,
          finish.canRemove,
          'remove_folder',
          'Delete the folder permanently',
          preview.folder_stays
            ? preview.folder_stays.replace(/^Skipped because it (now )?/, 'It stays: it ').replace(/^Skipped because /, 'It stays: ')
            : finish.canRemove
              ? `${worktree.measurement_complete ? '' : 'At least '}${formatBytes(worktree.allocated_bytes)}, with its build output and dependencies`
              : 'It stays while a process works in it',
        )}
      </div>
      {#if preview.already_kept > 0}
        <p class="text-meta text-muted-foreground">{preview.already_kept === 1 ? 'Another session already has' : `${preview.already_kept} other sessions already have`} a copy.</p>
      {/if}
    {:else if !finish.error}
      <p class="py-3 text-meta text-muted-foreground" role="status">Looking at what is still running, its sessions and its folder…</p>
    {/if}

    {#if finish.error}<InlineNotice plain variant="destructive" message={finish.error} />{/if}

    <div class="flex justify-end gap-2">
      <Button id="finish-cancel" variant="ghost" size="sm" disabled={finish.finishing} onclick={() => finish.close()}>Cancel</Button>
      <Button variant={effective.remove_folder ? 'destructive' : 'primary'} size="sm" disabled={!preview || !finish.hasWork || finish.finishing} onclick={() => void run()}>
        <LoadingActionContent busy={finish.finishing} busyLabel="Finishing…">Finish</LoadingActionContent>
      </Button>
    </div>
  </Dialog>
{/if}
