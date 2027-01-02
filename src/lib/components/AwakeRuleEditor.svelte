<script lang="ts">
  import { untrack } from 'svelte';
  import type { AwakeRule } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { awakeRuleName, namesPrograms } from '../utils/awake';
  import { describeError } from '../utils/errors';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';

  /**
   * For what is not an app: a rule that looks for a process by name. It stays
   * a raw rule; battery and display are changed in the list, like for an app.
   */
  interface Props {
    /** The rule being edited, or `null` for a new one. */
    rule: AwakeRule | null;
    onClose: () => void;
  }

  let { rule, onClose }: Props = $props();

  // The draft is seeded once from the rule the editor was opened with.
  const initial = untrack(() => rule);
  let name = $state(initial ? awakeRuleName(initial) : '');
  let pattern = $state(initial?.executable_pattern ?? '');
  let alsoNeeds = $state(initial?.requires_process_pattern ?? '');
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let valid = $derived(Boolean(name.trim() && pattern.trim()));
  let wanted = $derived({ executable_pattern: pattern.trim(), requires_process_pattern: alsoNeeds.trim() || null });
  let whole = $derived(initial !== null && namesPrograms({ id: initial.id, ...wanted }));

  async function save() {
    if (saving || !valid) return;
    saving = true;
    problem = null;
    // A name that was not changed stays as it is stored, which is not always what is shown.
    const app_name = initial && name.trim() === awakeRuleName(initial) ? initial.app_name : name.trim();
    const draft = { app_name, ...wanted };
    try {
      const saved = initial ? await awakeStore.updateRule({ ...initial, ...draft }) : await awakeStore.addRule(draft);
      if (saved) onClose();
      else problem = settingsStore.error ?? 'It was not saved. Try again.';
    } catch (error: unknown) {
      problem = describeError(error);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog onCancel={() => { if (!saving) onClose(); }} initialFocus="#process-name" aria-labelledby="rule-editor-title" size="md">
  <form onsubmit={(event) => { event.preventDefault(); void save(); }}>
    <h2 id="rule-editor-title" class="text-title">{initial ? 'Edit process name' : 'Add by process name'}</h2>
    <p class="mt-1 text-meta text-pretty text-muted-foreground">{initial ? 'Stays' : 'For a script or tool without an app. This Mac stays'} awake while {whole ? 'a program with this name runs' : 'a process has this in its name or command'}.</p>
    <div class="space-y-4 pt-5">
      <div class="space-y-1.5"><label for="process-name" class="text-meta text-muted-foreground">Name in the list</label><input id="process-name" type="text" bind:value={name} placeholder="Nightly build" class="h-9 w-full field px-3" /></div>
      <div class="space-y-1.5"><label for="process-pattern" class="text-meta text-muted-foreground">Process to look for</label><input id="process-pattern" type="text" bind:value={pattern} placeholder="cargo" class="h-9 w-full field px-3" /></div>
      <div class="space-y-1.5"><label for="process-also" class="text-meta text-muted-foreground">Only together with (optional)</label><input id="process-also" type="text" bind:value={alsoNeeds} placeholder="rustc" aria-describedby="process-also-help" class="h-9 w-full field px-3" /><p id="process-also-help" class="text-meta text-muted-foreground">Put | between names to accept any of them.</p></div>
    </div>
    {#if problem}<InlineNotice plain variant="destructive" message={problem} class="mt-4" />{/if}
    <div class="mt-6 flex justify-end gap-2">
      <Button variant="ghost" size="sm" onclick={() => { if (!saving) onClose(); }} aria-disabled={saving}>Cancel</Button>
      <Button type="submit" variant="primary" size="sm" disabled={!valid} aria-busy={saving}>
        <LoadingActionContent busy={saving} busyLabel="Saving…">{initial ? 'Save' : 'Add'}</LoadingActionContent>
      </Button>
    </div>
  </form>
</Dialog>
