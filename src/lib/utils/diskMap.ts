import type { DiskMapItem, KnownPlace } from '../models/types';

export interface PlaceNote {
  /** What it is, in a few plain words. */
  what: string;
  /** The neati page that can do something about it. */
  page?: { route: string; label: string };
}

const CACHES = { route: 'storage', label: 'Caches' };
const APPS = { route: 'applications', label: 'Apps' };
const TOOLS = { route: 'developer-tools', label: 'Developer tools' };

const NOTES: Record<KnownPlace, PlaceNote> = {
  caches: { what: 'Copies apps keep to be faster', page: CACHES },
  tool_caches: { what: 'What developer tools downloaded', page: CACHES },
  trash: { what: 'Deleted files that still take space', page: CACHES },
  docker: { what: 'Images and volumes of your containers', page: { route: 'docker', label: 'Containers' } },
  models: { what: 'AI models downloaded to this Mac', page: { route: 'models', label: 'Models' } },
  apps: { what: 'Your apps', page: APPS },
  app_data: { what: 'What apps keep for you. Uninstalling an app can take its part', page: APPS },
  homebrew: { what: 'Command-line tools Homebrew installed', page: TOOLS },
  rust_toolchains: { what: 'Rust versions', page: TOOLS },
  xcode: { what: 'Xcode builds, simulators and device files', page: CACHES },
  agent_sessions: { what: 'Conversations with coding agents', page: { route: 'sessions', label: 'Sessions' } },
  project_packages: { what: 'Packages a project installs again when needed', page: { route: 'developer-artifacts', label: 'Projects' } },
  device_backups: { what: 'iPhone and iPad backups. Finder can delete them' },
  messages: { what: 'Messages and the pictures sent with them' },
  mail: { what: 'Mail and its attachments' },
  swap_files: { what: 'Memory macOS moved to the disk. It shrinks by itself' },
};

export function placeNote(place: KnownPlace | null): PlaceNote | null {
  return place ? NOTES[place] : null;
}

/** What is mostly in a folder nothing is known about. */
export function insideNote(item: DiskMapItem): string | null {
  return item.inside.slice(0, 2).map((child) => child.name).join(', ') || null;
}
