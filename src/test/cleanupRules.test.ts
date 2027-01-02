import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SettingsCleanupRules from '../lib/components/settings/SettingsCleanupRules.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import {
  DEFAULT_CLEANUP_RULES,
  cleanInclusionDetail,
  cleanInclusionLabel,
  idleDays,
  resolveCleanupRules,
} from '../lib/utils/cleanupRules';
import { otherFilesNote, removalConsents, removalConsequence } from '../lib/utils/developerArtifactKinds';
import type { CleanInclusion, DeveloperArtifact } from '../lib/models/types';

const INCLUSIONS: CleanInclusion[] = [
  'included',
  'not_offered',
  'not_verified',
  'holds_other_files',
  'rule_off',
  'no_lockfile',
  'recently_active',
  'activity_unknown',
  'in_use',
  'use_unknown',
  'trim_rule_off',
  'covered_by_whole_output',
];

describe('Project cleanup rules (#504)', () => {
  const original = settingsStore.settings.cleanup_rules;
  afterEach(() => {
    settingsStore.settings.cleanup_rules = original;
  });

  it('fills an older settings file with the backend defaults, which keep new rules off', () => {
    expect(resolveCleanupRules(undefined)).toEqual(DEFAULT_CLEANUP_RULES);
    expect(resolveCleanupRules({})).toEqual(DEFAULT_CLEANUP_RULES);
    expect(resolveCleanupRules({ dependency_stores: { enabled: true } })).toEqual({
      build_output_min_idle_days: 0,
      dependency_stores: { enabled: true, idle_days: 30 },
      worktrees: { enabled: false, idle_days: 14 },
      stale_build_units: { enabled: false, idle_days: 3 },
    });
    expect(DEFAULT_CLEANUP_RULES.dependency_stores.enabled).toBe(false);
    // The superseded-unit trim is a new kind of removal (#537): off until the person turns it on.
    expect(DEFAULT_CLEANUP_RULES.stale_build_units.enabled).toBe(false);
  });

  it('names every inclusion state with a short label and a reason', () => {
    for (const inclusion of INCLUSIONS) {
      expect(cleanInclusionLabel(inclusion).length).toBeGreaterThan(0);
      expect(cleanInclusionDetail(inclusion).length).toBeGreaterThan(0);
    }
    expect(cleanInclusionLabel('included')).toBe('In Clean');
    expect(cleanInclusionDetail('rule_off')).toContain('Settings');
  });

  it('names the files a build folder holds that no build wrote', () => {
    const folder = (project_name: string, other_files: string[] | null) =>
      ({ project_name, other_files, status: 'complete' }) as unknown as DeveloperArtifact;
    expect(otherFilesNote(folder('app', []))).toBeNull();
    expect(otherFilesNote(folder('app', ['notes.md', 'keys/']))).toBe('Also holds notes.md and keys/, which no build wrote.');
    expect(otherFilesNote(folder('app', null))).toContain('may hold files of yours');
    expect(removalConsents([folder('app', [])])).toEqual([]);
    expect(removalConsents([folder('app', ['notes.md']), folder('site', null)]).map((consent) => consent.label)).toEqual([
      'Also delete app/notes.md, which no build wrote',
      'Delete files of yours too, if any are in site',
    ]);
    // The list above it names every one.
    expect(removalConsents([folder('app', ['notes.md', 'keys/']), folder('site', ['a.txt'])])[0]?.label).toBe(
      'Also delete the 3 items no build wrote',
    );
    // The question never says that what it is about to take stays.
    expect(removalConsequence([folder('app', [])])).toContain('your code and settings stay');
    for (const holds of [['notes.md'], null]) {
      expect(removalConsequence([folder('app', []), folder('site', holds)])).toContain('but not the files of yours');
    }
  });

  it('counts idle days from the backend timestamp', () => {
    const now = Date.UTC(2026, 10, 24);
    expect(idleDays(null, now)).toBeNull();
    expect(idleDays(now / 1000 - 45 * 86_400, now)).toBe(45);
    expect(idleDays(now / 1000 + 60, now)).toBe(0);
  });

  it('shows the dependency rule off by default and states the consequence', () => {
    settingsStore.settings.cleanup_rules = {};
    const body = render(SettingsCleanupRules).body;
    expect(body).toContain('In your project folders');
    expect(body).toContain('deletes these permanently');
    expect(body).toContain('aria-label="Dependencies of quiet projects"');
    expect(body).toContain('lockfile');
    // The period picker appears only once the rule is on.
    expect(body).not.toContain('cleanup-dependency-days');
    expect(body).toContain('Whenever nothing has it open');
  });

  it('offers the period once the dependency rule is on', () => {
    settingsStore.settings.cleanup_rules = {
      build_output_min_idle_days: 14,
      dependency_stores: { enabled: true, idle_days: 60 },
      worktrees: { enabled: false, idle_days: 14 },
    };
    const body = render(SettingsCleanupRules).body;
    expect(body).toContain('cleanup-dependency-days');
    expect(body).toContain('60 days without work');
  });
});
