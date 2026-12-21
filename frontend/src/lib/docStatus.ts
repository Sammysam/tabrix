// How an invoice's or bill's status reads in a list: the ledger words (POSTED, PAID) become what
// they mean to the person — Unpaid, Part paid, Overdue, Paid — so overdue documents stand out.

const pad = (n: number) => String(n).padStart(2, '0');

/** Today on this PC as YYYY-MM-DD (the app's dates are local, D25). */
export function todayIso() {
  const d = new Date();
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** True when a posted document's due date has passed and something is still owed. */
export function isOverdue(status: string, dueDate?: string | null, balance?: number) {
  return status === 'POSTED' && !!dueDate && dueDate < todayIso() && (balance == null || balance > 0);
}

/**
 * The word shown for a document. `balance` and `total` are optional: without them a posted
 * document is "Unpaid" (or "Overdue").
 */
export function docStatusLabel(status: string, dueDate?: string | null, balance?: number, total?: number): string {
  switch (status) {
    case 'DRAFT': return 'Draft';
    case 'PAID': return 'Paid';
    case 'VOID': return 'Void';
    case 'POSTED':
      if (isOverdue(status, dueDate, balance)) return 'Overdue';
      if (balance != null && total != null && balance > 0 && balance < total) return 'Part paid';
      return 'Unpaid';
    default: return status.charAt(0) + status.slice(1).toLowerCase();
  }
}

/** The badge colour for a document: OVERDUE is shown in red. */
export function docStatusTone(status: string, dueDate?: string | null, balance?: number) {
  return isOverdue(status, dueDate, balance) ? 'OVERDUE' : status;
}

/** What choosing another status in a list's status menu does. */
export const STATUS_ACTION: Record<string, string> = { DRAFT: 'Back to draft', POSTED: 'Post', VOID: 'Void' };
