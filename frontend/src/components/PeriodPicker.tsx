import { fiscalYearStart, todayIso } from '../lib/region';

/** Quick date ranges for list filters and reports, counted from today and the financial year. */
export function periodRange(key: string, today = new Date()): [string, string] | null {
  const iso = (d: Date) => todayIso(d);
  const y = today.getFullYear();
  const m = today.getMonth();
  const fy = fiscalYearStart(today);
  const fyStart = new Date(Number(fy.slice(0, 4)), Number(fy.slice(5, 7)) - 1, 1);
  const q = Math.floor(m / 3) * 3;
  switch (key) {
    case 'this-month': return [iso(new Date(y, m, 1)), iso(new Date(y, m + 1, 0))];
    case 'last-month': return [iso(new Date(y, m - 1, 1)), iso(new Date(y, m, 0))];
    case 'this-quarter': return [iso(new Date(y, q, 1)), iso(new Date(y, q + 3, 0))];
    case 'last-quarter': return [iso(new Date(y, q - 3, 1)), iso(new Date(y, q, 0))];
    case 'year-to-date': return [iso(fyStart), iso(today)];
    case 'this-year': return [iso(fyStart), iso(new Date(fyStart.getFullYear() + 1, fyStart.getMonth(), 0))];
    case 'last-year': return [iso(new Date(fyStart.getFullYear() - 1, fyStart.getMonth(), 1)), iso(new Date(fyStart.getFullYear(), fyStart.getMonth(), 0))];
    default: return null;
  }
}

const PERIODS: [string, string][] = [
  ['this-month', 'This month'],
  ['last-month', 'Last month'],
  ['this-quarter', 'This quarter'],
  ['last-quarter', 'Last quarter'],
  ['year-to-date', 'Financial year to date'],
  ['this-year', 'This financial year'],
  ['last-year', 'Last financial year'],
];

/** The preset whose range is exactly from–to, or '' (custom / any). */
export function periodOf(from: string, to: string): string {
  if (!from && !to) return '';
  return PERIODS.find(([k]) => {
    const r = periodRange(k);
    return r && r[0] === from && r[1] === to;
  })?.[0] ?? 'custom';
}

/**
 * A "Period" list beside From / To: picking one fills both dates. `anyLabel` names the empty choice
 * (e.g. "Any date" on lists); without it the list starts at "Custom".
 */
export default function PeriodPicker({ from, to, onChange, anyLabel, className = '' }: {
  from: string;
  to: string;
  onChange: (from: string, to: string) => void;
  anyLabel?: string;
  className?: string;
}) {
  const value = periodOf(from, to);
  return (
    <select
      className={className}
      aria-label="Period"
      value={value === '' && !anyLabel ? 'custom' : value}
      onChange={(e) => {
        if (e.target.value === '') return onChange('', '');
        const r = periodRange(e.target.value);
        if (r) onChange(r[0], r[1]);
      }}
    >
      {anyLabel && <option value="">{anyLabel}</option>}
      {PERIODS.map(([k, label]) => <option key={k} value={k}>{label}</option>)}
      <option value="custom" disabled>Custom dates</option>
    </select>
  );
}
