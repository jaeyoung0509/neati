import type { ShareEnd, ShareFile, ShareFileWarning, ShareReach, ShareTerms } from '../models/types';

/**
 * Words for sending files (#580). The backend owns which values are allowed;
 * these are the choices it accepts, in the order the view offers them.
 */
export const SHARE_LIFETIMES: readonly { minutes: number; label: string }[] = [
  { minutes: 15, label: '15 minutes' },
  { minutes: 60, label: '1 hour' },
  { minutes: 240, label: '4 hours' },
  { minutes: 1440, label: '1 day' },
];

export const SHARE_DOWNLOAD_LIMITS: readonly number[] = [1, 5, 25];

/** Cloudflare's own page, for a Mac without Homebrew. Only the person opens it. */
export const CLOUDFLARED_DOWNLOADS = 'https://developers.cloudflare.com/tunnel/downloads/';

export const DEFAULT_SHARE_TERMS: ShareTerms = { reach: 'local_network', lifetime_minutes: 60, max_downloads: 5 };

export const SHARE_REACH: Record<ShareReach, { label: string; detail: string }> = {
  local_network: {
    label: 'People on this network',
    detail: 'Works for devices on the same Wi-Fi or cable network. Files travel unencrypted, so use it on a network you trust.',
  },
  public: {
    label: 'Anyone with the link',
    detail: "Opens a temporary public address through Cloudflare's free test tunnel, using the cloudflared you installed.",
  },
};

export function fileCount(count: number): string {
  return `${count} ${count === 1 ? 'file' : 'files'}`;
}

export function lifetimeLabel(minutes: number): string {
  return SHARE_LIFETIMES.find((entry) => entry.minutes === minutes)?.label ?? `${minutes} minutes`;
}

export function downloadsLabel(count: number): string {
  return count === 1 ? '1 download of each file' : `${count} downloads of each file`;
}

export function warningLabel(warning: ShareFileWarning): string {
  const parts: string[] = [];
  if (warning.credential_name) parts.push('the name suggests a key or password file');
  if (warning.likely_secrets > 0) {
    parts.push(`${warning.likely_secrets} likely ${warning.likely_secrets === 1 ? 'secret' : 'secrets'} inside`);
  }
  const text = parts.join(', ');
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function partlyCheckedNote(files: readonly ShareFile[]): string | null {
  const count = files.filter((file) => file.partly_checked).length;
  if (count === 0) return null;
  return `Only the first 16 MB of ${count === 1 ? '1 large file was' : `${count} large files were`} checked for secrets.`;
}

/** Time left, rounded up to whole minutes: 61 seconds reads "2 min left". */
export function timeLeftLabel(seconds: number): string {
  if (seconds <= 60) return 'Less than a minute left';
  const minutes = Math.ceil(seconds / 60);
  if (minutes < 60) return `${minutes} min left`;
  const rest = minutes % 60;
  return rest === 0 ? `${Math.floor(minutes / 60)} h left` : `${Math.floor(minutes / 60)} h ${rest} min left`;
}

export const SHARE_END: Record<ShareEnd, { variant: 'info' | 'warning'; title: string; message: string }> = {
  stopped: { variant: 'info', title: 'Sharing stopped', message: 'The link no longer works.' },
  expired: { variant: 'info', title: 'The share expired', message: 'Its time ran out, so the link no longer works.' },
  tunnel_ended: {
    variant: 'warning',
    title: 'The public address was lost',
    message: 'cloudflared ended, so neati ended the share. Start it again to get a new link.',
  },
};
