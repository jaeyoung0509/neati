import type { ConfirmItem } from '../components/ConfirmDialog.svelte';
import { countLabel, formatBytes, shortNames } from './format';
import type { LogoNames } from './toolLogos';
import type {
  DeveloperArtifact,
  DeveloperArtifactKind,
  DeveloperArtifactStatus,
  DeveloperArtifactUninspected,
  DeveloperArtifactUninspectedReason,
  DeveloperWorkspaceSuggestion,
} from '../models/types';

/**
 * One name per developer artifact kind, shared by every view that lists them. The command line
 * says the same (`DeveloperArtifactKind::label` in Rust, and a test there compares both).
 */
const KIND_LABELS: Record<DeveloperArtifactKind, string> = {
  cargo_target: 'Rust build output',
  node_modules: 'Node dependencies',
  svelte_kit_output: 'SvelteKit output',
  svelte_kit_types: 'SvelteKit generated types',
  next_webpack_cache: 'Next.js Webpack build cache',
  next_output: 'Next.js output',
  python_venv: 'Python environment',
  go_module_cache: 'Go module cache',
  maven_target: 'Maven target',
  sbt_target: 'sbt target',
  clojure_target: 'Clojure target',
  gradle_build: 'Gradle build',
  gradle_cache: 'Gradle cache',
  composer_vendor: 'Composer vendor',
  ruby_bundle: 'Ruby bundle',
  dotnet_bin: '.NET bin',
  dotnet_obj: '.NET obj',
  c_make_build: 'CMake build',
  swift_build: 'Swift build',
  flutter_tooling: 'Flutter tooling',
  elixir_build: 'Elixir build',
  elixir_deps: 'Elixir dependencies',
  erlang_build: 'Erlang build',
  haskell_stack_work: 'Stack work',
  haskell_dist_newstyle: 'Cabal build',
  zig_cache: 'Zig cache',
  terraform_cache: 'Terraform cache',
  python_bytecode_cache: 'Python bytecode cache',
  pytest_cache: 'pytest cache',
  mypy_cache: 'mypy cache',
  ruff_cache: 'Ruff cache',
  tox_environments: 'tox environments',
  nox_environments: 'nox environments',
  turbo_cache: 'Turborepo cache',
  angular_cache: 'Angular CLI cache',
  nx_cache: 'Nx cache',
  unity_library: 'Unity Library',
  unity_temp: 'Unity Temp',
  unity_obj: 'Unity Obj',
  unity_logs: 'Unity logs',
  unreal_intermediate: 'Unreal Intermediate',
  unreal_derived_data_cache: 'Unreal derived data cache',
  godot_cache: 'Godot import cache',
  elm_stuff: 'Elm build cache',
  clojure_cpcache: 'Clojure classpath cache',
  bloop_cache: 'Bloop build server',
  metals_cache: 'Metals index',
  cargo_stale_units: 'Old Rust build units',
};

export function developerArtifactKindLabel(kind: DeveloperArtifactKind): string {
  return KIND_LABELS[kind];
}

/** The folder a kind lives in, as a person sees it in a project. */
const SCOPE_LABELS: Record<DeveloperArtifactKind, string> = {
  cargo_target: 'target/',
  node_modules: 'node_modules/',
  svelte_kit_output: '.svelte-kit/',
  svelte_kit_types: '.svelte-kit/types/',
  next_output: '.next/',
  next_webpack_cache: '.next/cache/webpack/',
  python_venv: 'venv/',
  go_module_cache: 'pkg/mod/',
  maven_target: 'target/',
  sbt_target: 'target/',
  clojure_target: 'target/',
  gradle_build: 'build/',
  gradle_cache: '.gradle/',
  composer_vendor: 'vendor/',
  ruby_bundle: 'vendor/bundle/',
  dotnet_bin: 'bin/',
  dotnet_obj: 'obj/',
  c_make_build: 'build/',
  swift_build: '.build/',
  flutter_tooling: '.dart_tool/',
  elixir_build: '_build/',
  elixir_deps: 'deps/',
  erlang_build: '_build/',
  haskell_stack_work: '.stack-work/',
  haskell_dist_newstyle: 'dist-newstyle/',
  zig_cache: '.zig-cache/',
  terraform_cache: '.terraform/',
  python_bytecode_cache: '__pycache__/',
  pytest_cache: '.pytest_cache/',
  mypy_cache: '.mypy_cache/',
  ruff_cache: '.ruff_cache/',
  tox_environments: '.tox/',
  nox_environments: '.nox/',
  turbo_cache: '.turbo/',
  angular_cache: '.angular/',
  nx_cache: '.nx/',
  unity_library: 'Library/',
  unity_temp: 'Temp/',
  unity_obj: 'Obj/',
  unity_logs: 'Logs/',
  unreal_intermediate: 'Intermediate/',
  unreal_derived_data_cache: 'DerivedDataCache/',
  godot_cache: '.godot/',
  elm_stuff: 'elm-stuff/',
  clojure_cpcache: '.cpcache/',
  bloop_cache: '.bloop/',
  metals_cache: '.metals/',
  cargo_stale_units: 'target/ · old builds only',
};

/** What removing this artifact covers, or that nothing is offered. */
export function artifactScopeLabel(item: DeveloperArtifact): string {
  if (item.status === 'observation_only' && (item.kind === 'svelte_kit_output' || item.kind === 'next_output')) {
    return 'Shown only';
  }
  if (item.kind === 'python_venv' && item.path.endsWith('/.venv')) return '.venv/';
  return SCOPE_LABELS[item.kind];
}

/** What a build folder holds that no build wrote, in one line; null for nothing. */
export function otherFilesNote(item: DeveloperArtifact): string | null {
  if (item.other_files === null) return 'neati could not look through all of it, so it may hold files of yours.';
  return item.other_files.length > 0 ? `Also holds ${shortNames(item.other_files)}, which no build wrote.` : null;
}

/** What a question about these folders lists: each, and every file of yours in it. */
export function artifactQuestionRows(items: readonly DeveloperArtifact[]): ConfirmItem[] {
  return items.flatMap((item) => {
    const kind = developerArtifactKindLabel(item.kind);
    return [
      {
        id: item.id, name: item.project_name, detail: `${kind} · ${item.path}`,
        size: `${item.status === 'measurement_incomplete' ? '≥ ' : ''}${formatBytes(item.allocated_bytes)}`, logo: artifactLogo(item),
      },
      ...(item.other_files ?? []).map((name) => ({ id: `${item.id}:${name}`, name, detail: 'No build wrote this.', inside: true })),
    ];
  });
}

/** What deleting these folders means. What no build wrote does not come back. */
export function removalConsequence(items: readonly DeveloperArtifact[]): string {
  return items.some((item) => otherFilesNote(item) !== null)
    ? 'Deleting is permanent. Your tools can build these again, but not the files of yours in them.'
    : 'Deleting is permanent, but your code and settings stay, and your tools can build these again.';
}

/** What a person agrees to before these folders are deleted, beyond the list that names each of them. */
export function removalConsents(items: readonly DeveloperArtifact[]): { id: string; label: string }[] {
  const consents = [];
  if (items.some((item) => item.status === 'measurement_incomplete')) {
    consents.push({ id: 'partial', label: 'Delete them even if they are larger than shown' });
  }
  const named = items.flatMap((item) => (item.other_files ?? []).map((name) => `${item.project_name}/${name}`));
  const unclear = items.filter((item) => item.other_files === null).map((item) => item.project_name);
  if (named.length > 0) {
    const what = named.length === 1 ? `${named[0]}, which no build wrote` : `the ${named.length} items no build wrote`;
    consents.push({ id: 'other-files', label: `Also delete ${what}` });
  }
  if (unclear.length > 0) {
    consents.push({ id: 'unclear', label: `Delete files of yours too, if any are in ${shortNames(unclear)}` });
  }
  return consents;
}

/** What the mark of a project folder is looked up by: "Old Rust build units" names no tool first. */
export function artifactLogo(item: DeveloperArtifact): LogoNames {
  return [developerArtifactKindLabel(item.kind), item.ecosystem];
}

export function artifactStatusLabel(status: DeveloperArtifactStatus): string {
  switch (status) {
    case 'measurement_incomplete':
      return 'Partly measured';
    case 'safety_blocked':
      return 'Kept for safety';
    case 'scan_cancelled':
      return 'Scan stopped early';
    case 'observation_only':
      return 'Shown only';
    default:
      return '';
  }
}

const FRAMEWORK_KINDS: readonly DeveloperArtifactKind[] = [
  'svelte_kit_output',
  'svelte_kit_types',
  'next_output',
  'next_webpack_cache',
];

export function uninspectedReasonLabel(reason: DeveloperArtifactUninspectedReason): string {
  return reason === 'permission_denied'
    ? 'The system did not let neati look inside.'
    : 'neati could not read this folder.';
}

export function uninspectedStatusLabel(entry: DeveloperArtifactUninspected): string {
  return entry.retryable ? 'Needs permission' : 'Unreadable';
}

/** Why a folder is suggested: its projects and recent agent work in it. */
export function suggestionFacts(suggestion: DeveloperWorkspaceSuggestion): string {
  const projects = `${countLabel(suggestion.project_count, 'project')}`;
  return suggestion.agent_sessions > 0
    ? `${projects} · coding agents worked here in ${suggestion.agent_sessions} recent ${suggestion.agent_sessions === 1 ? 'session' : 'sessions'}`
    : projects;
}
