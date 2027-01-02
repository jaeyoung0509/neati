/** @vitest-environment jsdom */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount, type Component } from 'svelte';
import AwakeApps from '../lib/components/AwakeApps.svelte';
import AwakeTimer from '../lib/components/AwakeTimer.svelte';
import LidWork from '../lib/components/LidWork.svelte';
import { awakeStore } from '../lib/stores/awake.svelte';
import { lidWorkStore } from '../lib/stores/lidWork.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import { tauriListOpenApplications, tauriSetManualAwake } from '../lib/utils/tauri';

// Vitest resolves `svelte` to its server build; mounted components need the other one.
vi.mock('svelte', () => import('../../node_modules/svelte/src/index-client.js' as string));
vi.mock('../lib/utils/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/utils/tauri')>();
  return {
    ...actual,
    tauriListOpenApplications: vi.fn(actual.tauriListOpenApplications),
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

  it('says that a closed Mac still sleeps when only a timer or an app keeps it awake', async () => {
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
    expect(choices().map(shown)).toEqual(['Any AI app', 'Claude', 'ChatGPT', 'Codex', 'Agents in a terminal']);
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
});

describe('the apps this Mac stays awake for', () => {
  const rule = (name: string) => settingsStore.settings.awake_rules.find((candidate) => candidate.app_name === name);

  it('asks which apps are open only when the choices open, and offers each once', async () => {
    show(AwakeApps);
    await settled();
    expect(tauriListOpenApplications).not.toHaveBeenCalled();
    pressPointer(word('Choose apps'));
    expect(choices()).toEqual([]);
    await settled();
    expect(tauriListOpenApplications).toHaveBeenCalledTimes(1);
    expect(choices().map(shown)).toEqual(['Claude', 'Docker', 'Figma', 'Google Chrome', 'Slack', 'Terminal']);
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

  it('keeps the focus on an app when picking it makes a rule of it', async () => {
    show(AwakeApps);
    pressKey(word('Choose apps'));
    await settled();
    expect(shown(document.activeElement)).toBe('Claude');
    pressKey(choice('Figma'));
    await settled();
    expect(shown(document.activeElement)).toBe('Figma');
    expect(chosen()).toEqual(['Figma']);
  });

  it('says when they count for all at once, or for each app', async () => {
    show(AwakeApps);
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(choice('Claude'));
    pressPointer(choice('Figma'));
    await settled();
    pressPointer(word('Choose when they count'));
    expect(chosen()).toEqual(['Only when plugged in']);
    pressPointer(choice('Different for each app'));
    const claude = document.body.querySelector('[aria-label="When Claude counts"]')!;
    pressPointer([...claude.querySelectorAll('button')].find((button) => shown(button) === 'On battery too')!);
    await settled();
    expect(rule('Claude Code / Claude Desktop')!.power_condition).toBe('always');
    expect(rule('Figma')!.power_condition).toBe('ac_power_only');
    expect(shown(word('Choose when they count'))).toBe('on battery only Claude');
    expect(chosen()).toEqual(['Different for each app', 'On battery too', 'Only when plugged in']);

    pressPointer(choice('On battery too'));
    await settled();
    expect(rule('Figma')!.power_condition).toBe('always');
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
      seen.push(`${this.getAttribute('aria-label') ?? this.className.split(' ')[0]} ${(options as ScrollIntoViewOptions).block}`);
    };
    show(AwakeApps);
    pressPointer(word('Choose when they count'));
    pressPointer(choice('Different for each app'));
    pressPointer(word('Choose apps'));
    await settled();
    pressPointer(named('More options'));
    pressPointer(buttons().find((button) => button.getAttribute('aria-label') === 'Claude options')!);
    expect(seen).toEqual(['When they count nearest', 'each nearest', 'Apps that keep this Mac awake nearest', 'All apps nearest', 'options nearest']);
    Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
  });

  it('asks for each app only as long as they differ or these choices are open', async () => {
    await awakeStore.toggleRule('rule.claude');
    await awakeStore.toggleRule('rule.codex');
    show(AwakeApps);
    pressPointer(word('Choose when they count'));
    pressPointer(choice('Different for each app'));
    expect(chosen()).toEqual(['Different for each app', 'Only when plugged in', 'Only when plugged in']);
    key('Escape');
    pressPointer(word('Choose when they count'));
    expect(chosen()).toEqual(['Only when plugged in']);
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

    pressKey(choice('While an agent works in it'));
    await settled();
    expect(rule('Zed')!.agent_ids).toEqual(['codex', 'claude', 'antigravity', 'opencode']);
    expect(shown(document.activeElement)).toBe('While an agent works in it');
    pressPointer(choice('Codex'));
    await settled();
    // Pressed once more it keeps the ones that were picked.
    pressPointer(choice('While an agent works in it'));
    await settled();
    expect(rule('Zed')!.agent_ids).toEqual(['claude', 'antigravity', 'opencode']);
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
});

describe('the timer', () => {
  const now = () => Date.now();
  const number = () => buttons().find((button) => button.classList.contains('number'))!;
  const sentence = () => document.body.querySelector('section[aria-label="Timer"] p')!.textContent!.replace(/\s+/g, ' ').trim();

  it('says in words how long, until when, and what the screen does', async () => {
    const at = new Date(2027, 0, 2, 16, 0, 0).getTime();
    vi.useFakeTimers({ now: at, toFake: ['Date'] });
    show(AwakeTimer, { now: at, working: false });
    expect(sentence()).toBe('Stay awake for 1 hour, until 5:00 PM. The screen turns off as usual.');
    pressPointer(number());
    pressPointer(choice('No end'));
    expect(sentence()).toBe('Stay awake until you stop it. The screen turns off as usual.');
    const field = document.body.querySelector<HTMLInputElement>('input[type="time"]')!;
    field.value = '18:30';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(sentence()).toBe('Stay awake until 6:30 PM. The screen turns off as usual.');
    pressPointer(named('Start'));
    await settled();
    expect(sentence()).toBe('Awake until 6:30 PM. The screen turns off as usual.');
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
    pressPointer(number());
    const field = document.body.querySelector<HTMLInputElement>('input[type="time"]')!;
    expect(field.value).toBe('17:00');
    field.value = '18:30';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(shown(number())).toBe('2:30');
    expect(chosen()).toEqual([]);
    pressPointer(named('Start'));
    await settled();
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(9000, 'prevent_system_sleep');
    expect(settingsStore.settings.awake_timer!.minutes).toBe(60);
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
