<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { DiagnosticsSnapshot, EnvironmentReport } from '../../models/types';
  import { settingsStore } from '../../stores/settings.svelte';
  import { frontendErrorStore } from '../../stores/frontendErrors.svelte';
  import { platformContextStore } from '../../stores/platformContext.svelte';
  import { describeError } from '../../utils/errors';
  import { TimedValue } from '../../utils/timedValue.svelte';
  import { LOG_DIRECTORY_FALLBACK } from '../../utils/platformCopy';
  import { tauriGetDiagnostics, tauriOpenLogsFolder, tauriRunEnvironmentSelfCheck } from '../../utils/tauri';
  import Button from '../Button.svelte';
  import Card from '../Card.svelte';
  import Badge from '../Badge.svelte';
  import ToolDetectionDisclosure from '../ai-activity/ToolDetectionDisclosure.svelte';
  import InlineNotice from '../InlineNotice.svelte';

  /** Where a report is filed; `null` hides the link. */
  let { issueUrl = null }: { issueUrl?: string | null } = $props();

  let diagnosticsData = $state<DiagnosticsSnapshot | null>(null);
  const copiedDiagnostics = new TimedValue<true>(2500);
  onDestroy(() => copiedDiagnostics.dispose());
  // The same self-check the `--doctor` command line runs, so a user who cannot
  // open a terminal can still see which invariant failed on their machine.
  let selfCheck = $state<EnvironmentReport | null>(null);
  let selfCheckRunning = $state(false);
  let selfCheckError = $state<string | null>(null);

  onMount(() => { void loadDiagnostics(); });

  async function loadDiagnostics() {
    try {
      diagnosticsData = await tauriGetDiagnostics();
    } catch {
      // preview mode fallback
    }
  }

  async function handleOpenLogs() {
    try {
      await tauriOpenLogsFolder();
    } catch (e) {
      settingsStore.error = describeError(e, 'Couldn’t open the logs folder');
    }
  }

  async function handleExportDiagnostics() {
    try {
      diagnosticsData = await tauriGetDiagnostics();
      if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(JSON.stringify(diagnosticsData, null, 2));
        copiedDiagnostics.show(true);
      }
    } catch (e) {
      settingsStore.error = describeError(e, 'Failed to export diagnostics');
    }
  }

  async function handleRunSelfCheck() {
    selfCheckRunning = true;
    selfCheckError = null;
    try {
      selfCheck = await tauriRunEnvironmentSelfCheck();
    } catch (e) {
      selfCheck = null;
      selfCheckError = describeError(e, 'Environment self-check did not complete');
    } finally {
      selfCheckRunning = false;
    }
  }

</script>

<!-- Diagnostics & Logs -->
<div class="space-y-3">
  <ToolDetectionDisclosure />
  <Card class="p-4 space-y-4">
    <div class="space-y-1">
      <div class="text-body text-foreground">Logs on this Mac</div>
      <p class="text-meta text-muted-foreground">
        neati sends no analytics and no secrets anywhere. Its log stays at <span class="break-all text-foreground">{platformContextStore.logDirectory ?? LOG_DIRECTORY_FALLBACK}</span>.
      </p>
    </div>

    {#if diagnosticsData?.settings_corrupt_recovered}
      <InlineNotice plain variant="warning" message="Your settings file was damaged. neati kept a copy and started again with defaults." />
    {/if}

    <div class="flex flex-wrap gap-2 pt-1">
      <Button variant="secondary" size="sm" onclick={handleOpenLogs}>
        <span>Open logs</span>
      </Button>
      <Button variant="secondary" size="sm" onclick={handleExportDiagnostics}>
        <span>{copiedDiagnostics.current ? 'Diagnostics copied' : 'Copy diagnostics'}</span>
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={handleRunSelfCheck}
        disabled={selfCheckRunning}
      >
        <span>{selfCheckRunning ? 'Checking environment…' : 'Check environment'}</span>
      </Button>
    </div>
    {#if issueUrl}
      <p class="text-meta text-muted-foreground">
        Found a problem? Copy diagnostics, then
        <a class="link" href={issueUrl} target="_blank" rel="noreferrer noopener" title="Opens a new GitHub issue in your browser">open an issue</a>
        and paste it. Diagnostics contain no file names from your cleanups; review them before posting.
      </p>
    {/if}

    <div class="space-y-2">
      <div class="text-body text-foreground">Errors in this window</div>
      {#if frontendErrorStore.entries.length === 0}
        <p class="text-meta text-muted-foreground">None since neati started.</p>
      {:else}
        <ul class="rows">
          {#each frontendErrorStore.entries as entry (entry.id)}
            <li class="py-2 text-meta" role="alert">
              <p><i class="status-mark mr-2 mb-0.5 text-destructive" aria-hidden="true"></i>{entry.kind === 'rejection' ? 'Unhandled rejection' : 'Uncaught error'} <span class="text-muted-foreground">{entry.at}</span></p>
              <p class="break-words text-muted-foreground">{entry.message}</p>
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    {#if selfCheckError}<InlineNotice plain variant="destructive" message={selfCheckError} />{/if}

    {#if selfCheck}
      <div class="space-y-2">
        {#if selfCheck.failures > 0}
          <InlineNotice plain variant="destructive" message={`${selfCheck.failures} self-check ${selfCheck.failures === 1 ? 'invariant' : 'invariants'} failed on this machine. Copy the diagnostics into a bug report.`} />
        {:else}
          <InlineNotice plain variant="success" message={`All ${selfCheck.checks.length} environment self-checks passed.`} />
        {/if}

        <div class="inset-surface p-3 text-meta text-muted-foreground space-y-1">
          <div class="text-foreground">Environment fingerprint</div>
          {#each selfCheck.fingerprint as line}
            <div class="truncate">{line}</div>
          {/each}
        </div>

        <div
          class="inset-surface p-3 text-meta space-y-1"
          aria-label="Environment self-check results"
        >
          {#each selfCheck.checks as row}
            <div class="flex items-start gap-2">
              <span
                class={row.outcome === 'pass' ? 'text-success' : 'text-destructive'}
              >
                {row.outcome === 'pass' ? 'Pass' : 'Fail'}
              </span>
              <span class="text-foreground">{row.name}</span>
              <span class="text-muted-foreground truncate">{row.detail}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    {#if diagnosticsData}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the diagnostics region) -->
      <div
        role="region"
        aria-label="Application diagnostics"
        tabindex="0"
        class="mt-3 inset-surface p-3 text-meta font-mono text-muted-foreground space-y-1 overflow-x-auto max-h-48 overflow-y-auto scroll-stable focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <div>
          <span class="text-foreground">neati:</span>
          {diagnosticsData.app_version} ({diagnosticsData.arch}{diagnosticsData.emulated ? ', emulated' : ''})
        </div>
        <div><span class="text-foreground">OS:</span> {diagnosticsData.os_version}</div>
        {#if diagnosticsData.native_arch}
          <div><span class="text-foreground">Native arch:</span> {diagnosticsData.native_arch}</div>
        {/if}
        {#if diagnosticsData.webview_version}
          <div><span class="text-foreground">WebView:</span> {diagnosticsData.webview_version}</div>
        {/if}
        {#if diagnosticsData.elevated !== null}
          <div><span class="text-foreground">Elevated:</span> {diagnosticsData.elevated ? 'yes' : 'no'}</div>
        {/if}
        {#if diagnosticsData.locale}
          <div><span class="text-foreground">Locale:</span> {diagnosticsData.locale}</div>
        {/if}
        <div><span class="text-foreground">Log:</span> {diagnosticsData.log_path}</div>
        {#if diagnosticsData.log_failure}
          <div class="pt-2 text-destructive">Diagnostics encountered a write failure:</div>
          <div class="text-destructive/80">{diagnosticsData.log_failure}</div>
        {/if}
        {#if diagnosticsData.recent_errors.length > 0}
          <div class="pt-2 text-destructive">Recent errors ({diagnosticsData.recent_errors.length}):</div>
          {#each diagnosticsData.recent_errors as err}
            <div class="text-destructive/80 truncate">{err}</div>
          {/each}
        {:else}
          <!-- An empty list is absence of data, not evidence of health. -->
          <div class="pt-1 text-muted-foreground">No recent errors in the log file.</div>
        {/if}
      </div>
    {/if}
  </Card>
</div>
