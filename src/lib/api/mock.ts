import type {
  TaskFinishPreview,
  DashboardRoute,
  PlatformCapabilities,
  PlatformContext,
} from '../models/types';
import type { nativeApi } from './native';
import * as emptyTrashMock from './mocks/emptyTrash';
import { createDevelopmentPortsMock } from './mocks/developmentPorts';
import { createCommandLineMock } from './mocks/commandLine';
import { createAgentAftermathMock } from './mocks/agentAftermath';
import { createAgentSessionsMock } from './mocks/agentSessions';
import { createAgentWaitsMock } from './mocks/agentWaits';
import { createIdenticalFilesMock } from './mocks/identicalFiles';
import { createDiskMapMock } from './mocks/diskMap';
import { createDeveloperToolsMock } from './mocks/developerTools';
import { createAppUpdatesMock, createStartupItemsMock, findAppIcons } from './mocks/apps';
import { createFileInboxMock } from './mocks/fileInbox';
import { createFileShareMock } from './mocks/fileShare';
import { previewPlatform } from './mocks/previewPlatform';
import { goldenCapabilitiesByPlatform } from '../models/platformCapabilities';
import { goldenPlatformContextByPlatform } from '../models/platformContext';
import { cleanupMock } from './mocks/cleanup';
import { aiUsageMock } from './mocks/aiUsage';
import { aiControlCenterMock } from './mocks/aiControlCenter';
import { agentActivityMock } from './mocks/agentActivity';
import { machineMock } from './mocks/machine';
import { keepAwakeMock } from './mocks/keepAwake';
import { settingsMock } from './mocks/settings';
import { temporaryStorageMock } from './mocks/temporaryStorage';
import { diagnosticsMock } from './mocks/diagnostics';

type NeatiApi = typeof nativeApi;

const developmentPortsMock = createDevelopmentPortsMock();
const commandLineMock = createCommandLineMock();
const agentSessionsMock = createAgentSessionsMock();
const agentAftermathMock = createAgentAftermathMock(
  async () => (await (await import('./mocks/storage')).mockStorageApi.scanWorktrees()).items,
  async () => (await agentSessionsMock.inventory()).projects.flatMap((project) => project.sessions),
);
const fileInboxMock = createFileInboxMock();
const fileShareMock = createFileShareMock();
const agentWaits = createAgentWaitsMock();
const identicalFilesMock = createIdenticalFilesMock();
const diskMapMock = createDiskMapMock();
const developerToolsMock = createDeveloperToolsMock();
const appUpdatesMock = createAppUpdatesMock();
const startupItemsMock = createStartupItemsMock();

export const mockApi = {
  ...cleanupMock,
  ...aiUsageMock,
  ...aiControlCenterMock,
  ...agentActivityMock,
  ...machineMock,
  ...keepAwakeMock,
  ...settingsMock,
  ...diagnosticsMock,

  async getPlatformCapabilities(): Promise<PlatformCapabilities> {
    return goldenCapabilitiesByPlatform[previewPlatform()];
  },

  async getPlatformContext(): Promise<PlatformContext> {
    return goldenPlatformContextByPlatform[previewPlatform()];
  },

  getAgentIntegrations: agentWaits.integrations,
  setupAgentIntegration: agentWaits.connect,
  removeAgentIntegration: agentWaits.disconnect,
  getAgentWaits: agentWaits.list,
  showAgentWait: agentWaits.show,
  previewEmptyTrash: emptyTrashMock.previewEmptyTrash,
  executeEmptyTrash: emptyTrashMock.executeEmptyTrash,
  cancelEmptyTrash: emptyTrashMock.cancelEmptyTrash,

  async showInFileManager(_path: string): Promise<void> {
    // No-op in browser mock
  },

  async openDashboard(route: DashboardRoute | null = null): Promise<void> {
    if (typeof window !== 'undefined') {
      // The browser preview cannot hand a route to a second window, so it
      // records the request and jumps to the dashboard view.
      if (route) window.sessionStorage?.setItem('neati.pending-navigation', route);
      window.location.hash = '#dashboard';
    }
  },

  async takePendingNavigation(): Promise<DashboardRoute | null> {
    if (typeof window === 'undefined') return null;
    const route = window.sessionStorage?.getItem('neati.pending-navigation') ?? null;
    window.sessionStorage?.removeItem('neati.pending-navigation');
    return (route as DashboardRoute | null) ?? null;
  },

  /** The browser preview has no window to keep. */
  async setMainWindowWorking(): Promise<void> {},

  getCommandLineStatus: commandLineMock.status,
  installAgentSkill: commandLineMock.install,
  getAgentSessions: agentSessionsMock.inventory,
  keepAgentSessions: agentSessionsMock.keep,
  openKeptSession: agentSessionsMock.openKept,
  prepareAgentSessionDelete: agentSessionsMock.prepareDelete,
  deleteAgentSession: agentSessionsMock.deleteSession,
  listAgentLeftovers: agentAftermathMock.list,
  stopAgentLeftovers: agentAftermathMock.stop,

  async reviewTaskFinish(_scanId: string, worktreeId: string): Promise<TaskFinishPreview> {
    return agentAftermathMock.review(worktreeId);
  },

  finishTask: agentAftermathMock.finish,
  prepareSessionExport: agentSessionsMock.prepareExport,
  exportSessionBundle: agentSessionsMock.exportBundle,
  openSessionBundle: agentSessionsMock.openBundle,
  pickSessionProjectFolder: agentSessionsMock.pickProjectFolder,
  importSessionBundle: agentSessionsMock.importBundle,
  async cancelSessionOperation(): Promise<void> {},
  checkDeveloperTools: developerToolsMock.check,
  upgradeDeveloperTool: developerToolsMock.upgrade,
  removeUnneededTools: developerToolsMock.removeUnneeded,
  getRustToolchains: developerToolsMock.toolchains,
  removeRustToolchain: developerToolsMock.removeToolchain,
  getClaudeVersions: developerToolsMock.claudeVersions,
  removeClaudeVersion: developerToolsMock.removeClaudeVersion,
  findIdenticalFiles: identicalFilesMock.find,
  cancelIdenticalFiles: identicalFilesMock.cancel,
  shareIdenticalFiles: identicalFilesMock.share,
  startDiskMap: diskMapMock.start,
  cancelDiskMap: diskMapMock.cancel,
  getDiskMap: diskMapMock.get,
  openDiskMapFolder: diskMapMock.open,
  revealDiskMapItem: diskMapMock.reveal,
  checkAppUpdates: appUpdatesMock.check,
  upgradeApp: appUpdatesMock.upgrade,
  openAppUpdate: appUpdatesMock.open,
  getAppUpdateIcon: appUpdatesMock.icon,
  findAppIcons,
  getStartupItems: startupItemsMock.list,
  setStartupItemEnabled: startupItemsMock.setEnabled,
  removeStartupLeftover: startupItemsMock.remove,
  revealStartupItem: startupItemsMock.reveal,

  async openLoginItemsSettings(): Promise<void> {
    // No-op in browser mock
  },

  startTemporaryStorageScan: temporaryStorageMock.scan,
  cancelTemporaryStorageScan: temporaryStorageMock.cancelScan,
  prepareTemporaryStorageReview: temporaryStorageMock.prepare,
  executeTemporaryStorageReview: temporaryStorageMock.execute,
  cancelTemporaryStorageReview: temporaryStorageMock.cancelExecution,
  getFileShareStatus: fileShareMock.status,
  chooseShareFiles: fileShareMock.choose,
  prepareFileShare: fileShareMock.prepare,
  startFileShare: fileShareMock.start,
  stopFileShare: fileShareMock.stop,
  getFileInboxStatus: fileInboxMock.status,
  chooseInboxFolder: fileInboxMock.choose,
  startFileInbox: fileInboxMock.start,
  stopFileInbox: fileInboxMock.stop,
  showReceivedFiles: fileInboxMock.show,
  listDevelopmentListeners: developmentPortsMock.list,
  releaseDevelopmentListener: developmentPortsMock.release,

  async hideCurrentWindow(): Promise<void> {
    // No-op in browser mock
  },
} satisfies NeatiApi;
