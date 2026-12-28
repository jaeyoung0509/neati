<script lang="ts">
  import type { CleanupQuitPreview } from '../models/types';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import ToolLogo from './ToolLogo.svelte';
  let { preview, busy, progress, onConfirm, onCancel }: {
    preview: CleanupQuitPreview; busy: boolean; progress: string;
    onConfirm: () => void; onCancel: () => void;
  } = $props();
  const id = $props.id();
</script>

<Dialog {onCancel} aria-labelledby={id + '-title'} aria-describedby={id + '-description'}>
  <h2 id={id + '-title'} class="text-title">Quit these apps first?</h2>
  <p id={id + '-description'} class="mt-2 text-body text-muted-foreground">
    Their caches can only be cleaned while they are closed. Save your work: each app is asked to quit, then neati scans again and shows what it found before cleaning.
  </p>
  <ul class="rows my-4 border-y border-border">
    {#each preview.apps as app (app.lease_id)}<li class="row"><ToolLogo names={[app.name]} size={20} />{app.name}</li>{/each}
  </ul>
  {#if preview.unavailable.length > 0}
    <p class="text-meta text-muted-foreground">neati can’t quit {preview.unavailable.join(', ')}. Close {preview.unavailable.length === 1 ? 'it' : 'them'} yourself, then scan again.</p>
  {/if}
  {#if progress}<p role="status" class="mt-3 text-body">{progress}</p>{/if}
  {#if busy}<p class="mt-2 text-meta text-muted-foreground">Cancel stops the next step. Apps already asked to quit may close.</p>{/if}
  <div class="mt-5 flex justify-end gap-2">
    <Button variant="ghost" onclick={onCancel}>{busy ? 'Stop after current step' : 'Cancel'}</Button>
    <Button disabled={busy || preview.apps.length === 0} onclick={onConfirm}>Quit and check caches</Button>
  </div>
</Dialog>
