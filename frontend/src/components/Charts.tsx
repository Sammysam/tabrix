import { useState, type ReactNode } from 'react';
import { compactAmount, money } from '../lib/money';
import { axisSteps, CHART } from '../lib/charts';

const defaultFmt = (v: number) => money(Number(v ?? 0));
/** How a chart writes an amount; the company's currency unless a screen passes its own. */
export type Format = (v: number) => string;

/**
 * The app's own small charts (no chart library): grouped bars, horizontal bars and a donut.
 * Amounts are in the open company's currency (`lib/money`); hovering shows the exact figures,
 * and a chart with nothing to show says so instead of drawing an empty frame. They contain no
 * <table>, so Export (Excel, PDF, CSV) keeps writing the report's tables only.
 */

/** A white framed box with a title, around one chart. */
export function ChartCard({ title, note, children, className = '', testId }: { title: string; note?: ReactNode; children: ReactNode; className?: string; testId?: string }) {
  return (
    <section className={`bg-white border border-[#e0e0e0] rounded-md p-3 ${className}`} data-testid={testId}>
      <div className="flex items-baseline justify-between gap-3 mb-2">
        <h2 className="text-sm font-semibold text-[#1b1b1b]">{title}</h2>
        {note && <span className="text-xs text-gray-500">{note}</span>}
      </div>
      {children}
    </section>
  );
}

export function ChartEmpty({ children = 'Nothing to show yet.' }: { children?: ReactNode }) {
  return <p className="text-sm text-gray-500 py-6 text-center" data-testid="chart-empty">{children}</p>;
}

export function Legend({ items }: { items: { label: string; color: string; dot?: boolean }[] }) {
  return (
    <div className="flex flex-wrap items-center gap-4 text-xs text-gray-600 mb-2">
      {items.map((i) => (
        <span key={i.label} className="flex items-center gap-1.5">
          <span className={`w-2.5 h-2.5 ${i.dot ? 'rounded-full' : ''}`} style={{ background: i.color }} />
          {i.label}
        </span>
      ))}
    </div>
  );
}

export interface Series { name: string; color: string; values: number[]; colors?: string[] }

/**
 * Vertical bars, one group per category (months, ageing periods, …). Values below zero (a loss,
 * a negative balance) are drawn downwards from the zero line, which is then raised so they fit.
 * `marker` draws a dot per category (e.g. profit: teal, a loss red, below the zero line).
 */
export function BarChart({
  categories, series, marker, height = 192, onPick, label, extra, format,
}: {
  categories: string[];
  series: Series[];
  marker?: { name: string; values: number[] };
  height?: number;
  onPick?: (index: number) => void;
  /** What the chart shows, for screen readers. */
  label: string;
  /** Extra tooltip lines for a category. */
  extra?: (index: number) => string[];
  format?: Format;
}) {
  const fmt = format ?? defaultFmt;
  const [hover, setHover] = useState<number | null>(null);
  const all = series.flatMap((s) => s.values).concat(marker?.values ?? []);
  if (categories.length === 0 || all.every((v) => !v)) return <ChartEmpty />;
  const lowest = Math.min(0, ...all);
  const highest = Math.max(0, ...all);
  // Round steps sized on the larger side; as many as needed below zero.
  const steps = axisSteps(Math.max(1, highest, -lowest));
  const step = steps[0];
  const top = highest > 0 ? (steps.find((v) => v >= highest) ?? steps[2]) : 0;
  const bottom = lowest < 0 ? -Math.ceil(-lowest / step) * step : 0;
  const ticks: number[] = [];
  for (let v = bottom; v <= top + step / 2; v += step) ticks.push(Math.round(v * 100) / 100);
  const span = top - bottom || 1;
  const pos = (v: number) => Math.max(0, Math.min(100, ((v - bottom) / span) * 100));
  const zero = pos(0);
  return (
    <div role="img" aria-label={label} data-testid="bar-chart">
      <div className="flex">
        <div className="relative w-14 shrink-0 text-[11px] text-gray-500 tabular-nums" style={{ height }}>
          {ticks.map((v) => (
            <span key={v} className="absolute right-2" style={{ bottom: `${pos(v)}%`, transform: 'translateY(50%)' }}>{compactAmount(v)}</span>
          ))}
        </div>
        <div className="relative flex-1 flex gap-2 border-l border-[#d9d9d9] px-1" style={{ height }}>
          {ticks.filter((v) => v !== 0).map((v) => (
            <div key={v} className="absolute left-0 right-0 border-t border-dashed border-[#ececec]" style={{ bottom: `${pos(v)}%` }} />
          ))}
          <div className="absolute left-0 right-0 border-t border-[#c8c8c8]" style={{ bottom: `${zero}%` }} />
          {categories.map((c, i) => (
            <div
              key={`${c}-${i}`}
              className={`relative flex-1 h-full flex justify-center gap-0.5 ${onPick ? 'cursor-pointer' : ''} ${hover === i ? 'bg-orange-50/60' : ''}`}
              onMouseEnter={() => setHover(i)}
              onMouseLeave={() => setHover(null)}
              onClick={onPick ? () => onPick(i) : undefined}
              data-testid="bar-group"
            >
              {series.map((s) => {
                const v = s.values[i] ?? 0;
                const h = Math.abs(pos(v) - zero);
                return (
                  <div key={s.name} className="relative max-w-6 flex-1 h-full">
                    <div
                      className={`absolute left-0 right-0 transition-opacity ${v < 0 ? 'rounded-b-sm' : 'rounded-t-sm'}`}
                      style={{
                        bottom: `${v < 0 ? pos(v) : zero}%`,
                        height: v === 0 ? 0 : `max(${h}%, 2px)`,
                        background: s.colors?.[i] ?? s.color,
                        opacity: hover === null || hover === i ? 1 : 0.55,
                      }}
                      data-testid={v < 0 ? 'bar-negative' : undefined}
                    />
                  </div>
                );
              })}
              {marker && (marker.values[i] ?? 0) !== 0 && (
                <span
                  className="absolute left-1/2 w-2 h-2 rounded-full border border-white"
                  style={{
                    bottom: `${pos(marker.values[i] ?? 0)}%`,
                    transform: 'translate(-50%, 50%)',
                    background: (marker.values[i] ?? 0) < 0 ? CHART.loss : CHART.profit,
                  }}
                />
              )}
              {hover === i && (
                <div className="absolute z-10 bottom-full mb-1 left-1/2 -translate-x-1/2 whitespace-nowrap bg-[#1b1b1b] text-white text-[11px] rounded px-2 py-1 shadow pointer-events-none" role="tooltip">
                  <p className="font-semibold">{c}</p>
                  {series.map((s) => <p key={s.name}>{s.name}: {fmt(s.values[i] ?? 0)}</p>)}
                  {marker && <p>{marker.name}: {fmt(marker.values[i] ?? 0)}</p>}
                  {extra?.(i).map((t) => <p key={t}>{t}</p>)}
                </div>
              )}
            </div>
          ))}
        </div>
      </div>
      <div className="flex gap-2 mt-1 px-1 ml-14">
        {categories.map((c, i) => <span key={`${c}-${i}`} className="flex-1 text-center text-[11px] text-gray-500 truncate" title={c}>{c}</span>)}
      </div>
    </div>
  );
}

export interface HBar { label: string; value: number; note?: string; color?: string; onPick?: () => void }

/** Horizontal bars with the name and the amount on each row, biggest first as given. */
export function HBarChart({ rows, label, format }: { rows: HBar[]; label: string; format?: Format }) {
  const fmt = format ?? defaultFmt;
  if (rows.length === 0 || rows.every((r) => !r.value)) return <ChartEmpty />;
  const max = Math.max(...rows.map((r) => r.value), 1);
  return (
    <div className="space-y-2" role="img" aria-label={label} data-testid="hbar-chart">
      {rows.map((r) => {
        const inner = (
          <>
            <div className="flex items-baseline justify-between gap-2 text-xs">
              <span className="truncate text-[#1b1b1b]">{r.label}</span>
              <span className="tabular-nums font-medium text-[#1b1b1b] shrink-0">{fmt(r.value)}</span>
            </div>
            <div className="h-2 mt-0.5 rounded-full bg-[#f1f1f1]">
              <div className="h-2 rounded-full" style={{ width: `${Math.max(2, (r.value / max) * 100)}%`, background: r.color ?? CHART.revenue }} />
            </div>
            {r.note && <p className="text-[11px] text-gray-500 mt-0.5">{r.note}</p>}
          </>
        );
        return r.onPick
          ? <button key={r.label} type="button" onClick={r.onPick} className="block w-full text-left hover:bg-[#f7f7f7] rounded -mx-1 px-1 py-0.5" title={`${r.label}: ${fmt(r.value)}`}>{inner}</button>
          : <div key={r.label} className="py-0.5" title={`${r.label}: ${fmt(r.value)}`}>{inner}</div>;
      })}
    </div>
  );
}

export interface Slice { label: string; value: number; onPick?: () => void }

/**
 * A donut for parts of one whole: the biggest `max` slices and the rest as "Other", with a
 * legend giving each amount and share. Only positive amounts count.
 */
export function DonutChart({ slices, label, centre, max = 5, format }: { slices: Slice[]; label: string; centre?: string; max?: number; format?: Format }) {
  const fmt = format ?? defaultFmt;
  const [hover, setHover] = useState<number | null>(null);
  const positive = slices.filter((s) => s.value > 0).sort((a, b) => b.value - a.value);
  if (positive.length === 0) return <ChartEmpty />;
  // Negative balances (accumulated depreciation, a contra account) can't be slices: they are
  // listed under the legend as "Less", and the centre shows the net total, as the report does.
  const negative = slices.filter((s) => s.value < 0);
  const net = slices.reduce((t, s) => t + s.value, 0);
  const shown: (Slice & { color: string })[] = positive.slice(0, max).map((s, i) => ({ ...s, color: CHART.slices[i % CHART.slices.length] }));
  const rest = positive.slice(max);
  if (rest.length) shown.push({ label: `Other (${rest.length})`, value: rest.reduce((t, s) => t + s.value, 0), color: CHART.other });
  const total = shown.reduce((t, s) => t + s.value, 0);
  const r = 40, c = 2 * Math.PI * r;
  // Where each slice starts along the ring.
  const starts = shown.map((_, i) => shown.slice(0, i).reduce((t, s) => t + (s.value / total) * c, 0));
  return (
    <div className="flex flex-wrap items-center justify-center gap-4" role="img" aria-label={label} data-testid="donut-chart">
      <svg viewBox="0 0 100 100" className="w-36 h-36 shrink-0 -rotate-90">
        <circle cx="50" cy="50" r={r} fill="none" stroke="#f1f1f1" strokeWidth="16" />
        {shown.map((s, i) => {
          const len = (s.value / total) * c;
          return (
            <circle
              key={s.label}
              cx="50" cy="50" r={r} fill="none" stroke={s.color}
              strokeWidth={hover === i ? 19 : 16}
              strokeDasharray={`${len} ${c - len}`}
              strokeDashoffset={-starts[i]}
              className={s.onPick ? 'cursor-pointer' : ''}
              onMouseEnter={() => setHover(i)}
              onMouseLeave={() => setHover(null)}
              onClick={s.onPick}
            >
              <title>{`${s.label}: ${fmt(s.value)} (${Math.round((s.value / total) * 100)}%)`}</title>
            </circle>
          );
        })}
        <g className="rotate-90 origin-center">
          <text x="50" y="47" textAnchor="middle" className="fill-gray-500" style={{ fontSize: 7 }}>{hover !== null ? shown[hover].label.slice(0, 18) : (centre ?? 'Total')}</text>
          <text x="50" y="58" textAnchor="middle" className="fill-[#1b1b1b] font-semibold" style={{ fontSize: 9 }}>{compactAmount(hover !== null ? shown[hover].value : net)}</text>
        </g>
      </svg>
      <ul className="min-w-[240px] flex-1 space-y-1 text-xs">
        {shown.map((s, i) => (
          <li key={s.label}>
            <button
              type="button"
              disabled={!s.onPick}
              onClick={s.onPick}
              onMouseEnter={() => setHover(i)}
              onMouseLeave={() => setHover(null)}
              className={`w-full flex items-center gap-2 text-left rounded px-1 -mx-1 ${s.onPick ? 'hover:bg-[#f7f7f7]' : 'cursor-default'} ${hover === i ? 'bg-[#f7f7f7]' : ''}`}
            >
              <span className="w-2.5 h-2.5 rounded-sm shrink-0" style={{ background: s.color }} />
              <span className="truncate flex-1 text-[#1b1b1b]">{s.label}</span>
              <span className="tabular-nums text-gray-500 shrink-0">{Math.round((s.value / total) * 100)}%</span>
              <span className="tabular-nums font-medium text-[#1b1b1b] shrink-0 w-24 text-right">{fmt(s.value)}</span>
            </button>
          </li>
        ))}
        {negative.map((s) => (
          <li key={`less-${s.label}`} className="flex items-center gap-2 px-1 -mx-1 text-gray-600" data-testid="donut-less">
            <span className="w-2.5 h-2.5 shrink-0" />
            <span className="truncate flex-1">Less: {s.label}</span>
            <span className="tabular-nums font-medium text-red-700 shrink-0 w-24 text-right">({fmt(-s.value)})</span>
          </li>
        ))}
        {negative.length > 0 && (
          <li className="flex items-center gap-2 px-1 -mx-1 border-t border-[#ececec] pt-1 font-semibold text-[#1b1b1b]">
            <span className="w-2.5 h-2.5 shrink-0" />
            <span className="flex-1">Total</span>
            <span className="tabular-nums shrink-0 w-24 text-right">{fmt(net)}</span>
          </li>
        )}
      </ul>
    </div>
  );
}

export interface Step { label: string; value: number; /** A running total (opening, closing), drawn from zero. */ total?: boolean }

/** Where each bridge bar starts and ends: totals from zero, changes from the running total. */
function bridge(steps: Step[]): { from: number; to: number }[] {
  const out: { from: number; to: number }[] = [];
  let run = 0;
  for (const s of steps) {
    if (s.total) { out.push({ from: 0, to: s.value }); run = s.value; } else { out.push({ from: run, to: run + s.value }); run += s.value; }
  }
  return out;
}

/**
 * A bridge (waterfall): totals as full bars, each change floating from the running total, green
 * when it adds and red when it takes away (e.g. opening cash → operating → investing → financing →
 * closing cash).
 */
export function WaterfallChart({ steps, label, height = 180, format }: { steps: Step[]; label: string; height?: number; format?: Format }) {
  const fmt = format ?? defaultFmt;
  const [hover, setHover] = useState<number | null>(null);
  if (steps.every((s) => !s.value)) return <ChartEmpty />;
  const bars = bridge(steps);
  const lo = Math.min(0, ...bars.flatMap((b) => [b.from, b.to]));
  const hi = Math.max(1, ...bars.flatMap((b) => [b.from, b.to]));
  const pos = (v: number) => ((v - lo) / (hi - lo)) * 100;
  const colour = (s: Step) => (s.total ? '#475569' : s.value >= 0 ? '#10b981' : '#ef4444');
  return (
    <div role="img" aria-label={label} data-testid="waterfall-chart">
      <div className="flex">
        <div className="relative w-14 shrink-0 text-[11px] text-gray-500 tabular-nums" style={{ height }}>
          {[...new Set([lo, 0, hi])].map((v) => (
            <span key={v} className="absolute right-2" style={{ bottom: `${pos(v)}%`, transform: 'translateY(50%)' }}>{compactAmount(v)}</span>
          ))}
        </div>
        <div className="relative flex-1 flex items-stretch gap-3 border-l border-[#d9d9d9] px-1" style={{ height }}>
          <div className="absolute left-0 right-0 border-t border-[#d9d9d9]" style={{ bottom: `${pos(0)}%` }} />
          {steps.map((s, i) => {
            const b = bars[i];
            const bottom = pos(Math.min(b.from, b.to)), top = pos(Math.max(b.from, b.to));
            return (
              <div key={s.label} className="relative flex-1" onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)} data-testid="bar-group">
                <div className="absolute left-1/2 -translate-x-1/2 w-3/5 max-w-14 rounded-sm"
                  style={{ bottom: `${bottom}%`, height: `${Math.max(top - bottom, 0.8)}%`, background: colour(s), opacity: hover === null || hover === i ? 1 : 0.55 }} />
                {hover === i && (
                  <div className="absolute z-10 left-1/2 -translate-x-1/2 whitespace-nowrap bg-[#1b1b1b] text-white text-[11px] rounded px-2 py-1 shadow pointer-events-none"
                    style={{ bottom: `${Math.min(top, 80)}%` }} role="tooltip">
                    <p className="font-semibold">{s.label}</p>
                    <p>{s.total ? fmt(s.value) : `${s.value >= 0 ? '+' : '−'}${fmt(Math.abs(s.value))}`}</p>
                    {!s.total && <p>After it: {fmt(b.to)}</p>}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>
      <div className="flex gap-3 mt-1 px-1 ml-14">
        {steps.map((s) => <span key={s.label} className="flex-1 text-center text-[11px] text-gray-500 truncate" title={s.label}>{s.label}</span>)}
      </div>
    </div>
  );
}
