// D78: "What's new" — shown once after Tabrix is updated to a version listed here, and any
// time from Help → What's new. Written in the app, so it works offline. Add the new version's
// points at the top with every release (the same points as the release notes).

export const WHATS_NEW: Record<string, string[]> = {
  '1.1.7': [
    'Two-step sign-in secrets are now stored encrypted on this PC. Nothing to do: they are encrypted at the first start, and your authenticator app keeps working.',
    'Ask Tabby\'s model can be downloaded from Hugging Face or from Cloudflare: choose where when you download it.',
    'Voiding a bill, an expense or an invoice now tells you the exact date the reversal takes: the document\'s own date, or today when that date is in a locked period.',
    'A new invoice is due in 30 days (Net 30), like a new bill; you can still change the terms.',
    'The dashboard\'s Receivables and Payables cards stop at today like its other figures; invoices and bills dated later are named under the card.',
    'The activity log shows a journal entry\'s amount and, when settings are saved, which settings changed.',
    'Account lists are tidier: bill lines no longer offer bank and cash accounts, and a stock adjustment offers only expense and equity accounts.',
    'After posting stock dated before sales already posted, the note says how to recost those sales.',
  ],
  '1.1.6': [
    'Charts on the dashboard, reports, customer and vendor pages and pay runs: where the money goes, who owes you by age, top customers, how cash moved and more. Hover for the figures, click to open what is behind them.',
    'Several companies on one PC, with one sign-in: an administrator adds a company (status bar or File → Add a company), each with its own books, backups (and restore) and users; the company name in the status bar switches between them.',
    'Ask Tabby comes in two sizes, Standard and Precise; Settings → AI says which one suits this PC.',
    'Click a customer or vendor to open their page: what they owe, what is overdue, open invoices or bills and the history.',
    'Unpaid, overdue and draft totals above Invoices and Bills; overdue invoices and bills are marked in red.',
    'Search customers, vendors, invoices and products from the toolbar (Ctrl+Shift+F).',
    'Quick periods on reports and lists, a clearer dashboard chart, and an Ask Tabby box with example questions.',
    'Estimates and Payments show their totals at the top: open and accepted quotes, money in and out this month.',
    'After saving, the message has buttons to view the record or post it at once; empty lists say what to do first.',
    'Voiding an invoice, bill, payment or pay run now cancels it on its own date, so the reports for that period are right. Documents in a locked period are still corrected on the day of the void.',
    'Receivables, Payables and the stock account now change only through invoices, bills, payments, notes and stock adjustments, so they always match the ageing reports and the stock list. Admin Centre → Books health shows that they agree.',
    'The activity log now names each document and its amount and says exactly what was done (posted, voided, returned to draft).',
    'A sale entered late is costed at the average stock cost on its own date, not at the price of purchases made after it.',
  ],
  '1.1.5': [
    'TallyCheck is now Tabrix: a new name and logo. Your books, users and settings stay exactly where they were.',
    'The AI assistant is now Ask Tabby, with a newly trained model that answers more questions correctly (US sales tax, claiming back VAT, bank reconciliation). If you already use it, an administrator downloads the new model once under Settings → AI.',
    'Save a report (Profit & Loss, Balance Sheet, Cash Flow, AR / AP Aging) under Reports → Saved Reports and open it again with live figures.',
    'Export to Excel (.xlsx) and Save as PDF in a classic statement layout, from the toolbar, the File menu or an Ask Tabby answer.',
    'Cleaner screens: one colour for links, larger page titles, a shorter navigation pane and clearer report totals.',
    'Security updates to the libraries Tabrix uses.',
  ],
  '1.1.4': [
    'Sign in with your email. The first-run screen and New user ask for an email; usernames still work, and administrators can add an email to existing users (Users → ⋮ → Add email).',
    'US payroll: enter what employees were already paid this year before Tabrix (US payroll → Payroll before Tabrix). It counts towards the wage limits and Forms 941, 940 and W-2.',
    '"Save as file" on the recovery key screen now saves the key into your Downloads folder and says so.',
    'The activity log now says exactly what was done with each US pay run.',
  ],
  '1.1.3': [
    'US sales tax you pay to vendors is now part of the cost, and the tax return owes only the sales tax you collected. Each tax code says whether purchase tax can be claimed back (VAT / GST).',
    'The Viewer role is read-only: posting, reversing and reconciling need the new "Post to the ledger" right.',
    'Trial balance with net balances and an "as of" date; balance sheet with profit inside total equity; empty accounts hidden unless you ask.',
    'Cash flow counts balances brought in from your old system as opening cash; Quick start numbers equipment, stock and loans by kind.',
    'New bills are due in 30 days; account lists offer only the accounts that fit; questions now open in Tabrix\'s own window.',
  ],
  '1.1.2': [
    'Tabrix from the Microsoft Store now checks the Store for updates when an administrator opens it, and shows "Update to …" at the bottom of the window. Without internet it says nothing.',
    'The version number is at the bottom right; click it to see what is new.',
    'Security updates to the libraries Tabrix uses.',
  ],
  '1.1.1': [
    'Getting started checklist on the dashboard that ticks itself off as you go.',
    'Backups are turned on in the setup wizard, and the first copy is made straight away.',
    'Opening balances for a business that is already running (Move books in → Quick start).',
    'Receive payment / Pay bill from an invoice or bill, with the amount filled in.',
    'Account lists offer the usual accounts first, with "+ New expense account…" on bills.',
    'Estimates / quotes that become invoices with one click.',
    'Recurring invoices: weekly, monthly, quarterly or yearly drafts.',
    'Automatic backups every few days, with Choose folder….',
    'US payroll in several states: 2026 state income tax, disability and paid leave, unemployment and local taxes.',
  ],
};

const SEEN_KEY = 'tc.whatsNew.seenVersion';

let pending: boolean | undefined;

/** True the first time this version runs after an update (and until the window is closed). */
export function whatsNewPending(current: string): boolean {
  if (pending === undefined) {
    let seen: string | null;
    try {
      seen = localStorage.getItem(SEEN_KEY);
      localStorage.setItem(SEEN_KEY, current);
    } catch {
      seen = current;
    }
    // A first start (nothing seen yet) is a new install, not an update: nothing to announce.
    pending = seen !== null && seen !== current && Boolean(WHATS_NEW[current]);
  }
  return pending;
}

export function whatsNewSeen() {
  pending = false;
}
