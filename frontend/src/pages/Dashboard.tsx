import { useEffect, useState, type ComponentType, type ReactNode } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import {
  AlertTriangle,
  ArrowDownRight,
  ArrowUpRight,
  Banknote,
  CheckCircle2,
  Landmark,
  Sparkles,
  TrendingUp,
  Wallet,
} from 'lucide-react';
import api from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import PageHeader from '../components/PageHeader';
import GettingStarted, { checklistHidden } from '../components/GettingStarted';
import { askTabby } from '../lib/assistant';
import { isMoney } from '../lib/accountChoices';
import { fiscalYearStart, fmtDate, region } from '../lib/region';
import { money } from '../lib/money';
import { BarChart, DonutChart, HBarChart, Legend } from '../components/Charts';
import { CHART } from '../lib/charts';

type Icon = ComponentType<{ size?: number; className?: string; strokeWidth?: number }>;
interface Metric { label: string; value: number; note: string; icon: Icon; tone: string }
interface Month { label: string; revenue: number; expenses: number }
interface Aging { total: number; upcoming: number; overdue: number; overdueCount: number; buckets: { total: number; count: number }[] }

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
/** Questions offered on the dashboard's Ask Tabby box. */
const QUESTIONS = ['Who owes me money?', 'What was my profit last month?', 'How much is in the bank?'];
const OVERDUE_BUCKETS = ['days1_30', 'days31_60', 'days61_90', 'days90plus'];

const fmt = (v: number) =>
  money(Number(v ?? 0));
const isoDate = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

type Bucket = { total?: number; items?: { date?: string; amount?: number }[] };
type BsLine = { account: { id: string; code: string; name: string; type: string; subtype?: string | null; isActive?: boolean }; balance: number };
type PlLine = { account: { id: string; code: string; name: string }; balance: number };
interface TopCustomer { name: string; customerId: string | null; invoices: number; total: number }
const AGE_BUCKETS = [
  { key: 'current', label: 'Not due' },
  { key: 'days1_30', label: '1–30' },
  { key: 'days31_60', label: '31–60' },
  { key: 'days61_90', label: '61–90' },
  { key: 'days90plus', label: '90+' },
];

/** `upcoming`: documents dated after today (they sit in "not due"); the dashboard's cards stop
 *  at today like its cash and expense figures, so they are left out of the card's total. */
function agingOf(data: Record<string, unknown>, today: string): Aging {
  const bucket = (k: string) => (data?.[k] ?? {}) as Bucket;
  const upcoming = AGE_BUCKETS.flatMap((b) => bucket(b.key).items ?? [])
    .filter((i) => (i.date ?? '') > today).reduce((s, i) => s + Number(i.amount ?? 0), 0);
  const overdue = OVERDUE_BUCKETS.reduce((s, k) => s + Number(bucket(k).total ?? 0), 0);
  const overdueCount = OVERDUE_BUCKETS.reduce((s, k) => s + (bucket(k).items?.length ?? 0), 0);
  const buckets = AGE_BUCKETS.map((b) => ({ total: Number(bucket(b.key).total ?? 0), count: bucket(b.key).items?.length ?? 0 }));
  return { total: Number(data?.grandTotal ?? 0), upcoming, overdue, overdueCount, buckets };
}

/** A titled group box, the desktop way of framing a block of information. */
function Panel({ title, note, children, className = '' }: { title: string; note?: string; children: ReactNode; className?: string }) {
  return (
    <section className={`bg-white border border-[#e0e0e0] rounded-md ${className}`}>
      <header className="flex items-baseline justify-between gap-3 px-3 py-2 border-b border-[#ececec] bg-[#fafafa] rounded-t-md">
        <h2 className="text-sm font-semibold text-[#1b1b1b]">{title}</h2>
        {note && <span className="text-xs text-gray-500">{note}</span>}
      </header>
      <div className="p-3">{children}</div>
    </section>
  );
}

export default function Dashboard() {
  const { hasPermission, user } = useAuth();
  const navigate = useNavigate();
  // D72: an administrator is told when automatic backups are off (null = unknown / not asked).
  const [backupsOff, setBackupsOff] = useState<null | { passwordSet: boolean }>(null);
  useEffect(() => {
    if (user?.role !== 'Admin') return;
    api.get('/system/backup')
      .then((r) => setBackupsOff(r.data?.settings?.enabled ? null : { passwordSet: !!r.data?.passwordSet }))
      .catch(() => setBackupsOff(null));
  }, [user?.role]);
  // The backup warning repeats the checklist's backup step, so it shows only once that list is hidden.
  const [listHidden, setListHidden] = useState(checklistHidden);
  // The Ask Tabby box, unless Ask Tabby is switched off for this company.
  const [aiOn, setAiOn] = useState(false);
  useEffect(() => {
    api.get('/assistant').then((r) => setAiOn(r.data?.enabled !== false)).catch(() => setAiOn(false));
  }, []);
  // The year-to-date figures are company-wide reporting data, so they follow
  // the reports permission — a user without it never sees or fetches them.
  const showOverview = hasPermission('reports');
  const [metrics, setMetrics] = useState<Metric[]>([]);
  const [months, setMonths] = useState<Month[]>([]);
  const [ar, setAr] = useState<Aging | null>(null);
  const [ap, setAp] = useState<Aging | null>(null);
  const [costs, setCosts] = useState<PlLine[]>([]);
  const [top, setTop] = useState<{ customers: TopCustomer[]; otherTotal: number; otherCount: number } | null>(null);
  const [range, setRange] = useState({ dateFrom: '', dateTo: '' });
  const [loading, setLoading] = useState(true);
  // D25: figures run from the start of the company's financial year.
  const yearStart = fiscalYearStart();

  const loadMetrics = () => {
    const now = new Date();
    const today = isoDate(now);
    const [startYear, startMonth] = yearStart.split('-').map(Number);
    const count = (now.getFullYear() - startYear) * 12 + now.getMonth() - (startMonth - 1) + 1;
    const monthRanges = Array.from({ length: count }, (_, i) => {
      const first = new Date(startYear, startMonth - 1 + i, 1);
      return {
        label: MONTHS[first.getMonth()],
        from: isoDate(first),
        // The current month runs to today, like the year-to-date cards above the chart.
        to: [isoDate(new Date(first.getFullYear(), first.getMonth() + 1, 0)), today].sort()[0],
      };
    });
    setLoading(true);
    Promise.all([
      api.get('/reports/profit-loss', { params: { dateFrom: yearStart, dateTo: today } }),
      api.get('/reports/balance-sheet', { params: { asOf: today } }),
      api.get('/reports/ar-aging'),
      api.get('/reports/ap-aging'),
      Promise.all(monthRanges.map((r) => api.get('/reports/profit-loss', { params: { dateFrom: r.from, dateTo: r.to } }))),
      api.get('/reports/sales-by-customer', { params: { dateFrom: yearStart, dateTo: today, limit: 5 } }).catch(() => null),
    ])
      .then(([pl, bs, arRes, apRes, monthly, sales]) => {
        setRange({ dateFrom: yearStart, dateTo: today });
        setCosts([...((pl.data.cogs ?? []) as PlLine[]), ...((pl.data.operatingExpenses ?? []) as PlLine[])]);
        setTop(sales?.data ?? null);
        const revenue = Number(pl.data.totalRevenue ?? 0);
        const net = Number(pl.data.netIncome ?? 0);
        const arA = agingOf(arRes.data, today);
        const apA = agingOf(apRes.data, today);
        setAr(arA);
        setAp(apA);
        setMetrics([
          { label: 'Total Revenue', value: revenue, note: 'Income this year', icon: TrendingUp, tone: 'text-blue-600' },
          { label: 'Total Expenses', value: revenue - net, note: 'Costs this year', icon: Wallet, tone: 'text-rose-600' },
          { label: 'Net Income', value: net, note: net >= 0 ? 'Profit this year' : 'Loss this year', icon: Banknote, tone: 'text-emerald-600' },
          {
            label: 'Cash and bank',
            value: ((bs.data.assets ?? []) as BsLine[]).filter((l) => isMoney(l.account)).reduce((t, l) => t + Number(l.balance ?? 0), 0),
            note: 'In your bank and cash accounts today', icon: Landmark, tone: 'text-violet-600',
          },
          { label: 'Receivables (AR)', value: arA.total - arA.upcoming, note: arA.upcoming ? `Customers owe you today; ${fmt(arA.upcoming)} more on later-dated invoices` : 'Customers owe you', icon: ArrowDownRight, tone: 'text-amber-600' },
          { label: 'Payables (AP)', value: apA.total - apA.upcoming, note: apA.upcoming ? `You owe vendors today; ${fmt(apA.upcoming)} more on later-dated bills` : 'You owe vendors', icon: ArrowUpRight, tone: 'text-orange-600' },
        ]);
        setMonths(monthly.map((r, i) => {
          const rev = Number(r.data.totalRevenue ?? 0);
          return { label: monthRanges[i].label, revenue: rev, expenses: rev - Number(r.data.netIncome ?? 0) };
        }));
      })
      .catch(() => {})
      .finally(() => setLoading(false));
  };

  useEffect(() => { if (showOverview) loadMetrics(); }, [showOverview]);

  // Nothing recorded yet this year: a first-steps card instead of an empty chart scale.
  const empty = !loading && months.every((m) => m.revenue === 0 && m.expenses === 0) && (ar?.total ?? 0) === 0 && (ap?.total ?? 0) === 0;
  const backupNotice = backupsOff && (user?.role !== 'Admin' || listHidden) && (
    <div className="mb-3 px-4 py-2.5 bg-amber-50 border border-amber-200 text-amber-800 text-sm rounded-md flex items-center justify-between gap-3" role="status">
      <span>Automatic backups are off — your books are not being backed up. {backupsOff.passwordSet ? 'Turn them on' : 'Set a backup password and turn them on'} under Settings → Backup &amp; restore.</span>
      <Link to="/settings?tab=backup" className="btn btn-secondary whitespace-nowrap">Set up backups</Link>
    </div>
  );

  if (!showOverview) {
    return (
      <div>
        <PageHeader title="Dashboard" />
        {backupNotice}
        <p className="text-sm text-gray-600">Use the menu bar, the toolbar or the navigation pane to open a screen.</p>
      </div>
    );
  }

  return (
    <div>
      <PageHeader title="Dashboard" subtitle={`Financial year from ${fmtDate(yearStart)}`} />
      {backupNotice}
      {/* D73: the administrator's checklist; others see the short first-steps list. */}
      {user?.role === 'Admin' && <GettingStarted onHide={() => setListHidden(true)} />}
      {empty && user?.role !== 'Admin' && (
        <div className="mb-3 px-4 py-3 bg-white border border-[#e0e0e0] rounded-md text-sm" aria-label="Getting started">
          <p className="font-semibold text-gray-800 mb-1">Getting started</p>
          <ol className="list-decimal pl-5 space-y-0.5 text-gray-700">
            <li>Add your <Link to="/customers" className="btn-link">customers</Link> and <Link to="/vendors" className="btn-link">vendors</Link>.</li>
            <li>Add the <Link to="/items" className="btn-link">products and services</Link> you sell.</li>
            <li>Create your first <Link to="/invoices" className="btn-link">invoice</Link>, post it, then record the payment when it comes in.</li>
            <li>Enter the <Link to="/bills" className="btn-link">bills</Link> you have to pay. Your figures appear here as you go.</li>
          </ol>
        </div>
      )}

      {/* Key figures */}
      <div className="grid grid-cols-2 lg:grid-cols-3 2xl:grid-cols-6 gap-2 mb-3">
        {(loading ? Array.from({ length: 6 }, () => null) : metrics).map((m, i) =>
          m === null ? (
            <div key={i} className="bg-white border border-[#e0e0e0] rounded-md px-3 py-2.5 h-[74px] space-y-2" aria-hidden>
              <span className="skeleton h-3 w-24" /><span className="skeleton h-5 w-28" /><span className="skeleton h-2.5 w-16" />
            </div>
          ) : (
            <div key={m.label} className="bg-white border border-[#e0e0e0] rounded-md px-3 py-2.5">
              <div className="flex items-center gap-1.5 text-xs text-gray-600">
                <m.icon size={14} strokeWidth={2} className={m.tone} />
                {m.label}
              </div>
              <p className={`mt-1 text-lg font-semibold tabular-nums ${m.value < 0 ? 'text-red-600' : 'text-[#1b1b1b]'}`}>{fmt(m.value)}</p>
              <p className="text-[11px] text-gray-500">{m.note}</p>
            </div>
          ),
        )}
      </div>

      {loading && (
        <div className="grid grid-cols-1 xl:grid-cols-3 gap-3" aria-busy="true" aria-label="Loading">
          <section className="bg-white border border-[#e0e0e0] rounded-md p-3 xl:col-span-2">
            <span className="skeleton h-3.5 w-48 mb-4" />
            <div className="flex items-end gap-3 h-40">
              {[40, 65, 50, 80, 60, 72, 45, 90, 55, 70, 62, 48].map((h, i) => <span key={i} className="skeleton flex-1" style={{ height: `${h}%` }} />)}
            </div>
          </section>
          <section className="bg-white border border-[#e0e0e0] rounded-md p-3 space-y-3">
            <span className="skeleton h-3.5 w-36" />
            {[0, 1, 2, 3, 4].map((i) => <span key={i} className="skeleton h-3" />)}
          </section>
        </div>
      )}

      {!loading && (
        <div className="grid grid-cols-1 xl:grid-cols-3 gap-3">
          <Panel title="Revenue and expenses" note={empty ? `By month from ${fmtDate(yearStart)} · nothing recorded yet` : `By month from ${fmtDate(yearStart)} · ${region().currency}`} className="xl:col-span-2">
            <Legend items={[
              { label: 'Revenue', color: CHART.revenue },
              { label: 'Expenses', color: CHART.expenses },
              { label: 'Profit', color: CHART.profit, dot: true },
            ]} />
            <BarChart
              label="Revenue and expenses by month"
              categories={months.map((m) => m.label)}
              series={[
                { name: 'Revenue', color: CHART.revenue, values: months.map((m) => m.revenue) },
                { name: 'Expenses', color: CHART.expenses, values: months.map((m) => m.expenses) },
              ]}
              marker={{ name: 'Profit', values: months.map((m) => m.revenue - m.expenses) }}
              extra={(i) => (months[i].revenue === 0 && months[i].expenses === 0 ? ['Nothing recorded'] : [])}
            />
          </Panel>

          <Panel title="Needs attention" note="From the ageing reports">
            <div className="divide-y divide-[#efefef]">
              {[
                { label: 'Overdue customer invoices', a: ar, to: '/reports/ar-aging' },
                { label: 'Overdue vendor bills', a: ap, to: '/reports/ap-aging' },
              ].map(({ label, a, to }) => (
                <Link key={label} to={to} className="flex items-start gap-2.5 py-2.5 first:pt-0 last:pb-0 hover:bg-[#f7f7f7] -mx-1 px-1 rounded">
                  {a && a.overdue > 0 ? (
                    <>
                      <AlertTriangle size={16} className="mt-0.5 text-amber-600 shrink-0" />
                      <div className="min-w-0">
                        <p className="text-sm text-[#1b1b1b]">{label}</p>
                        <p className="text-base font-semibold tabular-nums">{fmt(a.overdue)}</p>
                        <p className="text-xs text-gray-500">{a.overdueCount} item{a.overdueCount === 1 ? '' : 's'} past due · of {fmt(a.total)} outstanding</p>
                      </div>
                    </>
                  ) : (
                    <>
                      <CheckCircle2 size={16} className="mt-0.5 text-emerald-600 shrink-0" />
                      <div>
                        <p className="text-sm text-[#1b1b1b]">{label}</p>
                        <p className="text-xs text-gray-500">Nothing overdue</p>
                      </div>
                    </>
                  )}
                </Link>
              ))}
            </div>
            {aiOn && (
              <div className="mt-3 pt-3 border-t border-[#efefef]" data-testid="dashboard-ask-tabby">
                <p className="flex items-center gap-1.5 text-sm font-semibold text-[#1b1b1b]">
                  <Sparkles size={14} className="text-orange-600" /> Ask Tabby
                </p>
                <p className="text-xs text-gray-500 mb-2">Ask about your books in plain words. Answers stay on this PC.</p>
                <div className="flex flex-wrap gap-1.5">
                  {QUESTIONS.map((q) => (
                    <button key={q} type="button" onClick={() => askTabby(q)}
                      className="text-xs px-2.5 py-1 rounded-full border border-orange-200 bg-orange-50 text-orange-800 hover:bg-orange-100">
                      {q}
                    </button>
                  ))}
                </div>
              </div>
            )}
          </Panel>
        </div>
      )}

      {!loading && !empty && (
        <div className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-3 mt-3" data-testid="dashboard-charts">
          <Panel title="Where the money goes" note="Expenses this year">
            <DonutChart
              label="Expenses by account this year"
              centre="Expenses"
              slices={costs.map((l) => ({
                label: l.account.name,
                value: Number(l.balance ?? 0),
                onPick: hasPermission('ledger') ? () => navigate(`/ledger/account/${l.account.id}?dateFrom=${range.dateFrom}&dateTo=${range.dateTo}`) : undefined,
              }))}
            />
          </Panel>
          <Panel title="Who owes you" note={ar ? `${fmt(ar.total)} outstanding` : undefined}>
            <BarChart
              label="What customers owe, by days past due"
              height={150}
              categories={AGE_BUCKETS.map((b) => b.label)}
              series={[{ name: 'Owed', color: CHART.ageing[0], colors: CHART.ageing, values: (ar?.buckets ?? []).map((b) => b.total) }]}
              extra={(i) => [`${ar?.buckets[i]?.count ?? 0} invoice${ar?.buckets[i]?.count === 1 ? '' : 's'}`, i === 0 ? 'Not yet due' : `${AGE_BUCKETS[i].label} days past due`]}
              onPick={() => navigate('/reports/ar-aging')}
            />
          </Panel>
          <Panel title="Top customers" note="Invoiced this year, tax included" className="lg:col-span-2 xl:col-span-1">
            <HBarChart
              label="Top 5 customers by sales this year"
              rows={[
                ...(top?.customers ?? []).map((c) => ({
                  label: c.name,
                  value: Number(c.total),
                  note: `${c.invoices} invoice${c.invoices === 1 ? '' : 's'}`,
                  onPick: c.customerId && hasPermission('customers') ? () => navigate(`/customers/${c.customerId}`) : undefined,
                })),
                ...(top && top.otherCount > 0 ? [{ label: `${top.otherCount} other customer${top.otherCount === 1 ? '' : 's'}`, value: Number(top.otherTotal), color: CHART.other }] : []),
              ]}
            />
          </Panel>
        </div>
      )}
    </div>
  );
}
