import { api, isTauri, refusalForPreview } from '../api';
import { storageApi } from '../api/storage';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { TemporaryReviewConsent, TemporaryReviewPreview, TemporaryStorageEvent, TemporaryStorageInventory } from '../models/types';
import type {
  AiProviderUsage,
  AiUsageSnapshot,
  AiControlCenterSnapshot,
  AiControlPreferences,
  BackgroundLoopHealth,
  AgentActivitySnapshot,
  AppUninstallInspection,
  AwakeBehavior,
  AwakeState,
  Category,
  CleanEvent,
  CleanResult,
  OneButtonActivity,
  AgentSkillInstall,
  AgentSkillTarget,
  CommandLineStatus,
  AutomaticCleanStatus,
  AgentSessionInventory,
  AgentLeftover,
  AgentLeftoverStop,
  SessionDeleteOutcome,
  SessionDeletePreview,
  SessionKeepOutcome,
  TaskFinishChoice,
  TaskFinishOutcome,
  TaskFinishPreview,
  SessionBundlePreview,
  SessionExportOutcome,
  SessionExportPreview,
  SessionImportOutcome,
  SessionRemap,
  ActiveShare,
  AppUpgrade,
  AppUpdateReport,
  StartupInventory,
  StartupItem,
  ActiveInbox,
  FileInboxStatus,
  FileShareStatus,
  InboxSelection,
  ShareConfirmation,
  ShareSelection,
  ShareTerms,
  OneButtonOutcome,
  OneButtonPreview,
  DevelopmentListener,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperWorkspace,
  DeveloperWorkspaceRestore,
  DeveloperWorkspaceSuggestion,
  DiagnosticsSnapshot,
  EnvironmentReport,
  BatteryMetrics,
  CpuMetrics,
  DashboardRoute,
  DiskGrowth,
  DiskVolume,
  DockerStatus,
  AppLeftoverInventory,
  InstalledAppInventory,
  LargeFileScanEvent,
  LargeFileScanRequest,
  LargeFileScanResult,
  LocalModelInventory,
  MemoryMetrics,
  MemoryTerminationMode,
  MemoryTerminationResult,
  PlanPreview,
  AppQuitPreview,
  CleanupQuitPreview,
  PlatformCapabilities,
  PlatformContext,
  UpdateCheck,
  LaunchAtLogin,
  AiToolProfileSuggestion,
  CleanupHistoryEntry,
  ProviderDescriptor,
  ProviderId,
  RecommendationPreview,
  SafetySnapshot,
  ReleaseDevelopmentListenerResult,
  ReleaseMode,
  ScanEvent,
  ScanDiscovery,
  ScanItem,
  ScanResult,
  SelectedApplication,
  RemovalPlanPreview,
  RemovalResult,
  NeatiSettings,
  AgentIntegrationInfo,
  AgentIntegrationResult,
  AgentQuickSummary,
  AgentWait,
  IdenticalReport,
  IdenticalSearchProgress,
  SharedOutcome,
  DiskMapFolder,
  DiskMapProgress,
  RustToolchain,
  ClaudeVersion,
  ToolReport,
  UnneededTools,
} from '../models/types';

export { isTauri, refusalForPreview };

export function tauriStartTemporaryStorageScan(onEvent: (event: TemporaryStorageEvent) => void): Promise<TemporaryStorageInventory> {
  return api.startTemporaryStorageScan(onEvent);
}
export function tauriCancelTemporaryStorageScan(scanId: string): Promise<void> {
  return api.cancelTemporaryStorageScan(scanId);
}
export function tauriPrepareTemporaryStorageReview(scanId: string, selectedOptionIds: string[]): Promise<TemporaryReviewPreview> {
  return api.prepareTemporaryStorageReview(scanId, selectedOptionIds);
}
export function tauriExecuteTemporaryStorageReview(planId: string, consent: TemporaryReviewConsent): Promise<RemovalResult> {
  return api.executeTemporaryStorageReview(planId, consent);
}
export function tauriCancelTemporaryStorageReview(planId: string): Promise<void> {
  return api.cancelTemporaryStorageReview(planId);
}

let latestScanDiscovery: ScanDiscovery = { status: 'exhausted' };

export function tauriGetProjectContext(force = false): Promise<AgentActivitySnapshot> {
  return api.getProjectContext(force);
}

export function tauriRequestStopAgentSession(sessionId: string, leaseId: string): Promise<void> {
  return api.requestStopAgentSession(sessionId, leaseId);
}

export function tauriGetAgentIntegrations(): Promise<AgentIntegrationInfo[]> {
  return api.getAgentIntegrations();
}

export function tauriSetupAgentIntegration(toolId: string): Promise<AgentIntegrationResult> {
  return api.setupAgentIntegration(toolId);
}

export function tauriRemoveAgentIntegration(toolId: string): Promise<AgentIntegrationResult> {
  return api.removeAgentIntegration(toolId);
}

export function tauriGetAgentQuickSummary(): Promise<AgentQuickSummary | null> {
  return api.getAgentQuickSummary();
}

export function tauriGetAgentWaits(): Promise<AgentWait[]> {
  return api.getAgentWaits();
}

export function tauriShowAgentWait(waitId: string): Promise<void> {
  return api.showAgentWait(waitId);
}

export async function observeAgentWaits(onChange: () => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen('agent-waits-changed', onChange);
}

export function tauriOpenProjectInTerminal(projectId: string): Promise<void> {
  return api.openProjectInTerminal(projectId);
}

export function tauriGetAiUsage(
  force = false,
  onProvider?: (provider: AiProviderUsage) => void
): Promise<AiUsageSnapshot> {
  return api.getAiUsage(force, onProvider);
}

export function tauriGetAiProviderDescriptors(): Promise<ProviderDescriptor[]> {
  return api.getAiProviderDescriptors();
}

export function tauriGetAiControlCenter(force = false): Promise<AiControlCenterSnapshot> {
  return api.getAiControlCenter(force);
}

export function tauriGetAiRuntimeHealth(): Promise<BackgroundLoopHealth> {
  return api.getAiRuntimeHealth();
}

export function tauriSaveAiControlPreferences(preferences: AiControlPreferences): Promise<void> {
  return api.saveAiControlPreferences(preferences);
}

export function tauriRunAiSafetyScan(): Promise<SafetySnapshot> {
  return api.runAiSafetyScan();
}

export function tauriDismissAiSafetyFinding(findingId: string): Promise<void> {
  return api.dismissAiSafetyFinding(findingId);
}

export function tauriPreviewAiRecommendation(recommendationId: string): Promise<RecommendationPreview> {
  return api.previewAiRecommendation(recommendationId);
}

export function tauriConsumeAiRecommendationPreview(previewId: string): Promise<RecommendationPreview> {
  return api.consumeAiRecommendationPreview(previewId);
}

export function tauriGetAiControlGitDiff(projectId: string): Promise<string> {
  return api.getAiControlGitDiff(projectId);
}

export function tauriConnectOpenRouter(): Promise<void> {
  return api.connectOpenRouter();
}

export function tauriDisconnectAiProvider(provider: ProviderId): Promise<void> {
  return api.deleteAiProviderCredential(provider);
}

export async function tauriScan(
  onEvent: (event: ScanEvent) => void,
  categories?: Category[]
): Promise<ScanResult> {
  const published = await api.startScan(onEvent, categories);
  latestScanDiscovery = published.discovery ?? { status: 'exhausted' };
  return published.result;
}

export async function tauriResumeScan(
  onEvent: (event: ScanEvent) => void,
  scanId: string,
  continuationId: string
): Promise<ScanResult> {
  const published = await api.resumeScan(onEvent, scanId, continuationId);
  latestScanDiscovery = published.discovery ?? { status: 'exhausted' };
  return published.result;
}

export function tauriScanDiscovery(): ScanDiscovery {
  return latestScanDiscovery;
}

/** Stops the scan that reported `scanId`; the scan's own result states the outcome. */
export function tauriCancelScan(scanId: string): Promise<void> {
  return api.cancelScan(scanId);
}

export async function tauriGetLastScan(): Promise<ScanResult | null> {
  const published = await api.getLastScan();
  latestScanDiscovery = published?.discovery ?? { status: 'exhausted' };
  return published?.result ?? null;
}

export function tauriCreatePlan(scanId: string, items: ScanItem[]): Promise<PlanPreview> {
  return api.createPlan(scanId, items);
}

export function tauriExecuteClean(
  plan: PlanPreview,
  confirmed: boolean,
  onEvent: (event: CleanEvent) => void
): Promise<CleanResult> {
  return api.executeClean(plan, confirmed, onEvent);
}

/** Previews the one-button set; the backend holds it behind the returned id. */
export function tauriPreviewOneButtonClean(
  onEvent: (event: OneButtonActivity) => void
): Promise<OneButtonPreview> {
  return api.previewOneButtonClean(onEvent);
}

/** Executes, once, exactly the preview the id names. */
export function tauriExecuteOneButtonClean(
  previewId: string,
  onEvent: (event: OneButtonActivity) => void
): Promise<OneButtonOutcome> {
  return api.executeOneButtonClean(previewId, onEvent);
}

export function tauriGetMemoryMetrics(): Promise<MemoryMetrics> {
  return api.getMemoryMetrics();
}

export function tauriGetCpuMetrics(): Promise<CpuMetrics> {
  return api.getCpuMetrics();
}

export function tauriGetBatteryMetrics(): Promise<BatteryMetrics> {
  return api.getBatteryMetrics();
}

export function tauriTerminateMemoryGroup(
  leaseId: string,
  mode: MemoryTerminationMode
): Promise<MemoryTerminationResult> {
  return api.terminateMemoryGroup(leaseId, mode);
}

export function tauriListDevelopmentListeners(): Promise<DevelopmentListener[]> {
  return api.listDevelopmentListeners();
}

export function tauriReleaseDevelopmentListener(
  id: string,
  mode: ReleaseMode
): Promise<ReleaseDevelopmentListenerResult> {
  return api.releaseDevelopmentListener(id, mode);
}

export function tauriPickKeepAwakeApplication(): Promise<SelectedApplication | null> {
  return api.pickKeepAwakeApplication();
}

export function tauriGetDiskGrowth(): Promise<DiskGrowth | null> {
  return api.getDiskGrowth();
}

export function tauriGetDiskVolumes(): Promise<DiskVolume[]> {
  return api.getDiskVolumes();
}

export function tauriOpenStorageSettings(): Promise<void> {
  return api.openStorageSettings();
}

export function tauriOpenFullDiskAccessSettings(): Promise<void> {
  return api.openFullDiskAccessSettings();
}

export function tauriGetDockerStatus(): Promise<DockerStatus> {
  return api.getDockerStatus();
}

export function tauriPruneDocker(signatureId: string): Promise<number> {
  return api.pruneDocker(signatureId);
}

export function tauriGetLocalModels(): Promise<LocalModelInventory> {
  return api.getLocalModels();
}

/** `null` means the model was deleted but the reclaimed amount is unknown. */
export function tauriDeleteLocalModel(modelId: string): Promise<number | null> {
  return api.deleteLocalModel(modelId);
}

export function tauriGetAwakeState(): Promise<AwakeState> {
  return api.getAwakeState();
}

export function tauriSetManualAwake(
  durationSecs: number | null,
  behavior: AwakeBehavior
): Promise<void> {
  return api.setManualAwake(durationSecs, behavior);
}

export function tauriDisableManualAwake(): Promise<void> {
  return api.disableManualAwake();
}

export function tauriGetSettings(): Promise<NeatiSettings> {
  return api.getSettings();
}

export function tauriSaveSettings(settings: NeatiSettings): Promise<void> {
  return api.saveSettings(settings);
}

export function tauriShowInFileManager(path: string): Promise<void> {
  return api.showInFileManager(path);
}

/**
 * Opens the main window, optionally on an exact destination. The destination is
 * consumed once by the shell, so a cold window load cannot lose it.
 */
export function tauriOpenDashboard(route: DashboardRoute | null = null): Promise<void> {
  return api.openDashboard(route);
}

export function tauriTakePendingNavigation(): Promise<DashboardRoute | null> {
  return api.takePendingNavigation();
}

/** Keeps the window alive while it runs a Clean, even when it is closed (#633). */
export function tauriSetMainWindowWorking(working: boolean): Promise<void> {
  return api.setMainWindowWorking(working);
}

export async function observeDashboardNavigation(onPending: () => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen('dashboard-navigation-pending', onPending);
}

export function tauriGetPlatformCapabilities(): Promise<PlatformCapabilities> {
  return api.getPlatformCapabilities();
}

export function tauriGetPlatformContext(): Promise<PlatformContext> {
  return api.getPlatformContext();
}

export function tauriGetDiagnostics(): Promise<DiagnosticsSnapshot> {
  return api.getDiagnostics();
}

export function tauriRunEnvironmentSelfCheck(): Promise<EnvironmentReport> {
  return api.runEnvironmentSelfCheck();
}

export function tauriOpenLogsFolder(): Promise<void> {
  return api.openLogsFolder();
}

export function tauriGetCleanupHistory(): Promise<CleanupHistoryEntry[]> {
  return api.getCleanupHistory();
}

/** The configuration folder of another account, chosen in the system dialog; `null` when it was closed. */
export function tauriPickAiToolProfile(): Promise<string | null> {
  return api.pickAiToolProfile();
}

export function tauriSuggestAiToolProfiles(): Promise<AiToolProfileSuggestion[]> {
  return api.suggestAiToolProfiles();
}

/** Where `neati` resolves and which agent skills are installed (#500). */
export function tauriGetCommandLineStatus(): Promise<CommandLineStatus> {
  return api.getCommandLineStatus();
}

/** What automatic Clean last did and when it may run next (#507). */
export function tauriGetAutomaticCleanStatus(): Promise<AutomaticCleanStatus> {
  return api.getAutomaticCleanStatus();
}

/** Installs neati's agent skill; never replaces a file neati did not write. */
export function tauriInstallAgentSkill(target: AgentSkillTarget): Promise<AgentSkillInstall> {
  return api.installAgentSkill(target);
}

/** Claude Code and Codex sessions on this Mac, by project; read-only (#508). */
export function tauriGetAgentSessions(): Promise<AgentSessionInventory> {
  return api.getAgentSessions();
}

/** Copies sessions into neati's own folder; the tools' files stay as they are (#588). */
export function tauriKeepAgentSessions(keys: string[]): Promise<SessionKeepOutcome> {
  return api.keepAgentSessions(keys);
}

/** Verifies a kept copy and holds it for the ordinary import. */
export function tauriOpenKeptSession(id: string): Promise<SessionBundlePreview> {
  return api.openKeptSession(id);
}

/** Checks one named conversation and holds it for one confirmed deletion. */
export function tauriPrepareAgentSessionDelete(key: string): Promise<SessionDeletePreview> {
  return api.prepareAgentSessionDelete(key);
}

/** Permanently deletes exactly the held conversation, once. */
export function tauriDeleteAgentSession(previewId: string): Promise<SessionDeleteOutcome> {
  return api.deleteAgentSession(previewId);
}

/** Processes ended agent sessions left running; read-only (#593). */
export function tauriListAgentLeftovers(): Promise<AgentLeftover[]> {
  return api.listAgentLeftovers();
}

/** Asks exactly the confirmed leftovers to exit. Takes one-shot ids, never a PID. */
export function tauriStopAgentLeftovers(ids: string[]): Promise<AgentLeftoverStop[]> {
  return api.stopAgentLeftovers(ids);
}

/** Everything around one worktree, held for one confirmed finish (#591). */
export function tauriReviewTaskFinish(scanId: string, worktreeId: string): Promise<TaskFinishPreview> {
  return api.reviewTaskFinish(scanId, worktreeId);
}

/** Does what the person left checked, for exactly the reviewed units, once. */
export function tauriFinishTask(previewId: string, choice: TaskFinishChoice): Promise<TaskFinishOutcome> {
  return api.finishTask(previewId, choice);
}

/** Opens Claude Code or Codex in Terminal as one of the person's accounts (#590). */
export function tauriOpenAiAccount(provider: ProviderId, accountId: string | null): Promise<void> {
  return api.openAiAccount(provider, accountId);
}

/** The command that starts the same account in any shell. */
export function tauriAiAccountCommand(provider: ProviderId, accountId: string | null): Promise<string> {
  return api.aiAccountCommand(provider, accountId);
}

/** Counts likely secrets in the chosen sessions and holds the export (#509). */
export function tauriPrepareSessionExport(keys: string[]): Promise<SessionExportPreview> {
  return api.prepareSessionExport(keys);
}

/** Opens the save dialog and writes the held export; `null` when it was closed. */
export function tauriExportSessionBundle(previewId: string, allowSecrets: boolean): Promise<SessionExportOutcome | null> {
  return api.exportSessionBundle(previewId, allowSecrets);
}

/** Opens the file dialog and verifies the chosen bundle; `null` when it was closed. */
export function tauriOpenSessionBundle(): Promise<SessionBundlePreview | null> {
  return api.openSessionBundle();
}

/** A project folder chosen in the system dialog, for a remap. */
export function tauriPickSessionProjectFolder(): Promise<string | null> {
  return api.pickSessionProjectFolder();
}

/** Imports the held bundle; existing files are kept, never replaced. */
export function tauriImportSessionBundle(previewId: string, remaps: SessionRemap[]): Promise<SessionImportOutcome> {
  return api.importSessionBundle(previewId, remaps);
}

/** Stops the running session read, export or import. */
export function tauriCancelSessionOperation(): Promise<void> {
  return api.cancelSessionOperation();
}

/** Looks for newer versions of other apps once (#610). */
export function tauriCheckDeveloperTools(): Promise<ToolReport> {
  return api.checkDeveloperTools();
}

export function tauriUpgradeDeveloperTool(toolId: string): Promise<string> {
  return api.upgradeDeveloperTool(toolId);
}

export function tauriRemoveUnneededTools(listId: string): Promise<UnneededTools | null> {
  return api.removeUnneededTools(listId);
}

export function tauriGetRustToolchains(): Promise<RustToolchain[]> {
  return api.getRustToolchains();
}

export function tauriRemoveRustToolchain(toolchainId: string): Promise<void> {
  return api.removeRustToolchain(toolchainId);
}

export function tauriGetClaudeVersions(): Promise<ClaudeVersion[]> {
  return api.getClaudeVersions();
}

export function tauriRemoveClaudeVersion(versionId: string): Promise<void> {
  return api.removeClaudeVersion(versionId);
}

export function tauriFindIdenticalFiles(onProgress: (progress: IdenticalSearchProgress) => void): Promise<IdenticalReport> {
  return api.findIdenticalFiles(onProgress);
}

export function tauriCancelIdenticalFiles(): Promise<void> {
  return api.cancelIdenticalFiles();
}

export function tauriShareIdenticalFiles(groupId: string): Promise<SharedOutcome> {
  return api.shareIdenticalFiles(groupId);
}

export function tauriStartDiskMap(onProgress: (progress: DiskMapProgress) => void): Promise<DiskMapFolder> {
  return api.startDiskMap(onProgress);
}

export function tauriCancelDiskMap(): Promise<void> {
  return api.cancelDiskMap();
}

export function tauriGetDiskMap(): Promise<DiskMapFolder | null> {
  return api.getDiskMap();
}

export function tauriOpenDiskMapFolder(folderId: string): Promise<DiskMapFolder> {
  return api.openDiskMapFolder(folderId);
}

export function tauriRevealDiskMapItem(itemId: string): Promise<void> {
  return api.revealDiskMapItem(itemId);
}

export function tauriCheckAppUpdates(): Promise<AppUpdateReport> {
  return api.checkAppUpdates();
}

export function tauriUpgradeApp(updateId: string, version: string): Promise<AppUpgrade> {
  return api.upgradeApp(updateId, version);
}

export function tauriOpenAppUpdate(updateId: string): Promise<void> {
  return api.openAppUpdate(updateId);
}

/** An app's own icon, by the id of the last check. */
export function tauriGetAppUpdateIcon(updateId: string): Promise<string | null> {
  return api.getAppUpdateIcon(updateId);
}

/** The icons of installed apps by the names a list has for them: one entry for each app asked about. */
export function tauriFindAppIcons(apps: string[][]): Promise<(string | null)[]> {
  return api.findAppIcons(apps);
}

/** What starts by itself on this Mac (#611). */
export function tauriGetStartupItems(): Promise<StartupInventory> {
  return api.getStartupItems();
}

export function tauriSetStartupItemEnabled(itemId: string, enabled: boolean): Promise<StartupItem> {
  return api.setStartupItemEnabled(itemId, enabled);
}

/** Permanently removes one leftover whose program is gone. */
export function tauriRemoveStartupLeftover(itemId: string): Promise<void> {
  return api.removeStartupLeftover(itemId);
}

export function tauriRevealStartupItem(itemId: string): Promise<void> {
  return api.revealStartupItem(itemId);
}

export function tauriOpenLoginItemsSettings(): Promise<void> {
  return api.openLoginItemsSettings();
}

/** What can be shared from this Mac, and what is shared now (#580). */
export function tauriGetFileShareStatus(): Promise<FileShareStatus> {
  return api.getFileShareStatus();
}

/** Asks for files in the system dialog; `null` when it was closed. */
export function tauriChooseShareFiles(): Promise<ShareSelection | null> {
  return api.chooseShareFiles();
}

/** Freezes picked files and terms for one confirmation; starts nothing. */
export function tauriPrepareFileShare(selectionId: string, terms: ShareTerms): Promise<ShareConfirmation> {
  return api.prepareFileShare(selectionId, terms);
}

/** Starts exactly the confirmed share. */
export function tauriStartFileShare(confirmationId: string, includeLikelySecrets: boolean): Promise<ActiveShare> {
  return api.startFileShare(confirmationId, includeLikelySecrets);
}

/** Ends the running share, or the start of one. */
export function tauriStopFileShare(): Promise<void> {
  return api.stopFileShare();
}

/** Whether files are being received, and what arrived (#636). */
export function tauriGetFileInboxStatus(): Promise<FileInboxStatus> {
  return api.getFileInboxStatus();
}

/** Asks for the folder received files go to; `null` when it was closed. */
export function tauriChooseInboxFolder(): Promise<InboxSelection | null> {
  return api.chooseInboxFolder();
}

/** Starts taking files from this network into the picked folder. */
export function tauriStartFileInbox(selectionId: string, lifetimeMinutes: number): Promise<ActiveInbox> {
  return api.startFileInbox(selectionId, lifetimeMinutes);
}

export function tauriStopFileInbox(): Promise<void> {
  return api.stopFileInbox();
}

/** Shows what arrived in Finder. */
export function tauriShowReceivedFiles(): Promise<void> {
  return api.showReceivedFiles();
}

export function tauriGetLaunchAtLogin(): Promise<LaunchAtLogin> {
  return api.getLaunchAtLogin();
}

export function tauriSetLaunchAtLogin(enabled: boolean): Promise<LaunchAtLogin> {
  return api.setLaunchAtLogin(enabled);
}

export function tauriCheckForUpdate(): Promise<UpdateCheck> {
  return api.checkForUpdate();
}

export function tauriInstallUpdate(version: string): Promise<void> {
  return api.installUpdate(version);
}

export function tauriHideCurrentWindow(): Promise<void> {
  return api.hideCurrentWindow();
}

/** Keep AppKit material appearance aligned with the web content's preference. */
export async function tauriSetWindowTheme(theme: string): Promise<void> {
  if (!isTauri()) return;
  await getCurrentWindow().setTheme(theme === 'dark' || theme === 'light' ? theme : null);
}

export async function tauriStartWindowDrag(): Promise<void> {
  if (!isTauri()) return;
  await getCurrentWindow().startDragging();
}

export function tauriStartLargeFileScan(
  request: LargeFileScanRequest,
  onEvent: (event: LargeFileScanEvent) => void
): Promise<LargeFileScanResult> {
  return storageApi.startLargeFileScan(request, onEvent);
}

export function tauriCancelLargeFileScan(scanId: string): Promise<void> {
  return storageApi.cancelLargeFileScan(scanId);
}

export function tauriPrepareLargeFileRemoval(
  scanId: string,
  selectedItemIds: string[]
): Promise<RemovalPlanPreview> {
  return storageApi.prepareLargeFileRemoval(scanId, selectedItemIds);
}

export function tauriRevealLargeFile(itemId: string): Promise<void> {
  return storageApi.revealLargeFile(itemId);
}

export function tauriPickDeveloperWorkspace(): Promise<DeveloperWorkspace | null> {
  return storageApi.pickDeveloperWorkspace();
}

export function tauriRegisterDeveloperHomeWorkspace(): Promise<DeveloperWorkspace> {
  return storageApi.registerDeveloperHomeWorkspace();
}

export function tauriRestoreDeveloperWorkspaces(): Promise<DeveloperWorkspaceRestore> {
  return storageApi.restoreDeveloperWorkspaces();
}

export function tauriSuggestDeveloperWorkspaces(): Promise<DeveloperWorkspaceSuggestion[]> {
  return storageApi.suggestDeveloperWorkspaces();
}

export function tauriAddSuggestedDeveloperWorkspace(path: string): Promise<DeveloperWorkspace> {
  return storageApi.addSuggestedDeveloperWorkspace(path);
}

export function tauriStartDeveloperArtifactScan(
  workspaceIds: string[],
  onEvent: (event: DeveloperArtifactScanEvent) => void
): Promise<DeveloperArtifactScanResult> {
  return storageApi.startDeveloperArtifactScan(workspaceIds, onEvent);
}

export function tauriCancelDeveloperArtifactScan(scanId: string): Promise<void> {
  return storageApi.cancelDeveloperArtifactScan(scanId);
}

export function tauriPrepareDeveloperArtifactCleanup(
  scanId: string,
  selectedItemIds: string[],
  chosenByRules: boolean
): Promise<RemovalPlanPreview> {
  return storageApi.prepareDeveloperArtifactCleanup(scanId, selectedItemIds, chosenByRules);
}

export function tauriGetInstalledApps(): Promise<InstalledAppInventory> {
  return storageApi.getInstalledApps();
}

export function tauriGetAppLeftovers(): Promise<AppLeftoverInventory> {
  return storageApi.getAppLeftovers();
}

/** The app's own icon as a data URL, or `null` when it ships none. */
export function tauriGetAppIcon(appId: string): Promise<string | null> {
  return storageApi.getAppIcon(appId);
}

/** Leases that ask one running app to quit. */
export function tauriPreviewAppQuit(appId: string): Promise<AppQuitPreview> {
  return storageApi.previewAppQuit(appId);
}

export function tauriInspectAppUninstall(appId: string): Promise<AppUninstallInspection> {
  return storageApi.inspectAppUninstall(appId);
}

export function tauriPrepareAppUninstall(
  inspectionId: string,
  selectedRelatedIds: string[]
): Promise<RemovalPlanPreview> {
  return storageApi.prepareAppUninstall(inspectionId, selectedRelatedIds);
}

export function tauriExecuteRemovalPlan(planId: string): Promise<RemovalResult> {
  return storageApi.executeRemovalPlan(planId);
}

export function tauriPreviewCleanupQuit(scanId: string, itemIds: string[]): Promise<CleanupQuitPreview> {
  return api.previewCleanupQuit(scanId, itemIds);
}

export function tauriPreviewEmptyTrash() { return api.previewEmptyTrash(); }
export function tauriExecuteEmptyTrash(planId: string) { return api.executeEmptyTrash(planId); }
export function tauriCancelEmptyTrash(planId: string) { return api.cancelEmptyTrash(planId); }
