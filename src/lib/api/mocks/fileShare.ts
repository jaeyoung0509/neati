import type { ActiveShare, FileShareStatus, ShareConfirmation, ShareFile, ShareSelection, ShareTerms } from '../../models/types';

const EXPIRED = 'This review expired or was already used. Choose the files again.';

/** Browser-preview fixture: three picked entries, one a likely credential and one a folder. */
export function createFileShareMock() {
  const files: ShareFile[] = [
    { name: 'Quarterly report.pdf', size_bytes: 4_812_390, warning: null, partly_checked: false },
    { name: 'interview.mov', size_bytes: 268_435_456, warning: null, partly_checked: true },
    {
      name: 'staging.env',
      size_bytes: 812,
      warning: { credential_name: true, likely_secrets: 1 },
      partly_checked: false,
    },
  ];
  const selections = new Set<string>();
  let counter = 0;
  const nextId = () => `00000000-0000-4000-8000-${String(++counter).padStart(12, '0')}`;

  return {
    async status(): Promise<FileShareStatus> {
      return {
        tunnel_available: false,
        tunnel_install_command: 'brew install cloudflared',
        local_address: '192.168.0.24',
        starting: false,
        active: null,
        last_end: null,
      };
    },
    async choose(): Promise<ShareSelection | null> {
      const id = nextId();
      selections.add(id);
      return {
        id,
        files: structuredClone(files),
        refused: [{ name: 'Photos', reason: 'neati cannot share a folder or an app bundle. Compress it first.' }],
      };
    },
    async prepare(selectionId: string, terms: ShareTerms): Promise<ShareConfirmation> {
      if (!selections.has(selectionId)) throw new Error(EXPIRED);
      return {
        id: nextId(),
        terms,
        files: structuredClone(files),
        total_bytes: files.reduce((sum, file) => sum + file.size_bytes, 0),
        needs_secret_consent: true,
      };
    },
    async start(): Promise<ActiveShare> {
      throw new Error('The browser preview cannot share files.');
    },
    async stop(): Promise<void> {},
  };
}
