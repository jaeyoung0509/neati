<script lang="ts">
  import { onMount } from 'svelte';
  import { Archive, RotateCw, Trash2, X } from '@lucide/svelte';
  import { agentSessionsStore as sessions } from '../../lib/stores/agentSessions.svelte';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { formatTimeAgo } from '../../lib/utils/format';
  import {
    SESSION_TOOL_LABELS,
    bundleSummary,
    deleteConsequence,
    findingLines,
    folderStateLabel,
    keepSummary,
    sessionIssueLabel,
    leavesLine,
    retentionLine,
    sessionLabel,
  } from '../../lib/utils/agentSessions';
  import Badge from '../../lib/components/Badge.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ByteValue from '../../lib/components/ByteValue.svelte';
  import Checkbox from '../../lib/components/Checkbox.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import CrewHead from '../../lib/components/CrewHead.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';

  /**
   * Agent sessions (#508, #509, #588): Claude Code and Codex sessions by
   * project, when the tool deletes them, copies that outlive that, bundles
   * for another Mac, and deleting one named session.
   */
  let acknowledged = $state(false);

  /** Rows a project shows at first; the newest are what people look for. */
  const FIRST_ROWS = 8;
  /** Projects whose older sessions are shown too. */
  let opened = $state<string[]>([]);

  onMount(() => {
    void sessions.load();
  });

  let inventory = $derived(sessions.inventory);
  let projects = $derived(inventory?.projects ?? []);
  let reading = $derived(sessions.reading);
  let busy = $derived(sessions.exportStep === 'preparing' || sessions.exportStep === 'writing' || sessions.importStep === 'importing' || sessions.keeping || sessions.deleting);
  let selectedCount = $derived(sessions.selected.length);
  let anyTool = $derived(inventory?.tools.some((tool) => tool.present) ?? false);
  let findings = $derived(sessions.exportPreview?.findings ?? []);
  let missingProjects = $derived(sessions.bundle?.projects.filter((project) => project.folder === 'missing') ?? []);
  let keptFiles = $derived(sessions.bundle?.sessions.reduce((sum, entry) => sum + entry.existing_files, 0) ?? 0);

  let total = $derived(projects.reduce((sum, project) => sum + project.sessions.length, 0));
  let presentTools = $derived(inventory?.tools.filter((tool) => tool.present) ?? []);
  let soon = $derived(sessions.leavingSoon);
  let soonKeys = $derived(new Set(soon.map((entry) => entry.key)));
  let title = $derived(
    soon.length > 0
      ? `${soon.length} ${soon.length === 1 ? 'session goes' : 'sessions go'} this week`
      : total > 0 ? `${total} agent ${total === 1 ? 'session' : 'sessions'}` : 'Sessions',
  );
  let retention = $derived(retentionLine(presentTools));

  function projectKeys(index: number): string[] {
    return projects[index]?.sessions.map((entry) => entry.key) ?? [];
  }

  function projectSelection(index: number): { checked: boolean; indeterminate: boolean } {
    const keys = projectKeys(index);
    const chosen = keys.filter((key) => sessions.isSelected(key)).length;
    return { checked: chosen > 0 && chosen === keys.length, indeterminate: chosen > 0 && chosen < keys.length };
  }

  function openExport() {
    acknowledged = false;
    void sessions.prepareExport();
  }
</script>

<div class="space-y-6">
  <CrewHead {title} detail={soon.length > 0 ? `${retention} A copy stays.` : retention} crew={['twig']} working={busy || (reading && !inventory)}>
    {#snippet actions()}
      {#if soon.length > 0}
        <Button size="lg" disabled={busy} onclick={() => void sessions.keep(soon.map((entry) => entry.key))}>
          <LoadingActionContent busy={sessions.keeping} busyLabel="Copying…">Keep {soon.length === 1 ? 'a copy' : `copies of ${soon.length}`}</LoadingActionContent>
        </Button>
      {/if}
    {/snippet}
    {#snippet tools()}
      <Button variant="ghost" size="sm" disabled={sessions.importStep !== 'idle' || busy} onclick={() => void sessions.openBundle()}>
        <LoadingActionContent busy={sessions.importStep === 'opening'} busyLabel="Verifying…">Import bundle…</LoadingActionContent>
      </Button>
      <Button variant="ghost" size="sm" disabled={reading} onclick={() => void sessions.load()} aria-label="Read sessions again" title="Read sessions again">
        <LoadingActionContent busy={reading} busyLabel="Reading…">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </CrewHead>

  {#if presentTools.length > 0}
    <p class="flex flex-wrap gap-x-5 gap-y-1 text-meta text-muted-foreground" aria-label="Totals per tool">
      {#each presentTools as tool (tool.tool)}
        <span class="inline-flex items-center gap-1.5"><ToolLogo names={[SESSION_TOOL_LABELS[tool.tool]]} size={15} />{SESSION_TOOL_LABELS[tool.tool]} · {tool.sessions} · <ByteValue bytes={tool.bytes} /></span>
      {/each}
    </p>
  {/if}

  {#if sessions.careError}
    <InlineNotice variant="destructive" message={sessions.careError} onDismiss={() => (sessions.careError = null)} />
  {/if}
  {#if sessions.keepResult}
    {@const kept = sessions.keepResult}
    <InlineNotice
      variant={kept.failed.length > 0 ? 'warning' : 'success'}
      message={keepSummary(kept)}
      onDismiss={() => (sessions.keepResult = null)}
    />
  {/if}
  {#if sessions.deleted}
    <InlineNotice variant="success" message={`“${sessions.deleted}” is deleted.`} onDismiss={() => (sessions.deleted = null)} />
  {/if}

  {#if sessions.exportStep === 'preparing'}
    <div class="flex items-center gap-3 text-meta text-muted-foreground" role="status">
      <span>Checking the selected sessions for likely secrets…</span>
      <Button variant="ghost" size="xs" onclick={() => void sessions.stop()}>
        Stop
      </Button>
    </div>
  {/if}

  {#if sessions.exportResult}
    <InlineNotice
      variant="success"
      title="Bundle saved"
      message={`${bundleSummary(sessions.exportResult.sessions, sessions.exportResult.files, sessions.exportResult.bytes)} written to ${sessions.exportResult.path}.`}
      onDismiss={() => (sessions.exportResult = null)}
    />
  {/if}
  {#if sessions.importResult}
    <InlineNotice
      variant="success"
      title="Sessions imported"
      message={`${sessions.importResult.written_files} files written${sessions.importResult.kept_existing.length > 0 ? `; ${sessions.importResult.kept_existing.length} existing files were kept, not replaced` : ''}${sessions.importResult.rewritten_files > 0 ? `; the project folder was updated in ${sessions.importResult.rewritten_files} files` : ''}.`}
      onDismiss={() => (sessions.importResult = null)}
    />
  {/if}
  {#if sessions.exportError && sessions.exportStep === 'idle'}
    <InlineNotice variant="destructive" title="Export stopped" message={sessions.exportError} onDismiss={() => (sessions.exportError = null)} />
  {/if}
  {#if sessions.importError && sessions.importStep === 'idle'}
    <InlineNotice variant="destructive" title="Import stopped" message={sessions.importError} onDismiss={() => (sessions.importError = null)} />
  {/if}

  {#if sessions.error && sessions.phase === 'ready'}
    <InlineNotice variant="destructive" title="Sessions could not be read again" message={sessions.error} actionLabel="Retry" onAction={() => void sessions.load()} />
  {/if}
  {#if inventory && inventory.incomplete_reasons.length > 0}
    <InlineNotice variant="warning" title={inventory.truncated ? 'Some sessions were not read' : 'Some sessions are incomplete'} message={inventory.incomplete_reasons.join(' ')} />
  {/if}

  {#if awaitingFirstAnswer(sessions.phase)}
    <LoadingState message="Reading agent sessions…" detail="Only the first and last part of each session file is read." />
  {:else if sessions.phase === 'error'}
    <EmptyState
      title="Sessions could not be read"
      description={sessions.error ?? undefined}
      actionLabel="Retry"
      onAction={() => void sessions.load()}
    />
  {:else if !anyTool}
    <EmptyState
      title="No session folders found"
      description="Claude Code keeps sessions in ~/.claude/projects and Codex in ~/.codex/sessions. Neither folder exists on this Mac."
    />
  {:else if projects.length === 0}
    <EmptyState title="No sessions yet" description="Sessions appear here after Claude Code or Codex records one." />
  {:else}
    <div class="space-y-7">
      {#each projects as project, index (project.key)}
        {@const selection = projectSelection(index)}
        {@const folderLabel = folderStateLabel(project.folder)}
        {@const shown = opened.includes(project.key) ? project.sessions : project.sessions.filter((entry, row) => row < FIRST_ROWS || soonKeys.has(entry.key))}
        <section aria-label={project.display_name}>
          <header class="flex items-center gap-3 border-b border-border pb-2.5">
            <Checkbox
              checked={selection.checked}
              indeterminate={selection.indeterminate}
              ariaLabel={`Select every session in ${project.display_name}`}
              title={`Select every session in ${project.display_name}`}
              onchange={(on) => sessions.setSelected(projectKeys(index), on)}
            />
            <div class="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-3">
              <h2 class="text-title break-words">{project.display_name}</h2>
              {#if project.cwd}<p class="min-w-0 truncate text-meta text-muted-foreground" title={project.cwd}>{project.cwd}</p>{/if}
              {#if folderLabel}<Badge variant={project.folder === 'missing' ? 'warning' : 'outline'}>{folderLabel}</Badge>{/if}
            </div>
            <ByteValue bytes={project.total_bytes} class="shrink-0 text-right" />
          </header>
          <ul class="rows">
            {#each shown as entry (entry.key)}
              {@const issue = sessionIssueLabel(entry.issue)}
              <li class="row">
                <Checkbox
                  checked={sessions.isSelected(entry.key)}
                  ariaLabel={`Select ${sessionLabel(entry.title, entry.session_id)}`}
                  onchange={(on) => sessions.setSelected([entry.key], on)}
                />
                <ToolLogo names={[SESSION_TOOL_LABELS[entry.tool]]} size={18} />
                <div class="min-w-0 flex-1">
                  <p class="truncate" title={entry.title ?? entry.session_id}>{sessionLabel(entry.title, entry.session_id)}</p>
                  <p class="text-meta text-muted-foreground">
                    {SESSION_TOOL_LABELS[entry.tool]} · {entry.last_activity_at ? formatTimeAgo(entry.last_activity_at) : 'date unknown'}{entry.dates_from_records ? '' : ' (file date)'}{entry.file_count > 1 ? ` · ${entry.file_count} files` : ''}{entry.archived ? ' · Archived' : ''}{#if entry.kept === 'current'}{' '}· Kept in neati{:else if soonKeys.has(entry.key)}<span class="text-foreground">{' '}· {leavesLine(entry.deleted_after, inventory?.observed_at ?? 0)}</span>{:else if entry.kept === 'older'}{' '}· An older copy is kept{/if}{#if issue}<span class="text-foreground">{' '}· {issue}</span>{/if}
                  </p>
                </div>
                <ByteValue bytes={entry.size_bytes} class="shrink-0 text-right text-muted-foreground" />
                <span class="row-tools">
                  <Button variant="ghost" size="icon" disabled={busy || entry.kept === 'current'} onclick={() => void sessions.keep([entry.key])} aria-label={`Keep a copy of ${sessionLabel(entry.title, entry.session_id)}`} title={entry.kept === 'current' ? 'neati has a copy' : 'Keep a copy in neati'}>
                    <Archive size={15} strokeWidth={1.6} aria-hidden="true" />
                  </Button>
                  <Button variant="ghost" size="icon" class="danger" disabled={busy} onclick={() => void sessions.askDelete(entry.key)} aria-label={`Delete ${sessionLabel(entry.title, entry.session_id)}`} title="Delete this session…">
                    <Trash2 size={15} strokeWidth={1.6} aria-hidden="true" />
                  </Button>
                </span>
              </li>
            {/each}
          </ul>
          {#if shown.length < project.sessions.length}
            <Button variant="ghost" size="sm" class="mt-1" onclick={() => (opened = [...opened, project.key])}>Show {project.sessions.length - shown.length} older</Button>
          {/if}
        </section>
      {/each}
    </div>
  {/if}

  {#if sessions.onlyHere.length > 0}
    <section aria-labelledby="kept-title">
      <header class="border-b border-border pb-2.5">
        <h2 id="kept-title" class="text-title">Only in neati</h2>
        <p class="text-meta text-muted-foreground">The tool deleted the original. Restoring puts it back where the tool looks for it.</p>
      </header>
      <ul class="rows">
        {#each sessions.onlyHere as copy (copy.id)}
          <li class="row">
            <ToolLogo names={[SESSION_TOOL_LABELS[copy.tool]]} size={18} />
            <div class="min-w-0 flex-1">
              <p class="truncate">{copy.title ?? 'Untitled session'}</p>
              <p class="truncate text-meta text-muted-foreground" title={copy.cwd}>{formatTimeAgo(copy.last_activity_at)}{copy.cwd ? ` · ${copy.cwd}` : ''}</p>
            </div>
            <ByteValue bytes={copy.bytes} class="shrink-0 text-right text-muted-foreground" />
            <span class="row-tools"><Button variant="ghost" size="sm" disabled={busy || sessions.importStep !== 'idle'} onclick={() => void sessions.restore(copy.id)}>Restore…</Button></span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if selectedCount > 0 && sessions.exportStep === 'idle'}
    <FloatBar label="Selected sessions">
      <p class="min-w-0 flex-1 tabular-nums">{selectedCount} {selectedCount === 1 ? 'session' : 'sessions'} selected<span class="block text-meta text-muted-foreground"><ByteValue bytes={sessions.selectedBytes} /></span></p>
      <Button variant="secondary" size="lg" disabled={busy} onclick={openExport}>Export…</Button>
      <Button size="lg" disabled={busy} onclick={() => void sessions.keep([...sessions.selected])}>
        <LoadingActionContent busy={sessions.keeping} busyLabel="Copying…">Keep a copy</LoadingActionContent>
      </Button>
    </FloatBar>
  {/if}

  {#if sessions.exportPreview && (sessions.exportStep === 'review' || sessions.exportStep === 'writing')}
    {@const preview = sessions.exportPreview}
    <Dialog
      onCancel={() => sessions.closeExport()}
      initialFocus="#session-export-cancel"
      aria-labelledby="session-export-title"
      aria-describedby="session-export-description"
      size="md"
      class="space-y-4"
    >
      <div>
        <h3 id="session-export-title" class="text-title">Export sessions to a bundle</h3>
        <p id="session-export-description" class="mt-1 text-meta leading-relaxed text-muted-foreground">
          {bundleSummary(preview.sessions, preview.files, preview.bytes)}. The bundle holds the session files exactly as they are, with a checksummed manifest. No machine name or account is recorded. neati never replaces an existing file.
        </p>
      </div>
      {#if findings.length > 0}
        <div class="inset-surface space-y-2 p-3.5" role="alert">
          <p><i class="status-mark mr-2 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>Likely secrets in these sessions</p>
          <ul class="list-disc pl-5 text-meta text-foreground">
            {#each findingLines(findings) as line (line)}<li>{line}</li>{/each}
          </ul>
          <p class="text-meta text-muted-foreground">Only counts are shown. Anyone who opens the bundle can read them.</p>
          <Checkbox
            checked={acknowledged}
            ariaLabel="Include the likely secrets in the bundle anyway"
            label="Include them in the bundle anyway"
            class="w-fit justify-start gap-2"
            onchange={(on) => (acknowledged = on)}
          />
        </div>
      {:else}
        <p class="text-meta text-muted-foreground">No likely secrets were found. Sessions can still hold other private text.</p>
      {/if}
      {#if sessions.exportError}
        <InlineNotice variant="destructive" message={sessions.exportError} />
      {/if}
      <div class="flex justify-end gap-2">
        {#if sessions.exportStep === 'writing'}
          <Button variant="ghost" size="sm" onclick={() => void sessions.stop()}>
            Stop
          </Button>
        {/if}
        <Button id="session-export-cancel" variant="ghost" size="sm" disabled={sessions.exportStep === 'writing'} onclick={() => sessions.closeExport()}>Cancel</Button>
        <Button
          size="sm"
          disabled={sessions.exportStep === 'writing' || (findings.length > 0 && !acknowledged)}
          title={findings.length > 0 && !acknowledged ? 'Confirm the findings first' : undefined}
          onclick={() => void sessions.exportBundle(findings.length > 0 && acknowledged)}
        >
          <LoadingActionContent busy={sessions.exportStep === 'writing'} busyLabel="Writing…">
            <span>Choose where to save…</span>
          </LoadingActionContent>
        </Button>
      </div>
    </Dialog>
  {/if}

  {#if sessions.bundle && (sessions.importStep === 'review' || sessions.importStep === 'importing')}
    {@const bundle = sessions.bundle}
    <Dialog
      onCancel={() => sessions.closeImport()}
      initialFocus="#session-import-cancel"
      aria-labelledby="session-import-title"
      aria-describedby="session-import-description"
      size="lg"
      class="space-y-4"
    >
      <div>
        <h3 id="session-import-title" class="text-title">Import {bundle.name}</h3>
        <p id="session-import-description" class="mt-1 text-meta leading-relaxed text-muted-foreground">
          Verified: every file matches its checksum. {bundle.sessions.length} {bundle.sessions.length === 1 ? 'session' : 'sessions'} from neati {bundle.neati_version} go into the Claude Code and Codex session folders. Existing files are kept, never replaced{keptFiles > 0 ? ` (${keptFiles} already here)` : ''}.
        </p>
      </div>
      {#if missingProjects.length > 0}
        <div class="space-y-2">
          <p class="text-body">Project folders that are not on this Mac</p>
          <p class="text-meta text-muted-foreground">Choose where each project lives now, or import the sessions with the recorded folder.</p>
          <ul class="rows border-y border-border">
            {#each missingProjects as project (project.original_cwd)}
              {@const chosen = sessions.remaps[project.original_cwd]}
              <li class="row">
                <div class="min-w-0 flex-1">
                  <p class="truncate text-meta text-muted-foreground" title={project.original_cwd}>{project.original_cwd}</p>
                  {#if chosen}
                    <p class="truncate text-meta text-foreground" title={chosen}>→ {chosen}</p>
                  {/if}
                </div>
                <Button variant="secondary" size="sm" disabled={sessions.importStep === 'importing'} onclick={() => void sessions.chooseRemap(project.original_cwd)}>
                  <span>{chosen ? 'Change…' : 'Choose folder…'}</span>
                </Button>
                {#if chosen}
                  <Button
                    variant="ghost"
                    size="icon"
                    class="h-7 w-7"
                    aria-label={`Keep the recorded folder for ${project.original_cwd}`}
                    title="Keep the recorded folder"
                    disabled={sessions.importStep === 'importing'}
                    onclick={() => sessions.clearRemap(project.original_cwd)}
                  >
                    <X size={12} aria-hidden="true" />
                  </Button>
                {/if}
              </li>
            {/each}
          </ul>
        </div>
      {/if}
      {#if sessions.importError}
        <InlineNotice variant="destructive" message={sessions.importError} />
      {/if}
      <div class="flex justify-end gap-2">
        {#if sessions.importStep === 'importing'}
          <Button variant="ghost" size="sm" onclick={() => void sessions.stop()}>
            Stop
          </Button>
        {/if}
        <Button id="session-import-cancel" variant="ghost" size="sm" disabled={sessions.importStep === 'importing'} onclick={() => sessions.closeImport()}>Cancel</Button>
        <Button size="sm" disabled={sessions.importStep === 'importing'} onclick={() => void sessions.importBundle()}>
          <LoadingActionContent busy={sessions.importStep === 'importing'} busyLabel="Importing…">
            <span>Import</span>
          </LoadingActionContent>
        </Button>
      </div>
    </Dialog>
  {/if}

  {#if sessions.deletion}
    {@const asked = sessions.deletion}
    <Dialog onCancel={() => sessions.closeDelete()} size="md" tone="destructive" initialFocus="#session-delete-cancel" aria-labelledby="session-delete-title" class="space-y-4">
      <div>
        <h3 id="session-delete-title" class="text-title">Delete “{sessionLabel(asked.title, asked.session_id)}”?</h3>
        <p class="mt-1 text-meta text-muted-foreground">
          {SESSION_TOOL_LABELS[asked.tool]} · {asked.last_activity_at ? formatTimeAgo(asked.last_activity_at) : 'date unknown'} · {asked.files} {asked.files === 1 ? 'file' : 'files'} · <ByteValue bytes={asked.bytes} />
        </p>
      </div>
      <p class="text-body">{deleteConsequence(asked)}</p>
      <div class="flex justify-end gap-2">
        <Button id="session-delete-cancel" variant="ghost" size="sm" disabled={sessions.deleting} onclick={() => sessions.closeDelete()}>Cancel</Button>
        <Button variant="destructive" size="sm" disabled={sessions.deleting} onclick={() => void sessions.confirmDelete()}>
          <LoadingActionContent busy={sessions.deleting} busyLabel="Deleting…">Delete permanently</LoadingActionContent>
        </Button>
      </div>
    </Dialog>
  {/if}
</div>
