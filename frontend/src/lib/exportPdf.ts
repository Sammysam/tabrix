import jsPDF from 'jspdf';
import { saveFile } from './exportCsv';
import { region } from './region';
import { buildReport, isAmount, preparedLine, statementAmount, type ReportModel } from './reportModel';

/**
 * D88: "Save as PDF" — the same classic statement as the Excel export (`reportModel.ts`), drawn
 * with jsPDF: centred company / title / period / currency, a navy column-heading band repeated on
 * every page, section headings, indented detail rows, totals with a rule above, the final figure
 * with a double rule below, negatives in brackets, and a footer with "Prepared by Tabrix on …"
 * and "Page n of N". US letter for a US company, A4 otherwise; landscape for wide reports.
 */

const NAVY: [number, number, number] = [31, 56, 100];
const INK: [number, number, number] = [17, 24, 39];
const GREY: [number, number, number] = [107, 114, 128];

export function modelToPdf(m: ReportModel): jsPDF {
  const landscape = m.columns > 4;
  const doc = new jsPDF({ unit: 'pt', format: region().country === 'US' ? 'letter' : 'a4', orientation: landscape ? 'landscape' : 'portrait' });
  const W = doc.internal.pageSize.getWidth();
  const H = doc.internal.pageSize.getHeight();
  const L = 50;
  const R = W - 50;
  const shown = (v: string) => (isAmount(v) ? statementAmount(v) : v);

  // Column widths from their contents (bold, the widest case), the first column taking what is left.
  // One layout for a report with one heading band; otherwise each section (with its own band, e.g.
  // the ageing summary and the invoice list) is laid out on its own.
  let widths: number[] = [];
  const layout = (sections: ReportModel['sections'], band: string[] | null) => {
    doc.setFont('helvetica', 'bold').setFontSize(9.5);
    // A section of figures only (the ageing buckets) spreads its columns evenly.
    if (!band && sections.length === 1 && sections[0].numeric[0]) {
      widths = Array.from({ length: m.columns }, () => (R - L) / m.columns);
      return;
    }
    const need = Array.from({ length: m.columns }, () => 54);
    const measure = (cells: string[]) => cells.forEach((v, c) => { if (c > 0 && v) need[c] = Math.max(need[c], doc.getTextWidth(shown(v)) + 14); });
    if (band) measure(band);
    for (const sct of sections) { if (sct.band) measure(sct.band); sct.rows.forEach((r) => measure(r.cells)); }
    const rest = need.slice(1).reduce((a, b) => a + b, 0);
    const minFirst = 150;
    // Too wide: the other columns shrink proportionally (their text is then cut with "…").
    const scale = Math.min(1, (R - L - minFirst) / Math.max(1, rest));
    widths = need.map((w, c) => (c === 0 ? 0 : w * scale));
    widths[0] = R - L - widths.slice(1).reduce((a, b) => a + b, 0);
  };
  layout(m.band ? m.sections : [m.sections[0]], m.band);
  const left = (c: number) => L + widths.slice(0, c).reduce((a, b) => a + b, 0);
  const right = (c: number) => left(c) + widths[c];
  let y = 56;

  const fit = (text: string, width: number) => {
    if (doc.getTextWidth(text) <= width) return text;
    let t = text;
    while (t.length > 1 && doc.getTextWidth(`${t}…`) > width) t = t.slice(0, -1);
    return `${t}…`;
  };
  /** Draws one cell: amounts (and column 0 of a figures-only row) to the right, text to the left. */
  const put = (v: string, c: number, numeric: boolean[], indent = 0) => {
    if (!v) return;
    const text = shown(v);
    const alignRight = numeric[c] || isAmount(v);
    if (c === 0 && !alignRight) doc.text(fit(text, widths[0] - 8 - indent), L + indent, y + 4);
    else if (alignRight) doc.text(fit(text, widths[c] - 8), right(c) - (c === m.columns - 1 ? 0 : 8), y + 4, { align: 'right' });
    else doc.text(fit(text, widths[c] - 8), left(c) + 4, y + 4);
  };
  const band = (heads: string[], numeric: boolean[]) => {
    doc.setFillColor(...NAVY);
    doc.rect(L - 6, y, R - L + 12, 18, 'F');
    doc.setFont('helvetica', 'bold').setFontSize(9).setTextColor(255, 255, 255);
    y += 8.5;
    heads.forEach((h, c) => put(h, c, numeric));
    doc.setTextColor(...INK);
    y += 15.5;
  };
  let currentBand: { heads: string[]; numeric: boolean[] } | null = m.band ? { heads: m.band, numeric: m.numeric } : null;
  const room = (needed: number) => {
    if (y + needed <= H - 60) return;
    doc.addPage();
    y = 50;
    if (currentBand) band(currentBand.heads, currentBand.numeric);
  };
  const rule = (numeric: boolean[], at: number) => {
    for (let c = 0; c < m.columns; c++) {
      if (!numeric[c]) continue;
      const end = right(c) - (c === m.columns - 1 ? 0 : 8);
      doc.line(Math.max(left(c) + 4, end - Math.min(80, widths[c] - 12)), at, end, at);
    }
  };

  // Heading block.
  doc.setTextColor(...NAVY).setFont('helvetica', 'bold').setFontSize(15);
  if (m.company) { doc.text(m.company.toUpperCase(), W / 2, y, { align: 'center' }); y += 20; }
  doc.setTextColor(...INK).setFontSize(12.5);
  doc.text(m.title, W / 2, y, { align: 'center' });
  y += 16;
  doc.setFont('helvetica', 'italic').setFontSize(9.5).setTextColor(75, 85, 99);
  if (m.period) { doc.text(m.period, W / 2, y, { align: 'center' }); y += 13; }
  doc.text(`(amounts in ${m.currency})`, W / 2, y, { align: 'center' });
  y += 20;
  doc.setTextColor(...INK);
  if (currentBand) band(currentBand.heads, currentBand.numeric);

  for (const sct of m.sections) {
    const numeric = m.band ? m.numeric : sct.numeric;
    if (!m.band) layout([sct], null);
    if (sct.band) { room(40); currentBand = { heads: sct.band, numeric }; band(sct.band, numeric); }
    if (sct.title) {
      room(34);
      doc.setFont('helvetica', 'bold').setFontSize(9.5);
      doc.text(fit(sct.title, R - L), L, y + 4);
      doc.setDrawColor(156, 163, 175).setLineWidth(0.5);
      doc.line(L, y + 8, R, y + 8);
      y += 20;
    }
    for (const row of sct.rows) {
      room(20);
      const strong = row.kind !== 'detail';
      doc.setFont('helvetica', strong ? 'bold' : 'normal').setFontSize(9.5);
      if (strong && row.ruleAbove) {
        // A rule above the amounts of a total.
        doc.setDrawColor(...INK).setLineWidth(0.6);
        rule(numeric.map((n, c) => n && c > 0), y - 4);
        y += 3;
      }
      const indent = strong || isAmount(row.cells[0] ?? '') ? 0 : 10 + row.level * 12;
      row.cells.forEach((v, c) => put(v, c, numeric, indent));
      if (row.kind === 'grand') {
        // A double rule below the final figure.
        doc.setDrawColor(...INK).setLineWidth(0.6);
        const amounts = numeric.map((n, c) => n && c > 0 && isAmount(row.cells[c] ?? ''));
        rule(amounts, y + 8);
        rule(amounts, y + 10.5);
        y += 6;
      }
      y += strong ? 17 : 15;
    }
    y += 8;
  }

  // Footer on every page.
  const pages = doc.getNumberOfPages();
  for (let p = 1; p <= pages; p++) {
    doc.setPage(p);
    doc.setDrawColor(209, 213, 219).setLineWidth(0.5);
    doc.line(L, H - 40, R, H - 40);
    doc.setFont('helvetica', 'normal').setFontSize(8).setTextColor(...GREY);
    doc.text(`${preparedLine()}${m.company ? ` · ${m.company}` : ''}`, L, H - 28);
    doc.text(`Page ${p} of ${pages}`, R, H - 28, { align: 'right' });
  }
  return doc;
}

/** Saves the screen's tables as "<title> <date>.pdf"; the file name, or null when there was no table. */
export function exportPdf(root: ParentNode, title: string, subtitle = ''): string | null {
  const m = buildReport(root, title, subtitle);
  if (!m) return null;
  return saveFile([modelToPdf(m).output('arraybuffer')], 'application/pdf', title, 'pdf');
}
