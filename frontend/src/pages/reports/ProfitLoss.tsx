import { useEffect, useState } from 'react';
import PeriodPicker from '../../components/PeriodPicker';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { BarChart, DonutChart, Legend } from '../../components/Charts';
import { CHART } from '../../lib/charts';
import { useAuth } from '../../contexts/AuthContext';
import api from '../../api/client';
import PageHeader from '../../components/PageHeader';
import { toast } from '../../lib/toast';
import SaveReportButton from '../../components/SaveReportButton';
import { ReportTable } from '../../components/ReportTable';
import { sectionRows, type AccountLine } from '../../lib/reportRows';
import { previousPeriod, samePeriodLastYear } from '../../lib/periods';
import { fiscalYearStart, fmtDate, todayIso } from '../../lib/region';

interface ProfitLossData {
  revenue: AccountLine[];
  cogs: AccountLine[];
  operatingExpenses: AccountLine[];
  totalRevenue: number;
  totalCogs: number;
  totalOperatingExpenses: number;
  grossProfit: number;
  netIncome: number;
}

type CompareWith = '' | 'previous' | 'lastYear';
interface Range { dateFrom: string; dateTo: string }

export default function ProfitLoss() {
  const [data, setData] = useState<ProfitLossData | null>(null);
  const navigate = useNavigate();
  const { hasPermission } = useAuth();
  const [before, setBefore] = useState<ProfitLossData | null>(null);
  const today = todayIso();
  const yearStart = fiscalYearStart();
  // D86: ?from=YYYY-MM-DD&to=YYYY-MM-DD (the AI assistant's card buttons) opens those dates.
  const [params] = useSearchParams();
  const isDate = (v: string | null) => (v && /^\d{4}-\d{2}-\d{2}$/.test(v) ? v : null);
  const [dateFrom, setDateFrom] = useState(isDate(params.get('from')) ?? yearStart);
  const [dateTo, setDateTo] = useState(isDate(params.get('to')) ?? today);
  const [compareWith, setCompareWith] = useState<CompareWith>('');
  // The dates the figures on screen were run for; account links drill into the same range.
  const [ran, setRan] = useState<Range>({ dateFrom, dateTo });
  const [ranBefore, setRanBefore] = useState<Range | null>(null);
  // N7: as on the balance sheet and trial balance, accounts with nothing on them only on request.
  const [showZero, setShowZero] = useState(false);

  const load = (range: Range = { dateFrom, dateTo }) => {
    const other = compareWith === 'previous' ? previousPeriod(range.dateFrom, range.dateTo)
      : compareWith === 'lastYear' ? samePeriodLastYear(range.dateFrom, range.dateTo) : null;
    return Promise.all([
      api.get('/reports/profit-loss', { params: range }),
      other ? api.get('/reports/profit-loss', { params: other }) : Promise.resolve(null),
    ]).then(([now, then]) => {
      setData(now.data);
      setBefore(then?.data ?? null);
      setRan(range);
      setRanBefore(other);
    });
  };
  useEffect(() => { load(); }, []);
  // Another assistant button clicked while this report is open: show its dates too.
  const linkFrom = isDate(params.get('from'));
  const linkTo = isDate(params.get('to'));
  useEffect(() => {
    if (!linkFrom || !linkTo || (linkFrom === ran.dateFrom && linkTo === ran.dateTo)) return;
    // The address changed (a link clicked while this report is open): follow it.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setDateFrom(linkFrom);
    setDateTo(linkTo);
    load({ dateFrom: linkFrom, dateTo: linkTo });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [linkFrom, linkTo]);

  const head = (r: Range) => `${fmtDate(r.dateFrom)} – ${fmtDate(r.dateTo)}`;
  const compareHeader = before && ranBefore ? head(ranBefore) : undefined;
  const keep = (lines: AccountLine[] | undefined) => (showZero ? lines ?? [] : (lines ?? []).filter((l) => Number(l.balance) !== 0));
  const cmp = (lines: AccountLine[] | undefined, total: number | undefined) =>
    before ? { lines: keep(lines), total: total ?? 0 } : undefined;

  return (
    <div>
      <PageHeader
        title="Profit & Loss"
        subtitle={data ? `${head(ran)} · click an account to see its entries` : undefined}
        action={
          <div className="flex gap-2 items-center">
            <label className="flex items-center gap-1.5 text-xs text-gray-600 mr-2 whitespace-nowrap">
              <input type="checkbox" checked={showZero} onChange={(e) => setShowZero(e.target.checked)} />
              Show accounts with no balance
            </label>
            <PeriodPicker className="!w-44" from={dateFrom} to={dateTo} onChange={(f, t) => { setDateFrom(f); setDateTo(t); }} />
            <input type="date" value={dateFrom} onChange={(e) => setDateFrom(e.target.value)} className="!w-40" aria-label="From" />
            <span className="text-gray-500 text-sm">to</span>
            <input type="date" value={dateTo} onChange={(e) => setDateTo(e.target.value)} className="!w-40" aria-label="To" />
            <select value={compareWith} onChange={(e) => setCompareWith(e.target.value as CompareWith)} className="!w-64" aria-label="Compare with">
              <option value="">No comparison</option>
              <option value="previous">Compare: previous period</option>
              <option value="lastYear">Compare: same period last year</option>
            </select>
            <button onClick={() => load().then(() => toast(`Profit & Loss updated: ${fmtDate(dateFrom)} – ${fmtDate(dateTo)}`))} className="btn btn-primary">Run</button>
            <SaveReportButton path={`/reports/profit-loss?from=${ran.dateFrom}&to=${ran.dateTo}`} />
          </div>
        }
      />
      {data && (
        <div className={`${compareHeader ? 'max-w-5xl' : 'max-w-4xl'} space-y-3`}>
          {/* Charts first, on screen only: Export keeps writing the tables below. */}
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-3" data-testid="pl-charts">
            <section className="bg-white border border-[#e0e0e0] rounded-md p-3">
              <h2 className="text-sm font-semibold text-[#1b1b1b] mb-2">Income and costs</h2>
              {before && <Legend items={[{ label: head(ran), color: CHART.revenue }, { label: compareHeader ?? '', color: CHART.compare }]} />}
              <BarChart
                label="Revenue, cost of goods, expenses and net income"
                height={160}
                categories={['Revenue', 'Cost of goods', 'Expenses', 'Net income']}
                series={[
                  {
                    name: before ? head(ran) : 'Amount',
                    color: CHART.revenue,
                    colors: [CHART.revenue, CHART.expenses, CHART.expenses, Number(data.netIncome) < 0 ? CHART.loss : CHART.profit],
                    values: [data.totalRevenue, data.totalCogs, data.totalOperatingExpenses, data.netIncome].map(Number),
                  },
                  ...(before ? [{
                    name: compareHeader ?? 'Compare',
                    color: CHART.compare,
                    values: [before.totalRevenue, before.totalCogs, before.totalOperatingExpenses, before.netIncome].map(Number),
                  }] : []),
                ]}
              />
            </section>
            <section className="bg-white border border-[#e0e0e0] rounded-md p-3">
              <h2 className="text-sm font-semibold text-[#1b1b1b] mb-2">Where the money goes</h2>
              <DonutChart
                label="Costs by account"
                centre="Costs"
                slices={[...(data.cogs ?? []), ...(data.operatingExpenses ?? [])].map((l) => ({
                  label: l.account.name,
                  value: Number(l.balance ?? 0),
                  onPick: hasPermission('ledger') ? () => navigate(`/ledger/account/${l.account.id}?dateFrom=${ran.dateFrom}&dateTo=${ran.dateTo}`) : undefined,
                }))}
              />
            </section>
          </div>
          <ReportTable title="Revenue" amountHeader={compareHeader ? head(ran) : 'Amount'} compareHeader={compareHeader}
            rows={sectionRows('Revenue', keep(data.revenue), data.totalRevenue, ran, cmp(before?.revenue, before?.totalRevenue))} />
          <ReportTable title="Cost of Goods Sold" amountHeader={compareHeader ? head(ran) : 'Amount'} compareHeader={compareHeader}
            rows={sectionRows('Cost of Goods Sold', keep(data.cogs), data.totalCogs, ran, cmp(before?.cogs, before?.totalCogs))} />
          <ReportTable title="Operating Expenses" amountHeader={compareHeader ? head(ran) : 'Amount'} compareHeader={compareHeader}
            rows={sectionRows('Operating Expenses', keep(data.operatingExpenses), data.totalOperatingExpenses, ran,
              cmp(before?.operatingExpenses, before?.totalOperatingExpenses))} />
          <ReportTable
            title="Summary"
            amountHeader={compareHeader ? head(ran) : 'Amount'}
            compareHeader={compareHeader}
            rows={[
              { key: 'gross', label: 'Gross Profit', amount: Number(data.grossProfit), compare: before ? Number(before.grossProfit) : undefined, total: true },
              { key: 'net', label: 'Net Income', amount: Number(data.netIncome), compare: before ? Number(before.netIncome) : undefined, total: true, grand: true },
            ]}
          />
        </div>
      )}
    </div>
  );
}
