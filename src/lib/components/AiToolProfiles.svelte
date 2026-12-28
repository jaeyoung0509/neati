<script lang="ts">
  import InlineNotice from './InlineNotice.svelte';
  import Select from './Select.svelte';
  import { onMount } from 'svelte';
  import type { AiProfileTool, AiToolProfile, AiToolProfileSuggestion } from '../models/types';
  import { settingsStore } from '../stores/settings.svelte';
  import { usageStore } from '../stores/usage.svelte';
  import { tauriSuggestAiToolProfiles } from '../utils/tauri';
  import {
    AI_PROFILE_TOOLS,
    MAX_AI_TOOL_PROFILES,
    aiProfileToolLabel,
    hasProfile,
    profileFolderName,
  } from '../utils/aiToolProfiles';
  import Button from './Button.svelte';

  /** The backend refuses a longer name. */
  const MAX_LABEL = 24;
  const id = $props.id();
  let profiles = $derived(settingsStore.settings.ai_tool_profiles ?? []);
  let suggestions = $state<AiToolProfileSuggestion[]>([]);
  let tool = $state<AiProfileTool>('claude');
  let path = $state('');
  let label = $state('');
  let busy = $state(false);
  let error = $state('');
  let atLimit = $derived(profiles.length >= MAX_AI_TOOL_PROFILES);
  let openSuggestions = $derived(suggestions.filter((suggestion) => !hasProfile(profiles, suggestion)));

  async function loadSuggestions() {
    try {
      suggestions = await tauriSuggestAiToolProfiles();
    } catch {
      // Suggestions are a convenience; the manual field still works.
      suggestions = [];
    }
  }
  onMount(() => { void loadSuggestions(); });

  /** The backend validates the folder; a refusal keeps the previous list. */
  async function save(next: AiToolProfile[]): Promise<boolean> {
    busy = true;
    error = '';
    const saved = await settingsStore.save({ ai_tool_profiles: next });
    busy = false;
    if (!saved) {
      error = settingsStore.error ?? 'The profile could not be saved.';
      settingsStore.error = null;
    } else {
      // The list of accounts changed, so the last snapshot no longer answers for it.
      void usageStore.refresh(true);
    }
    return saved;
  }

  async function add(candidate: AiToolProfile) {
    const named = candidate.label?.trim();
    const trimmed: AiToolProfile = { tool: candidate.tool, path: candidate.path.trim(), ...(named ? { label: named } : {}) };
    if (!trimmed.path || atLimit || hasProfile(profiles, trimmed)) return;
    if (await save([...profiles, trimmed])) { path = ''; label = ''; }
  }

  async function remove(target: AiToolProfile) {
    await save(profiles.filter((profile) => !(profile.tool === target.tool && profile.path === target.path)));
  }

  async function rename(target: AiToolProfile, value: string) {
    const next = value.trim();
    if (next === (target.label ?? '')) return;
    await save(profiles.map((profile) => profile === target ? { tool: profile.tool, path: profile.path, ...(next ? { label: next } : {}) } : profile));
  }
</script>

<div class="space-y-3 text-meta" data-ai-tool-profiles>
  <p class="text-muted-foreground">
    Using Claude Code or Codex with more than one account? Add each account's configuration folder and Usage shows them all together. neati asks the tool itself and never reads its credentials. The folders' caches and logs are measured for review and never cleaned automatically.
  </p>

  {#if profiles.length > 0}
    <ul class="divide-y divide-border inset-surface">
      {#each profiles as profile (profile.tool + ':' + profile.path)}
        <li class="flex items-center justify-between gap-3 px-3 py-2">
          <div class="min-w-0">
            <div class="flex items-center gap-2 text-foreground">
              <span class="shrink-0">{aiProfileToolLabel(profile.tool)}</span>
              <input
                type="text"
                value={profile.label ?? ''}
                maxlength={MAX_LABEL}
                disabled={busy}
                placeholder={profileFolderName(profile.path)}
                aria-label={`Name of ${aiProfileToolLabel(profile.tool)} account ${profileFolderName(profile.path)}`}
                autocomplete="off"
                class="h-7 w-40 field px-2 text-meta"
                onchange={(event) => void rename(profile, event.currentTarget.value)}
              />
            </div>
            <div class="truncate text-caption text-muted-foreground" title={profile.path}>{profile.path}</div>
          </div>
          <Button size="sm" variant="ghost" disabled={busy} aria-label={`Remove ${aiProfileToolLabel(profile.tool)} profile ${profileFolderName(profile.path)}`} onclick={() => void remove(profile)}>Remove</Button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if openSuggestions.length > 0 && !atLimit}
    <div class="space-y-2 inset-surface p-3">
      <div class="text-body text-foreground">Folders that look like another account</div>
      <ul class="space-y-1">
        {#each openSuggestions as suggestion (suggestion.tool + ':' + suggestion.path)}
          <li class="flex items-center justify-between gap-3">
            <span class="min-w-0 truncate"><span class="text-foreground">{aiProfileToolLabel(suggestion.tool)}</span> <span class="text-caption text-muted-foreground">{suggestion.path}</span></span>
            <Button size="sm" variant="outline" disabled={busy} aria-label={`Add ${suggestion.path}`} onclick={() => void add(suggestion)}>Add</Button>
          </li>
        {/each}
      </ul>
      <p class="text-caption text-muted-foreground">Suggested by folder name only. Nothing inside is read until you add it.</p>
    </div>
  {/if}

  <form class="flex flex-wrap items-end gap-2" onsubmit={(event) => { event.preventDefault(); void add({ tool, path, label }); }}>
    <div class="space-y-1">
      <label class="block text-muted-foreground" for={id + '-tool'}>Tool</label>
      <Select id={id + '-tool'} bind:value={tool} disabled={busy || atLimit} options={AI_PROFILE_TOOLS.map((option) => ({ value: option.id, label: option.label }))} />
    </div>
    <label class="space-y-1" for={id + '-label'}>
      <span class="block text-muted-foreground">Name</span>
      <input id={id + '-label'} type="text" bind:value={label} maxlength={MAX_LABEL} disabled={busy || atLimit} placeholder="Work" autocomplete="off" class="h-8 w-28 field px-2 text-meta" />
    </label>
    <label class="min-w-0 flex-1 space-y-1" for={id + '-path'}>
      <span class="block text-muted-foreground">Configuration folder (full path)</span>
      <input
        id={id + '-path'}
        type="text"
        bind:value={path}
        disabled={busy || atLimit}
        placeholder="/Users/you/.claude-work"
        autocomplete="off"
        spellcheck="false"
        class="h-8 w-full field px-2 text-meta"
      />
    </label>
    <Button type="submit" size="sm" disabled={busy || atLimit || path.trim().length === 0}>{busy ? 'Saving…' : 'Add account'}</Button>
  </form>

  {#if atLimit}<p class="text-muted-foreground">{MAX_AI_TOOL_PROFILES} extra accounts is the limit. Remove one to add another.</p>{/if}
  {#if error}<InlineNotice plain variant="destructive" message={error} />{/if}
  <p class="text-caption text-muted-foreground">It must be a real folder inside your home folder that you signed in with.</p>
</div>
