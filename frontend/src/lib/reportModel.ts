import { company, fmtDate, region } from './region';
import { tableBlocks } from './exportCsv';

/**
 * D88: a report as the Excel and PDF exports lay it out — one "classic corporate" statement:
 * company name, title, period and currency centred on top, one column-heading band, sections with
 * their own heading, detail rows indented, totals with a rule above, the final figure (net income,
 * grand total…) with a double rule below. Built from the tables on the screen, so every screen and
 * every AI answer card exports the same way.
 */

export type RowKind = 'detail' | 'total' | 'grand';
export interface ReportRow {
  cells: string[];
  kind: RowKind;
  /** 0 normal, 1 a sub-line under the row above. */
  level: number;
  /** A total draws a rule above its amounts, unless it opens its section (an opening balance). */
  ruleAbove: boolean;
}
export interface ReportSection {
  title: string;
  band?: string[];
  rows: ReportRow[];
  /** Which of this section's columns hold amounts (a summary row may start with one). */
  numeric: boolean[];
}
export interface ReportModel {
  company: string;
  title: string;
  period: string;
  currency: string;
  /** The column headings when every section shares them (one band at the top). */
  band: string[] | null;
  sections: ReportSection[];
  columns: number;
  /** Which columns hold amounts (right-aligned, number format). */
  numeric: boolean[];
}

/** A plain amount as the table reader gives it ("-2500.63"). Codes such as "1000" stay text. */
export const isAmount = (v: string) => /^-?\d+\.\d+$/.test(v);

const TOTAL = /^(total|gross (profit|loss)|net |subtotal)/i;
const RANGE = /^(\d{4}-\d{2}-\d{2}) to (\d{4}-\d{2}-\d{2})$/;
const ISO = /^\d{4}-\d{2}-\d{2}$/;

export function buildReport(root: ParentNode, title: string, subtitle = ''): ReportModel | null {
  const blocks = tableBlocks(root).filter((b) => b.rows.length > 0 || b.headers.length > 0);
  if (blocks.length === 0) return null;
  let period = subtitle;
  // An AI answer card names its dates in the first heading ("2026-08-01 to 2026-08-31").
  const heads = blocks.map((b) => {
    const h = [...b.headers];
    const m = RANGE.exec(h[0] ?? '');
    if (m) {
      if (!period) period = `For the period ${fmtDate(m[1])} – ${fmtDate(m[2])}`;
      h[0] = '';
    }
    return h;
  });
  const columns = Math.max(1, ...blocks.map((b, i) => Math.max(heads[i].length, ...b.rows.map((r) => r.cells.length))));
  // One band for the whole report when every section has the same headings after the first.
  const tail = (h: string[]) => h.slice(1).join('\u0001');
  const shared = heads.every((h) => h.length > 1 && tail(h) === tail(heads[0]));
  const band = shared ? [blocks.length > 1 || !heads[0][0] ? 'Account' : heads[0][0], ...heads[0].slice(1)] : null;
  const sections: ReportSection[] = blocks.map((b, i) => ({
    // With a shared band, a section's own first heading ("Revenue") becomes its title.
    title: shared && blocks.length > 1 ? (heads[i][0] || b.title) : b.title,
    band: shared ? undefined : heads[i].length ? heads[i].map((h, j) => (j === 0 && !h ? 'Item' : h)) : undefined,
    rows: b.rows.map((r) => {
      const first = r.cells[0] ?? '';
      // A row of amounts only (an ageing summary) is a figure row, not a heading-like total.
      const kind: RowKind = !isAmount(first) && (r.bold || TOTAL.test(first)) ? 'total' : 'detail';
      // Dates are read as YYYY-MM-DD and shown in the company's style.
      return { cells: r.cells.map((v) => (ISO.test(v) ? fmtDate(v) : v)), kind, level: r.indent ? 1 : 0, ruleAbove: false };
    }),
    numeric: Array.from({ length: columns }, (_, c) => b.rows.some((r) => isAmount(r.cells[c] ?? ''))),
  }));
  for (const sct of sections) sct.rows.forEach((row, i) => { row.ruleAbove = row.kind === 'total' && i > 0; });
  // The report's final figure (net income, total liabilities and equity, closing cash, grand
  // total) is its last total when the report ends on one: double rule below.
  const lastSection = sections[sections.length - 1];
  const final = lastSection?.rows[lastSection.rows.length - 1];
  if (final?.kind === 'total') final.kind = 'grand';
  const numeric = Array.from({ length: columns }, (_, c) => c > 0 && sections.some((x) => x.numeric[c]));
  return {
    company: company().name || '',
    title,
    period: period.replace(/^(\d{4}-\d{2}-\d{2}) to (\d{4}-\d{2}-\d{2})$/, (_, a, b) => `${fmtDate(a)} – ${fmtDate(b)}`),
    currency: region().currency,
    band,
    sections,
    columns,
    numeric,
  };
}

/** "−2500.63" as the statement shows it: "(2,500.63)"; zero as "–". */
export function statementAmount(v: string): string {
  const n = Number(v);
  if (!Number.isFinite(n)) return v;
  if (n === 0) return '–';
  let s: string;
  try {
    s = Math.abs(n).toLocaleString(region().locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  } catch {
    s = Math.abs(n).toFixed(2);
  }
  return n < 0 ? `(${s})` : s;
}

/** "Prepared by Tabrix on 4 Dec 2026". */
export function preparedLine(): string {
  const d = new Date();
  const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  return `Prepared by Tabrix on ${fmtDate(iso)}`;
}
