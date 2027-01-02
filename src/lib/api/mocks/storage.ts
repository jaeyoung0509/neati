// Browser-preview fixtures for the storage workflows (Large Files, Projects,
// Apps, worktrees). Loaded on first use (#540), like the main preview API
// (#432): the packaged app answers from the native bridge and never parses
// them, and the entry chunk both windows load no longer carries them.
import type { StorageManagementApi } from '../storage';
import type {
  AppLeftoverInventory,
  AppUninstallInspection,
  DeveloperArtifact,
  DeveloperArtifactScanResult,
  DeveloperWorkspace,
  DeveloperWorkspaceSuggestion,
  InstalledApp,
  InstalledAppInventory,
  LargeFileItem,
  LargeFileScanResult,
  RemovalPlanPreview,
} from '../../models/types';
import { createWorktreesMock } from './worktrees';
import { isSelectedAppTrashLowerBound } from '../../utils/storageManagement';
import { mockAppLeftoversForPlatform } from './appLeftovers';
import { previewPlatform } from './previewPlatform';
import { frameworkArtifactFixtures, frameworkArtifactForPreview } from './frameworkArtifacts';
import { artifactPathsOverlap } from '../../utils/developerArtifactSelection';

const GIB = 1024 * 1024 * 1024;
const MIB = 1024 * 1024;

const mockLargeFiles: LargeFileItem[] = [
  {
    id: 'installer-dmg-1',
    name: 'ExampleTool.dmg',
    display_parent: '/Users/mock/Downloads',
    logical_size: 55 * MIB,
    allocated_size: 55 * MIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 12,
    kind: 'disk_image',
    extension: 'dmg',
  },
  {
    id: 'installer-pkg-1',
    name: 'ExampleSDK.pkg',
    display_parent: '/Users/mock/Downloads',
    logical_size: 120 * MIB,
    allocated_size: 120 * MIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 22,
    kind: 'installer',
    extension: 'pkg',
  },
  {
    id: 'large-video-1',
    name: 'screen-recording.mov',
    display_parent: '/Users/mock/Downloads',
    logical_size: 4.8 * GIB,
    allocated_size: 4.8 * GIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 18,
    kind: 'video',
    extension: 'mov',
  },
  {
    id: 'large-model-1',
    name: 'qwen-coder-q4.gguf',
    display_parent: '/Users/mock/Documents/models',
    logical_size: 3.1 * GIB,
    allocated_size: 3.1 * GIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 8,
    kind: 'ai_model',
    extension: 'gguf',
  },
  {
    id: 'large-archive-1',
    name: 'project-backup.zip',
    display_parent: '/Users/mock/Desktop',
    logical_size: 760 * MIB,
    allocated_size: 760 * MIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 43,
    kind: 'archive',
    extension: 'zip',
  },
];

const mockDeveloperWorkspaces: DeveloperWorkspace[] = [
  {
    id: 'workspace-myproject',
    name: 'Myproject',
    display_path: '/Users/mock/Myproject',
    path: '/Users/mock/Myproject',
  },
  {
    id: 'workspace-work',
    name: 'work',
    display_path: '/Users/mock/work',
    path: '/Users/mock/work',
  },
  {
    id: 'workspace-this-mac',
    name: 'This Computer',
    display_path: '/Users/mock',
    path: '/Users/mock',
  },
];

const mockDeveloperWorkspaceSuggestions: DeveloperWorkspaceSuggestion[] = [
  { path: '/Users/mock/Myproject', display_path: '/Users/mock/Myproject', project_count: 6, agent_sessions: 12 },
];

/** The preview keeps settings in localStorage, as the mock settings API does. */
function mockSavedProjectFolders(): string[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const saved = JSON.parse(localStorage.getItem('neati.settings') ?? '{}');
    return Array.isArray(saved.project_folders) ? saved.project_folders : [];
  } catch {
    return [];
  }
}

const mockDeveloperArtifacts: DeveloperArtifact[] = [
  ...frameworkArtifactFixtures,
  {
    id: 'artifact-rust-target',
    workspace_id: 'workspace-myproject',
    project_name: 'clean1',
    ecosystem: 'rust',
    kind: 'cargo_target',
    path: '/Users/mock/Myproject/clean1/target',
    logical_bytes: 31 * GIB,
    allocated_bytes: 30.7 * GIB,
    file_count: 184231,
    newest_mtime: Math.floor(Date.now() / 1000) - 86400 * 3,
    rebuild_hint: 'cargo build',
    evidence: ['Cargo.toml'],
    ownership: { state: 'verified_generated' },
    status: 'complete',
    incomplete_reason: null,
    selected_by_default: true,
    reviewable: true,

    project_last_activity: null,

    clean_inclusion: 'included',
    other_files: [],
  },
  {
    id: 'artifact-node-modules',
    workspace_id: 'workspace-work',
    project_name: 'bitbreif',
    ecosystem: 'node',
    kind: 'node_modules',
    path: '/Users/mock/work/bitbreif/node_modules',
    logical_bytes: 1.2 * GIB,
    allocated_bytes: 1.18 * GIB,
    file_count: 55342,
    newest_mtime: Math.floor(Date.now() / 1000) - 86400 * 12,
    rebuild_hint: 'pnpm install',
    evidence: ['package.json', 'pnpm-lock.yaml'],
    ownership: { state: 'verified_generated' },
    status: 'complete',
    incomplete_reason: null,
    selected_by_default: false,
    reviewable: true,

    project_last_activity: null,

    clean_inclusion: 'rule_off',
    other_files: [],
  },
  {
    id: 'artifact-gradle',
    workspace_id: 'workspace-work',
    project_name: 'android-app',
    ecosystem: 'kotlin',
    kind: 'gradle_build',
    path: '/Users/mock/work/android-app/build',
    logical_bytes: 4.6 * GIB,
    allocated_bytes: 4.4 * GIB,
    file_count: 87421,
    newest_mtime: Math.floor(Date.now() / 1000) - 86400 * 28,
    rebuild_hint: './gradlew build',
    evidence: ['build.gradle.kts'],
    ownership: { state: 'verified_generated' },
    status: 'complete',
    incomplete_reason: null,
    selected_by_default: true,
    reviewable: true,

    project_last_activity: null,

    clean_inclusion: 'included',
    other_files: [],
  },
  {
    id: 'artifact-php-vendor',
    workspace_id: 'workspace-work',
    project_name: 'billing-api',
    ecosystem: 'php',
    kind: 'composer_vendor',
    path: '/Users/mock/work/billing-api/vendor',
    logical_bytes: 640 * MIB,
    allocated_bytes: 612 * MIB,
    file_count: 24118,
    newest_mtime: Math.floor(Date.now() / 1000) - 86400 * 4,
    rebuild_hint: 'composer install',
    evidence: ['composer.json', 'composer.lock'],
    ownership: { state: 'verified_generated' },
    status: 'complete',
    incomplete_reason: null,
    selected_by_default: false,
    reviewable: true,

    project_last_activity: null,

    clean_inclusion: 'rule_off',
    other_files: [],
  },
  {
    id: 'artifact-cmake-build',
    workspace_id: 'workspace-myproject',
    project_name: 'player',
    ecosystem: 'cpp',
    kind: 'c_make_build',
    path: '/Users/mock/Myproject/player/build',
    logical_bytes: 430 * MIB,
    allocated_bytes: 412 * MIB,
    file_count: 1873,
    newest_mtime: Math.floor(Date.now() / 1000) - 86400 * 41,
    rebuild_hint: 'cmake --build build',
    evidence: ['CMakeLists.txt', 'build/CMakeCache.txt'],
    ownership: { state: 'verified_generated' },
    status: 'complete',
    incomplete_reason: null,
    selected_by_default: false,
    reviewable: true,
    project_last_activity: null,
    clean_inclusion: 'holds_other_files',
    other_files: ['notes.md', 'toolchain.local.cmake'],
  },
  {
    id: 'artifact-python-incomplete',
    workspace_id: 'workspace-myproject',
    project_name: 'sdk-python',
    ecosystem: 'python',
    kind: 'python_venv',
    path: '/Users/mock/Myproject/sdk-python/.venv',
    logical_bytes: 877 * MIB,
    allocated_bytes: 860 * MIB,
    file_count: 18201,
    newest_mtime: Math.floor(Date.now() / 1000),
    rebuild_hint: 'uv sync',
    evidence: ['pyproject.toml'],
    ownership: { state: 'verified_generated' },
    status: 'measurement_incomplete',
    incomplete_reason: 'Permission denied while reading one or more entries',
    selected_by_default: false,
    reviewable: true,

    project_last_activity: null,

    clean_inclusion: 'not_verified',
    other_files: [],
  },
  {
    id: 'artifact-node-safety-blocked',
    workspace_id: 'workspace-work',
    project_name: 'unsafe-link-project',
    ecosystem: 'node',
    kind: 'node_modules',
    path: '/Users/mock/work/unsafe-link-project/node_modules',
    logical_bytes: 96 * MIB,
    allocated_bytes: 92 * MIB,
    file_count: 2400,
    newest_mtime: Math.floor(Date.now() / 1000) - 86400 * 7,
    rebuild_hint: 'pnpm install',
    evidence: ['package.json'],
    ownership: { state: 'incomplete', reason: 'unreadable_metadata' },
    status: 'safety_blocked',
    incomplete_reason: 'Project markers could not be verified; cleanup is blocked.',
    selected_by_default: false,
    reviewable: false,

    project_last_activity: null,

    clean_inclusion: 'not_verified',
    other_files: [],
  },
  ...(['svelte_kit_output', 'next_output'] as const).map((kind): DeveloperArtifact => ({
    id: `artifact-${kind}`,
    workspace_id: 'workspace-work',
    project_name: kind === 'next_output' ? 'web-next' : 'web-svelte-kit',
    ecosystem: 'node',
    kind,
    path: kind === 'next_output' ? '/Users/mock/work/web-next/.next' : '/Users/mock/work/web-svelte-kit/.svelte-kit',
    logical_bytes: 124 * MIB,
    allocated_bytes: 120 * MIB,
    file_count: 920,
    newest_mtime: Math.floor(Date.now() / 1000),
    rebuild_hint: 'The framework regenerates its default output during dev/build. Custom configuration is not evaluated.',
    evidence: [`Direct package.json dependency: ${kind === 'next_output' ? 'next' : '@sveltejs/kit'}`],
    ownership: { state: 'verified_generated' },
    status: 'observation_only',
    incomplete_reason: 'Framework output is observed only; cleanup is unavailable until build/dev use and deployment/offline ownership can be verified.',
    selected_by_default: false,
    reviewable: false,

    project_last_activity: null,

    clean_inclusion: 'not_offered',
    other_files: [],
  })),
  ...(['svelte_kit_types', 'next_webpack_cache'] as const).map((kind): DeveloperArtifact => ({
    id: `artifact-${kind}`, workspace_id: 'workspace-work',
    project_name: kind === 'next_webpack_cache' ? 'web-next' : 'web-svelte-kit', ecosystem: 'node', kind,
    path: kind === 'next_webpack_cache' ? '/Users/mock/work/web-next/.next/cache/webpack' : '/Users/mock/work/web-svelte-kit/.svelte-kit/types',
    logical_bytes: 16 * MIB, allocated_bytes: 15 * MIB, file_count: 80, newest_mtime: Math.floor(Date.now() / 1000),
    rebuild_hint: 'Only this verified generated subtree is permanently removed; parent deployment and offline output stay. The framework regenerates it.',
    evidence: ['Browser fixture: positive supported file contract and completed negative project-use observation; native execution rechecks both.'],
    ownership: { state: 'verified_generated' }, status: 'complete', incomplete_reason: null, selected_by_default: false, reviewable: true,
    project_last_activity: null, clean_inclusion: 'not_offered', other_files: [],
  })),
];

const mockApps: InstalledApp[] = [
  {
    id: 'app-vscode',
    name: 'Visual Studio Code',
    bundle_id: 'com.microsoft.VSCode',
    version: '1.104.0',
    display_path: '/Applications/Visual Studio Code.app',
    executable_name: 'Electron',
    logical_size: 612 * MIB,
    allocated_size: 618 * MIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 5,
    last_opened_at: Math.floor(Date.now() / 1000) - 14400,
    install_source: 'application_bundle',
    is_running: false,
    is_system_protected: false,
    quality: 'fresh',
    size_quality: 'fresh',
    incomplete_reason: null,
    skipped_entries: 0,
  },
  {
    id: 'app-docker',
    name: 'Docker',
    bundle_id: 'com.docker.docker',
    version: '4.44.0',
    display_path: '/Applications/Docker.app',
    executable_name: 'Docker',
    logical_size: 1.4 * GIB,
    allocated_size: 1.4 * GIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 2,
    last_opened_at: Math.floor(Date.now() / 1000) - 120,
    install_source: 'application_bundle',
    is_running: true,
    is_system_protected: false,
    quality: 'fresh',
    size_quality: 'fresh',
    incomplete_reason: null,
    skipped_entries: 0,
  },
  {
    id: 'app-obsidian',
    name: 'Obsidian',
    bundle_id: 'md.obsidian',
    version: '1.8.10',
    display_path: '/Applications/Obsidian.app',
    executable_name: 'Obsidian',
    logical_size: 278 * MIB,
    allocated_size: 282 * MIB,
    modified_at: Math.floor(Date.now() / 1000) - 86400 * 31,
    last_opened_at: Math.floor(Date.now() / 1000) - 8294400,
    install_source: 'application_bundle',
    is_running: false,
    is_system_protected: false,
    quality: 'fresh',
    size_quality: 'fresh',
    incomplete_reason: null,
    skipped_entries: 0,
  },
];

interface MockRemovalPlan {
  preview: RemovalPlanPreview;
  itemIds: string[];
}

let activeMockScanId: string | null = null;
let mockScanCancelled = false;
let activeMockDeveloperScanId: string | null = null;
let mockDeveloperScanCancelled = false;
const mockScans = new Map<string, LargeFileScanResult>();
const mockDeveloperScans = new Map<string, DeveloperArtifactScanResult>();
const mockInspections = new Map<string, AppUninstallInspection>();
const mockPlans = new Map<string, MockRemovalPlan>();

function inspectionFor(app: InstalledApp): AppUninstallInspection {
  const inspectionId = `mock-inspection-${app.id}-${Date.now()}`;
  const bundleId = app.bundle_id ?? app.name.toLowerCase().replaceAll(' ', '-');
  const inspection: AppUninstallInspection = {
    inspection_id: inspectionId,
    app,
    related_items: [
      {
        id: `${app.id}-support`,
        name: bundleId,
        display_path: `/Users/mock/Library/Application Support/${bundleId}`,
        kind: 'application_support',
        confidence: 'high',
        evidence: 'Exact CFBundleIdentifier match',
        logical_size: 420 * MIB,
        allocated_size: 424 * MIB,
        selected_by_default: true,
        quality: 'fresh',
        incomplete_reason: null,
        skipped_entries: 0,
      },
      {
        id: `${app.id}-cache`,
        name: bundleId,
        display_path: `/Users/mock/Library/Caches/${bundleId}`,
        kind: 'cache',
        confidence: 'high',
        evidence: 'Exact CFBundleIdentifier match',
        logical_size: 168 * MIB,
        allocated_size: 170 * MIB,
        selected_by_default: true,
        quality: 'fresh',
        incomplete_reason: null,
        skipped_entries: 0,
      },
      {
        id: `${app.id}-name`,
        name: app.name,
        display_path: `/Users/mock/Library/Logs/${app.name}`,
        kind: 'log',
        confidence: 'medium',
        evidence: 'Exact application display-name match',
        logical_size: 18 * MIB,
        allocated_size: 18 * MIB,
        selected_by_default: false,
        quality: 'fresh',
        incomplete_reason: null,
        skipped_entries: 0,
      },
    ],
    incomplete: false,
    warnings: [],
  };
  mockInspections.set(inspectionId, inspection);
  return inspection;
}

// The browser preview never pretends to remove a checkout.
const worktreesMock = createWorktreesMock(
  () => 'The browser preview does not remove worktrees. Use the neati app.'
);

export const mockStorageApi: StorageManagementApi = {
  scanWorktrees: () => worktreesMock.scan(),
  prepareWorktreeRemoval: (scanId, selectedItemIds) => worktreesMock.prepare(scanId, selectedItemIds),
  executeWorktreeRemoval: (planId) => worktreesMock.execute(planId),
  forgetMissingWorktrees: (scanId) => worktreesMock.forgetMissing(scanId),

  async startLargeFileScan(request, onEvent) {
    const scanId = `mock-large-scan-${Date.now()}`;
    activeMockScanId = scanId;
    mockScanCancelled = false;
    const isInstallerFilter = request.filter === 'installers';
    const threshold = Math.max(request.min_size_bytes, isInstallerFilter ? 10 * MIB : 100 * MIB);
    const matchingMockFiles = mockLargeFiles
      .filter((item) => item.logical_size >= threshold)
      .filter((item) => !isInstallerFilter || ['dmg', 'pkg', 'mpkg', 'xip', 'iso'].includes(item.extension ?? ''));
    onEvent({ type: 'started', scan_id: scanId });

    const roots = request.roots.length > 0 ? request.roots : ['downloads', 'desktop', 'documents'];
    for (const root of roots) {
      if (mockScanCancelled) break;
      onEvent({ type: 'root_started', root });
      onEvent({
        type: 'progress',
        root,
        entries_scanned: 1200,
        matches_found: matchingMockFiles.length,
      });
      onEvent({ type: 'root_finished', root });
    }

    const items = mockScanCancelled
      ? []
      : matchingMockFiles;
    for (const item of items) {
      onEvent({ type: 'item_found', item });
    }

    const result: LargeFileScanResult = {
      scan_id: scanId,
      items,
      entries_scanned: mockScanCancelled ? 0 : 3600,
      skipped_entries: 14,
      cancelled: mockScanCancelled,
      truncated: false,
    };
    mockScans.set(scanId, result);
    if (mockScanCancelled) {
      onEvent({ type: 'cancelled', scan_id: scanId });
    } else {
      onEvent({ type: 'finished', result });
    }
    activeMockScanId = null;
    return result;
  },

  async cancelLargeFileScan(scanId) {
    if (activeMockScanId !== scanId) {
      throw new Error('Large-file scan is no longer running');
    }
    mockScanCancelled = true;
  },

  async prepareLargeFileRemoval(scanId, selectedItemIds) {
    const scan = mockScans.get(scanId);
    if (!scan) throw new Error('Large-file inventory expired. Scan again.');
    const selected = scan.items.filter((item) => selectedItemIds.includes(item.id));
    if (selected.length === 0) throw new Error('Select at least one file to permanently delete.');
    const planId = `mock-trash-plan-${Date.now()}`;
    const preview: RemovalPlanPreview = {
      id: planId,
      item_count: selected.length,
      logical_size: selected.reduce((sum, item) => sum + item.logical_size, 0),
      allocated_size: selected.reduce((sum, item) => sum + item.allocated_size, 0),
      expires_at: Math.floor(Date.now() / 1000) + 300,
      size_is_lower_bound: false,
      left_out: [],
    };
    mockPlans.set(planId, { preview, itemIds: selected.map((item) => item.id) });
    return preview;
  },

  async revealLargeFile(itemId) {
    let known = mockLargeFiles.some((item) => item.id === itemId);
    if (!known) {
      for (const scan of mockScans.values()) {
        if (scan.items.some((item) => item.id === itemId)) {
          known = true;
          break;
        }
      }
    }
    if (!known) {
      throw new Error('Large-file item is no longer in the scan inventory. Scan again.');
    }
    // Browser preview has no file manager to open.
  },

  async pickDeveloperWorkspace() {
    return { ...mockDeveloperWorkspaces[0] };
  },

  async registerDeveloperHomeWorkspace() {
    return { ...mockDeveloperWorkspaces[2] };
  },

  async restoreDeveloperWorkspaces() {
    const saved = mockSavedProjectFolders();
    return {
      workspaces: mockDeveloperWorkspaces
        .filter((workspace) => saved.includes(workspace.path))
        .map((workspace) => ({ ...workspace })),
      refused: [],
    };
  },

  async suggestDeveloperWorkspaces() {
    const saved = mockSavedProjectFolders();
    return mockDeveloperWorkspaceSuggestions.filter(
      (suggestion) => !saved.includes(suggestion.path)
    );
  },

  async addSuggestedDeveloperWorkspace(path) {
    const workspace = mockDeveloperWorkspaces.find((candidate) => candidate.path === path);
    if (!workspace || !mockDeveloperWorkspaceSuggestions.some((suggestion) => suggestion.path === path)) {
      throw new Error('That folder is no longer a suggestion. Use Add folder to choose it.');
    }
    return { ...workspace };
  },

  async startDeveloperArtifactScan(workspaceIds, onEvent) {
    const scanId = `mock-developer-scan-${Date.now()}`;
    activeMockDeveloperScanId = scanId;
    mockDeveloperScanCancelled = false;
    const wholeHome = workspaceIds.includes('workspace-this-mac');
    const selectedWorkspaces = wholeHome
      ? mockDeveloperWorkspaces.filter((workspace) => workspace.id === 'workspace-this-mac')
      : mockDeveloperWorkspaces.filter((workspace) => workspaceIds.includes(workspace.id));
    onEvent({
      type: 'started',
      scan_id: scanId,
      workspace_count: selectedWorkspaces.length,
    });
    // A whole-home preview reports the gated Downloads folder the way a macOS
    // denial does, so the preview exercises the uninspected notice and retry.
    const uninspected: Required<DeveloperArtifactScanResult>['uninspected'] = wholeHome
      ? [
          {
            path: '/Users/mock/Downloads',
            name: 'Downloads',
            reason: 'permission_denied',
            retryable: true,
          },
        ]
      : [];
    for (const entry of uninspected) {
      onEvent({ type: 'uninspected', ...entry });
    }
    const items: DeveloperArtifact[] = [];
    for (const workspace of selectedWorkspaces) {
      if (mockDeveloperScanCancelled) break;
      onEvent({ type: 'workspace_started', workspace });
      const workspaceArtifacts = wholeHome
        ? mockDeveloperArtifacts.map((artifact) => ({
            ...artifact,
            workspace_id: workspace.id,
          }))
        : mockDeveloperArtifacts.filter((item) => item.workspace_id === workspace.id);
      for (const observedArtifact of workspaceArtifacts) {
        const artifact = frameworkArtifactForPreview(observedArtifact, previewPlatform());
        if (mockDeveloperScanCancelled) break;
        onEvent({
          type: 'project_discovered',
          workspace_id: workspace.id,
          project_name: artifact.project_name,
          ecosystem: artifact.ecosystem,
        });
        onEvent({
          type: 'artifact_measurement_started',
          artifact_id: artifact.id,
          project_name: artifact.project_name,
          kind: artifact.kind,
        });
        items.push({ ...artifact, evidence: [...artifact.evidence] });
        onEvent({ type: 'artifact_found', artifact });
        onEvent({
          type: 'progress',
          workspace_id: workspace.id,
          discovered_count: items.length,
          measured_count: items.length,
          skipped_entries: artifact.status === 'complete' ? 0 : 1,
        });
      }
      onEvent({ type: 'workspace_finished', workspace_id: workspace.id });
    }
    const result: DeveloperArtifactScanResult = {
      scan_id: scanId,
      items,
      discovered_count: items.length,
      measured_count: items.length,
      skipped_entries:
        items.filter((item) => item.status !== 'complete').length + uninspected.length,
      cancelled: mockDeveloperScanCancelled,
      truncated: false,
      uninspected,
    };
    mockDeveloperScans.set(scanId, result);
    if (result.cancelled) onEvent({ type: 'cancelled', scan_id: scanId });
    onEvent({ type: 'finished', result });
    activeMockDeveloperScanId = null;
    return result;
  },

  async cancelDeveloperArtifactScan(scanId) {
    if (activeMockDeveloperScanId !== scanId) {
      throw new Error('Developer artifact scan is no longer running');
    }
    mockDeveloperScanCancelled = true;
  },

  async prepareDeveloperArtifactCleanup(scanId, selectedItemIds) {
    const scan = mockDeveloperScans.get(scanId);
    if (!scan) throw new Error('neati looked at these project folders too long ago. Scan them again.');
    if (scan.cancelled) throw new Error('This scan was cancelled. Scan the workspace again before cleanup.');
    const requestedIds = new Set(selectedItemIds);
    const selected = scan.items.filter((item) => requestedIds.has(item.id));
    if (selected.length === 0) {
      throw new Error('Select at least one developer artifact to permanently delete.');
    }
    if (selected.length !== requestedIds.size) {
      throw new Error('The developer-artifact inventory changed. Scan the workspace again.');
    }
    if (selected.some((item) => item.status === 'safety_blocked')) {
      throw new Error('Some selected artifacts are blocked because their cleanup safety checks could not be verified.');
    }
    if (selected.some((item) => item.status === 'observation_only')) {
      throw new Error('Framework output is observation-only; cleanup is unavailable.');
    }
    if (selected.some((item) => item.ownership.state !== 'verified_generated')) {
      throw new Error('Artifact ownership is unverified; cleanup is unavailable.');
    }
    if (selected.some((item) => item.status === 'scan_cancelled')) {
      throw new Error('Cancelled artifacts require a new scan before cleanup.');
    }
    if (selected.some((item, index) => selected.slice(index + 1).some(other => artifactPathsOverlap(item.path, other.path)))) {
      throw new Error('A whole artifact and its child overlap. Select one removal scope per directory.');
    }
    const planId = `mock-developer-trash-plan-${Date.now()}`;
    const preview: RemovalPlanPreview = {
      id: planId,
      item_count: selected.length,
      logical_size: selected.reduce((sum, item) => sum + item.logical_bytes, 0),
      allocated_size: selected.reduce((sum, item) => sum + item.allocated_bytes, 0),
      expires_at: Math.floor(Date.now() / 1000) + 300,
      size_is_lower_bound: selected.some((item) => item.status === 'measurement_incomplete'),
      left_out: [],
    };
    mockPlans.set(planId, { preview, itemIds: selected.map((item) => item.id) });
    return preview;
  },

  async getInstalledApps(): Promise<InstalledAppInventory> {
    return {
      apps: mockApps.map((app) => ({ ...app })),
      quality: 'fresh',
      skipped_entry_count: 0,
      incomplete_reasons: [],
    };
  },

  async getAppLeftovers(): Promise<AppLeftoverInventory> {
    return mockAppLeftoversForPlatform(previewPlatform());
  },

  async getAppIcon() {
    // The preview has no app bundles to read.
    return null;
  },

  async previewAppQuit(appId) {
    const app = mockApps.find((candidate) => candidate.id === appId);
    if (!app) throw new Error('The list of apps changed. Refresh and try again.');
    return { name: app.name, lease_ids: ['mock-lease-app-quit'] };
  },

  async inspectAppUninstall(appId) {
    const app = mockApps.find((candidate) => candidate.id === appId);
    if (!app) throw new Error('Application inventory is stale. Refresh applications.');
    if (app.is_running) throw new Error(`Quit ${app.name} before reviewing uninstall data.`);
    return inspectionFor({ ...app });
  },

  async prepareAppUninstall(inspectionId, selectedRelatedIds) {
    const inspection = mockInspections.get(inspectionId);
    if (!inspection) throw new Error('App uninstall review expired. Review the app again.');
    const selectedRelated = inspection.related_items.filter((item) =>
      selectedRelatedIds.includes(item.id)
    );
    const planId = `mock-app-trash-plan-${Date.now()}`;
    const preview: RemovalPlanPreview = {
      id: planId,
      item_count: selectedRelated.length + 1,
      logical_size:
        inspection.app.logical_size +
        selectedRelated.reduce((sum, item) => sum + item.logical_size, 0),
      allocated_size:
        inspection.app.allocated_size +
        selectedRelated.reduce((sum, item) => sum + item.allocated_size, 0),
      expires_at: Math.floor(Date.now() / 1000) + 300,
      size_is_lower_bound: isSelectedAppTrashLowerBound(inspection, selectedRelatedIds),
      left_out: [],
    };
    mockPlans.set(planId, {
      preview,
      itemIds: [inspection.app.id, ...selectedRelated.map((item) => item.id)],
    });
    return preview;
  },

  async executeRemovalPlan(planId) {
    const plan = mockPlans.get(planId);
    if (!plan) throw new Error('Removal plan not found or already used');
    mockPlans.delete(planId);
    return {
      removed_count: plan.itemIds.length,
      partial_count: 0,
      failed_count: 0,
      skipped_count: 0,
      removed_allocated_size: plan.preview.allocated_size,
      items: plan.itemIds.map((itemId) => ({
        item_id: itemId,
        status: 'success' as const,
        message: 'Permanently removed',
      })),
      size_is_lower_bound: plan.preview.size_is_lower_bound ?? false,
    };
  },
};
