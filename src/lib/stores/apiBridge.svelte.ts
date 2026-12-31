import { apiBridgeSnapshot, subscribeApiBridge, type ApiBridgeSnapshot } from '../api';
import { SharedSubscription } from '../utils/sharedSubscription';

/**
 * Reactive view of the native/preview data source decision. The bridge itself
 * resolves lazily per call; this store only mirrors the published transitions
 * so the interface can show that it is running on preview data.
 *
 * Subscription is explicit and reference counted: the dashboard and the
 * persistent quick panel each own one, and the first one to leave must not
 * silence the other.
 */
export class ApiBridgeStore {
  snapshot = $state<ApiBridgeSnapshot>(apiBridgeSnapshot());
  private readonly mirror = new SharedSubscription(() => {
    this.snapshot = apiBridgeSnapshot();
    return subscribeApiBridge((snapshot) => {
      this.snapshot = snapshot;
    });
  });

  subscribe(): () => void {
    return this.mirror.hold();
  }
}

export const apiBridgeStore = new ApiBridgeStore();
