<script lang="ts">
  import type { CleanupQuitPreview } from '../models/types';
  import ConfirmDialog from './ConfirmDialog.svelte';
  let { preview, busy, progress, onConfirm, onCancel }: {
    preview: CleanupQuitPreview; busy: boolean; progress: string;
    onConfirm: () => void; onCancel: () => void;
  } = $props();
</script>

<ConfirmDialog
  crew="dusty" title="Quit these apps first?"
  detail="Their caches can only be cleaned while they are closed, so save your work. neati then looks again and shows what it found before cleaning."
  items={preview.apps.map((app) => ({ id: app.lease_id, name: app.name, logo: app.name, app: true }))} itemsLabel="Apps to quit"
  confirmLabel="Quit and look" confirmDisabled={preview.apps.length === 0}
  {busy} busyLabel={progress || 'Quitting…'} stopLabel="Stop" {onCancel} {onConfirm}
>
  {#if preview.unavailable.length > 0}
    <p class="text-muted-foreground">neati can’t quit {preview.unavailable.join(', ')}. Close {preview.unavailable.length === 1 ? 'it' : 'them'} yourself, then scan again.</p>
  {/if}
  {#if busy}<p class="text-muted-foreground">Stop skips the next step. Apps already asked to quit may close.</p>{/if}
</ConfirmDialog>
