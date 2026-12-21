import type { ReactNode } from 'react';
import api from '../api/client';

export interface SummaryCard {
  label: string;
  value: ReactNode;
  note?: ReactNode;
  /** Colours the value: red for something to act on, green for all clear. */
  tone?: 'bad' | 'good';
  /** Filters the list below; without it the card is not clickable. */
  onClick?: () => void;
  title?: string;
}

/** Every row of a paged list (at most 50 pages of 100), for totals worked out on the screen. */
export async function readAllPages<T>(path: string, params: Record<string, unknown> = {}): Promise<T[]> {
  const out: T[] = [];
  for (let page = 1; page <= 50; page++) {
    const r = await api.get(path, { params: { ...params, page, limit: 100 } });
    out.push(...((r.data?.data ?? []) as T[]));
    if (page >= Number(r.data?.totalPages ?? 1)) break;
  }
  return out;
}

/** A strip of figure cards above a list, styled like the Invoices / Bills money strip. */
export default function SummaryCards({ cards, testId }: { cards: SummaryCard[] | null; testId?: string }) {
  if (!cards) {
    return (
      <div className="grid grid-cols-3 gap-2 mb-3" aria-hidden>
        {[0, 1, 2].map((i) => (
          <div key={i} className="bg-white border border-[#e0e0e0] rounded-md px-4 py-3 space-y-2">
            <span className="skeleton h-3 w-24" /><span className="skeleton h-5 w-32" /><span className="skeleton h-2.5 w-20" />
          </div>
        ))}
      </div>
    );
  }
  const base = 'text-left bg-white border border-[#e0e0e0] rounded-md px-4 py-2.5';
  return (
    <div className="grid gap-2 mb-3" style={{ gridTemplateColumns: `repeat(${cards.length}, minmax(0, 1fr))` }} data-testid={testId}>
      {cards.map((c) => {
        const body = (
          <>
            <p className="text-xs text-gray-600">{c.label}</p>
            <p className={`text-xl font-semibold tabular-nums ${c.tone === 'bad' ? 'text-red-600' : c.tone === 'good' ? 'text-emerald-700' : 'text-[#1b1b1b]'}`}>{c.value}</p>
            {c.note && <p className="text-[11px] text-gray-500">{c.note}</p>}
          </>
        );
        return c.onClick
          ? <button key={c.label} type="button" className={`${base} hover:border-orange-300`} onClick={c.onClick} title={c.title}>{body}</button>
          : <div key={c.label} className={base} title={c.title}>{body}</div>;
      })}
    </div>
  );
}
