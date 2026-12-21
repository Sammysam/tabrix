import api from '../api/client';
import { fmtDate } from './region';

/**
 * D97: a void is dated the document's own date, or today when that date is on or before the
 * books lock date. Says which, for the void confirmation ("on 3 Dec 2026" / "today, because …").
 */
export async function reversalWhen(date?: string | null): Promise<string> {
  if (!date) return "on the document's own date (today if that date is locked)";
  let locked: string | null = null;
  try {
    locked = (await api.get('/books/lock')).data?.lockedThrough ?? null;
  } catch {
    return `on ${fmtDate(date)} (today if that date is locked)`;
  }
  return locked && date <= locked
    ? `today, because ${fmtDate(date)} is in the locked period (up to ${fmtDate(locked)})`
    : `on ${fmtDate(date)}, its own date`;
}
