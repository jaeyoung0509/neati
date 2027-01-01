import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import { readFileSync } from 'node:fs';
import ShareView from '../routes/dashboard/ShareView.svelte';
import * as ipc from '../lib/utils/tauri';
import { FileInboxStore, fileInboxStore } from '../lib/stores/fileInbox.svelte';
import { LIVE_POLL_MS } from '../lib/stores/liveStatus.svelte';
import { shareDirection } from '../lib/stores/shareDirection.svelte';
import type { ActiveInbox, FileInboxStatus } from '../lib/models/types';
import { buttonTag, isDisabled } from './fixtures/markup';

const LINK = 'http://192.168.0.24:5000/s/0123456789abcdef/';
const active: ActiveInbox = {
  url: LINK,
  seconds_left: 3_500,
  folder: '~/Downloads',
  files: [
    { name: 'first.jpg', size_bytes: 10 },
    { name: 'second.jpg', size_bytes: 20 },
  ],
  arriving: 1,
  arriving_bytes: 80_000_000,
  arrived_bytes: 20_000_000,
};
const idle: FileInboxStatus = { local_address: '192.168.0.24', active: null, last: null };

function reset() {
  Object.assign(fileInboxStore, { status: null, phase: 'idle', step: 'idle', selection: null, error: null, lastDismissed: false });
  shareDirection.current = 'send';
}

const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

function shown(status: FileInboxStatus) {
  shareDirection.current = 'receive';
  fileInboxStore.status = status;
  fileInboxStore.phase = 'ready';
  return render(ShareView).body;
}

beforeEach(reset);
afterEach(() => {
  reset();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe('Receiving files (#636)', () => {
  it('is the other half of the page that sends', () => {
    expect(text(render(ShareView).body)).toContain('Send files');
    expect(text(shown(idle))).toContain('Receive files with a link');
  });

  it('says who can send and where files go before it starts', () => {
    fileInboxStore.selection = { id: 'one', folder: '~/Downloads' };
    const body = shown(idle);
    expect(text(body)).toContain('~/Downloads');
    expect(text(body)).toContain('Nothing in it is replaced');
    expect(text(body)).toContain('Anyone on this network with the link can send');
    expect(text(body)).toContain('unencrypted');
    expect(isDisabled(buttonTag(body, 'Start receiving'))).toBe(false);
    expect(isDisabled(buttonTag(shown({ ...idle, local_address: null }), 'Start receiving'))).toBe(true);
  });

  it('shows the link, what is arriving and the newest file first', () => {
    const body = shown({ ...idle, active });
    expect(body).toContain('data-share-code');
    expect(text(body)).toContain(LINK);
    expect(text(body)).toContain('2 files received, 59 min left');
    expect(text(body)).toContain('1 file arriving');
    expect(body.indexOf('second.jpg')).toBeLessThan(body.indexOf('first.jpg'));
    expect(text(shown({ ...idle, active, local_address: '10.0.0.4' }))).toContain('network address changed');
  });

  it('keeps what arrived in reach after the end', () => {
    const last = { end: 'expired' as const, folder: '~/Downloads', files: active.files };
    const body = text(shown({ ...idle, last }));
    expect(body).toContain('2 files arrived in ~/Downloads.');
    expect(body).toContain('Show in Finder');
    fileInboxStore.lastDismissed = true;
    expect(text(shown({ ...idle, last }))).not.toContain('arrived in');
  });

  it('never lets the window hand over a path', () => {
    const source = readFileSync(new URL('../lib/bindings/tauri.ts', import.meta.url), 'utf8');
    for (const command of ['chooseInboxFolder', 'startFileInbox', 'stopFileInbox', 'getFileInboxStatus', 'showReceivedFiles']) {
      const parameters = source.match(new RegExp(`${command}: \\(([^)]*)\\)`))?.[1];
      expect(parameters, command).toBeDefined();
      expect(parameters).not.toMatch(/path|folder/i);
    }
  });
});

describe('Inbox store (#636)', () => {
  it('starts nothing in the browser preview', async () => {
    const start = vi.spyOn(ipc, 'tauriStartFileInbox');
    const store = new FileInboxStore();
    await store.choose();
    await store.start();
    expect(start).not.toHaveBeenCalled();
    expect(store.error).toBeTruthy();
    expect(store.selection).not.toBeNull();
  });

  it('keeps the folder when a start fails and drops it once it runs', async () => {
    vi.spyOn(ipc, 'refusalForPreview').mockReturnValue(null);
    const start = vi.spyOn(ipc, 'tauriStartFileInbox').mockRejectedValueOnce('neati cannot save files in this folder.');
    vi.spyOn(ipc, 'tauriGetFileInboxStatus').mockResolvedValue({ ...idle, active });
    const store = new FileInboxStore();
    await store.choose();
    await store.start();
    expect(store.error).toBe('neati cannot save files in this folder.');
    expect(store.selection).not.toBeNull();
    start.mockResolvedValue(active);
    await Promise.all([store.start(), store.start()]);
    expect(start).toHaveBeenCalledTimes(2);
    expect(store.selection).toBeNull();
    expect(store.live).toBe(true);
  });

  it('reads an inbox only while it runs and someone looks', async () => {
    vi.useFakeTimers();
    vi.stubGlobal('document', { visibilityState: 'visible', addEventListener: () => {}, removeEventListener: () => {} });
    const status = vi.spyOn(ipc, 'tauriGetFileInboxStatus').mockResolvedValue(idle);
    const store = new FileInboxStore();
    const leave = store.observe();
    await vi.advanceTimersByTimeAsync(LIVE_POLL_MS * 5);
    expect(status).toHaveBeenCalledTimes(1);
    status.mockResolvedValue({ ...idle, active });
    await store.refresh();
    status.mockClear();
    await vi.advanceTimersByTimeAsync(LIVE_POLL_MS * 3);
    expect(status.mock.calls.length).toBeGreaterThanOrEqual(3);
    leave();
    status.mockClear();
    await vi.advanceTimersByTimeAsync(LIVE_POLL_MS * 5);
    expect(status).not.toHaveBeenCalled();
  });
});
