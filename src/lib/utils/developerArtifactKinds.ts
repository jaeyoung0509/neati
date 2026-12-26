import type {
  DeveloperArtifact,
  DeveloperArtifactKind,
  DeveloperArtifactStatus,
  DeveloperArtifactUninspected,
  DeveloperArtifactUninspectedReason,
  DeveloperWorkspaceSuggestion,
} from '../models/types';

/** One name per developer artifact kind, shared by every view that lists them. */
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
  cargo_stale_units: 'target/ · superseded units only',
};

/** What removing this artifact covers, or that nothing is offered. */
export function artifactScopeLabel(item: DeveloperArtifact): string {
  if (item.status === 'observation_only' && (item.kind === 'svelte_kit_output' || item.kind === 'next_output')) {
    return 'Observed output · no cleanup scope';
  }
  if (item.kind === 'python_venv' && item.path.endsWith('/.venv')) return '.venv/';
  return SCOPE_LABELS[item.kind];
}

export function ecosystemLabel(item: DeveloperArtifact): string {
  return item.ecosystem === 'dotnet'
    ? '.NET'
    : item.ecosystem.charAt(0).toUpperCase() + item.ecosystem.slice(1);
}

export function artifactStatusLabel(status: DeveloperArtifactStatus): string {
  switch (status) {
    case 'measurement_incomplete':
      return 'Partial measurement';
    case 'safety_blocked':
      return 'Blocked · safety check';
    case 'scan_cancelled':
      return 'Blocked · scan incomplete';
    case 'observation_only':
      return 'Observed only · cleanup unavailable';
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

export function isFrameworkOutput(kind: DeveloperArtifactKind): boolean {
  return FRAMEWORK_KINDS.includes(kind);
}

export function uninspectedReasonLabel(reason: DeveloperArtifactUninspectedReason): string {
  return reason === 'permission_denied'
    ? 'The operating system refused access, so this folder was not inspected.'
    : 'This folder could not be read, so it was not inspected.';
}

export function uninspectedStatusLabel(entry: DeveloperArtifactUninspected): string {
  return entry.retryable ? 'Permission refused · retry allowed' : 'Unreadable';
}

/** Why a folder is suggested: its projects and recent agent work in it. */
export function suggestionFacts(suggestion: DeveloperWorkspaceSuggestion): string {
  const projects = `${suggestion.project_count} ${suggestion.project_count === 1 ? 'project' : 'projects'}`;
  return suggestion.agent_sessions > 0
    ? `${projects} · coding agents worked here in ${suggestion.agent_sessions} recent ${suggestion.agent_sessions === 1 ? 'session' : 'sessions'}`
    : projects;
}
