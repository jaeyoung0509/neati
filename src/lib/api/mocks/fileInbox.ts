import type { ActiveInbox, FileInboxStatus, InboxSelection } from '../../models/types';

/** Browser-preview fixture: a folder can be picked, and nothing ever listens. */
export function createFileInboxMock() {
  return {
    async status(): Promise<FileInboxStatus> {
      return { local_address: '192.168.0.24', active: null, last: null };
    },
    async choose(): Promise<InboxSelection | null> {
      return { id: '00000000-0000-4000-8000-000000000636', folder: '~/Downloads' };
    },
    async start(): Promise<ActiveInbox> {
      throw new Error('The browser preview cannot receive files.');
    },
    async stop(): Promise<void> {},
    async show(): Promise<void> {},
  };
}
