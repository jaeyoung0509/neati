import { Channel } from '@tauri-apps/api/core';
import { dispatchApi, lazyPreviewApi } from './index';
import { commands } from '../bindings/tauri';
import type {
  AppLeftoverInventory,
  AppQuitPreview,
  AppUninstallInspection,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperWorkspace,
  DeveloperWorkspaceRestore,
  DeveloperWorkspaceSuggestion,
  InstalledAppInventory,
  LargeFileScanEvent,
  LargeFileScanRequest,
  LargeFileScanResult,
  RemovalPlanPreview,
  RemovalResult,
  WorktreeForgetResult,
  WorktreeInventory,
  WorktreeRemovalPreview,
  WorktreeRemovalResult,
} from '../models/types';
type CommandResult<T, E> = { status: 'ok'; data: T } | { status: 'error'; error: E };

async function unwrap<T, E>(promise: Promise<CommandResult<T, E>>): Promise<T> {
  const result = await promise;
  if (result.status === 'error') {
    throw new Error(String(result.error));
  }
  return result.data;
}

export interface StorageManagementApi {
  startLargeFileScan(
    request: LargeFileScanRequest,
    onEvent: (event: LargeFileScanEvent) => void
  ): Promise<LargeFileScanResult>;
  cancelLargeFileScan(scanId: string): Promise<void>;
  prepareLargeFileRemoval(
    scanId: string,
    selectedItemIds: string[]
  ): Promise<RemovalPlanPreview>;
  /** Reveals a scanned file; the backend resolves the path from its inventory. */
  revealLargeFile(itemId: string): Promise<void>;
  pickDeveloperWorkspace(): Promise<DeveloperWorkspace | null>;
  registerDeveloperHomeWorkspace(): Promise<DeveloperWorkspace>;
  /** Registers the project folders saved in settings again; the backend validates each. */
  restoreDeveloperWorkspaces(): Promise<DeveloperWorkspaceRestore>;
  /** Likely project folders that are not saved yet. Hints only. */
  suggestDeveloperWorkspaces(): Promise<DeveloperWorkspaceSuggestion[]>;
  /** Registers a folder the backend itself suggested. */
  addSuggestedDeveloperWorkspace(path: string): Promise<DeveloperWorkspace>;
  startDeveloperArtifactScan(
    workspaceIds: string[],
    onEvent: (event: DeveloperArtifactScanEvent) => void
  ): Promise<DeveloperArtifactScanResult>;
  cancelDeveloperArtifactScan(scanId: string): Promise<void>;
  /**
   * Holds the folders as a one-shot plan. `chosenByRules` is for Clean, where
   * the person's rules chose them: each rule is asked again before a removal.
   */
  prepareDeveloperArtifactCleanup(
    scanId: string,
    selectedItemIds: string[],
    chosenByRules: boolean
  ): Promise<RemovalPlanPreview>;
  getInstalledApps(): Promise<InstalledAppInventory>;
  getAppLeftovers(): Promise<AppLeftoverInventory>;
  getAppIcon(appId: string): Promise<string | null>;
  previewAppQuit(appId: string): Promise<AppQuitPreview>;
  inspectAppUninstall(appId: string): Promise<AppUninstallInspection>;
  prepareAppUninstall(
    inspectionId: string,
    selectedRelatedIds: string[]
  ): Promise<RemovalPlanPreview>;
  executeRemovalPlan(planId: string): Promise<RemovalResult>;
  /** Linked Git worktrees of the saved project folders (#505). */
  scanWorktrees(): Promise<WorktreeInventory>;
  /** Holds the selected finished worktrees as a one-shot plan. */
  prepareWorktreeRemoval(scanId: string, selectedItemIds: string[]): Promise<WorktreeRemovalPreview>;
  /** Removes exactly that plan's worktrees through Git. */
  executeWorktreeRemoval(planId: string): Promise<WorktreeRemovalResult>;
  /** Forgets Git's records of worktrees whose folders are gone (#523). */
  forgetMissingWorktrees(scanId: string): Promise<WorktreeForgetResult>;
}

const nativeStorageApi: StorageManagementApi = {
  async startLargeFileScan(request, onEvent) {
    const channel = new Channel<LargeFileScanEvent>();
    channel.onmessage = onEvent;
    return await unwrap(commands.startLargeFileScan(request, channel));
  },

  async cancelLargeFileScan(scanId) {
    await unwrap(commands.cancelLargeFileScan(scanId));
  },

  async prepareLargeFileRemoval(scanId, selectedItemIds) {
    return await unwrap(commands.prepareLargeFileRemoval(scanId, selectedItemIds));
  },

  async revealLargeFile(itemId) {
    await unwrap(commands.revealLargeFile(itemId));
  },

  async pickDeveloperWorkspace() {
    return await unwrap(commands.pickDeveloperWorkspace());
  },

  async registerDeveloperHomeWorkspace() {
    return await unwrap(commands.registerDeveloperHomeWorkspace());
  },

  async restoreDeveloperWorkspaces() {
    return await unwrap(commands.restoreDeveloperWorkspaces());
  },

  async suggestDeveloperWorkspaces() {
    return await unwrap(commands.suggestDeveloperWorkspaces());
  },

  async addSuggestedDeveloperWorkspace(path) {
    return await unwrap(commands.addSuggestedDeveloperWorkspace(path));
  },

  async startDeveloperArtifactScan(workspaceIds, onEvent) {
    const channel = new Channel<DeveloperArtifactScanEvent>();
    channel.onmessage = onEvent;
    return await unwrap(commands.startDeveloperArtifactScan(workspaceIds, channel));
  },

  async cancelDeveloperArtifactScan(scanId) {
    await unwrap(commands.cancelDeveloperArtifactScan(scanId));
  },

  async prepareDeveloperArtifactCleanup(scanId, selectedItemIds, chosenByRules) {
    return await unwrap(commands.prepareDeveloperArtifactCleanup(scanId, selectedItemIds, chosenByRules));
  },

  async getInstalledApps() {
    return await unwrap(commands.getInstalledApps());
  },

  async getAppLeftovers() {
    return await unwrap(commands.getAppLeftovers());
  },

  async getAppIcon(appId) {
    return await unwrap(commands.getAppIcon(appId));
  },

  async previewAppQuit(appId) {
    return await unwrap(commands.previewAppQuit(appId));
  },

  async inspectAppUninstall(appId) {
    return await unwrap(commands.inspectAppUninstall(appId));
  },

  async prepareAppUninstall(inspectionId, selectedRelatedIds) {
    return await unwrap(commands.prepareAppUninstall(inspectionId, selectedRelatedIds));
  },

  async executeRemovalPlan(planId) {
    return await unwrap(commands.executeRemovalPlan(planId));
  },

  async scanWorktrees() {
    return await unwrap(commands.scanWorktrees());
  },

  async prepareWorktreeRemoval(scanId, selectedItemIds) {
    return await unwrap(commands.prepareWorktreeRemoval(scanId, selectedItemIds));
  },

  async executeWorktreeRemoval(planId) {
    return await unwrap(commands.executeWorktreeRemoval(planId));
  },

  async forgetMissingWorktrees(scanId) {
    return await unwrap(commands.forgetMissingWorktrees(scanId));
  },
};

/** Preview fixtures live in `mocks/storage` and load on first use (#540). */
const previewStorageApi = lazyPreviewApi<StorageManagementApi>(() =>
  import('./mocks/storage').then((module) => module.mockStorageApi)
);

export const storageApi: StorageManagementApi = dispatchApi(
  nativeStorageApi,
  previewStorageApi
);

export { nativeStorageApi };
