import type { ClaudeVersionUse, RustToolchain } from '../models/types';

/** `1.94.0-aarch64-apple-darwin` is 1.94.0 on the Mac it was made for. */
export function toolchainName(name: string): string {
  return name.replace(/-(aarch64|x86_64)-apple-darwin$/, '');
}

export function toolchainFacts(toolchain: RustToolchain): string {
  switch (toolchain.used_by.kind) {
    case 'default': return 'Your default';
    case 'project': return `${toolchain.used_by.name} asks for it`;
    case 'linked': return 'Belongs to another program';
    case 'unknown': return 'Not every project could be checked';
    case 'no_folders': return 'Save a project folder, so neati can check who needs it';
    case 'free': return 'No project in your saved folders asks for it';
  }
}

export function claudeVersionFacts(used: ClaudeVersionUse): string {
  switch (used) {
    case 'current': return 'The one you use';
    case 'newest': return 'The newest one here';
    case 'running': return 'Running now';
    case 'unknown': return 'Something may need it';
    case 'free': return 'An older version nothing uses';
  }
}
