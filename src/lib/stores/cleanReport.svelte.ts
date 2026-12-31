import { cleanReportView, type CleanReport } from '../utils/cleanReport';

/**
 * The last finished Clean of this window (#628). It lives outside the page
 * that started it, so a run that ends while the person is elsewhere is still
 * reported where they are. It stays until they scan, clean again or leave the
 * page that showed it; nothing about it expires on a timer.
 */
export class CleanReportStore {
  current = $state.raw<CleanReport | null>(null);
  view = $derived(this.current ? cleanReportView(this.current) : null);

  show(report: CleanReport) {
    this.current = report;
  }

  clear() {
    this.current = null;
  }
}

export const cleanReportStore = new CleanReportStore();
