import { describe, expect, it, vi } from 'vitest';
import {
  attachQuickPanel,
  type PanelWindow,
  type QuickPanelActions,
  type QuickPanelHost,
} from '../lib/utils/quickPanelWindow';

function settle() {
  return new Promise<void>((resolve) => setTimeout(resolve, 0));
}

function setup(overrides: { panel?: Partial<PanelWindow>; browser?: boolean; dialogOpen?: boolean } = {}) {
  const listeners = new Map<string, (event: unknown) => void>();
  const target = {
    addEventListener: vi.fn((name: string, listener: (event: unknown) => void) => { listeners.set(name, listener); }),
    removeEventListener: vi.fn((name: string) => { listeners.delete(name); }),
  };
  const document = {
    ...target, visibilityState: 'visible',
    querySelector: vi.fn(() => (overrides.dialogOpen ? {} : null)),
  };
  let focus: (focused: boolean) => void = () => undefined;
  let moved: () => void = () => undefined;
  const unlisten = { focus: vi.fn(), moved: vi.fn(), scale: vi.fn() };
  const panel: PanelWindow = {
    isVisible: vi.fn(async () => false),
    onFocusChanged: vi.fn(async (listener) => { focus = listener; return unlisten.focus; }),
    onMoved: vi.fn(async (listener) => { moved = listener; return unlisten.moved; }),
    onScaleChanged: vi.fn(async () => unlisten.scale),
    setSize: vi.fn(async () => undefined),
    maximumHeight: vi.fn(async () => 740),
    ...overrides.panel,
  };
  const sizing = { viewportChanged: vi.fn(), dispose: vi.fn() };
  const actions = {
    activate: vi.fn(), deactivate: vi.fn(), close: vi.fn(),
    isDismissShortcut: vi.fn((event: KeyboardEvent) => event.key === 'Escape'),
    startSizing: vi.fn(() => sizing),
  } satisfies QuickPanelActions;
  const host = {
    events: target, document, loadWindow: overrides.browser ? null : async () => panel,
  } as unknown as QuickPanelHost;
  const detach = attachQuickPanel(host, actions);
  const press = (key: string) => {
    const event = { key, preventDefault: vi.fn(), stopImmediatePropagation: vi.fn() };
    listeners.get('keydown')?.(event);
    return event;
  };
  return {
    actions, detach, document, listeners, panel, press, sizing, unlisten,
    focus: (focused: boolean) => focus(focused), move: () => moved(),
  };
}

describe('quick panel window lifecycle (#564)', () => {
  it('works only while its window is shown and focused', async () => {
    const panel = setup();
    await settle();
    expect(panel.actions.activate).not.toHaveBeenCalled();
    panel.focus(true);
    expect(panel.actions.activate).toHaveBeenCalledTimes(1);
    panel.focus(false);
    expect(panel.actions.deactivate).toHaveBeenCalledTimes(1);
    panel.document.visibilityState = 'hidden';
    panel.listeners.get('visibilitychange')?.({});
    expect(panel.actions.deactivate).toHaveBeenCalledTimes(2);
  });

  it('starts at once when the window is already visible, and in the browser preview', async () => {
    const shown = setup({ panel: { isVisible: async () => true } });
    await settle();
    expect(shown.actions.activate).toHaveBeenCalledTimes(1);
    const preview = setup({ browser: true });
    expect(preview.actions.activate).toHaveBeenCalledTimes(1);
    expect(preview.actions.startSizing).not.toHaveBeenCalled();
  });

  it('closes on its shortcut unless a dialog is open', () => {
    const panel = setup();
    expect(panel.press('Escape').preventDefault).toHaveBeenCalled();
    expect(panel.actions.close).toHaveBeenCalledTimes(1);
    expect(panel.press('a').preventDefault).not.toHaveBeenCalled();
    const dialog = setup({ dialogOpen: true });
    dialog.press('Escape');
    expect(dialog.actions.close).not.toHaveBeenCalled();
  });

  it('passes display changes to sizing and stops everything it started', async () => {
    const panel = setup();
    await settle();
    panel.move();
    expect(panel.sizing.viewportChanged).toHaveBeenCalledTimes(1);
    panel.detach();
    panel.detach();
    for (const stop of [panel.unlisten.focus, panel.unlisten.moved, panel.unlisten.scale, panel.sizing.dispose]) {
      expect(stop).toHaveBeenCalledTimes(1);
    }
    expect(panel.listeners.size).toBe(0);
    expect(panel.actions.deactivate).toHaveBeenCalledTimes(1);
  });

  it('releases a listener that arrives after it was disposed', async () => {
    let answer!: (unlisten: () => void) => void;
    const late = vi.fn();
    const panel = setup({ panel: { onMoved: () => new Promise((resolve) => { answer = resolve; }) } });
    await settle();
    panel.detach();
    answer(late);
    await settle();
    expect(late).toHaveBeenCalledTimes(1);
    expect(panel.sizing.dispose).toHaveBeenCalledTimes(1);
    expect(panel.panel.onFocusChanged).not.toHaveBeenCalled();
    expect(panel.actions.activate).not.toHaveBeenCalled();
  });
});
