import { Channel } from '@tauri-apps/api/core';
import { commands } from '../bindings/tauri';
import type {
  RemovalResult,
  TemporaryReviewConsent,
  TemporaryReviewPreview,
  TemporaryStorageEvent,
  TemporaryStorageInventory,
  AiProviderUsage,
  AiUsageSnapshot,
  AiControlCenterSnapshot,
  AiControlPreferences,
  BackgroundLoopHealth,
  AgentActivitySnapshot,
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
  AwakeBehavior,
  AwakeState,
  BatteryMetrics,
  LidWorkState,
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
  ProviderId,
  SessionBundlePreview,
  SessionExportOutcome,
  SessionExportPreview,
  SessionImportOutcome,
  SessionRemap,
  ActiveInbox,
  ActiveShare,
  AppUpdate,
  AppUpdateReport,
  StartupInventory,
  StartupItem,
  FileInboxStatus,
  FileShareStatus,
  InboxSelection,
  ShareConfirmation,
  ShareSelection,
  ShareTerms,
  OneButtonOutcome,
  OneButtonPreview,
  CleanupFailure,
  CpuMetrics,
  DevelopmentListener,
  DashboardRoute,
  DiagnosticsSnapshot,
  EnvironmentReport,
  DiskGrowth,
  DiskVolume,
  DockerStatus,
  LocalModelInventory,
  MemoryMetrics,
  MemoryTerminationMode,
  MemoryTerminationResult,
  PlanPreview,
  CleanupQuitPreview,
  PlatformCapabilities,
  PlatformContext,
  UpdateCheck,
  LaunchAtLogin,
  AiToolProfileSuggestion,
  CleanupHistoryEntry,
  ProviderDescriptor,
  ProviderId_Deserialize,
  PublishedScan,
  RecommendationPreview,
  SafetySnapshot,
  ReleaseDevelopmentListenerResult,
  ReleaseMode,
  ScanEvent,
  ScanItem,
  SelectedApplication,
  NeatiSettings,
  NeatiSettings_Serialize,
} from '../models/types';

type Result<T, E> = { status: 'ok'; data: T } | { status: 'error'; error: E };

/**
 * A refused cleanup operation, with the scope its own contract states.
 *
 * The backend distinguishes an inventory that is no longer current from an
 * item a current policy refuses, and only the backend can: the first makes
 * everything the interface holds stale, the second changes one row. Flattening
 * both into a message is what made a correct refusal read as a broken
 * selection, so the structured answer travels as one.
 */
export class CleanupRefusalError extends Error {
  readonly scope: CleanupFailure['scope'];
  readonly reason: CleanupFailure['reason'];
  readonly items: CleanupFailure['items'];

  constructor(failure: CleanupFailure) {
    super(failure.message);
    this.name = 'CleanupRefusalError';
    this.scope = failure.scope;
    this.reason = failure.reason;
    this.items = failure.items;
  }

  /** Whether the inventory the interface holds is still usable. */
  get invalidatesInventory(): boolean {
    return this.scope === 'inventory_stale';
  }
}

/** Whether a command error is the structured refusal a cleanup command returns. */
const cleanupFailureScopes: ReadonlySet<CleanupFailure['scope']> = new Set([
  'inventory_stale', 'plan_unavailable', 'items', 'provider_busy',
  'permission', 'cancelled', 'internal',
]);

function isCleanupFailure(error: unknown): error is CleanupFailure {
  return (
    typeof error === 'object' &&
    error !== null &&
    cleanupFailureScopes.has((error as CleanupFailure).scope) &&
    typeof (error as CleanupFailure).reason === 'string' &&
    typeof (error as CleanupFailure).message === 'string' &&
    Array.isArray((error as CleanupFailure).items)
  );
}

async function unwrap<T, E>(promise: Promise<Result<T, E>>): Promise<T> {
  const result = await promise;
  if (result.status === 'error') {
    if (isCleanupFailure(result.error)) {
      throw new CleanupRefusalError(result.error);
    }
    throw new Error(String(result.error));
  }
  return result.data;
}

export const nativeApi = {
  async getProjectContext(force = false): Promise<AgentActivitySnapshot> {
    return await unwrap(commands.getProjectContext(force));
  },

  async requestStopAgentSession(sessionId: string, leaseId: string): Promise<void> {
    await unwrap(commands.requestStopAgentSession(sessionId, leaseId));
  },

  async getAgentIntegrations(): Promise<AgentIntegrationInfo[]> {
    return await unwrap(commands.getAgentIntegrations());
  },

  async setupAgentIntegration(toolId: string): Promise<AgentIntegrationResult> {
    return await unwrap(commands.setupAgentIntegration(toolId));
  },

  async removeAgentIntegration(toolId: string): Promise<AgentIntegrationResult> {
    return await unwrap(commands.removeAgentIntegration(toolId));
  },

  async getAgentQuickSummary(): Promise<AgentQuickSummary | null> {
    return await unwrap(commands.getAgentQuickSummary());
  },

  async getAgentWaits(): Promise<AgentWait[]> {
    return await unwrap(commands.getAgentWaits());
  },

  async showAgentWait(waitId: string): Promise<void> {
    await unwrap(commands.showAgentWait(waitId));
  },

  async openProjectInTerminal(projectId: string): Promise<void> {
    await unwrap(commands.openProjectInTerminal(projectId));
  },

  async getAiUsage(
    force = false,
    onProvider?: (provider: AiProviderUsage) => void
  ): Promise<AiUsageSnapshot> {
    // The generated command types its channel with the wire-side shape, so the
    // channel takes that type and each message is read as the model type.
    const channel: Parameters<typeof commands.getAiUsage>[0] = new Channel();
    channel.onmessage = (provider) => {
      onProvider?.(provider as AiProviderUsage);
    };
    return await unwrap(commands.getAiUsage(channel, force));
  },

  async getAiProviderDescriptors(): Promise<ProviderDescriptor[]> {
    return await commands.getAiProviderDescriptors();
  },

  async getAiControlCenter(force = false): Promise<AiControlCenterSnapshot> {
    return await unwrap(commands.getAiControlCenter(force));
  },

  async getAiRuntimeHealth(): Promise<BackgroundLoopHealth> {
    return await commands.getAiRuntimeHealth();
  },

  async saveAiControlPreferences(preferences: AiControlPreferences): Promise<void> {
    await unwrap(commands.saveAiControlPreferences(preferences));
  },

  async runAiSafetyScan(): Promise<SafetySnapshot> {
    return await unwrap(commands.runAiSafetyScan());
  },

  async dismissAiSafetyFinding(findingId: string): Promise<void> {
    await unwrap(commands.dismissAiSafetyFinding(findingId));
  },

  async previewAiRecommendation(recommendationId: string): Promise<RecommendationPreview> {
    return await unwrap(commands.previewAiRecommendation(recommendationId));
  },

  async consumeAiRecommendationPreview(previewId: string): Promise<RecommendationPreview> {
    return await unwrap(commands.consumeAiRecommendationPreview(previewId));
  },

  async getAiControlGitDiff(projectId: string): Promise<string> {
    return await unwrap(commands.getAiControlGitDiff(projectId));
  },

  async connectOpenRouter(): Promise<void> {
    await unwrap(commands.connectOpenrouterOauth());
  },

  async deleteAiProviderCredential(provider: ProviderId_Deserialize): Promise<void> {
    await unwrap(commands.deleteAiProviderCredential(provider));
  },

  async startScan(
    onEvent: (event: ScanEvent) => void,
    categories?: Category[]
  ): Promise<PublishedScan> {
    const channel = new Channel<ScanEvent>();
    channel.onmessage = (event) => {
      onEvent(event);
    };
    return await unwrap(commands.startScan(channel, categories ?? null));
  },

  async resumeScan(
    onEvent: (event: ScanEvent) => void,
    scanId: string,
    continuationId: string
  ): Promise<PublishedScan> {
    const channel = new Channel<ScanEvent>();
    channel.onmessage = (event) => {
      onEvent(event);
    };
    return await unwrap(commands.resumeScan(channel, scanId, continuationId));
  },

  async cancelScan(scanId: string): Promise<void> {
    await unwrap(commands.cancelScan(scanId));
  },

  async getLastScan(): Promise<PublishedScan | null> {
    return await commands.getLastScan();
  },

  async previewEmptyTrash() {
    return await unwrap(commands.previewEmptyTrash());
  },
  async executeEmptyTrash(planId: string) {
    return await unwrap(commands.executeEmptyTrash(planId, true));
  },
  async cancelEmptyTrash(planId: string) {
    return await commands.cancelEmptyTrash(planId);
  },
  async previewCleanupQuit(scanId: string, itemIds: string[]): Promise<CleanupQuitPreview> {
    return await unwrap(commands.previewCleanupQuit(scanId, itemIds));
  },

  async createPlan(scanId: string, items: ScanItem[]): Promise<PlanPreview> {
    return await unwrap(
      commands.createDeletePlan(
        scanId,
        items.map((item) => item.id)
      )
    );
  },

  async executeClean(
    plan: PlanPreview,
    confirmed: boolean,
    onEvent: (event: CleanEvent) => void
  ): Promise<CleanResult> {
    const channel = new Channel<CleanEvent>();
    channel.onmessage = (event) => {
      onEvent(event);
    };
    return await unwrap(commands.executeClean(plan.id, confirmed, channel));
  },

  async previewOneButtonClean(
    onEvent: (event: OneButtonActivity) => void
  ): Promise<OneButtonPreview> {
    const channel = new Channel<OneButtonActivity>();
    channel.onmessage = onEvent;
    return (await unwrap(commands.previewOneButtonClean(channel))) as OneButtonPreview;
  },

  async executeOneButtonClean(
    previewId: string,
    onEvent: (event: OneButtonActivity) => void
  ): Promise<OneButtonOutcome> {
    const channel = new Channel<OneButtonActivity>();
    channel.onmessage = onEvent;
    return (await unwrap(commands.executeOneButtonClean(previewId, channel))) as OneButtonOutcome;
  },

  async getMemoryMetrics(): Promise<MemoryMetrics> {
    return await unwrap(commands.getMemoryMetrics());
  },

  async terminateMemoryGroup(
    leaseId: string,
    mode: MemoryTerminationMode
  ): Promise<MemoryTerminationResult> {
    return await unwrap(commands.terminateMemoryGroup(leaseId, mode));
  },

  async pickKeepAwakeApplication(): Promise<SelectedApplication | null> {
    return await unwrap(commands.pickKeepAwakeApplication());
  },

  async listOpenApplications(): Promise<SelectedApplication[]> {
    return await unwrap(commands.listOpenApplications());
  },

  async getCpuMetrics(): Promise<CpuMetrics> {
    return await unwrap(commands.getCpuMetrics());
  },

  async getLidWork(): Promise<LidWorkState> {
    return await unwrap(commands.getLidWork());
  },

  async getBatteryMetrics(): Promise<BatteryMetrics> {
    return await unwrap(commands.getBatteryMetrics());
  },

  async getDiskGrowth(): Promise<DiskGrowth | null> {
    return await unwrap(commands.getDiskGrowth());
  },

  async getDiskVolumes(): Promise<DiskVolume[]> {
    return await unwrap(commands.getDiskVolumes());
  },

  async openStorageSettings(): Promise<void> {
    await unwrap(commands.openStorageSettings());
  },

  async openFullDiskAccessSettings(): Promise<void> {
    await unwrap(commands.openFullDiskAccessSettings());
  },

  async getDockerStatus(): Promise<DockerStatus> {
    return await unwrap(commands.getDockerStatus());
  },

  async pruneDocker(signatureId: string): Promise<number> {
    return await unwrap(commands.pruneDockerTarget(signatureId));
  },

  async getLocalModels(): Promise<LocalModelInventory> {
    return await unwrap(commands.getLocalModels());
  },

  async deleteLocalModel(modelId: string): Promise<number | null> {
    return await unwrap(commands.deleteLocalModel(modelId));
  },

  async getAwakeState(): Promise<AwakeState> {
    return await unwrap(commands.getAwakeState());
  },

  async setManualAwake(
    durationSecs: number | null,
    behavior: AwakeBehavior
  ): Promise<void> {
    await unwrap(commands.setManualAwake(durationSecs, behavior));
  },

  async disableManualAwake(): Promise<void> {
    await unwrap(commands.disableManualAwake());
  },

  async getSettings(): Promise<NeatiSettings_Serialize> {
    return await unwrap(commands.getSettings());
  },

  async saveSettings(settings: NeatiSettings): Promise<void> {
    await unwrap(commands.saveSettings(settings));
  },

  async showInFileManager(path: string): Promise<void> {
    await unwrap(commands.showInFileManager(path));
  },

  async openDashboard(route: DashboardRoute | null = null): Promise<void> {
    await unwrap(commands.openDashboardWindow(route));
  },

  async takePendingNavigation(): Promise<DashboardRoute | null> {
    return await commands.takePendingNavigation();
  },

  async setMainWindowWorking(working: boolean): Promise<void> {
    await commands.setMainWindowWorking(working);
  },

  async getPlatformCapabilities(): Promise<PlatformCapabilities> {
    return await commands.getPlatformCapabilities();
  },

  async getPlatformContext(): Promise<PlatformContext> {
    return await commands.getPlatformContext();
  },

  async getDiagnostics(): Promise<DiagnosticsSnapshot> {
    return await unwrap(commands.getDiagnostics());
  },

  async runEnvironmentSelfCheck(): Promise<EnvironmentReport> {
    return await unwrap(commands.runEnvironmentSelfCheck());
  },

  async openLogsFolder(): Promise<void> {
    await unwrap(commands.openLogsFolder());
  },

  async getCleanupHistory(): Promise<CleanupHistoryEntry[]> {
    return await unwrap(commands.getCleanupHistory());
  },

  async pickAiToolProfile(): Promise<string | null> {
    return await unwrap(commands.pickAiToolProfile());
  },

  async suggestAiToolProfiles(): Promise<AiToolProfileSuggestion[]> {
    return await unwrap(commands.suggestAiToolProfiles());
  },

  async getLaunchAtLogin(): Promise<LaunchAtLogin> {
    return await unwrap(commands.getLaunchAtLogin());
  },

  async getCommandLineStatus(): Promise<CommandLineStatus> {
    return await unwrap(commands.getCommandLineStatus());
  },

  async getAutomaticCleanStatus(): Promise<AutomaticCleanStatus> {
    return await commands.getAutomaticCleanStatus();
  },

  async installAgentSkill(target: AgentSkillTarget): Promise<AgentSkillInstall> {
    return await unwrap(commands.installAgentSkill(target));
  },

  async getAgentSessions(): Promise<AgentSessionInventory> {
    return await unwrap(commands.getAgentSessions());
  },

  async keepAgentSessions(keys: string[]): Promise<SessionKeepOutcome> {
    return await unwrap(commands.keepAgentSessions(keys));
  },

  async openKeptSession(id: string): Promise<SessionBundlePreview> {
    return await unwrap(commands.openKeptSession(id));
  },

  async prepareAgentSessionDelete(key: string): Promise<SessionDeletePreview> {
    return await unwrap(commands.prepareAgentSessionDelete(key));
  },

  async deleteAgentSession(previewId: string): Promise<SessionDeleteOutcome> {
    return await unwrap(commands.deleteAgentSession(previewId));
  },

  async listAgentLeftovers(): Promise<AgentLeftover[]> {
    return await unwrap(commands.listAgentLeftovers());
  },

  async stopAgentLeftovers(ids: string[]): Promise<AgentLeftoverStop[]> {
    return await unwrap(commands.stopAgentLeftovers(ids));
  },

  async reviewTaskFinish(scanId: string, worktreeId: string): Promise<TaskFinishPreview> {
    return await unwrap(commands.reviewTaskFinish(scanId, worktreeId));
  },

  async finishTask(previewId: string, choice: TaskFinishChoice): Promise<TaskFinishOutcome> {
    return await unwrap(commands.finishTask(previewId, choice));
  },

  async openAiAccount(provider: ProviderId, accountId: string | null): Promise<void> {
    await unwrap(commands.openAiAccount(provider, accountId));
  },

  async aiAccountCommand(provider: ProviderId, accountId: string | null): Promise<string> {
    return await unwrap(commands.aiAccountCommand(provider, accountId));
  },

  async prepareSessionExport(keys: string[]): Promise<SessionExportPreview> {
    return await unwrap(commands.prepareSessionExport(keys));
  },

  async exportSessionBundle(previewId: string, allowSecrets: boolean): Promise<SessionExportOutcome | null> {
    return await unwrap(commands.exportSessionBundle(previewId, allowSecrets));
  },

  async openSessionBundle(): Promise<SessionBundlePreview | null> {
    return await unwrap(commands.openSessionBundle());
  },

  async pickSessionProjectFolder(): Promise<string | null> {
    return await unwrap(commands.pickSessionProjectFolder());
  },

  async importSessionBundle(previewId: string, remaps: SessionRemap[]): Promise<SessionImportOutcome> {
    return await unwrap(commands.importSessionBundle(previewId, remaps));
  },

  async cancelSessionOperation(): Promise<void> {
    await commands.cancelSessionOperation();
  },

  async checkDeveloperTools(): Promise<ToolReport> {
    return await unwrap(commands.checkDeveloperTools());
  },

  async upgradeDeveloperTool(toolId: string): Promise<string> {
    return await unwrap(commands.upgradeDeveloperTool(toolId));
  },

  async removeUnneededTools(listId: string): Promise<UnneededTools | null> {
    return await unwrap(commands.removeUnneededTools(listId));
  },

  async getRustToolchains(): Promise<RustToolchain[]> {
    return await unwrap(commands.getRustToolchains());
  },

  async removeRustToolchain(toolchainId: string): Promise<void> {
    await unwrap(commands.removeRustToolchain(toolchainId));
  },

  async getClaudeVersions(): Promise<ClaudeVersion[]> {
    return await unwrap(commands.getClaudeVersions());
  },

  async removeClaudeVersion(versionId: string): Promise<void> {
    await unwrap(commands.removeClaudeVersion(versionId));
  },

  async findIdenticalFiles(onProgress: (progress: IdenticalSearchProgress) => void): Promise<IdenticalReport> {
    const channel = new Channel<IdenticalSearchProgress>();
    channel.onmessage = onProgress;
    return await unwrap(commands.findIdenticalFiles(channel));
  },

  async cancelIdenticalFiles(): Promise<void> {
    await commands.cancelIdenticalFiles();
  },

  async shareIdenticalFiles(groupId: string): Promise<SharedOutcome> {
    return await unwrap(commands.shareIdenticalFiles(groupId));
  },

  async startDiskMap(onProgress: (progress: DiskMapProgress) => void): Promise<DiskMapFolder> {
    const channel = new Channel<DiskMapProgress>();
    channel.onmessage = onProgress;
    return await unwrap(commands.startDiskMap(channel));
  },

  async cancelDiskMap(): Promise<void> {
    await commands.cancelDiskMap();
  },

  async getDiskMap(): Promise<DiskMapFolder | null> {
    return await commands.getDiskMap();
  },

  async openDiskMapFolder(folderId: string): Promise<DiskMapFolder> {
    return await unwrap(commands.openDiskMapFolder(folderId));
  },

  async revealDiskMapItem(itemId: string): Promise<void> {
    await unwrap(commands.revealDiskMapItem(itemId));
  },

  async checkAppUpdates(): Promise<AppUpdateReport> {
    return await unwrap(commands.checkAppUpdates());
  },

  async upgradeApp(updateId: string, version: string): Promise<AppUpdate> {
    return await unwrap(commands.upgradeApp(updateId, version));
  },

  async openAppUpdate(updateId: string): Promise<void> {
    await unwrap(commands.openAppUpdate(updateId));
  },

  async getAppUpdateIcon(updateId: string): Promise<string | null> {
    return await unwrap(commands.getAppUpdateIcon(updateId));
  },

  async getStartupItems(): Promise<StartupInventory> {
    return await unwrap(commands.getStartupItems());
  },

  async setStartupItemEnabled(itemId: string, enabled: boolean): Promise<StartupItem> {
    return await unwrap(commands.setStartupItemEnabled(itemId, enabled));
  },

  async removeStartupLeftover(itemId: string): Promise<void> {
    await unwrap(commands.removeStartupLeftover(itemId));
  },

  async revealStartupItem(itemId: string): Promise<void> {
    await unwrap(commands.revealStartupItem(itemId));
  },

  async openLoginItemsSettings(): Promise<void> {
    await unwrap(commands.openLoginItemsSettings());
  },

  async getFileShareStatus(): Promise<FileShareStatus> {
    return await unwrap(commands.getFileShareStatus());
  },

  async chooseShareFiles(): Promise<ShareSelection | null> {
    return await unwrap(commands.chooseShareFiles());
  },

  async prepareFileShare(selectionId: string, terms: ShareTerms): Promise<ShareConfirmation> {
    return await unwrap(commands.prepareFileShare(selectionId, terms));
  },

  async startFileShare(confirmationId: string, includeLikelySecrets: boolean): Promise<ActiveShare> {
    return await unwrap(commands.startFileShare(confirmationId, includeLikelySecrets));
  },

  async stopFileShare(): Promise<void> {
    await unwrap(commands.stopFileShare());
  },

  async getFileInboxStatus(): Promise<FileInboxStatus> {
    return await unwrap(commands.getFileInboxStatus());
  },

  async chooseInboxFolder(): Promise<InboxSelection | null> {
    return await unwrap(commands.chooseInboxFolder());
  },

  async startFileInbox(selectionId: string, lifetimeMinutes: number): Promise<ActiveInbox> {
    return await unwrap(commands.startFileInbox(selectionId, lifetimeMinutes));
  },

  async stopFileInbox(): Promise<void> {
    await unwrap(commands.stopFileInbox());
  },

  async showReceivedFiles(): Promise<void> {
    await unwrap(commands.showReceivedFiles());
  },

  async startTemporaryStorageScan(
    onEvent: (event: TemporaryStorageEvent) => void
  ): Promise<TemporaryStorageInventory> {
    const channel = new Channel<TemporaryStorageEvent>();
    channel.onmessage = onEvent;
    return await unwrap(commands.startTemporaryStorageScan(channel));
  },

  async cancelTemporaryStorageScan(scanId: string): Promise<void> {
    await unwrap(commands.cancelTemporaryStorageScan(scanId));
  },

  async prepareTemporaryStorageReview(
    scanId: string,
    selectedOptionIds: string[]
  ): Promise<TemporaryReviewPreview> {
    return await unwrap(commands.prepareTemporaryStorageReview(scanId, selectedOptionIds));
  },

  async executeTemporaryStorageReview(
    planId: string,
    consent: TemporaryReviewConsent
  ): Promise<RemovalResult> {
    return await unwrap(commands.executeTemporaryStorageReview(planId, consent));
  },

  async cancelTemporaryStorageReview(planId: string): Promise<void> {
    await unwrap(commands.cancelTemporaryStorageReview(planId));
  },

  async setLaunchAtLogin(enabled: boolean): Promise<LaunchAtLogin> {
    return await unwrap(commands.setLaunchAtLogin(enabled));
  },

  async checkForUpdate(): Promise<UpdateCheck> {
    return await unwrap(commands.checkForUpdate());
  },

  async installUpdate(version: string): Promise<void> {
    await unwrap(commands.installUpdate(version));
  },

  async listDevelopmentListeners(): Promise<DevelopmentListener[]> {
    return await unwrap(commands.listDevelopmentListeners());
  },

  async releaseDevelopmentListener(
    id: string,
    mode: ReleaseMode
  ): Promise<ReleaseDevelopmentListenerResult> {
    return await unwrap(commands.releaseDevelopmentListener(id, mode));
  },

  async hideCurrentWindow(): Promise<void> {
    const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
    await getCurrentWebviewWindow().hide();
  },
};
