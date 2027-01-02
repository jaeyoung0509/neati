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
    expect(body).toContain('This Mac stays awake while a process has this in its name or command.');
    expect(body).toMatch(/<button[^>]*type="submit"[^>]*disabled|<button[^>]*disabled[^>]*type="submit"/);
  });

  it('starts from the rule it was opened with', () => {
    const { body } = render(AwakeRuleEditor, { props: { rule: legacyRule, onClose: () => undefined } });
    expect(body).toContain('Edit process name');
    for (const value of ['Nightly build', 'cargo', 'rustc']) expect(body).toContain(`value="${value}"`);
    expect(body).toContain('Stays awake while a process has this in its name or command.');
  });

  it('calls what neati came with the name of a program', () => {
    const { body } = render(AwakeRuleEditor, { props: { rule: { ...legacyRule, id: 'rule.codex', app_name: 'Codex', executable_pattern: 'codex', requires_process_pattern: null }, onClose: () => undefined } });
    expect(body).toContain('Stays awake while a program with this name runs.');
  });
});
