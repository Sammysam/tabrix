import { useEffect, useState, type ReactNode } from 'react';
import { Link } from 'react-router-dom';
import api from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { money } from '../lib/money';
import SummaryCards from './SummaryCards';

const OVERDUE = ['days1_30', 'days31_60', 'days61_90', 'days90plus'];
const ALL = ['current', ...OVERDUE];

type Bucket = { total?: number; items?: unknown[] };
interface Summary { unpaid: number; unpaidCount: number; overdue: number; overdueCount: number; drafts: number }

/**
 * How many drafts a list holds. Invoices filter by status on the server; the bills list has no
 * status filter, so its pages are read and counted here.
 */
async function draftCount(list: string): Promise<number> {
  if (list === '/invoices') {
    const r = await api.get(list, { params: { status: 'DRAFT', page: 1, limit: 1 } });
    return Number(r.data?.total ?? 0);
  }
  let n = 0;
  for (let page = 1; page <= 50; page++) {
    const r = await api.get(list, { params: { page, limit: 100 } });
    n += (r.data?.data ?? []).filter((d: { status: string }) => d.status === 'DRAFT').length;
    if (page >= Number(r.data?.totalPages ?? 1)) break;
  }
  return n;
}

/**
 * The money strip above the Invoices and Bills lists: what is unpaid, what is overdue (red) and how
 * many drafts wait to be posted. Amounts come from the ageing reports, in the home currency, so it
 * shows only to people with the reports right; the drafts count needs only the list.
 */
export default function MoneySummary({ kind, onStatus, refreshKey }: {
  kind: 'AR' | 'AP';
  /** Filters the list below by a status (POSTED / DRAFT); without it the cards are not clickable. */
  onStatus?: (status: string) => void;
  /** Changes whenever the list is reloaded, so the strip follows posts, payments and voids. */
  refreshKey?: unknown;
}) {
  const { hasPermission } = useAuth();
  const canSeeAmounts = hasPermission('reports');
  const [s, setS] = useState<Summary | null>(null);

  useEffect(() => {
    const list = kind === 'AR' ? '/invoices' : '/bills';
    const aging = kind === 'AR' ? '/reports/ar-aging' : '/reports/ap-aging';
    Promise.all([
      canSeeAmounts ? api.get(aging).then((r) => r.data).catch(() => null) : Promise.resolve(null),
      draftCount(list).catch(() => 0),
    ]).then(([a, drafts]) => {
      const b = (k: string) => ((a?.[k] ?? {}) as Bucket);
      const sum = (keys: string[]) => keys.reduce((t, k) => t + Number(b(k).total ?? 0), 0);
      const count = (keys: string[]) => keys.reduce((t, k) => t + (b(k).items?.length ?? 0), 0);
      setS({
        unpaid: a ? Number(a.grandTotal ?? sum(ALL)) : 0,
        unpaidCount: count(ALL),
        overdue: sum(OVERDUE),
        overdueCount: count(OVERDUE),
        drafts,
      });
    });
  }, [kind, canSeeAmounts, refreshKey]);

  if (!s) return <SummaryCards cards={null} />;
  const noun = kind === 'AR' ? 'invoice' : 'bill';
  const plural = (n: number) => `${n} ${noun}${n === 1 ? '' : 's'}`;
  const card = 'text-left bg-white border border-[#e0e0e0] rounded-md px-4 py-2.5 hover:border-orange-300';
  const still = 'text-left bg-white border border-[#e0e0e0] rounded-md px-4 py-2.5';
  /** A card that filters the list when the list can be filtered, else plain. */
  const Card = ({ status, title, children }: { status: string; title: string; children: ReactNode }) =>
    onStatus
      ? <button type="button" className={card} onClick={() => onStatus(status)} title={title}>{children}</button>
      : <div className={still}>{children}</div>;

  return (
    <div className={`grid gap-2 mb-3 ${canSeeAmounts ? 'grid-cols-3' : 'grid-cols-1 max-w-xs'}`} data-testid="money-summary">
      {canSeeAmounts && (
        <Card status="POSTED" title={`Show posted ${noun}s`}>
          <p className="text-xs text-gray-600">{kind === 'AR' ? 'Unpaid · customers owe you' : 'Unpaid · you owe vendors'}</p>
          <p className="text-xl font-semibold tabular-nums text-[#1b1b1b]">{money(s.unpaid)}</p>
          <p className="text-[11px] text-gray-500">{plural(s.unpaidCount)}</p>
        </Card>
      )}
      {canSeeAmounts && (
        <Link to={kind === 'AR' ? '/reports/ar-aging' : '/reports/ap-aging'} className={card} title="Open the ageing report">
          <p className="text-xs text-gray-600">Overdue</p>
          <p className={`text-xl font-semibold tabular-nums ${s.overdue > 0 ? 'text-red-600' : 'text-emerald-700'}`}>{money(s.overdue)}</p>
          <p className="text-[11px] text-gray-500">{s.overdueCount > 0 ? `${plural(s.overdueCount)} past due` : 'Nothing overdue'}</p>
        </Link>
      )}
      <Card status="DRAFT" title={`Show draft ${noun}s`}>
        <p className="text-xs text-gray-600">Drafts</p>
        <p className="text-xl font-semibold tabular-nums text-[#1b1b1b]">{s.drafts}</p>
        <p className="text-[11px] text-gray-500">Not posted yet</p>
      </Card>
    </div>
  );
}
