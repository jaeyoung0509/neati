<script lang="ts">
  import InlineNotice from './InlineNotice.svelte';
  import { describeError } from '../utils/errors';
  import { untrack } from 'svelte';
  import { awakeStore } from '../stores/awake.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { tauriPickKeepAwakeApplication } from '../utils/tauri';
  import {
    AWAKE_AGENT_OPTIONS,
    awakeRuleSummary,
    selectedAwakeAgents,
    toggleAwakeAgent,
  } from '../utils/awake';
  import type {
    ApplicationIdentity,
    AwakeAgentId,
    AwakeBehavior,
    AwakeRule,
    PowerCondition,
  } from '../models/types';
  import Button from './Button.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import Dialog from './Dialog.svelte';
  import { Check, X } from '@lucide/svelte';
  import SegmentedChoice from './SegmentedChoice.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * Builds or edits one Keep Awake rule. `basic` rules bind a picked
   * application (and optional agents); `advanced` keeps a legacy raw rule raw.
   * The editor owns its draft; the caller only decides when it is open.
   */
  interface Props {
    mode: 'basic' | 'advanced';
    /** The rule being edited, or `null` for a new rule. */
    rule: AwakeRule | null;
    onClose: () => void;
  }

  let { mode: editorMode, rule: editingRule, onClose }: Props = $props();

  // The draft is seeded once from the rule the editor was opened with.
  const initial = untrack(() => editingRule);
  const basic = untrack(() => editorMode === 'basic');
  let editingRuleId = initial?.id ?? null;
  let newApplication = $state<ApplicationIdentity | null>(basic ? initial?.application ?? null : null);
  let selectedAgents = $state<AwakeAgentId[]>(basic && initial ? selectedAwakeAgents(initial) : []);
  let newAppName = $state(initial?.app_name ?? '');
  let newExecutable = $state(initial?.executable_pattern ?? '');
  let newRequiresPattern = $state(initial?.requires_process_pattern ?? '');
  let newBehavior = $state<AwakeBehavior>(initial?.behavior ?? 'prevent_system_sleep');
  let newPowerCondition = $state<PowerCondition>(initial?.power_condition ?? 'ac_power_only');
  let isPickingApp = $state(false);
  let isSavingRule = $state(false);
  let pickerError = $state<string | null>(null);

  function closeRuleEditor() {
    onClose();
  }

  async function pickApplication() {
    if (isPickingApp) return;
    isPickingApp = true;
    pickerError = null;
    try {
      const selection = await tauriPickKeepAwakeApplication();
      if (!selection) return;

      if (editorMode === 'basic') {
        newApplication = {
          display_name: selection.name,
          executable_name: selection.executable_pattern,
          path: selection.path,
        };
      } else {
        // Advanced rules remain explicitly raw. The picker only helps fill the
        // primary legacy fragment and never silently upgrades the rule shape.
        newAppName = selection.name;
        newExecutable = selection.executable_pattern;
      }
    } catch (error: unknown) {
      pickerError = describeError(error);
    } finally {
      isPickingApp = false;
    }
  }


  function isEditorValid(): boolean {
    if (editorMode === 'basic') return newApplication !== null;
    return Boolean(newAppName.trim() && newExecutable.trim());
  }

  async function saveRule() {
    if (isSavingRule || awakeStore.isLoading || !isEditorValid()) return;
    isSavingRule = true;
    pickerError = null;
    const existing = editingRule;
    const id = editingRuleId ?? `rule.${Date.now()}`;
    const enabled = existing?.enabled ?? false;
    const rule: AwakeRule = editorMode === 'basic'
      ? {
          id,
          app_name: newApplication?.display_name.trim() ?? '',
          executable_pattern: newApplication?.executable_name.trim() ?? '',
          requires_process_pattern: null,
          application: newApplication,
          agent_ids: [...selectedAgents],
          behavior: newBehavior,
          power_condition: newPowerCondition,
          enabled,
        }
      : {
          id,
          app_name: newAppName.trim(),
          executable_pattern: newExecutable.trim(),
          requires_process_pattern: newRequiresPattern.trim() || null,
          application: null,
          agent_ids: [],
          behavior: newBehavior,
          power_condition: newPowerCondition,
          enabled,
        };

    try {
      const saved = editingRuleId
        ? await awakeStore.updateRule(rule)
        : await awakeStore.addRule(rule);
      if (!saved) {
        pickerError = settingsStore.error ?? 'Could not save the rule. Please try again.';
        return;
      }
      closeRuleEditor();
    } catch (error: unknown) {
      pickerError = describeError(error);
    } finally {
      isSavingRule = false;
    }
  }

</script>

<Dialog
  onCancel={() => { if (!isSavingRule) closeRuleEditor(); }} initialFocus="#rule-editor-title"
  aria-labelledby="rule-editor-title"
  size="xl"
  >
    <div class="flex items-start justify-between gap-3">
      <div>
        <h2 id="rule-editor-title" tabindex="-1" class="text-title outline-none">{editorMode === 'basic' ? 'Keep awake while an app runs' : 'Rule by process name'}</h2>
        <p class="mt-1 text-meta text-muted-foreground">{editorMode === 'basic' ? 'neati holds this Mac awake only while everything you choose here is true.' : 'Use raw process fragments only for custom or older rules.'}</p>
      </div>
      <button type="button" onclick={closeRuleEditor} disabled={isSavingRule} class="h-8 w-8 rounded-lg text-muted-foreground hover:bg-secondary hover:text-foreground disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" title="Close rule editor" aria-label="Close rule editor">
        <X size={16} class="mx-auto" aria-hidden="true" />
      </button>
    </div>

    {#if editorMode === 'basic'}
      <div class="space-y-5 pt-5">
        <fieldset class="space-y-2">
          <legend class="text-body">While this app is open</legend>
          <div class="inset-surface flex items-center gap-3 p-3">
            {#if newApplication}<ToolLogo names={[newApplication.display_name]} size={28} />{/if}
            <div class="min-w-0 flex-1">
              <p class="truncate">{newApplication ? newApplication.display_name : 'No app chosen yet'}</p>
              <p class="truncate text-meta text-muted-foreground" title={newApplication?.path}>{newApplication ? newApplication.path : 'Cancelling leaves the rule unchanged.'}</p>
            </div>
            <Button variant="secondary" size="sm" onclick={() => void pickApplication()} disabled={isPickingApp}>{isPickingApp ? 'Opening Applications…' : newApplication ? 'Change…' : 'Choose app…'}</Button>
          </div>
        </fieldset>

        <fieldset class="space-y-2">
          <legend class="text-body">And one of these agents is working <span class="text-muted-foreground">(optional)</span></legend>
          <p class="text-meta text-muted-foreground">Leave empty to go by the app alone.</p>
          <div class="grid grid-cols-1 gap-2 sm:grid-cols-2" role="group" aria-label="Known Keep Awake agents">
            {#each AWAKE_AGENT_OPTIONS as agent}
              {@const selected = selectedAgents.includes(agent.id)}
              <button type="button" aria-pressed={selected} title={agent.hint} onclick={() => (selectedAgents = toggleAwakeAgent(selectedAgents, agent.id))} class="flex h-10 items-center gap-2.5 rounded-lg px-3 text-left transition-colors duration-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {selected ? 'bg-foreground/[0.08]' : 'text-muted-foreground hover:bg-foreground/[0.04] hover:text-foreground'}">
                <ToolLogo names={[agent.label]} size={18} />
                <span class="min-w-0 flex-1 truncate">{agent.label}</span>
                {#if selected}<Check size={14} strokeWidth={1.8} aria-hidden="true" />{/if}
              </button>
            {/each}
          </div>
        </fieldset>

        <fieldset class="space-y-2">
          <legend class="text-body">Power</legend>
          <SegmentedChoice label="Power" bind:value={newPowerCondition} options={[{ value: 'ac_power_only', label: 'Only when plugged in' }, { value: 'always', label: 'On battery too' }]} />
          <p class="text-meta text-muted-foreground">{newPowerCondition === 'ac_power_only' ? 'If the power source is unknown, the rule waits.' : 'This can drain the battery while you are away.'}</p>
        </fieldset>

        <fieldset class="space-y-2">
          <legend class="text-body">What stays awake</legend>
          <SegmentedChoice label="What stays awake" bind:value={newBehavior} options={[{ value: 'prevent_system_sleep', label: 'Mac only' }, { value: 'keep_display_awake', label: 'Mac and display' }]} />
        </fieldset>

        {#if newApplication}
          <div aria-live="polite">
            <p>{awakeRuleSummary({ id: 'preview', app_name: newApplication.display_name, executable_pattern: newApplication.executable_name, requires_process_pattern: null, application: newApplication, agent_ids: selectedAgents, behavior: newBehavior, power_condition: newPowerCondition, enabled: false })}</p>
            <p class="mt-0.5 text-meta text-muted-foreground">New rules are saved off. Turn it on when you are happy with it.</p>
          </div>
        {/if}
      </div>
    {:else}
      <div class="space-y-4 pt-5">
        <p class="text-meta text-muted-foreground">This looks at process names, executable paths and command lines. A rule for an app is safer when the app is one neati knows.</p>
        <div class="space-y-1.5"><label for="legacy-app-name" class="text-meta text-muted-foreground">Rule name</label><input id="legacy-app-name" type="text" bind:value={newAppName} placeholder="e.g. Blender render" class="h-9 w-full field px-3 text-meta" /></div>
        <div class="space-y-1.5"><label for="legacy-primary" class="text-meta text-muted-foreground">Executable fragments</label><input id="legacy-primary" type="text" bind:value={newExecutable} placeholder="custom process fragment" class="h-9 w-full field px-3 font-mono text-meta" /></div>
        <div class="space-y-1.5"><label for="legacy-required" class="text-meta text-muted-foreground">Also require process (optional)</label><input id="legacy-required" type="text" bind:value={newRequiresPattern} placeholder="secondary fragment or pipe-separated OR values" class="h-9 w-full field px-3 font-mono text-meta" /></div>
        <div class="flex flex-wrap gap-2">
          <SegmentedChoice label="Power" bind:value={newPowerCondition} options={[{ value: 'ac_power_only', label: 'Only when plugged in' }, { value: 'always', label: 'On battery too' }]} />
          <SegmentedChoice label="What stays awake" bind:value={newBehavior} options={[{ value: 'prevent_system_sleep', label: 'Mac only' }, { value: 'keep_display_awake', label: 'Mac and display' }]} />
        </div>
      </div>
    {/if}

    {#if pickerError}
      <InlineNotice plain variant="destructive" message={pickerError} class="mt-4" />
    {/if}

    <div class="flex justify-end gap-2 mt-6">
      <Button variant="ghost" size="sm" onclick={closeRuleEditor} disabled={isSavingRule}>Cancel</Button>
      <!-- Another Keep Awake change must finish before this one is saved (#491). -->
      <Button variant="primary" size="sm" onclick={() => void saveRule()} disabled={!isEditorValid() || isSavingRule || awakeStore.isLoading} aria-busy={isSavingRule}>
        <LoadingActionContent busy={isSavingRule} busyLabel="Saving…">{editingRuleId ? 'Save changes' : 'Save rule'}</LoadingActionContent>
      </Button>
    </div>
</Dialog>
