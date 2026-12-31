<script lang="ts">
  import { countLabel } from '../../utils/format';
  import Select from '../Select.svelte';
  import { settingsStore } from '../../stores/settings.svelte';
  import { projectCleanupStore } from '../../stores/projectCleanup.svelte';
  import { resolveCleanupRules, type ResolvedCleanupRules } from '../../utils/cleanupRules';
  import Card from '../Card.svelte';
  import Switch from '../Switch.svelte';

  /**
   * The person's rules for project leftovers in one-button Clean (#504).
   * The backend owns the decision; this only edits the saved rules.
   */
  const BUILD_OUTPUT_DAYS = [0, 3, 7, 14, 30, 60, 90];
  const DEPENDENCY_DAYS = [7, 14, 30, 60, 90, 180];
  const WORKTREE_DAYS = [1, 3, 7, 14, 30, 60];
  const STALE_UNIT_DAYS = [1, 3, 7, 14, 30];

  let rules = $derived<ResolvedCleanupRules>(resolveCleanupRules(settingsStore.settings.cleanup_rules));

  async function save(next: ResolvedCleanupRules) {
    // Inclusion is decided at scan time, so a saved rule asks for a fresh
    // project check; the backend also refuses to reuse the old decision.
    if (await settingsStore.save({ cleanup_rules: next })) {
      void projectCleanupStore.refresh();
    }
  }

  function buildOutputLabel(days: number): string {
    return days === 0 ? 'Whenever nothing has it open' : `After ${days} days without work`;
  }
</script>

<div class="space-y-3">
  <div>
    <h2 class="text-meta text-muted-foreground">
      In your project folders
    </h2>
    <p class="text-meta text-muted-foreground mt-1">
      Clean deletes these permanently, and your projects make them again. Anything in use stays.
    </p>
  </div>
  <Card class="px-4 py-0 divide-y divide-border">
    <div class="flex items-start justify-between gap-5 text-meta py-3.5">
      <div class="min-w-0">
        <label for="cleanup-build-output-days" class="text-body text-foreground">Build output</label>
        <div class="text-meta text-muted-foreground mt-0.5">
          What Cargo, Gradle, Maven, CMake, Swift, Zig and .NET compile.
        </div>
      </div>
      <Select
        id="cleanup-build-output-days"
        value={rules.build_output_min_idle_days}
        options={BUILD_OUTPUT_DAYS.map((days) => ({ value: days, label: buildOutputLabel(days) }))}
        onchange={(days) => save({ ...rules, build_output_min_idle_days: days })}
      />
    </div>

    <div class="flex items-start justify-between gap-5 text-meta py-3.5">
      <div class="min-w-0">
        <div class="text-body text-foreground">Old Rust build parts</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          Parts of target that newer builds no longer use. The current build stays.
        </div>
        {#if rules.stale_build_units.enabled}
          <div class="mt-2 flex items-center gap-2">
            <label for="cleanup-stale-unit-days" class="text-muted-foreground">Unused for</label>
            <Select
              id="cleanup-stale-unit-days"
              value={rules.stale_build_units.idle_days}
              options={STALE_UNIT_DAYS.map((days) => ({ value: days, label: `${countLabel(days, 'day')} before the newest build` }))}
              onchange={(days) => save({ ...rules, stale_build_units: { ...rules.stale_build_units, idle_days: days } })}
            />
          </div>
        {/if}
      </div>
      <Switch
        checked={rules.stale_build_units.enabled}
        onchange={(enabled) => save({ ...rules, stale_build_units: { ...rules.stale_build_units, enabled } })}
        ariaLabel="Old Rust build parts"
      />
    </div>

    <div class="flex items-start justify-between gap-5 text-meta py-3.5">
      <div class="min-w-0">
        <div class="text-body text-foreground">Dependencies of quiet projects</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          node_modules, Python environments and the like. Only with a lockfile, so installing brings back the same ones.
        </div>
        {#if rules.dependency_stores.enabled}
          <div class="mt-2 flex items-center gap-2">
            <label for="cleanup-dependency-days" class="text-muted-foreground">Include after</label>
            <Select
              id="cleanup-dependency-days"
              value={rules.dependency_stores.idle_days}
              options={DEPENDENCY_DAYS.map((days) => ({ value: days, label: `${days} days without work` }))}
              onchange={(days) => save({ ...rules, dependency_stores: { ...rules.dependency_stores, idle_days: days } })}
            />
          </div>
        {/if}
      </div>
      <Switch
        checked={rules.dependency_stores.enabled}
        onchange={(enabled) => save({ ...rules, dependency_stores: { ...rules.dependency_stores, enabled } })}
        ariaLabel="Dependencies of quiet projects"
      />
    </div>

    <div class="flex items-start justify-between gap-5 text-meta py-3.5">
      <div class="min-w-0">
        <div class="text-body text-foreground">Finished worktrees</div>
        <div class="text-meta text-muted-foreground mt-0.5">
          Checkouts with everything committed that nothing uses. Your branches and commits stay.
        </div>
        <div class="mt-2 flex items-center gap-2">
          <label for="cleanup-worktree-days" class="text-muted-foreground">Finished after</label>
          <Select
              id="cleanup-worktree-days"
              value={rules.worktrees.idle_days}
              options={WORKTREE_DAYS.map((days) => ({ value: days, label: `${countLabel(days, 'day')} without work` }))}
              onchange={(days) => save({ ...rules, worktrees: { ...rules.worktrees, idle_days: days } })}
            />
        </div>
      </div>
      <Switch
        checked={rules.worktrees.enabled}
        onchange={(enabled) => save({ ...rules, worktrees: { ...rules.worktrees, enabled } })}
        ariaLabel="Finished worktrees"
      />
    </div>
  </Card>
</div>
