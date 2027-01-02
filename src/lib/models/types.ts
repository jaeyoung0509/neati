// Re-export generated types from Tauri Specta bindings
export type { TemporaryContentKind, TemporaryRemovalMode, TemporaryReviewConsent, TemporaryRemovalOption, TemporaryReviewPreview, TemporaryStorageEvent, TemporaryStorageInventory, TemporaryStorageItem, TemporaryUsageObservation, TemporaryUsageState } from '../bindings/tauri';
export type {
  EmptyTrashPreview,
  EmptyTrashResult,
  EmptyTrashItemResult,
  CleanupQuitApp,
  AppQuitPreview,
  CleanupQuitPreview,
  AgentActivitySnapshot,
  AgentActivityStatus,
  AgentAdapterHealth,
  AgentAdapterState,
  AgentEvidence,
  AgentIntegrationInfo,
  AgentIntegrationResult,
  AgentNotificationPreferences,
  AgentQuickSessionRow,
  AgentQuickSummary,
  AgentSession,
  AttentionReason,
  ApplicationIdentity,
  AgentWait,
  IdenticalReport,
  IdenticalSearchProgress,
  SharedOutcome,
  IdenticalGroup,
  KeptCopy,
  KeptReason,
  DiskMapFolder,
  DiskMapProgress,
  DiskMapItem,
  DiskEntryKind,
  KnownPlace,
  RustToolchain,
  ClaudeVersion,
  ClaudeVersionUse,
  ToolReport,
  ToolUpdate,
  ToolchainUse,
  UnneededTools,
  WaitKind,
  AwakeAgentId,
  AppInstallSource,
  AppLeftoverClassification,
  AppLeftoverInventory,
  AppLeftoverItem,
  AppRelatedConfidence,
  AppRelatedItem,
  AppRelatedKind,
  AppUninstallInspection,
  AwakeBehavior,
  AwakeRule,
  AwakeRuleEvaluation,
  BatteryChargeState,
  BatteryMetrics,
  BatteryPresence,
  AwakeRuleStatus,
  AwakeState,
  AuditEntry,
  AutopilotPreferences,
  BudgetPeriod,
  BudgetStatus,
  BackgroundLoopHealth_Deserialize,
  BackgroundLoopHealth_Serialize,
  Category,
  CategoryResult,
  CacheArtifactKind,
  CacheManagementMode,
  CacheMetadata,
  CacheUsageConfidence,
  CacheSizeSemantics,
  CleanEvent,
  CleanFailureReason,
  CleanItemResult,
  CleanResult,
  CleanStatus,
  CleanupFailure,
  CleanupFailureScope,
  CleanupDisposition,
  CleanupEligibility,
  CleanupMode,
  ControlCenterQuickSummary,
  AppProcessorUse,
  CpuMetrics,
  HeatLevel,
  HeatReading,
  CpuSampleState,
  DashboardTab_Deserialize,
  DashboardTab_Serialize,
  DevelopmentListener,
  DeveloperArtifact,
  DeveloperArtifactKind,
  CleanInclusion,
  AutomaticCleanInterval,
  AutomaticCleanSettings,
  AutomaticCleanWait,
  WorktreeAgent,
  WorktreeForgetResult,
  WorktreeInventory,
  WorktreeItem,
  WorktreeRemovalFailure,
  WorktreeRemovalPreview,
  WorktreeRemovalResult,
  WorktreeState,
  CleanupRules,
  IdleRule,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperArtifactStatus,
  DeveloperArtifactUninspected,
  DeveloperArtifactUninspectedReason,
  DeveloperEcosystem,
  DeveloperWorkspace,
  DeveloperWorkspaceRefusal,
  DeveloperWorkspaceRestore,
  DeveloperWorkspaceSuggestion,
  DiagnosticsSnapshot,
  EnvironmentReport,
  SelfCheckRow,
  DiskVolume,
  DockerContainerItem,
  DockerImageItem,
  DockerOverview,
  DockerResourceUsage,
  DockerStatus,
  DockerVolumeItem,
  FileSize,
  InstalledApp,
  InstalledAppInventory,
  LargeFileFilter,
  LargeFileItem,
  LargeFileKind,
  LargeFileScanEvent,
  LargeFileScanRequest,
  LargeFileScanResult,
  ListenerExposure,
  ListenerProtocol,
  LocalModelItem,
  LocalModelInventory,
  LocalAlertBudget,
  ManualProviderUsage,
  MemoryMetrics,
  MemoryPressure,
  MemoryTerminationMode,
  MemoryTerminationOutcome,
  MemoryTerminationResult,
  MoneyMicros,
  NormalizedSafetyEvidence,
  ObservationPeriod,
  ObservationQuality,
  ObservationScope,
  ObservationSourceKind,
  ModelSource,
  PlanPreview,
  PlanRefusalPreview,
  PlanTargetPreview,
  PowerCondition,
  PowerSourceType,
  ProcessMemory,
  ProcessOwnership,
  PlatformCapabilities,
  PlatformContext,
  UpdateCheck,
  LaunchAtLogin,
  AiProfileTool,
  AiToolProfile,
  AiToolProfileSuggestion,
  CleanupHistoryEntry,
  PlatformFeatureCapability,
  PlatformFeatureStatus,
  PlatformKind,
  PublishedScan,
  ProjectContext,
  ProjectIdentity,
  ProviderId_Deserialize,
  ProviderId_Serialize,
  ProviderDescriptor_Deserialize,
  ProviderDescriptor_Serialize,
  AiAccountUsage_Serialize,
  AiProviderUsage_Deserialize,
  AiProviderUsage_Serialize,
  AiUsageSnapshot_Deserialize,
  AiUsageSnapshot_Serialize,
  ProviderMetric,
  ProviderObservation,
  CredentialKind,
  QuickPanelSection,
  RecommendationKind,
  ReleaseDevelopmentListenerResult,
  ReleaseMode,
  ReleaseOutcome,
  RiskSummary,
  RiskTier,
  ResourceAttribution,
  SafetyFinding,
  SafetyFindingKind,
  SafetySnapshot,
  FindingSeverity,
  GitChangeSummary,
  ScanEvent,
  ScanDiscovery,
  ScanGap,
  ScanGapKind,
  ScanItem,
  ScanResult,
  SnapshotQuality,
  SelectedApplication,
  UsageSummary,
  UsageSupport,
  UsageWindow,
  LimitScope,
  NeatiSettings_Deserialize,
  NeatiSettings_Serialize,
} from '../bindings/tauri';

import type {
  AutomaticCleanStatus_Serialize,
  AiControlPreferences_Serialize,
  AiControlCenterSnapshot_Serialize,
  BackgroundLoopHealth_Serialize,
  AiAccountUsage_Serialize,
  AiProviderUsage_Serialize,
  AiUsageSnapshot_Serialize,
  DashboardRoute_Serialize,
  DashboardTab_Serialize,
  ProviderDescriptor_Serialize,
  ProviderId_Serialize,
  Recommendation_Serialize,
  RecommendationPreview_Serialize,
  RemovalItemResult_Serialize,
  RemovalPlanPreview_Serialize,
  RemovalResult_Serialize,
  NeatiSettings_Serialize,
  OneButtonItem_Serialize,
  OneButtonOutcome_Serialize,
  OneButtonPreview_Serialize,
  AgentSessionInventory_Serialize,
  AgentSessionProject_Serialize,
  AgentSessionSummary_Serialize,
  AgentSessionToolTotal_Serialize,
  SessionBundlePreview_Serialize,
  SessionExportOutcome_Serialize,
  SessionExportPreview_Serialize,
  AgentLeftover_Serialize,
  KeptSession_Serialize,
  SessionDeleteOutcome_Serialize,
  SessionDeletePreview_Serialize,
  SessionKeepOutcome_Serialize,
  TaskFinishOutcome_Serialize,
  TaskFinishPreview_Serialize,
  DiskGrowth_Serialize,
  ActiveShare_Serialize,
  FileInboxStatus_Serialize,
  ActiveInbox_Serialize,
  InboxFile_Serialize,
  FileShareStatus_Serialize,
  ShareConfirmation_Serialize,
  ShareFile_Serialize,
  ShareSelection_Serialize,
} from '../bindings/tauri';

export type { OneButtonActivity, OneButtonSource } from '../bindings/tauri';
export type {
  AgentSkillInstall,
  AgentSkillState,
  AgentSkillStatus,
  AgentSkillTarget,
  CommandLineStatus,
} from '../bindings/tauri';
// Other apps on this Mac (#610, #611): names and states; ids name them back.
export type {
  AppUpdate,
  AppUpgrade,
  AppUpdateReport,
  StartupInventory,
  StartupItem,
} from '../bindings/tauri';
// Sending files (#580): names and counts, never a path.
export type { InboxSelection, ShareEnd, ShareFileWarning, ShareReach, ShareTerms } from '../bindings/tauri';
// Agent sessions (#508, #509): the window only ever receives these shapes.
export type {
  AgentSessionIssue,
  AgentSessionTool,
  ProjectFolderState,
  SecretFinding,
  SecretKind,
  SessionBundleProject,
  SessionImportOutcome,
  SessionRemap,
  SessionRetention,
  KeptCopyState,
  AgentLeftoverStop,
  LeftoverHold,
  TaskFinishChoice,
} from '../bindings/tauri';
export type AgentLeftover = AgentLeftover_Serialize;
export type KeptSession = KeptSession_Serialize;
export type SessionDeleteOutcome = SessionDeleteOutcome_Serialize;
export type SessionDeletePreview = SessionDeletePreview_Serialize;
export type SessionKeepOutcome = SessionKeepOutcome_Serialize;
export type TaskFinishOutcome = TaskFinishOutcome_Serialize;
export type TaskFinishPreview = TaskFinishPreview_Serialize;
export type DiskGrowth = DiskGrowth_Serialize;
export type AgentSessionInventory = AgentSessionInventory_Serialize;
export type AgentSessionProject = AgentSessionProject_Serialize;
export type AgentSessionSummary = AgentSessionSummary_Serialize;
export type AgentSessionToolTotal = AgentSessionToolTotal_Serialize;
export type SessionBundlePreview = SessionBundlePreview_Serialize;
export type SessionExportOutcome = SessionExportOutcome_Serialize;
export type ActiveShare = ActiveShare_Serialize;
export type ActiveInbox = ActiveInbox_Serialize;
export type FileInboxStatus = FileInboxStatus_Serialize;
export type InboxFile = InboxFile_Serialize;
export type FileShareStatus = FileShareStatus_Serialize;
export type ShareConfirmation = ShareConfirmation_Serialize;
export type ShareFile = ShareFile_Serialize;
export type ShareSelection = ShareSelection_Serialize;
export type SessionExportPreview = SessionExportPreview_Serialize;

// Results: the window only ever receives these shapes.
export type AutomaticCleanStatus = AutomaticCleanStatus_Serialize;
export type RemovalItemResult = RemovalItemResult_Serialize;
export type RemovalPlanPreview = RemovalPlanPreview_Serialize;
export type RemovalResult = RemovalResult_Serialize;
// One-button Clean (#500).
export type OneButtonItem = OneButtonItem_Serialize;
export type OneButtonOutcome = OneButtonOutcome_Serialize;
export type OneButtonPreview = OneButtonPreview_Serialize;

// In the frontend runtime, settings, snapshots, and provider structures are always fully resolved/serialized shapes
export type NeatiSettings = NeatiSettings_Serialize;
export type AiControlPreferences = AiControlPreferences_Serialize;
export type DashboardTab = DashboardTab_Serialize;
export type DashboardRoute = DashboardRoute_Serialize;
export type Recommendation = Recommendation_Serialize;
export type RecommendationPreview = RecommendationPreview_Serialize;
export type AiControlCenterSnapshot = AiControlCenterSnapshot_Serialize;
export type BackgroundLoopHealth = BackgroundLoopHealth_Serialize;
export type ProviderId = ProviderId_Serialize;
export type AiProviderUsage = AiProviderUsage_Serialize;
export type AiAccountUsage = AiAccountUsage_Serialize;
export type AiUsageSnapshot = AiUsageSnapshot_Serialize;
export type ProviderDescriptor = ProviderDescriptor_Serialize;

// Frontend-specific helper types and aliases
export type AiProviderId = ProviderId;

/** The primary volume's reading, which Home and the Quick Panel show. */
export type PrimaryDisk = Pick<import('../bindings/tauri').DiskVolume, 'mount_point' | 'total_bytes' | 'used_bytes' | 'available_bytes' | 'percent_used'>;
