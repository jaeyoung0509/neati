import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import AwakeRuleEditor from '../lib/components/AwakeRuleEditor.svelte';
import type { AwakeRule } from '../lib/models/types';

const legacyRule: AwakeRule = {
  id: 'rule.custom',
  app_name: 'Nightly build',
  executable_pattern: 'cargo',
  requires_process_pattern: 'rustc',
  application: null,
  agent_ids: [],
  behavior: 'keep_display_awake',
  power_condition: 'always',
  enabled: true,
};

describe('AwakeRuleEditor', () => {
  it('cannot add a process before it has a name to show and one to look for', () => {
    const { body } = render(AwakeRuleEditor, { props: { rule: null, onClose: () => undefined } });
    expect(body).toContain('Add by process name');
    expect(body).toMatch(/<button[^>]*type="submit"[^>]*disabled|<button[^>]*disabled[^>]*type="submit"/);
  });

  it('starts from the rule it was opened with', () => {
    const { body } = render(AwakeRuleEditor, { props: { rule: legacyRule, onClose: () => undefined } });
    expect(body).toContain('Edit process name');
    for (const value of ['Nightly build', 'cargo', 'rustc']) expect(body).toContain(`value="${value}"`);
  });
});
