/** @vitest-environment jsdom */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount, type Component } from 'svelte';
import AwakeApps from '../lib/components/AwakeApps.svelte';
import AwakeRuleEditor from '../lib/components/AwakeRuleEditor.svelte';
import AwakeTimer from '../lib/components/AwakeTimer.svelte';
import LidWork from '../lib/components/LidWork.svelte';
import type { AwakeRule } from '../lib/models/types';
import { awakeStore } from '../lib/stores/awake.svelte';
import { lidWorkStore } from '../lib/stores/lidWork.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import { tauriGetLidWork, tauriListOpenApplications, tauriPickKeepAwakeApplication, tauriSetManualAwake } from '../lib/utils/tauri';

// Vitest resolves `svelte` to its server build; mounted components need the other one.
vi.mock('svelte', () => import('../../node_modules/svelte/src/index-client.js' as string));
vi.mock('../lib/utils/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/utils/tauri')>();
  return {
    ...actual,
    tauriGetLidWork: vi.fn(actual.tauriGetLidWork),
    tauriListOpenApplications: vi.fn(actual.tauriListOpenApplications),
    tauriPickKeepAwakeApplication: vi.fn(actual.tauriPickKeepAwakeApplication),
    tauriSetManualAwake: vi.fn(actual.tauriSetManualAwake),
  };
});

const mounted: Record<string, unknown>[] = [];

function show(View: unknown, props: Record<string, unknown> = {}) {
  mounted.push(mount(View as Component<Record<string, unknown>>, { target: document.body, props }) as Record<string, unknown>);
  flushSync();
}

/** Everything asked of the preview backend has answered. */
async function settled() {
  for (let round = 0; round < 12; round += 1) await Promise.resolve();
  await new Promise((resolve) => setTimeout(resolve, 0));
  flushSync();
}

const buttons = () => [...document.body.querySelectorAll('button')];

/** What a button says; a drawn logo beside it says nothing. */
function shown(button: Element | null): string {
  const copy = button?.cloneNode(true) as Element;
  for (const drawn of copy.querySelectorAll('[aria-hidden="true"]')) drawn.remove();
  return copy.textContent!.replace(/\s+/g, ' ').trim();
}

/** An underlined word, by what pressing it changes. */
function word(label: string): HTMLButtonElement {
  return buttons().find((button) => button.getAttribute('aria-label')?.endsWith(`. ${label}`))!;
}

function named(name: string): HTMLButtonElement {
  return buttons().find((button) => shown(button) === name)!;
}

const choices = () => [...document.body.querySelectorAll<HTMLButtonElement>('[role="radio"], [role="checkbox"]')];
const choice = (name: string) => choices().find((candidate) => shown(candidate) === name)!;
const chosen = () => choices().filter((choice) => choice.getAttribute('aria-checked') === 'true').map(shown);

/** Enter or Space on a button, which a browser reports as a click without a count. */
function pressKey(button: HTMLElement) {
  button.focus();
  button.click();
  flushSync();
}

function pressPointer(button: HTMLElement) {
  button.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }));
  flushSync();
}

/** An answer of the backend that waits for `release`. */
function held<Answer>(answer: () => Promise<Answer>) {
  let release!: () => void;
  const wait = new Promise<void>((resolve) => { release = resolve; });
  return { release, answer: async () => { await wait; return answer(); } };
}

function key(name: string, target: Element = document.activeElement ?? document.body) {
  const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true });
  target.dispatchEvent(event);
  flushSync();
  return event;
}

beforeEach(async () => {
  window.matchMedia ??= vi.fn(() => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
  localStorage.clear();
  await settingsStore.load(true);
  await awakeStore.disableManual();
  await Promise.all([awakeStore.refresh(), lidWorkStore.refresh()]);
  vi.mocked(tauriSetManualAwake).mockClear();
  vi.mocked(tauriListOpenApplications).mockClear();
});

afterEach(async () => {
  for (const view of mounted.splice(0)) await unmount(view);
  document.body.replaceChildren();
  vi.useRealTimers();
});

describe('one row of choices under a sentence (#640)', () => {
  it('goes into the choices with a key, moves without choosing, and comes back to the word', async () => {
    show(LidWork);
    pressKey(word('Change the battery limit'));
    expect(choices().map(shown)).toEqual(['10%', '20%', '30%', '40%', '50%']);
    expect(chosen()).toEqual(['30%']);
    expect(shown(document.activeElement)).toBe('30%');

    expect(key('ArrowLeft').defaultPrevented).toBe(true);
    expect(shown(document.activeElement)).toBe('20%');
    key('Home');
    key('ArrowLeft');
    expect(shown(document.activeElement)).toBe('50%');
    // Like every group of radio buttons it is one stop for Tab: the one reached last.
    expect(choices().filter((choice) => choice.tabIndex === 0).map(shown)).toEqual(['50%']);
    expect(settingsStore.settings.lid_work!.min_battery_percent).toBe(30);

    pressKey(choice('20%'));
    await settled();
    expect(settingsStore.settings.lid_work!.min_battery_percent).toBe(20);
    expect(choices()).toEqual([]);
    expect(document.activeElement).toBe(word('Change the battery limit'));
    expect(shown(word('Change the battery limit'))).toBe('20%');
  });

  it('comes back to the word even when the choice rewrites the sentence', async () => {
    show(LidWork);
    pressKey(word('Choose what happens without internet'));
    pressKey(choice('Keep running without it'));
    await settled();
    expect(shown(word('Choose what happens without internet'))).toBe('even without internet');
    expect(document.activeElement).toBe(word('Choose what happens without internet'));
  });

  it('closes with Escape or its word, and not with a press elsewhere', () => {
    show(LidWork);
    const limit = word('Change the heat limit');
    pressPointer(limit);
    expect(limit.getAttribute('aria-expanded')).toBe('true');
    // The pointer moves no focus, so nothing is framed that nobody reached with a key.
    expect(document.activeElement).toBe(document.body);
    pressPointer(document.body);
    expect(choices()).toHaveLength(5);

    expect(key('Escape').defaultPrevented).toBe(true);
    expect(choices()).toEqual([]);
    expect(document.activeElement).toBe(limit);

    pressPointer(limit);
    pressPointer(limit);
    expect(limit.getAttribute('aria-expanded')).toBe('false');
    expect(key('Escape').defaultPrevented).toBe(false);
  });

  it('closes one row at a time with Escape: where the focus is, then the latest', async () => {
    show(LidWork);
    show(AwakeApps);
    const open = (label: string) => word(label).getAttribute('aria-expanded') === 'true';
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(word('Change the heat limit'));
    key('Escape');
    expect([open('Choose apps'), open('Change the heat limit')]).toEqual([true, false]);
    // The focus is at the other sentence now, and nothing is open there.
    key('Escape');
    expect(open('Choose apps')).toBe(false);

    pressPointer(word('Change the heat limit'));
    pressKey(word('Choose apps'));
    await settled();
    pressPointer(word('Change the battery limit'));
    key('Escape');
    expect([open('Choose apps'), open('Change the battery limit')]).toEqual([false, true]);
  });

  it('leaves Escape to an open dialog', () => {
    show(LidWork);
    pressPointer(word('Change the heat limit'));
    const dialog = document.createElement('dialog');
    dialog.setAttribute('open', '');
    document.body.append(dialog);
    expect(key('Escape', document.body).defaultPrevented).toBe(false);
    expect(choices()).toHaveLength(5);
  });

  it('says that it is off as long as a choice alone changes nothing', async () => {
    show(LidWork);
    const off = () => document.body.textContent!.includes('This is off. Turn on the switch to use it.');
    expect(off()).toBe(false);
    pressPointer(word('Change the battery limit'));
    expect(off()).toBe(true);
    pressPointer(choice('20%'));
    await settled();
    expect(off()).toBe(true);

    const lid = document.body.querySelector<HTMLInputElement>('input[aria-label="Keep working with the lid closed"]')!;
    lid.click();
    await settled();
    expect(off()).toBe(false);
    expect(document.body.textContent).toContain('You can close the lid: Claude is working.');
    // The rest of the window hears it at once: this keeps the Mac awake as well.
    expect(awakeStore.state.lid_ready).toBe(true);
    lid.click();
    await settled();
    expect(awakeStore.state.lid_ready).toBe(false);
    // Switched off on purpose needs no reminder.
    expect(off()).toBe(false);
  });

  it('says that a closed Mac still sleeps when only a timer keeps it awake', async () => {
    show(LidWork);
    const still = 'This is off, so closing the lid puts this Mac to sleep as usual.';
    expect(document.body.textContent).not.toContain(still);
    await awakeStore.startTimer();
    flushSync();
    expect(document.body.textContent).toContain(still);
    await lidWorkStore.save({ enabled: true });
    flushSync();
    expect(document.body.textContent).not.toContain(still);
  });

  it('keeps a row of apps open, and anyone counts again when the last one is taken away', async () => {
    show(LidWork);
    pressPointer(word('Choose whose work counts'));
    expect(choices().map(shown)).toEqual(['Any AI app', 'Claude', 'ChatGPT', 'Codex', 'Terminal agents, like Claude Code']);
    expect(chosen()).toEqual(['Any AI app']);
    pressPointer(choice('Claude'));
    pressPointer(choice('Codex'));
    await settled();
    expect(shown(word('Choose whose work counts'))).toBe('Claude or Codex');
    expect(settingsStore.settings.lid_work!.apps).toEqual(['Claude', 'Codex']);
    pressPointer(choice('Claude'));
    pressPointer(choice('Codex'));
    await settled();
    expect(chosen()).toEqual(['Any AI app']);
  });

  it('lets an app that is not on this Mac be taken back while the choices are open', async () => {
    await lidWorkStore.save({ apps: ['Claude', 'Cursor'] });
    show(LidWork);
    pressPointer(word('Choose whose work counts'));
    pressPointer(choice('Cursor'));
    await settled();
    expect(shown(word('Choose whose work counts'))).toBe('Claude');
    pressPointer(choice('Cursor'));
    await settled();
    expect(shown(word('Choose whose work counts'))).toBe('Claude or Cursor');

    pressPointer(choice('Cursor'));
    key('Escape');
    await settled();
    pressPointer(word('Choose whose work counts'));
    expect(choices().map(shown)).not.toContain('Cursor');
  });

  it('says what closing the lid does only once it was read with the setting on', async () => {
    show(LidWork);
    const waiting = held(vi.mocked(tauriGetLidWork).getMockImplementation()!);
    vi.mocked(tauriGetLidWork).mockImplementationOnce(waiting.answer);
    document.body.querySelector<HTMLInputElement>('input[aria-label="Keep working with the lid closed"]')!.click();
    await settled();
    expect(document.body.querySelector('[role="status"]')).toBeNull();
    waiting.release();
    await settled();
    expect(document.body.querySelector('[role="status"]')!.textContent).toContain('You can close the lid: Claude is working.');
  });
});

describe('the apps this Mac stays awake for', () => {
  const rule = (name: string) => settingsStore.settings.awake_rules.find((candidate) => candidate.app_name === name);
  const on = () => settingsStore.settings.awake_rules.filter((candidate) => candidate.enabled).map(({ id }) => id);

  it('asks which apps are open only when the choices open, and offers each once', async () => {
    show(AwakeApps);
    await settled();
    expect(tauriListOpenApplications).not.toHaveBeenCalled();
    pressPointer(word('Choose apps'));
    expect(choices()).toEqual([]);
    await settled();
    expect(tauriListOpenApplications).toHaveBeenCalledTimes(1);
    expect(choices().map(shown)).toEqual(['Claude', 'Figma', 'Google Chrome', 'Slack', 'Terminal']);
    expect(document.body.textContent).toContain('Open now, or added before.');
  });

  it('claims no open app where none is', async () => {
    vi.mocked(tauriListOpenApplications).mockResolvedValueOnce([]);
    await awakeStore.switchOn(['rule.codex']);
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    expect(choices().map(shown)).toEqual(['Codex']);
    expect(document.body.textContent).toContain('No other app is open right now.');
  });

  it('says what an app does as soon as it is picked', async () => {
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(choice('Figma'));
    await settled();
    expect(chosen()).toEqual(['Figma']);
    expect(document.body.textContent).toContain('Figma is open, but this Mac is not plugged in.');
    pressPointer(word('Choose when they count'));
    pressPointer(choice('On battery too'));
    await settled();
    expect(document.body.textContent).toContain('Figma keeps this Mac awake now.');
  });

  it('keeps every quick pick, and a slip is one press to undo', async () => {
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    const before = settingsStore.settings.awake_rules.length;
    for (const name of ['Claude', 'Figma', 'Slack']) pressPointer(choice(name));
    await settled();
    expect(shown(word('Choose apps'))).toBe('Claude, Figma or Slack');
    // Claude came with neati; the other two are new.
    expect(rule('Claude Code / Claude Desktop')).toMatchObject({ enabled: true });
    expect(new Set(settingsStore.settings.awake_rules.map(({ id }) => id)).size).toBe(before + 2);

    pressPointer(choice('Claude'));
    await settled();
    expect(choices().map(shown)).toContain('Claude');
    expect(shown(word('Choose apps'))).toBe('Figma or Slack');
  });

  it('gives an app back exactly as it was when a press is taken back', async () => {
    // Switched on in the full list, so it means the tool called `claude` as well.
    await awakeStore.switchOn(['rule.claude']);
    await awakeStore.setPower('always');
    await awakeStore.addApplication({ name: 'Figma', executable_pattern: 'Figma', path: '/Applications/Figma.app' });
    await awakeStore.setPower('ac_power_only', [rule('Figma')!.id]);
    const before = settingsStore.settings.awake_rules;
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    for (const name of ['Claude', 'Figma', 'Figma', 'Claude']) pressPointer(choice(name));
    await settled();
    expect(settingsStore.settings.awake_rules).toEqual(before);
    // Once more, in one go: the last state counts, not the first.
    pressPointer(choice('Figma'));
    await settled();
    expect(rule('Figma')!.enabled).toBe(false);
    pressPointer(choice('Figma'));
    await settled();
    expect(settingsStore.settings.awake_rules).toEqual(before);
  });

  it('keeps the focus on an app when picking it makes a rule of it', async () => {
    show(AwakeApps);
    pressKey(word('Choose apps'));
    await settled();
    expect(shown(document.activeElement)).toBe('Claude');
    for (const name of ['Figma', 'Claude']) {
      pressKey(choice(name));
      await settled();
      expect(shown(document.activeElement)).toBe(name);
    }
    expect(chosen()).toEqual(['Claude', 'Figma']);
    // A tool called `claude` is not meant by the app.
    expect(rule('Claude Code / Claude Desktop')!.application!.path).toBe('/Applications/Claude.app');
  });

  it('adds nothing twice with "Another app…", and keeps the focus there', async () => {
    await awakeStore.switchOn(['rule.claude']);
    const waiting = held(async () => ({ name: 'Claude', executable_pattern: 'Claude', path: '/Applications/Claude.app' }));
    vi.mocked(tauriPickKeepAwakeApplication).mockImplementationOnce(waiting.answer);
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressKey(named('Another app…'));
    expect([named('Another app…').disabled, named('Another app…').getAttribute('aria-busy')]).toEqual([false, 'true']);
    pressKey(named('Another app…'));
    expect(tauriPickKeepAwakeApplication).toHaveBeenCalledTimes(1);
    waiting.release();
    await settled();
    expect(on()).toEqual(['rule.claude']);
    expect(shown(word('Choose apps'))).toBe('Claude');
    expect(choices().map(shown).filter((name) => name === 'Claude')).toHaveLength(1);
    expect(document.activeElement).toBe(named('Another app…'));
  });

  it('forgets why an app could not be added once the choices close', async () => {
    vi.mocked(tauriPickKeepAwakeApplication).mockRejectedValueOnce(new Error('neati cannot tell when this app is open, so it was not added.'));
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(named('Another app…'));
    await settled();
    expect(document.body.textContent).toContain('so it was not added.');
    key('Escape');
    pressPointer(word('Choose apps'));
    await settled();
    expect(document.body.textContent).not.toContain('so it was not added.');
  });

  it('switches an app that two entries stand for off and back on as one', async () => {
    const slack = (id: string, agent: 'codex' | 'claude'): AwakeRule => ({
      id, app_name: 'Slack', executable_pattern: 'Slack', requires_process_pattern: null, agent_ids: [agent], enabled: agent === 'claude',
      application: { display_name: 'Slack', executable_name: 'Slack', path: '/Applications/Slack.app' }, behavior: 'prevent_system_sleep', power_condition: 'ac_power_only',
    });
    await settingsStore.save({ awake_rules: [...settingsStore.settings.awake_rules, slack('rule.1', 'codex'), slack('rule.2', 'claude')] as typeof settingsStore.settings.awake_rules });
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    expect(chosen()).toEqual(['Slack']);
    pressPointer(choice('Slack'));
    await settled();
    expect([on(), chosen()]).toEqual([[], []]);
    pressPointer(choice('Slack'));
    await settled();
    expect([on(), chosen()]).toEqual([['rule.2'], ['Slack']]);
  });

  it('says an app once in the sentence', async () => {
    await awakeStore.addApplication({ name: 'Figma', executable_pattern: 'Figma', path: '/Applications/Figma.app' });
    await awakeStore.addApplication({ name: 'Figma', executable_pattern: 'Figma', path: '/Users/someone/Applications/Figma.app' });
    show(AwakeApps);
    expect(shown(word('Choose apps'))).toBe('Figma');
  });

  it('says when they count for all at once, or picks the ones that use the battery', async () => {
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(choice('Claude'));
    pressPointer(choice('Figma'));
    await settled();
    pressPointer(word('Choose when they count'));
    expect(chosen()).toEqual(['Only when plugged in']);
    pressPointer(choice('Only some on battery'));
    expect(choices().map(shown)).toEqual(['Only when plugged in', 'On battery too', 'Only some on battery', 'Claude', 'Figma']);
    expect(document.body.textContent).toContain('Pick the ones that count on battery too.');
    pressPointer(choice('Claude'));
    await settled();
    expect(rule('Claude Code / Claude Desktop')!.power_condition).toBe('always');
    expect(rule('Figma')!.power_condition).toBe('ac_power_only');
    expect(document.body.querySelector('.sentence')!.textContent!.replace(/\s+/g, ' ')).toBe('Stay awake while Claude or Figma is open, but on battery only for Claude.');
    expect(chosen()).toEqual(['Only some on battery', 'Claude']);
    pressPointer(choice('Claude'));
    await settled();
    expect(rule('Claude Code / Claude Desktop')!.power_condition).toBe('ac_power_only');
    expect(shown(word('Choose when they count'))).toBe('only when plugged in');
    // Still asked for, so the next one can be picked instead.
    expect(chosen()).toEqual(['Only some on battery']);

    pressPointer(choice('On battery too'));
    await settled();
    expect([rule('Claude Code / Claude Desktop')!.power_condition, rule('Figma')!.power_condition]).toEqual(['always', 'always']);
    expect(choices()).toEqual([]);

    // One more app counts like the others, so the sentence stays true for all.
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(choice('Slack'));
    await settled();
    expect(shown(word('Choose when they count'))).toBe('on battery too');
  });

  it('brings into view whatever opens low in a small window', async () => {
    await awakeStore.toggleRule('rule.claude');
    await awakeStore.toggleRule('rule.codex');
    const seen: string[] = [];
    Element.prototype.scrollIntoView = function (this: Element, options) {
      seen.push(`${this.getAttribute('aria-label') ?? this.querySelector('[aria-label]')?.getAttribute('aria-label')} ${(options as ScrollIntoViewOptions).block}`);
    };
    show(AwakeApps);
    pressPointer(word('Choose when they count'));
    pressPointer(choice('Only some on battery'));
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(named('More options'));
    pressPointer(buttons().find((button) => button.getAttribute('aria-label') === 'Claude options')!);
    expect(seen).toEqual(['When they count nearest', 'Apps that count on battery too nearest', 'Apps that keep this Mac awake nearest', 'All apps nearest', 'When Claude counts nearest']);
    Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
  });

  it('asks which ones use the battery only as long as they differ or these choices are open', async () => {
    await awakeStore.toggleRule('rule.claude');
    await awakeStore.toggleRule('rule.codex');
    show(AwakeApps);
    pressPointer(word('Choose when they count'));
    pressPointer(choice('Only some on battery'));
    expect(chosen()).toEqual(['Only some on battery']);
    key('Escape');
    pressPointer(word('Choose when they count'));
    expect(chosen()).toEqual(['Only when plugged in']);
  });

  it('says beside the app that a closed lid ends it, and nothing above the choices moves', async () => {
    show(LidWork);
    show(AwakeApps);
    const ends = 'With the lid closed, this Mac sleeps as usual.';
    await awakeStore.switchOn(['rule.claude']);
    await awakeStore.setPower('always');
    flushSync();
    expect(document.body.textContent).toContain(`Claude keeps this Mac awake now. ${ends}`);
    // The sentence above has no line of its own for it.
    expect(document.body.querySelector('[role="status"]')).toBeNull();
    await lidWorkStore.save({ enabled: true });
    flushSync();
    expect(document.body.textContent).toContain('Claude keeps this Mac awake now.');
    expect(document.body.textContent).not.toContain(ends);
  });

  it('still offers the chosen ones when the open apps cannot be read', async () => {
    vi.mocked(tauriListOpenApplications).mockRejectedValueOnce(new Error('no answer'));
    await awakeStore.toggleRule('rule.codex');
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    expect(choices().map(shown)).toEqual(['Codex']);
    expect(document.body.textContent).toContain('The apps that are open could not be read.');
  });

  it('asks an added app first whether an agent matters, and only then which', async () => {
    await awakeStore.addApplication({ name: 'Zed', executable_pattern: 'zed', path: '/Applications/Zed.app' });
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(named('More options'));
    pressPointer(buttons().find((button) => button.getAttribute('aria-label') === 'Zed options')!);
    expect(chosen()).toContain('While it is open');
    expect(choice('Codex')).toBeUndefined();

    pressKey(choice('Only while a coding agent runs too'));
    await settled();
    expect(rule('Zed')!.agent_ids).toEqual(['codex', 'claude', 'antigravity', 'opencode']);
    expect(shown(document.activeElement)).toBe('Only while a coding agent runs too');
    pressPointer(choice('Codex'));
    await settled();
    // Pressed once more it keeps the ones that were picked.
    pressPointer(choice('Only while a coding agent runs too'));
    await settled();
    expect(rule('Zed')!.agent_ids).toEqual(['claude', 'antigravity', 'opencode']);
    // Without any, being open would be enough, and nobody chose that.
    for (const agent of ['Claude Code', 'Antigravity', 'OpenCode / OMP']) pressPointer(choice(agent));
    await settled();
    expect(rule('Zed')!.agent_ids).toEqual(['codex', 'claude', 'antigravity', 'opencode']);
    pressPointer(choice('While it is open'));
    await settled();
    expect(rule('Zed')!.agent_ids).toEqual([]);
    expect(choice('Codex')).toBeUndefined();
  });

  it('goes to the full list and back, with the way home for the keyboard', async () => {
    show(AwakeApps);
    pressKey(word('Choose apps'));
    await settled();
    pressKey(named('More options'));
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Claude options');
    pressKey(named('Fewer options'));
    await settled();
    expect(shown(document.activeElement)).toBe('Claude');
    key('Escape');
    expect(document.activeElement).toBe(word('Choose apps'));
  });

  it('goes to the next app when one is removed from the list', async () => {
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(named('More options'));
    const heads = () => buttons().filter((button) => button.classList.contains('head')).map((button) => button.getAttribute('aria-label'));
    const open = (label: string) => buttons().find((button) => button.getAttribute('aria-label') === label)!;
    const [first, second] = heads();
    pressKey(open(first!));
    pressKey(named('Remove from this list'));
    await settled();
    expect(heads()[0]).toBe(second);
    expect(document.activeElement).toBe(open(second!));

    const last = heads().at(-1)!;
    pressKey(open(last));
    pressKey(named('Remove from this list'));
    await settled();
    expect(document.activeElement).toBe(open(heads().at(-1)!));
  });

  it('keeps the stored name of an entry when only what it looks for changes', async () => {
    window.HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
    window.HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.open = false; };
    await awakeStore.switchOn(['rule.terminal']);
    show(AwakeApps);
    expect(shown(word('Choose apps'))).toBe('a terminal');
    show(AwakeRuleEditor, { rule: settingsStore.settings.awake_rules.find(({ id }) => id === 'rule.terminal'), onClose: () => undefined });
    const field = document.body.querySelector<HTMLInputElement>('#process-pattern')!;
    field.value = 'ghostty';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    pressPointer(named('Save'));
    await settled();
    expect(settingsStore.settings.awake_rules.find(({ id }) => id === 'rule.terminal')!).toMatchObject({ app_name: 'Terminal / iTerm2 / Ghostty', executable_pattern: 'ghostty' });
    // It is not any terminal from now on, so it has the name from the list.
    expect(shown(word('Choose apps'))).toBe('Terminal, iTerm2 or Ghostty');
  });

  it('says in the dialog what counts, and keeps the focus when it cannot save', async () => {
    window.HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
    window.HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.open = false; };
    const close = vi.fn();
    show(AwakeRuleEditor, { rule: settingsStore.settings.awake_rules.find(({ id }) => id === 'rule.codex'), onClose: close });
    expect(document.body.textContent).toContain('Stays awake while a program with this name runs.');
    const field = document.body.querySelector<HTMLInputElement>('#process-pattern')!;
    field.value = 'codex|aider';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(document.body.textContent).toContain('while a process has this in its name or command.');

    let refuse!: () => void;
    const save = vi.spyOn(settingsStore, 'save').mockReturnValue(new Promise((resolve) => { refuse = () => resolve(false); }));
    pressKey(named('Save'));
    expect(save).toHaveBeenCalledTimes(1);
    const busy = document.activeElement as HTMLButtonElement;
    // A browser takes the focus from a button that is disabled.
    expect([busy.getAttribute('aria-busy'), busy.disabled]).toEqual(['true', false]);
    // Pressed again or given up now, it still saves once and stays open.
    pressKey(busy);
    pressPointer(named('Cancel'));
    expect([save.mock.calls.length, close.mock.calls.length]).toEqual([1, 0]);
    refuse();
    await settled();
    expect(document.body.textContent).toContain('It was not saved. Try again.');
    expect(document.activeElement).toBe(named('Save'));
    save.mockRestore();
  });
});

describe('the timer', () => {
  const now = () => Date.now();
  const number = () => buttons().find((button) => button.classList.contains('number'))!;
  const field = () => document.body.querySelector<HTMLInputElement>('input[placeholder="Another time"]')!;
  const type = (text: string) => {
    field().value = text;
    field().dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
  };
  const heard = () => document.body.querySelector('section[aria-label="Timer"] [role="status"]')!.textContent!.replace(/\s/g, ' ');
  const sentence = () => document.body.querySelector('section[aria-label="Timer"] p:not([role])')!.textContent!.replace(/\s+/g, ' ').trim();

  it('says in words how long, until when, and what the screen does', async () => {
    const at = new Date(2027, 0, 2, 16, 0, 0).getTime();
    vi.useFakeTimers({ now: at, toFake: ['Date'] });
    show(AwakeTimer, { now: at, working: false });
    expect(sentence()).toBe('Stay awake for 1 hour, until 5:00 PM. The screen turns off as usual.');
    pressPointer(number());
    pressPointer(choice('No end'));
    expect(sentence()).toBe('Stay awake until you stop it. The screen turns off as usual.');
    pressPointer(word('Choose until when'));
    expect(chosen()).toEqual(['No end']);
    type('630');
    expect(chosen()).toEqual([]);
    expect(sentence()).toBe('Stay awake for 2 h 30 min, until 6:30 PM. The screen turns off as usual.');
    pressPointer(named('Start'));
    await settled();
    expect(sentence()).toBe('Awake until 6:30 PM. The screen turns off as usual.');
  });

  it('offers the next whole hours to end at, before and during a run', async () => {
    const at = new Date(2027, 0, 2, 16, 0, 0).getTime();
    vi.useFakeTimers({ now: at, toFake: ['Date'] });
    show(AwakeTimer, { now: at, working: false });
    pressPointer(word('Choose until when'));
    expect(choices().map(shown)).toEqual(['5 PM', '6 PM', '7 PM', '8 PM', '9 PM', 'No end']);
    expect(chosen()).toEqual(['5 PM']);
    pressPointer(choice('7 PM'));
    expect(chosen()).toEqual(['7 PM']);
    expect([shown(number()), sentence()]).toEqual(['3:00', 'Stay awake for 3 hours, until 7:00 PM. The screen turns off as usual.']);
    pressPointer(named('Start'));
    await settled();
    expect(choices()).toEqual([]);
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(10_800, 'prevent_system_sleep');

    pressPointer(word('Choose until when'));
    expect(chosen()).toEqual(['7 PM']);
    pressPointer(choice('9 PM'));
    expect(choices()).toEqual([]);
    expect(sentence()).toBe('Awake until 9:00 PM. The screen turns off as usual.');
    await settled();
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(18_000, 'prevent_system_sleep');
    pressPointer(word('Choose until when'));
    pressPointer(choice('No end'));
    await settled();
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(null, 'prevent_system_sleep');
  });

  it('says the end that was asked for at once, although the page is a moment behind the clock', async () => {
    const at = new Date(2027, 0, 2, 16, 0, 0, 500).getTime();
    vi.useFakeTimers({ now: at + 900, toFake: ['Date'] });
    await awakeStore.startTimer();
    show(AwakeTimer, { now: at, working: true });
    pressPointer(word('Choose until when'));
    pressPointer(choice('9 PM'));
    expect(sentence()).toContain('Awake until 9:00 PM.');
    await settled();
    expect(sentence()).toContain('Awake until 9:00 PM.');
    pressPointer(word('Choose until when'));
    type('930');
    expect([sentence().slice(0, 20), heard()]).toEqual(['Awake until 9:30 PM.', '9:30 PM']);
    await settled();
  });

  it('has the focus where a clock time is typed, and gives it back to the word', () => {
    show(AwakeTimer, { now: now(), working: false });
    for (const press of [pressPointer, pressKey]) {
      press(word('Choose until when'));
      expect(document.activeElement).toBe(field());
      key('Escape');
      expect(document.activeElement).toBe(word('Choose until when'));
    }
  });

  it('comes back to the number when a choice takes the pressed word out of the sentence', () => {
    show(AwakeTimer, { now: now(), working: false });
    show(LidWork);
    const length = buttons().findLast((button) => button.getAttribute('aria-label') === '1 hour. Choose how long')!;
    pressKey(length);
    pressKey(choice('No end'));
    expect(length.isConnected).toBe(false);
    // Another row opened later does not get the Escape that is meant for this one.
    pressPointer(word('Change the heat limit'));
    key('Escape');
    expect(word('Change the heat limit').getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(number());
  });

  it('keeps the lengths open until Start, and starts the next one like this one', async () => {
    show(AwakeTimer, { now: now(), working: false });
    expect(shown(number())).toBe('1:00');
    pressPointer(word('Choose how long'));
    expect(chosen()).toEqual(['1 hour']);
    pressPointer(choice('2 hours'));
    expect(shown(number())).toBe('2:00');
    expect(chosen()).toEqual(['2 hours']);
    expect(settingsStore.settings.awake_timer!.minutes).toBe(60);

    pressPointer(named('Start'));
    await settled();
    expect(choices()).toEqual([]);
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(7200, 'prevent_system_sleep');
    expect(settingsStore.settings.awake_timer).toEqual({ minutes: 120, behavior: 'prevent_system_sleep' });
    await awakeStore.disableManual();
    flushSync();
    expect(shown(number())).toBe('2:00');
  });

  it('does not remember a clock time as a length', async () => {
    const at = new Date(2027, 0, 2, 16, 0, 0).getTime();
    vi.useFakeTimers({ now: at, toFake: ['Date'] });
    show(AwakeTimer, { now: at, working: false });
    pressPointer(word('Choose until when'));
    type('18:30');
    expect(shown(number())).toBe('2:30');
    expect(chosen()).toEqual([]);
    pressPointer(named('Start'));
    await settled();
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(9000, 'prevent_system_sleep');
    expect(settingsStore.settings.awake_timer!.minutes).toBe(60);
  });

  it('takes a clock time with Enter, before and during a run', async () => {
    const at = new Date(2027, 0, 2, 16, 0, 0).getTime();
    vi.useFakeTimers({ now: at, toFake: ['Date'] });
    show(AwakeTimer, { now: at, working: false });
    const endAt = async (clock: string) => {
      pressPointer(word('Choose until when'));
      // What nobody can read as a time leaves everything as it is.
      const before = sentence();
      type('soon');
      key('Enter', field());
      expect([field().value, sentence(), named('Start') ?? named('Stop')]).toEqual(['soon', before, expect.anything()]);
      type(clock);
      // The word that has the focus then is not pressed by the same key.
      expect(key('Enter', field()).defaultPrevented).toBe(true);
      await settled();
      expect(choices()).toEqual([]);
    };
    await endAt('18:30');
    expect(shown(number())).toBe('2:30');
    expect(document.activeElement).toBe(word('Choose until when'));
    expect(tauriSetManualAwake).not.toHaveBeenCalled();
    pressPointer(named('Start'));
    await settled();
    await endAt('7 pm');
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(10_800, 'prevent_system_sleep');
  });

  it('forgets a clock time that was typed for a timer that is stopped', async () => {
    vi.useFakeTimers({ now: new Date(2027, 0, 2, 16, 0, 0), toFake: ['Date'] });
    await awakeStore.startTimer();
    show(AwakeTimer, { now: now(), working: true });
    pressPointer(word('Choose until when'));
    for (const text of ['6', '63', '630']) type(text);
    // It counts as it is typed, but only what it came to is sent after the first key.
    expect([shown(number()), sentence(), heard()]).toEqual(['2:30', 'Awake until 6:30 PM. The screen turns off as usual.', '6:30 PM']);
    await settled();
    expect(vi.mocked(tauriSetManualAwake).mock.calls.map(([seconds]) => seconds)).toEqual([3600, 7200, 9000]);
    pressPointer(named('Stop'));
    await settled();
    expect(shown(number())).toBe('1:00');
    expect(field().value).toBe('');
  });

  it('empties the clock time that was typed once something else is chosen', () => {
    vi.useFakeTimers({ now: new Date(2027, 0, 2, 16, 0, 0), toFake: ['Date'] });
    show(AwakeTimer, { now: now(), working: false });
    pressPointer(word('Choose until when'));
    for (const other of [() => choice('7 PM'), () => choice('No end'), () => buttons().find((button) => button.getAttribute('aria-label') === 'Longer')!]) {
      type('630');
      expect(shown(number())).toBe('2:30');
      pressPointer(other());
      expect(field().value).toBe('');
      expect(shown(number())).not.toBe('2:30');
    }
  });

  it('says a length after − and +, and keeps the focus where they end', async () => {
    await settingsStore.save({ awake_timer: { minutes: 30, behavior: 'prevent_system_sleep' } });
    show(AwakeTimer, { now: now(), working: false });
    const shorter = buttons().find((button) => button.getAttribute('aria-label') === 'Shorter')!;
    const said = () => document.body.querySelector('section[aria-label="Timer"] [role="status"]')!.textContent;
    expect(said()).toBe('');
    pressKey(shorter);
    expect([said(), number().getAttribute('aria-label')]).toEqual(['15 min', '15 min. Choose how long']);
    expect([shorter.disabled, shorter.getAttribute('aria-disabled')]).toEqual([false, 'true']);
    pressKey(shorter);
    expect(shown(number())).toBe('0:15');
    expect(document.activeElement).toBe(shorter);
  });

  it('keeps the screen choice that is made while a new length still saves', async () => {
    await awakeStore.startTimer();
    show(AwakeTimer, { now: now(), working: true });
    const real = vi.mocked(tauriSetManualAwake).getMockImplementation()!;
    let release!: () => void;
    vi.mocked(tauriSetManualAwake).mockImplementationOnce(async (...args) => {
      await new Promise<void>((resolve) => { release = resolve; });
      return real(...args);
    });
    pressPointer(buttons().find((button) => button.getAttribute('aria-label') === 'Longer')!);
    pressPointer(word('Choose whether the screen stays on'));
    pressPointer(choice('Stays on'));
    expect([shown(number()), shown(word('Choose whether the screen stays on'))]).toEqual(['1:30', 'stays on']);
    release();
    await settled();
    expect(awakeStore.state.behavior).toBe('keep_display_awake');
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(5400, 'keep_display_awake');
  });

  it('applies a choice to the running timer at once, and the screen to both', async () => {
    await awakeStore.startTimer();
    show(AwakeTimer, { now: now(), working: true });
    pressPointer(word('Choose how long'));
    pressPointer(choice('4 hours'));
    expect(choices()).toEqual([]);
    expect(shown(number())).toBe('4:00');
    await settled();
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(14_400, 'prevent_system_sleep');
    // Changing a running timer is not starting one.
    expect(settingsStore.settings.awake_timer!.minutes).toBe(60);

    pressPointer(word('Choose whether the screen stays on'));
    expect(shown(word('Choose whether the screen stays on'))).toBe('turns off as usual');
    pressPointer(choice('Stays on'));
    await settled();
    expect(shown(word('Choose whether the screen stays on'))).toBe('stays on');
    expect(vi.mocked(tauriSetManualAwake).mock.lastCall![1]).toBe('keep_display_awake');
    expect(vi.mocked(tauriSetManualAwake).mock.lastCall![0]).toBeGreaterThan(14_390);
    expect(settingsStore.settings.awake_timer).toEqual({ minutes: 60, behavior: 'keep_display_awake' });
  });

  it('shows every quick press and sends only the last one', async () => {
    await awakeStore.startTimer();
    vi.mocked(tauriSetManualAwake).mockClear();
    show(AwakeTimer, { now: now(), working: true });
    const longer = buttons().find((button) => button.getAttribute('aria-label') === 'Longer')!;
    for (const expected of ['1:30', '2:00', '2:30']) {
      pressPointer(longer);
      expect(shown(number())).toBe(expected);
    }
    await settled();
    expect(vi.mocked(tauriSetManualAwake).mock.calls.map(([seconds]) => seconds)).toEqual([5400, 9000]);
  });

  it('leaves the focus on Start, and stays unchanged when macOS refuses', async () => {
    vi.mocked(tauriSetManualAwake).mockRejectedValueOnce(new Error('refused'));
    show(AwakeTimer, { now: now(), working: false });
    pressKey(word('Choose how long'));
    pressKey(choice('8 hours'));
    pressKey(named('Start'));
    await settled();
    expect(document.activeElement).toBe(named('Start'));
    expect(shown(number())).toBe('8:00');
    expect(awakeStore.error).toContain('refused');
    expect(settingsStore.settings.awake_timer!.minutes).toBe(60);
  });
});
