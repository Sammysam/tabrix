import { strToU8, zipSync } from 'fflate';
import { saveFile } from './exportCsv';
import { buildReport, isAmount, preparedLine, type ReportModel } from './reportModel';

/**
 * D88: "Export to Excel" as a real workbook (.xlsx) laid out as a classic financial statement
 * (`reportModel.ts`): company, title, period and currency centred on top, a navy column-heading
 * band, section headings, detail rows indented, totals with a rule above, the final figure with a
 * double rule below, negatives in brackets, no gridlines, fitted to the page width with a footer
 * ("Prepared by Tabrix on …", page numbers). Amounts are real numbers, so Excel can add them
 * up; text is stored as inline strings, never formulas, so a value such as "=1+1" stays text.
 */

// Control characters are not allowed in XML; they are dropped.
const esc = (s: string) =>
  // eslint-disable-next-line no-control-regex
  s.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Column letters: 0 → A, 26 → AA. */
function col(n: number): string {
  let s = '';
  for (let i = n + 1; i > 0; i = Math.floor((i - 1) / 26)) s = String.fromCharCode(65 + ((i - 1) % 26)) + s;
  return s;
}

// cellXfs, in this order (the S constants below are their positions).
const S = {
  company: 1, title: 2, period: 3, bandText: 4, bandNum: 5, section: 6,
  detailText: 7, detailNum: 8, totalText: 9, totalNum: 10, grandText: 11, grandNum: 12, note: 13,
  subText: 14, totalNumPlain: 15,
} as const;

const NAVY = 'FF1F3864';
const STYLES = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<numFmts count="1"><numFmt numFmtId="164" formatCode="#,##0.00_);(#,##0.00);&quot;–&quot;_)"/></numFmts>
<fonts count="7">
<font><sz val="10"/><name val="Calibri"/></font>
<font><b/><sz val="10"/><name val="Calibri"/></font>
<font><b/><sz val="14"/><color rgb="${NAVY}"/><name val="Calibri"/></font>
<font><b/><sz val="12"/><name val="Calibri"/></font>
<font><i/><sz val="10"/><color rgb="FF4B5563"/><name val="Calibri"/></font>
<font><b/><sz val="10"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font>
<font><i/><sz val="8"/><color rgb="FF6B7280"/><name val="Calibri"/></font>
</fonts>
<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="${NAVY}"/><bgColor indexed="64"/></patternFill></fill></fills>
<borders count="4">
<border><left/><right/><top/><bottom/><diagonal/></border>
<border><left/><right/><top style="thin"><color rgb="FF111827"/></top><bottom/><diagonal/></border>
<border><left/><right/><top style="thin"><color rgb="FF111827"/></top><bottom style="double"><color rgb="FF111827"/></bottom><diagonal/></border>
<border><left/><right/><top/><bottom style="thin"><color rgb="FF9CA3AF"/></bottom><diagonal/></border>
</borders>
<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
<cellXfs count="16">
<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
<xf numFmtId="0" fontId="2" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center"/></xf>
<xf numFmtId="0" fontId="3" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center"/></xf>
<xf numFmtId="0" fontId="4" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center"/></xf>
<xf numFmtId="0" fontId="5" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1" applyAlignment="1"><alignment vertical="center"/></xf>
<xf numFmtId="0" fontId="5" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
<xf numFmtId="0" fontId="1" fillId="0" borderId="3" xfId="0" applyFont="1" applyBorder="1"/>
<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment indent="1"/></xf>
<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/>
<xf numFmtId="164" fontId="1" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyBorder="1"/>
<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/>
<xf numFmtId="164" fontId="1" fillId="0" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyBorder="1"/>
<xf numFmtId="0" fontId="6" fillId="0" borderId="0" xfId="0" applyFont="1"/>
<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment indent="3"/></xf>
<xf numFmtId="164" fontId="1" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1"/>
</cellXfs>
<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>
</styleSheet>`;

export function modelToXlsx(m: ReportModel): Uint8Array {
  const rows: string[] = [];
  const merges: string[] = [];
  const last = col(m.columns - 1);
  const widths: number[] = Array.from({ length: m.columns }, (_, i) => (i === 0 ? 34 : 16));
  let r = 0;
  const cell = (c: number, v: string, style: number, number = false) =>
    number
      ? `<c r="${col(c)}${r}" s="${style}"><v>${v}</v></c>`
      : v === ''
        ? `<c r="${col(c)}${r}" s="${style}"/>`
        : `<c r="${col(c)}${r}" s="${style}" t="inlineStr"><is><t xml:space="preserve">${esc(v)}</t></is></c>`;
  const line = (cells: string[], height?: number) =>
    rows.push(`<row r="${r}"${height ? ` ht="${height}" customHeight="1"` : ''}>${cells.join('')}</row>`);
  const centred = (v: string, style: number, height?: number) => {
    r += 1;
    line([cell(0, v, style)], height);
    if (m.columns > 1) merges.push(`A${r}:${last}${r}`);
  };
  const band = (heads: string[], numeric: boolean[]) => {
    r += 1;
    line(Array.from({ length: m.columns }, (_, c) => cell(c, heads[c] ?? '', numeric[c] ? S.bandNum : S.bandText)), 18);
  };

  if (m.company) centred(m.company.toUpperCase(), S.company, 20);
  centred(m.title, S.title, 17);
  if (m.period) centred(m.period, S.period);
  centred(`(amounts in ${m.currency})`, S.period);
  r += 1; // a blank row before the figures
  if (m.band) band(m.band, m.numeric);
  for (const s of m.sections) {
    const numeric = m.band ? m.numeric : s.numeric;
    if (s.band) { r += 1; band(s.band, numeric); }
    if (s.title) { r += 1; line(Array.from({ length: m.columns }, (_, c) => cell(c, c === 0 ? s.title : '', S.section))); }
    for (const row of s.rows) {
      r += 1;
      const text = row.kind === 'grand' ? S.grandText : row.kind === 'total' ? S.totalText : row.level ? S.subText : S.detailText;
      const num = row.kind === 'grand' ? S.grandNum
        : row.kind === 'total' ? (row.ruleAbove ? S.totalNum : S.totalNumPlain) : S.detailNum;
      line(Array.from({ length: m.columns }, (_, c) => {
        const v = row.cells[c] ?? '';
        if (isAmount(v)) return cell(c, v, num, true);
        // Totals keep their rule across the amount columns even where a cell is empty.
        if (c > 0 && numeric[c] && row.kind !== 'detail') return cell(c, v, num);
        widths[c] = Math.max(widths[c], Math.min(60, v.length + 3));
        return cell(c, v, c === 0 ? text : 0);
      }));
    }
    r += 1; // a blank row between sections
  }
  r += 1;
  line([cell(0, preparedLine(), S.note)]);

  const prepared = esc(preparedLine());
  const sheet = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr>
<sheetViews><sheetView workbookViewId="0" showGridLines="0"/></sheetViews>
<cols>${widths.map((w, i) => `<col min="${i + 1}" max="${i + 1}" width="${w}" customWidth="1"/>`).join('')}</cols>
<sheetData>${rows.join('')}</sheetData>
${merges.length ? `<mergeCells count="${merges.length}">${merges.map((ref) => `<mergeCell ref="${ref}"/>`).join('')}</mergeCells>` : ''}
<printOptions horizontalCentered="1"/>
<pageMargins left="0.6" right="0.6" top="0.7" bottom="0.7" header="0.3" footer="0.3"/>
<pageSetup orientation="${m.columns > 4 ? 'landscape' : 'portrait'}" fitToWidth="1" fitToHeight="0"/>
<headerFooter><oddFooter>&amp;L&amp;8${prepared}&amp;R&amp;8Page &amp;P of &amp;N</oddFooter></headerFooter>
</worksheet>`;
  const sheetName = esc((m.title || 'Report').replace(/[\\/?*[\]:]/g, ' ').slice(0, 31).trim() || 'Report');
  return zipSync({
    '[Content_Types].xml': strToU8(`<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>`),
    '_rels/.rels': strToU8(`<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>`),
    'xl/workbook.xml': strToU8(`<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="${sheetName}" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    'xl/_rels/workbook.xml.rels': strToU8(`<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>`),
    'xl/worksheets/sheet1.xml': strToU8(sheet),
    'xl/styles.xml': strToU8(STYLES),
  });
}

/** The screen's tables as an .xlsx workbook; null when there is no table. */
export function tablesToXlsx(root: ParentNode, title: string, subtitle = ''): Uint8Array | null {
  const m = buildReport(root, title, subtitle);
  return m ? modelToXlsx(m) : null;
}

/** Saves the screen's tables as "<title> <date>.xlsx"; the file name, or null when there was no table. */
export function exportExcel(root: ParentNode, title: string, subtitle = ''): string | null {
  const bytes = tablesToXlsx(root, title, subtitle);
  if (!bytes) return null;
  return saveFile([bytes as BlobPart], 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', title, 'xlsx');
}
