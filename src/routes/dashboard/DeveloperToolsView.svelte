<script lang="ts">
  import { onMount } from 'svelte';
  import type { ClaudeVersion, ToolUpdate } from '../../lib/models/types';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import { developerToolsStore as tools, type ToolQuestion } from '../../lib/stores/developerTools.svelte';
  import { claudeVersionFacts, toolchainFacts, toolchainName } from '../../lib/utils/developerTools';
  import { countLabel, formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { RotateCw } from '@lucide/svelte';

  /** Command-line tools with a newer version, and the Rust (#614) and Claude Code (#635) versions here. */
  onMount(() => {
    void tools.loadToolchains();
    void tools.loadClaudeVersions();
  });

  let mine = $derived(tools.report?.updates.filter((tool) => tool.asked_for) ?? []);
  let others = $derived(tools.report?.updates.filter((tool) => !tool.asked_for) ?? []);
  let unneeded = $derived(tools.report?.unneeded ?? null);
  let unneededBytes = $derived(unneeded?.tools.reduce((sum, tool) => sum + tool.bytes, 0) ?? 0);
  let oldClaude = $derived(tools.claudeVersions.filter((one) => one.used_by === 'free'));
  const total = (versions: ClaudeVersion[]) => formatBytes(versions.reduce((sum, one) => sum + one.bytes, 0));
  let failed = $derived(Object.keys(tools.failures).length);
  let title = $derived(
    tools.checking ? 'Asking Homebrew'
      : tools.updating ? `Updating ${tools.updating.tool.name}`
      : !tools.report ? 'Are your command-line tools up to date?'
      : !tools.report.homebrew ? 'Homebrew is not on this Mac'
      : mine.length > 0 ? `${mine.length} of your tools ${mine.length === 1 ? 'has' : 'have'} an update`
      : 'Your tools are up to date',
  );

  let asker: HTMLElement | null = null;
  function ask(event: MouseEvent, question: ToolQuestion) {
    asker = event.currentTarget as HTMLElement;
    tools.ask(question);
  }
  const versions = (tool: ToolUpdate) => `${tool.installed} → ${tool.newer}`;
  /** Homebrew calls a tool from somebody else's list `owner/tap/tool`. */
  const commandOf = (tool: ToolUpdate) => tool.name.split('/').at(-1);
</script>

{#snippet toolRow(tool: ToolUpdate)}
  <li class="row min-h-[56px]">
    <ToolLogo names={[commandOf(tool)]} command size={24} />
    <div class="min-w-0 flex-1">
      <p class="truncate">{tool.name}</p>
      <p class="truncate text-meta tabular-nums text-muted-foreground" title={versions(tool)}>{versions(tool)}</p>
      {#if tools.failures[tool.id]}<p class="text-meta text-destructive" role="alert">{tools.failures[tool.id]}</p>{/if}
    </div>
    <Button variant="secondary" size="sm" disabled={tools.busy} aria-label={`Update ${tool.name}`} onclick={(event) => ask(event, { kind: 'update', tools: [tool] })}>
      <LoadingActionContent busy={tools.updating?.tool.id === tool.id} busyLabel="Updating…">Update</LoadingActionContent>
    </Button>
  </li>
{/snippet}

<div class="space-y-8">
  <PageHeader
    {title}
    subtitle={tools.report ? undefined : 'neati asks Homebrew for its current list and changes nothing yet.'}
    working={tools.checking || tools.updating !== null}
  >
    {#snippet actions()}
      {#if tools.checkedAt && !tools.busy}<span class="text-meta text-muted-foreground">Checked {formatTimeAgo(tools.checkedAt).toLowerCase()}</span>{/if}
      <Button variant={tools.report ? 'ghost' : 'primary'} size="sm" disabled={tools.busy} onclick={() => void tools.check()}>
        <LoadingActionContent busy={tools.checking} busyLabel="Checking…">
          {#if tools.report}<RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />{/if}<span>{tools.report ? 'Check again' : 'Check for updates'}</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if tools.error}<InlineNotice variant="destructive" message={tools.error} onDismiss={() => (tools.error = null)} />{/if}
  {#if tools.report?.homebrew && !tools.report.refreshed}
    <InlineNotice variant="warning" title="Homebrew could not refresh its list" message="These are the versions it knew before. Check again when you are online." />
  {/if}
  {#if tools.updating}
    <div class="row border-y border-border" role="status">
      <p class="min-w-0 flex-1 text-meta text-muted-foreground">{tools.updating.of > 1 ? `${tools.updating.at} of ${tools.updating.of}. ` : ''}Homebrew downloads and replaces it. Some tools take minutes.</p>
      {#if tools.updating.at < tools.updating.of}
        <Button variant="outline" size="sm" disabled={tools.stopping} onclick={() => tools.stop()}>{tools.stopping ? 'Stopping after this one…' : 'Stop after this one'}</Button>
      {/if}
    </div>
  {:else if tools.updated > 0 || failed > 0}
    <InlineNotice
      variant={failed > 0 ? 'warning' : 'success'}
      message={`${countLabel(tools.updated, 'tool')} updated${failed > 0 ? `, ${failed} not. The reason is beside each one` : ''}.`}
      onDismiss={() => { tools.updated = 0; tools.failures = {}; }}
    />
  {/if}

  {#if tools.report?.homebrew}
    <section class="space-y-4" aria-label="Command-line tools">
      {#if mine.length > 0}
        <div class="flex items-center justify-between gap-3">
          <h2 class="text-meta text-muted-foreground">You installed these</h2>
          {#if mine.length > 1}<Button size="sm" disabled={tools.busy} onclick={(event) => ask(event, { kind: 'update', tools: mine })}>Update all {mine.length}</Button>{/if}
        </div>
        <ul class="rows border-y border-border" aria-label="Tools with an update">
          {#each mine as tool (tool.id)}{@render toolRow(tool)}{/each}
        </ul>
      {/if}
      {#if others.length > 0}
        <details>
          <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
            Parts they use <span class="ml-1 text-meta tabular-nums text-muted-foreground">{others.length}</span>
          </summary>
          <div class="row">
            <p class="min-w-0 flex-1 text-meta text-muted-foreground">Homebrew updates a part when a tool needs the newer one.</p>
            <Button variant="outline" size="sm" disabled={tools.busy} onclick={(event) => ask(event, { kind: 'update', tools: others })}>Update these too</Button>
          </div>
          <ul class="rows border-y border-border">{#each others as tool (tool.id)}{@render toolRow(tool)}{/each}</ul>
        </details>
      {/if}
      {#if unneeded}
        <div class="row border-t border-border">
          <p class="min-w-0 flex-1">
            {countLabel(unneeded.tools.length, 'part')} nothing needs any more
            <span class="block truncate text-meta text-muted-foreground">{unneeded.tools.map((tool) => tool.name).join(', ')}</span>
          </p>
          <span class="shrink-0 tabular-nums"><AnimatedValue value={formatBytes(unneededBytes)} /></span>
          <Button variant="outline" size="sm" disabled={tools.busy} onclick={(event) => ask(event, { kind: 'unneeded', list: unneeded })}>Remove…</Button>
        </div>
      {/if}
      {#if tools.report.pinned > 0}<p class="text-meta text-muted-foreground">{tools.report.pinned} pinned by you {tools.report.pinned === 1 ? 'stays' : 'stay'} as {tools.report.pinned === 1 ? 'it is' : 'they are'}.</p>{/if}
    </section>
  {/if}

  {#if tools.toolchainsError}
    <InlineNotice variant="warning" message={tools.toolchainsError} />
  {:else if tools.toolchains && tools.toolchains.length > 0}
    <section class="space-y-3" aria-label="Rust versions">
      <h2 class="text-meta text-muted-foreground">Rust versions</h2>
      <ul class="rows border-y border-border">
        {#each tools.toolchains as toolchain (toolchain.id)}
          <li class="row min-h-[56px]">
            <ToolLogo names={['rust']} size={24} />
            <div class="min-w-0 flex-1">
              <p class="truncate" title={toolchain.name}>{toolchainName(toolchain.name)}</p>
              <p class="truncate text-meta text-muted-foreground">{toolchainFacts(toolchain)}</p>
            </div>
            {#if toolchain.bytes > 0}<span class="shrink-0 tabular-nums">{formatBytes(toolchain.bytes)}</span>{/if}
            {#if toolchain.used_by.kind === 'free'}
              <Button variant="outline" size="sm" disabled={tools.busy} aria-label={`Remove Rust ${toolchainName(toolchain.name)}`} onclick={(event) => ask(event, { kind: 'toolchain', toolchain })}>Remove…</Button>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if tools.claudeVersions.length > 0}
    <section class="space-y-3" aria-label="Claude Code versions">
      <div class="flex items-center justify-between gap-3">
        <h2 class="text-meta text-muted-foreground">Claude Code versions</h2>
        {#if oldClaude.length > 1}<Button variant="outline" size="sm" disabled={tools.busy} onclick={(event) => ask(event, { kind: 'claude', versions: oldClaude })}>Remove {oldClaude.length} old versions…</Button>{/if}
      </div>
      <ul class="rows border-y border-border">
        {#each tools.claudeVersions as one (one.id)}
          <li class="row min-h-[56px]">
            <ToolLogo names={['claude']} size={24} />
            <div class="min-w-0 flex-1">
              <p class="truncate tabular-nums">{one.version}</p>
              <p class="truncate text-meta text-muted-foreground">{claudeVersionFacts(one.used_by)}</p>
            </div>
            {#if one.bytes > 0}<span class="shrink-0 tabular-nums">{formatBytes(one.bytes)}</span>{/if}
            {#if one.used_by === 'free'}
              <Button variant="outline" size="sm" disabled={tools.busy} aria-label={`Remove Claude Code ${one.version}`} onclick={(event) => ask(event, { kind: 'claude', versions: [one] })}>Remove…</Button>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</div>

{#if tools.asked?.kind === 'update'}
  {@const asked = tools.asked.tools}
  <ConfirmDialog
    title={asked.length === 1 ? `Update ${asked[0].name}?` : `Update ${asked.length} tools?`}
    detail="Homebrew replaces the old version and deletes it. What a tool shares with others can be updated along."
    items={asked.map((tool) => ({ id: tool.id, name: tool.name, detail: versions(tool), logo: tool.name }))}
    itemsLabel="Tools to update" confirmLabel="Update"
    returnFocusTarget={() => asker} onCancel={() => tools.dismiss()} onConfirm={() => void tools.confirm()}
  />
{:else if tools.asked?.kind === 'unneeded'}
  {@const list = tools.asked.list}
  <ConfirmDialog
    title={`Remove ${list.tools.length} unneeded ${list.tools.length === 1 ? 'part' : 'parts'}?`}
    detail="Homebrew deletes them permanently. No Homebrew tool needs them, but something you built yourself might. They can be installed again."
    items={list.tools.map((tool) => ({ id: tool.name, name: tool.name, size: formatBytes(tool.bytes), logo: tool.name }))}
    itemsLabel="Parts to remove" confirmLabel="Remove" tone="destructive"
    busy={tools.removing} busyLabel="Homebrew is removing them…" error={tools.askedError}
    returnFocusTarget={() => asker} onCancel={() => tools.dismiss()} onConfirm={() => void tools.confirm()}
  />
{:else if tools.asked?.kind === 'toolchain'}
  {@const toolchain = tools.asked.toolchain}
  <ConfirmDialog
    title={`Remove Rust ${toolchainName(toolchain.name)}?`}
    detail={`rustup deletes this version permanently, ${formatBytes(toolchain.bytes)}. A project that asks for it later downloads it again.`}
    confirmLabel="Remove" tone="destructive"
    busy={tools.removing} busyLabel="rustup is removing it…" error={tools.askedError}
    returnFocusTarget={() => asker} onCancel={() => tools.dismiss()} onConfirm={() => void tools.confirm()}
  />
{:else if tools.asked?.kind === 'claude'}
  {@const old = tools.asked.versions}
  <ConfirmDialog
    title={old.length === 1 ? `Remove Claude Code ${old[0].version}?` : `Remove ${old.length} old Claude Code versions?`}
    detail={`Deleted permanently, ${total(old)}. The version you use, your conversations and your settings stay.`}
    items={old.length > 1 ? old.map((one) => ({ id: one.id, name: one.version, size: formatBytes(one.bytes), logo: 'claude' })) : undefined}
    itemsLabel="Versions to remove" confirmLabel="Remove" tone="destructive"
    busy={tools.removing} busyLabel="Removing…" error={tools.askedError}
    returnFocusTarget={() => asker} onCancel={() => tools.dismiss()} onConfirm={() => void tools.confirm()}
  />
{/if}
