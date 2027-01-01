import { BellRing, Clock3, FolderKey, History, LayoutPanelTop, Leaf, Palette, RefreshCw, ScrollText, SquareTerminal, UserRound } from '@lucide/svelte';
import type { IconMove } from '../components/MenuIcon.svelte';
import type { IconComponent } from '../models/icons';

/** One Settings page. The sidebar lists them in three groups (#579). */
export type SettingsPage =
  | 'rules' | 'schedule' | 'access' | 'history'
  | 'accounts' | 'alerts' | 'command-line'
  | 'appearance' | 'quick-panel' | 'updates' | 'diagnostics';

export interface SettingsPageDef {
  id: SettingsPage;
  label: string;
  icon: IconComponent;
  move: IconMove;
  /** One line under the page's title. */
  about: string;
  /** Words a person may search for that the label does not say. */
  finds: string;
}

export const SETTINGS_GROUPS: readonly { label: string; pages: readonly SettingsPageDef[] }[] = [
  {
    label: 'Cleanup',
    pages: [
      { id: 'rules', label: 'Rules', icon: Leaf, move: 'sway', about: 'What Clean includes, and how long something stays unused first.', finds: 'build output dependencies node_modules worktrees rust units categories docker ai developer' },
      { id: 'schedule', label: 'Automatic clean', icon: Clock3, move: 'turn', about: 'Clean runs by itself with your rules while neati is in the menu bar.', finds: 'daily weekly schedule idle power' },
      { id: 'access', label: 'Scan access', icon: FolderKey, move: 'hop', about: 'Which locations every scan covers, and which need your permission.', finds: 'full disk access permission protected locations extended cache' },
      { id: 'history', label: 'History', icon: History, move: 'back', about: 'What neati removed, and when.', finds: 'past cleanups removed log' },
    ],
  },
  {
    label: 'Agents',
    pages: [
      { id: 'accounts', label: 'Accounts', icon: UserRound, move: 'hop', about: 'Every account whose usage neati shows, and the folders they live in.', finds: 'claude codex gemini cursor opencode openrouter profile api key provider' },
      { id: 'command-line', label: 'Command line', icon: SquareTerminal, move: 'nudge', about: 'Let a terminal or a coding agent preview and clean.', finds: 'cli path skill terminal agent' },
    ],
  },
  {
    label: 'App',
    pages: [
      { id: 'appearance', label: 'General', icon: Palette, move: 'sway', about: 'How neati looks and starts.', finds: 'theme dark light login start welcome guide appearance' },
      { id: 'alerts', label: 'Notifications', icon: BellRing, move: 'ring', about: 'What neati tells you about disk space, usage and agent sessions.', finds: 'free space low usage alert limit reset finished waiting' },
      { id: 'quick-panel', label: 'Quick Panel', icon: LayoutPanelTop, move: 'hop', about: 'What the menu bar panel shows, and in which order.', finds: 'menu bar gauges sections order' },
      { id: 'updates', label: 'Updates', icon: RefreshCw, move: 'spin', about: 'The installed version and where new ones come from.', finds: 'version release about' },
      { id: 'diagnostics', label: 'Diagnostics', icon: ScrollText, move: 'hop', about: 'Logs and checks for when something goes wrong.', finds: 'report logs problem issue' },
    ],
  },
];

/** The pages that match a search, still in their groups. */
export function findSettings(query: string) {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return SETTINGS_GROUPS.map((group) => ({
    label: group.label,
    pages: group.pages.filter((page) => {
      const text = `${group.label} ${page.label} ${page.finds}`.toLowerCase();
      return words.every((word) => text.includes(word));
    }),
  })).filter((group) => group.pages.length > 0);
}

export function settingsPage(id: SettingsPage): SettingsPageDef {
  return SETTINGS_GROUPS.flatMap((group) => group.pages).find((page) => page.id === id)!;
}

/** The open Settings page. A view that sends the person to one setting sets it first. */
class SettingsPageStore {
  current = $state<SettingsPage>('rules');
}

export const settingsPageStore = new SettingsPageStore();
