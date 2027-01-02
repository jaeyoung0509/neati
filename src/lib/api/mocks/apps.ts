import type { AppUpdate, AppUpdateReport, AppUpgrade, StartupInventory, StartupItem } from '../../models/types';

/** Browser-preview fixtures for updates (#610) and what opens at login (#611). */

const update = (id: string, name: string, installed_version: string | null, rest: Pick<AppUpdate, 'source' | 'status' | 'step'>): AppUpdate =>
  ({ id, name, installed_version, ...rest });
const none = { kind: 'none' } as const;

export function createAppUpdatesMock() {
  let apps: AppUpdate[] = [];
  const find = (id: string) => {
    const app = apps.find((row) => row.id === id);
    if (!app) throw new Error('This list is out of date. Check again.');
    return app;
  };
  return {
    async check(): Promise<AppUpdateReport> {
      await new Promise((resolve) => setTimeout(resolve, 900));
      apps = [
        update('update-aldente', 'AlDente', '1.39.2', { source: 'developer', status: { kind: 'available', version: '1.40.3' }, step: { kind: 'open_app' } }),
        update('update-dbeaver', 'DBeaver', '24.0.2', { source: 'homebrew', status: { kind: 'available', version: '26.3.1' }, step: { kind: 'open_app' } }),
        update('update-obsidian', 'Obsidian', '1.12.4', { source: 'homebrew', status: { kind: 'available', version: '1.13.0' }, step: { kind: 'homebrew' } }),
        update('update-docker', 'Docker', '4.44.0', { source: 'homebrew', status: { kind: 'available', version: '4.45.0' }, step: { kind: 'command', command: 'brew upgrade --cask docker-desktop' } }),
        update('update-figma', 'Figma', '126.4.2', { source: 'homebrew', status: { kind: 'available', version: '126.5.0' }, step: { kind: 'website' } }),
        update('update-kakao', 'KakaoTalk', '26.5.0', { source: 'app_store', status: { kind: 'elsewhere' }, step: { kind: 'app_store' } }),
        update('update-numbers', 'Numbers', '16.0', { source: 'app_store', status: { kind: 'elsewhere' }, step: { kind: 'app_store' } }),
        update('update-warp', 'Warp', '0.2026.12.16', { source: 'homebrew', status: { kind: 'current' }, step: none }),
        update('update-zed', 'Zed', '1.33.0', { source: 'homebrew', status: { kind: 'current' }, step: none }),
        update('update-kollus', 'KollusPlayer', '1.0.3.9', { source: 'none', status: { kind: 'unclear', doubt: 'no_source' }, step: none }),
        update('update-xcodes', 'Xcodes', '2.1', { source: 'developer', status: { kind: 'needs_newer_macos', version: '3.0', macos: '28.0' }, step: none }),
      ];
      return structuredClone({ apps, catalogue_read: true });
    },
    async upgrade(id: string, version: string): Promise<AppUpgrade> {
      const app = find(id);
      await new Promise((resolve) => setTimeout(resolve, 1_500));
      const updated: AppUpdate = { ...app, installed_version: version, status: { kind: 'current' }, step: none };
      apps = apps.map((row) => (row.id === id ? updated : row));
      return structuredClone({ app: updated, problem: null });
    },
    async open(id: string): Promise<void> {
      find(id);
    },
    async icon(): Promise<string | null> {
      return null;
    },
  };
}

const item = (id: string, name: string, label: string, rest: Partial<StartupItem>): StartupItem => ({
  id, name, label, maker: null, app_name: null, program_path: `/Applications/${name}`, scope: 'shared',
  state: 'ready', trigger: 'login', program: 'present', control: 'switch', ...rest,
});

/** The made-up app of the preview. Its drawing is neati's own, so no maker's icon is shown here. */
const PAPERBOAT_ICON = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAGAAAABgCAYAAADimHc4AAAEX0lEQVR42u2dT0tUURjG/QjzKVpP0AeYZdt0F1KLoIW4cFNhi5ggaJWzcWGFTVhJZKiEhWU5lmli1i01k0iviImJMSklRYvTeYd75TLO/XfuOff8ue8DDwiFzX1+57znPS9xp6kJhUKhUCgUCoVCoVDm6HjPaI664Liomd3PndMt9Dx1idqiJobYcp4pr3LwsFoqBoXuZ3jGgmplppyB4Otdll6enHJjZzB817a0suSEX81w+K6rqUPA8CVCcGq+jaE3LEe5NACUMWz/gzmNVhODDnZBJIAKBhx+TxB58GLA0ZwXAaCEwUZ2SQQAC4ONPjsS0XpisPGcM777Of9olnQMvjG/G1IVwMrOHpld284EgKJqD3itskBAWz9/kytPLRUBFI0GsLW3fwBg8dsPBJCm7859Ja4AALjn9RICSMMtt56TX3//HQKwur1LmumfIYAUV78XgIK7wDwAp++9JPXyAoBd0HpnAgGI8rPljUAA4IfWKgJIa/U3AgBWZBeYBeAjbTWjApj4sokAeI8c/NQIAFiBEYU5APxWfxAABXaBGQDckUNcAAqMKMwA4I4cWABIHlHoD6Bn6jMJUxAAcNf4AgLgMXJgBSBxRKE3gPqRAysAiSMKfQHApSvK6o8KQNKIQl8AjUYOSQBIGlHoCcBv5JAUgIQRhZ4Agi5dSQE8WVxHAKwjBx4AUh5R6Acg7upnAZDiiEIOAOjfYSXH/cCXR98TFsUFAL448jb252sfmCInesf02AHT9vdaGwndDATLY+TAE0DUEcW54RnSN7NMLPo8A/Reok0Jqr/Fws8ABQZrLQ1upWEDN94A/AZ1sMIvjczVwobQlzd2aoafY65++WdAUElxYUDLCX+3jW5vKFsshkOVxWfvT9b+7ZN94wehu4HXG3aClocwBB0m+O+FMHRzYaRhCP0q3QEvltZ9Q3fNUHrUARB1oOaFMTS/VtsRvEM/0/+KXJ/8FCn0hKVHrTaUubuhhzLAYOmovJ0LhD5NW8+ooXMoPerdA6KUoiDF6ai8nQtL6BxKj3oA4paiMBjejsqvc0nihKVHzZswaykKE4/AOZcedUcRSUtRGgA4lB51AfAsRSIAcCo9ag/jeJciBUuP+tNQnqVIwdKjPgCepUjB0sMfQKFrqEhNeLpzcEoZAO39FcL7+SAzbgCOdHQXqQlvj82vSgdwe+IDEfFskJnyAI513iS7+3+kAXi3skmOXriRXQDgtt7H0gCc6h4WFb4+AMCt3UPMbr72gNkin0krAIYaAZgEoICBxnYBARgEIIeBxjbfd4jSX2hhqJHN95VlDoASBhvZJREA8hhsZIt5jzT9xRUMN9RiXtyK3ZCE7scHQhlD9rXYl3d7WlIbwz5km3vrGXIgVzH0A1eFHbwIQcHw6yDYGS87cr9bzDkTsngwl1Or+TFa1CzcEyrCW00OZalk2OzIcp5J3a8yDChPBcdFzex+br2+zBOFQqFQKBQKhUKhUMH6D8iXSXaRd7jSAAAAAElFTkSuQmCC';

/** Answers like `find_app_icons`: one entry for each app asked about. */
export async function findAppIcons(apps: string[][]): Promise<(string | null)[]> {
  return apps.map((names) => (names.some((name) => /paperboat/i.test(name)) ? PAPERBOAT_ICON : null));
}

export function createStartupItemsMock() {
  let items: StartupItem[] = [
    item('startup-aldente', 'AlDente', 'com.apphousekitchen.aldente-pro.helper', { maker: 'AppHouseKitchen GmbH', app_name: 'AlDente', scope: 'computer', state: 'running', trigger: 'when_needed', control: 'system_settings' }),
    item('startup-delfino', 'Delfino', 'com.wizvera.delfino', { maker: 'WIZVERA Co., Ltd.', state: 'running' }),
    item('startup-docker', 'Docker', 'com.docker.vmnetd', { maker: 'Docker Inc', scope: 'computer', state: 'not_loaded', control: 'system_settings' }),
    item('startup-google', 'Google', 'com.google.GoogleUpdater.wake', { maker: 'Google LLC', scope: 'person', trigger: 'schedule' }),
    item('startup-old', 'Old Sync', 'com.oldsync.agent', { scope: 'person', program: 'missing', control: 'remove' }),
    item('startup-nxkey', 'TouchEn nxKey', 'com.raon.agent.touchen.nxkey', { maker: 'RaonSecure Co., Ltd.', state: 'running' }),
    item('startup-nxkey-user', 'TouchEn nxKey', 'com.raon.touchen.UserAgent', { maker: 'RaonSecure Co., Ltd.', state: 'off' }),
    item('startup-paperboat', 'Paperboat', 'com.example.paperboat.helper', { app_name: 'Paperboat', scope: 'app', state: 'running', control: 'none' }),
    item('startup-veraport', 'Veraport', 'com.wizvera.veraport', { maker: 'WIZVERA Co., Ltd.' }),
  ];
  const find = (id: string) => {
    const found = items.find((row) => row.id === id);
    if (!found) throw new Error('This list is out of date. Refresh it and try again.');
    return found;
  };
  return {
    async list(): Promise<StartupInventory> {
      return structuredClone({ items, unread: 0, state_known: true });
    },
    async setEnabled(id: string, enabled: boolean): Promise<StartupItem> {
      const now: StartupItem = { ...find(id), state: enabled ? 'running' : 'off' };
      items = items.map((row) => (row.id === id ? now : row));
      return structuredClone(now);
    },
    async remove(id: string): Promise<void> {
      find(id);
      items = items.filter((row) => row.id !== id);
    },
    async reveal(id: string): Promise<void> {
      find(id);
    },
  };
}
