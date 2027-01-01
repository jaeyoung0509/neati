import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import { readFileSync } from 'node:fs';
import ShareView from '../routes/dashboard/ShareView.svelte';
import * as ipc from '../lib/utils/tauri';
import { FileShareStore, fileShareStore } from '../lib/stores/fileShare.svelte';
import { LIVE_POLL_MS } from '../lib/stores/liveStatus.svelte';
import { createFileShareMock } from '../lib/api/mocks/fileShare';
import { qrModules, qrPath } from '../lib/utils/qr';
import { DEFAULT_SHARE_TERMS, timeLeftLabel, warningLabel } from '../lib/utils/fileShare';
import { routeEntry, sectionForRoute } from '../lib/utils/dashboardNavigation';
import type { ActiveShare, FileShareStatus, ShareConfirmation } from '../lib/models/types';
import { buttonTag, isDisabled } from './fixtures/markup';

const LINK = 'https://quiet-river-demo.trycloudflare.com/s/0123456789abcdef/';

const active: ActiveShare = {
  terms: { reach: 'public', lifetime_minutes: 60, max_downloads: 5 },
  url: LINK,
  seconds_left: 3_500,
  files: [{ name: 'report.pdf', size_bytes: 10, started: 2, completed: 1, changed: false }],
  transfers: 1,
};

const idle: FileShareStatus = {
  tunnel_available: true,
  tunnel_install_command: 'brew install cloudflared',
  local_address: '192.168.0.24',
  starting: false,
  active: null,
  last_end: null,
};

function reset() {
  fileShareStore.status = null;
  fileShareStore.phase = 'idle';
  fileShareStore.step = 'idle';
  fileShareStore.selection = null;
  fileShareStore.confirmation = null;
  fileShareStore.error = null;
  fileShareStore.endDismissed = false;
  fileShareStore.terms = { ...DEFAULT_SHARE_TERMS };
}

const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

beforeEach(reset);
afterEach(() => {
  reset();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe('Share view (#580)', () => {
  it('is a page of Home that Bricks works on, and starts on the narrower reach', () => {
    expect(sectionForRoute('share').id).toBe('home');
    expect(routeEntry('share')).toMatchObject({ label: 'Send & receive', under: 'overview', crew: 'bricks' });
    expect(fileShareStore.terms.reach).toBe('local_network');
  });

  it('names the files, the audience and the expiry before going public', async () => {
    const mock = createFileShareMock();
    const selection = (await mock.choose())!;
    fileShareStore.status = idle;
    fileShareStore.phase = 'ready';
    fileShareStore.selection = selection;
    fileShareStore.confirmation = await mock.prepare(selection.id, { reach: 'public', lifetime_minutes: 60, max_downloads: 5 });
    fileShareStore.step = 'review';
    const html = render(ShareView).body;
    const dialog = text(html.split('<dialog')[1]);
    for (const file of selection.files) expect(dialog).toContain(file.name);
    expect(dialog).toContain('Anyone with the link can download them, from anywhere');
    expect(dialog).toContain('ends after 1 hour');
    expect(dialog).toContain('Cloudflare, which could read them');
    // The likely secret keeps the action closed until it is accepted.
    expect(dialog).toContain('Share them even if they hold keys or passwords');
    expect(isDisabled(buttonTag(html, 'Share on the internet'))).toBe(true);
  });

  it('says cloudflared is missing and offers only a command to copy', async () => {
    fileShareStore.status = { ...idle, tunnel_available: false };
    fileShareStore.phase = 'ready';
    fileShareStore.selection = await createFileShareMock().choose();
    fileShareStore.terms = { ...DEFAULT_SHARE_TERMS, reach: 'public' };
    const html = render(ShareView).body;
    expect(text(html)).toContain('neati never installs it');
    expect(html).toContain('brew install cloudflared');
    expect(html).toContain('Copy command');
    expect(html).toContain('href="https://developers.cloudflare.com/tunnel/downloads/"');
    expect(html).toContain('Check again');
  });

  it('mentions cloudflared setup only once the public reach is chosen', async () => {
    fileShareStore.status = { ...idle, tunnel_available: false };
    fileShareStore.phase = 'ready';
    expect(render(ShareView).body).not.toContain('data-share-install');
    fileShareStore.selection = await createFileShareMock().choose();
    const html = render(ShareView).body;
    expect(html).not.toContain('data-share-install');
    // The local network works without it.
    const action = html.match(/<button[^>]*>(?:(?!<\/button>).)*Review and share/s)?.[0];
    expect(action).toBeDefined();
    expect(action).not.toContain('disabled=""');
  });

  it('shows the link, the time left and a way to stop', () => {
    fileShareStore.status = { ...idle, active };
    fileShareStore.phase = 'ready';
    const body = text(render(ShareView).body);
    expect(body).toContain(LINK);
    expect(body).toContain('59 min left');
    expect(body).toContain('2 of 5 downloads used');
    expect(body).toContain('Stop sharing');
  });

  it('draws the link as a code while the link works', () => {
    fileShareStore.phase = 'ready';
    fileShareStore.status = { ...idle, active };
    const { body } = render(ShareView);
    expect(body).toContain('aria-label="QR code for the link"');
    expect(body).toContain(qrPath(qrModules(LINK)!));
    // Nothing to scan once the address in it is gone.
    const url = 'http://192.168.0.24:5000/s/x/';
    fileShareStore.status = { ...idle, local_address: '10.0.0.4', active: { ...active, terms: { ...active.terms, reach: 'local_network' }, url } };
    expect(render(ShareView).body).not.toContain('data-share-code');
  });

  it('says why a share ended', () => {
    fileShareStore.status = { ...idle, last_end: 'tunnel_ended' };
    fileShareStore.phase = 'ready';
    expect(text(render(ShareView).body)).toContain('The public address was lost');
  });

  it('keeps a dismissed end notice closed until another share runs', async () => {
    const status = vi.spyOn(ipc, 'tauriGetFileShareStatus').mockResolvedValue({ ...idle, last_end: 'stopped' });
    await fileShareStore.refresh();
    expect(text(render(ShareView).body)).toContain('Sharing stopped');
    fileShareStore.dismissEnd();
    await fileShareStore.refresh();
    expect(text(render(ShareView).body)).not.toContain('Sharing stopped');
    status.mockResolvedValue({ ...idle, active });
    await fileShareStore.refresh();
    status.mockResolvedValue({ ...idle, last_end: 'expired' });
    await fileShareStore.refresh();
    expect(text(render(ShareView).body)).toContain('The share expired');
  });

  it('says when a network link broke because the address changed', () => {
    const local: ActiveShare = { ...active, terms: { ...active.terms, reach: 'local_network' }, url: 'http://192.168.0.24:5000/s/x/' };
    fileShareStore.phase = 'ready';
    fileShareStore.status = { ...idle, active: local };
    expect(text(render(ShareView).body)).not.toContain('network address changed');
    fileShareStore.status = { ...idle, active: local, local_address: '10.0.0.4' };
    expect(text(render(ShareView).body)).toContain('network address changed');
  });

  it('never lets the window hand over a path', () => {
    const source = readFileSync(new URL('../lib/bindings/tauri.ts', import.meta.url), 'utf8');
    for (const command of ['chooseShareFiles', 'prepareFileShare', 'startFileShare', 'stopFileShare', 'getFileShareStatus']) {
      const parameters = source.match(new RegExp(`${command}: \\(([^)]*)\\)`))?.[1];
      expect(parameters, command).toBeDefined();
      expect(parameters).not.toMatch(/path|file/i);
    }
  });
});

describe('Share store (#580)', () => {
  it('refuses to start in the browser preview and keeps the review open', async () => {
    const start = vi.spyOn(ipc, 'tauriStartFileShare');
    const store = new FileShareStore();
    await store.choose();
    await store.review();
    expect(store.step).toBe('review');
    await store.start(true);
    expect(start).not.toHaveBeenCalled();
    expect(store.error).toBeTruthy();
    expect(store.step).toBe('review');
  });

  it('keeps the pick when a start fails, and drops the used confirmation', async () => {
    vi.spyOn(ipc, 'refusalForPreview').mockReturnValue(null);
    vi.spyOn(ipc, 'tauriStartFileShare').mockRejectedValue('cloudflared did not connect.');
    const store = new FileShareStore();
    await store.choose();
    await store.review();
    await store.start(true);
    expect(store.error).toBe('cloudflared did not connect.');
    expect(store.selection).not.toBeNull();
    expect(store.confirmation).toBeNull();
    expect(store.step).toBe('idle');
  });

  it('keeps the earlier pick when the dialog is closed', async () => {
    const store = new FileShareStore();
    await store.choose();
    const before = store.selection;
    vi.spyOn(ipc, 'tauriChooseShareFiles').mockResolvedValue(null);
    await store.choose();
    expect(store.selection).toEqual(before);
  });

  it('starts a share once, whatever is clicked', async () => {
    vi.spyOn(ipc, 'refusalForPreview').mockReturnValue(null);
    vi.spyOn(ipc, 'tauriGetFileShareStatus').mockResolvedValue({ ...idle, active });
    const start = vi.spyOn(ipc, 'tauriStartFileShare').mockResolvedValue(active);
    const store = new FileShareStore();
    store.confirmation = { id: 'one' } as ShareConfirmation;
    store.step = 'review';
    await Promise.all([store.start(false), store.start(false)]);
    expect(start).toHaveBeenCalledTimes(1);
    expect(store.live).toBe(true);
  });

  it('reads a share only while it runs and someone looks', async () => {
    vi.useFakeTimers();
    vi.stubGlobal('document', {
      visibilityState: 'visible',
      addEventListener: () => {},
      removeEventListener: () => {},
    });
    const status = vi.spyOn(ipc, 'tauriGetFileShareStatus').mockResolvedValue(idle);
    const store = new FileShareStore();
    const leave = store.observe();
    await vi.advanceTimersByTimeAsync(LIVE_POLL_MS * 5);
    expect(status).toHaveBeenCalledTimes(1);

    status.mockResolvedValue({ ...idle, active });
    await store.refresh();
    status.mockClear();
    await vi.advanceTimersByTimeAsync(LIVE_POLL_MS * 3);
    expect(status.mock.calls.length).toBeGreaterThanOrEqual(3);

    leave();
    leave();
    status.mockClear();
    await vi.advanceTimersByTimeAsync(LIVE_POLL_MS * 5);
    expect(status).not.toHaveBeenCalled();
  });
});

describe('Share wording (#580)', () => {
  it('rounds the time left up to whole minutes', () => {
    expect(timeLeftLabel(30)).toBe('Less than a minute left');
    expect(timeLeftLabel(61)).toBe('2 min left');
    expect(timeLeftLabel(3_600)).toBe('1 h left');
    expect(timeLeftLabel(3_601)).toBe('1 h 1 min left');
  });

  it('describes a warning by kind and count only', () => {
    expect(warningLabel({ credential_name: true, likely_secrets: 0 })).toBe('Looks like a key or password file');
    expect(warningLabel({ credential_name: false, likely_secrets: 2 })).toBe('2 likely secrets inside');
  });
});
