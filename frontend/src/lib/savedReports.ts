import api from '../api/client';
import { fmtDate } from './region';

/** D88: a saved report — a report screen with its dates; opening it reads the ledger again. */
export interface SavedReport {
  id: string;
  name: string;
  path: string;
  createdById: string;
  createdBy: string | null;
  createdAt: string;
}

/** Report screens that can be saved, by address. */
export const SAVABLE: Record<string, string> = {
  '/reports/profit-loss': 'Profit & Loss',
  '/reports/balance-sheet': 'Balance Sheet',
  '/reports/cash-flow': 'Cash Flow',
  '/reports/ar-aging': 'AR Aging',
  '/reports/ap-aging': 'AP Aging',
};

export const isSavable = (path: string) => path.split('?')[0] in SAVABLE;

/** Which report and which dates a saved address opens, in words. */
export function describe(path: string): { report: string; period: string } {
  const [screen, query = ''] = path.split('?');
  const q = new URLSearchParams(query);
  const from = q.get('from');
  const to = q.get('to');
  const asOf = q.get('asOf');
  const period = from && to ? `${fmtDate(from)} – ${fmtDate(to)}`
    : asOf ? `As of ${fmtDate(asOf)}`
      : 'Today (always up to date)';
  return { report: SAVABLE[screen] ?? screen, period };
}

/** A name to offer: the report and its dates, e.g. "Profit & Loss, Aug 1, 2026 – Aug 31, 2026". */
export function defaultName(path: string): string {
  const { report, period } = describe(path);
  return period.startsWith('Today') ? report : `${report}, ${period}`.slice(0, 100);
}

export const listSavedReports = () => api.get<SavedReport[]>('/saved-reports').then((r) => r.data);
export const saveReport = (name: string, path: string) => api.post<SavedReport>('/saved-reports', { name, path }).then((r) => r.data);
export const deleteSavedReport = (id: string) => api.delete(`/saved-reports/${id}`);
