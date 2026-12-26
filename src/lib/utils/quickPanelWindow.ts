import { handleQuickPanelFocusChanged } from './quickPanel';

/** The native window calls the panel's lifecycle needs, and nothing else. */
export interface PanelWindow {
  isVisible: () => Promise<boolean>;
  onFocusChanged: (listener: (focused: boolean) => void) => Promise<() => void>;
  onMoved: (listener: () => void) => Promise<() => void>;
  onScaleChanged: (listener: () => void) => Promise<() => void>;
  setSize: (width: number, height: number) => Promise<void>;
  /** The tallest panel the display it is on can show. */
  maximumHeight: () => Promise<number>;
}

export interface QuickPanelHost {
  events: Pick<Window, 'addEventListener' | 'removeEventListener'>;
  document: Pick<Document, 'addEventListener' | 'removeEventListener' | 'visibilityState' | 'querySelector'>;
  /** `null` in the browser preview, which has no window of its own. */
  loadWindow: (() => Promise<PanelWindow>) | null;
}

export interface QuickPanelActions {
  activate: () => void | Promise<void>;
  deactivate: () => void;
  close: () => void;
  isDismissShortcut: (event: KeyboardEvent) => boolean;
  /** Starts sizing for this window; the answer hears about width and display changes. */
  startSizing: (panel: PanelWindow) => { viewportChanged: () => void; dispose: () => void };
}

/** Loads Tauri's window API only when there is a window to drive. */
export async function loadCurrentPanelWindow(): Promise<PanelWindow> {
  const [{ getCurrentWebviewWindow }, { LogicalSize }, { currentMonitor }] = await Promise.all([
    import('@tauri-apps/api/webviewWindow'),
    import('@tauri-apps/api/dpi'),
    import('@tauri-apps/api/window'),
  ]);
  const current = getCurrentWebviewWindow();
  return {
    isVisible: () => current.isVisible(),
    onFocusChanged: (listener) => current.onFocusChanged(({ payload }) => listener(payload)),
    onMoved: (listener) => current.onMoved(listener),
    onScaleChanged: (listener) => current.onScaleChanged(listener),
    setSize: (width, height) => current.setSize(new LogicalSize(width, height)),
    maximumHeight: async () => {
      const monitor = await currentMonitor();
      return monitor ? Math.floor(monitor.workArea.size.height / monitor.scaleFactor - 24) : 740;
    },
  };
}

/**
 * Wires the panel to its window: it works only while shown, closes on its
 * shortcut and stops everything it started when disposed (#564).
 */
export function attachQuickPanel(host: QuickPanelHost, actions: QuickPanelActions): () => void {
  let disposed = false;
  const cleanups: (() => void)[] = [];
  /** Keeps a cleanup, or runs it now when the panel went away while it was awaited. */
  const own = (cleanup: () => void) => {
    if (disposed) cleanup();
    else cleanups.push(cleanup);
  };

  const onKeydown = ((event: KeyboardEvent) => {
    // Let the active native dialog consume Escape before dismissing its window.
    if (event.key === 'Escape' && host.document.querySelector('dialog[open]')) return;
    if (!actions.isDismissShortcut(event)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    actions.close();
  }) as EventListener;
  const onVisibilityChange = () => {
    if (host.document.visibilityState === 'hidden') actions.deactivate();
  };
  host.events.addEventListener('keydown', onKeydown, true);
  host.document.addEventListener('visibilitychange', onVisibilityChange);
  own(() => host.events.removeEventListener('keydown', onKeydown, true));
  own(() => host.document.removeEventListener('visibilitychange', onVisibilityChange));

  async function follow(load: () => Promise<PanelWindow>) {
    const panel = await load();
    if (disposed) return;
    const sizing = actions.startSizing(panel);
    own(() => sizing.dispose());
    own(await panel.onMoved(() => sizing.viewportChanged()));
    if (disposed) return;
    own(await panel.onScaleChanged(() => sizing.viewportChanged()));
    if (disposed) return;
    own(await panel.onFocusChanged((focused) => {
      handleQuickPanelFocusChanged(focused, {
        activate: actions.activate,
        deactivate: actions.deactivate,
      });
    }));
    if (disposed) return;
    if ((await panel.isVisible()) && !disposed) void actions.activate();
  }

  if (host.loadWindow) void follow(host.loadWindow);
  else void actions.activate();

  return () => {
    if (disposed) return;
    disposed = true;
    for (const cleanup of cleanups.splice(0).reverse()) cleanup();
    actions.deactivate();
  };
}
