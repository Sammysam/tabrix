import { useEffect, useState } from 'react';
import PeriodPicker from '../../components/PeriodPicker';
import { useSearchParams } from 'react-router-dom';
import api, { errMsg } from '../../api/client';
import PageHeader from '../../components/PageHeader';
import { toast } from '../../lib/toast';
import SaveReportButton from '../../components/SaveReportButton';
import { AccountLink, ReportTable, type ReportRow } from '../../components/ReportTable';
import type { AccountRef } from '../../lib/reportRows';
import { isMoney } from '../../lib/accountChoices';
import { fiscalYearStart, fmtDate, todayIso } from '../../lib/region';
import { ChartCard, WaterfallChart } from '../../components/Charts';

/**
 * D24: where the cash came from and went, straight from the ledger. Each cash movement is
 * listed against the account on the other side of the entry, grouped into operating,
 * investing and financing.
 */

interface Account extends AccountRef { type: string; isActive: boolean }
interface Section { lines: { account: AccountRef; amount: number }[]; total: number }
interface CashFlowData {
  cashAccounts: AccountRef[];
  openingCash: number;
  /** M4: balances brought in from another system during the period (part of the opening cash). */
  broughtIn?: number;
  operating: Section;
  investing: Section;
  financing: Section;
  netChange: number;
  closingCash: number;
}

export default function CashFlow() {
  const [allAssets, setAllAssets] = useState(false);
  const today = todayIso();
  const yearStart = fiscalYearStart();
  // The AI assistant's "Open Cash Flow" button passes the answer's dates (?from=…&to=…).
  const [params] = useSearchParams();
  const isDate = (v: string | null) => (v && /^\d{4}-\d{2}-\d{2}$/.test(v) ? v : null);
  const [dateFrom, setDateFrom] = useState(isDate(params.get('from')) ?? yearStart);
  const [dateTo, setDateTo] = useState(isDate(params.get('to')) ?? today);
  const [ran, setRan] = useState({ dateFrom, dateTo });
  const [assets, setAssets] = useState<Account[]>([]);
  const [cash, setCash] = useState<Set<string>>(new Set());
  const [data, setData] = useState<CashFlowData | null>(null);
  const [error, setError] = useState('');

  const run = (ids: Set<string>, range = { dateFrom, dateTo }) =>
    api.get('/reports/cash-flow', { params: { ...range, cashAccounts: [...ids].join(',') || undefined } })
      .then((r) => {
        setData(r.data);
        setRan(range);
        // The server chose the default cash accounts when none were picked: show them ticked.
        setCash(new Set((r.data.cashAccounts as AccountRef[]).map((a) => a.id)));
      })
      .then(() => { setError(''); return true; })
      .catch((e) => { setError(errMsg(e, 'Could not run the cash flow statement')); return false; });

  useEffect(() => {
    api.get('/accounts').then((r) => setAssets(r.data.filter((a: Account) => a.type === 'ASSET' && a.isActive)));
    run(new Set());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // Another assistant button clicked while this report is open: show its dates too.
  const linkFrom = isDate(params.get('from'));
  const linkTo = isDate(params.get('to'));
  useEffect(() => {
    if (!linkFrom || !linkTo || (linkFrom === ran.dateFrom && linkTo === ran.dateTo)) return;
    // The address changed (a link clicked while this report is open): follow it.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setDateFrom(linkFrom);
    setDateTo(linkTo);
    run(cash, { dateFrom: linkFrom, dateTo: linkTo });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [linkFrom, linkTo]);

  const toggle = (id: string) => setCash((s) => {
    const n = new Set(s);
    if (n.has(id)) n.delete(id); else n.add(id);
    return n;
  });

  const rows = (title: string, s: Section): ReportRow[] => [
    ...s.lines.map((l) => ({ key: l.account.id, label: <AccountLink account={l.account} {...ran} />, amount: Number(l.amount) })),
    { key: `total-${title}`, label: `Net cash from ${title.toLowerCase()} activities`, amount: Number(s.total), total: true },
  ];

  return (
    <div>
      <PageHeader
        title="Cash Flow"
        subtitle={data ? `${fmtDate(ran.dateFrom)} – ${fmtDate(ran.dateTo)} · money in is positive, money out negative` : undefined}
        action={
          <div className="flex gap-2 items-center">
            <PeriodPicker className="!w-44" from={dateFrom} to={dateTo} onChange={(f, t) => { setDateFrom(f); setDateTo(t); }} />
            <input type="date" value={dateFrom} onChange={(e) => setDateFrom(e.target.value)} className="!w-40" aria-label="From" />
            <span className="text-gray-500 text-sm">to</span>
            <input type="date" value={dateTo} onChange={(e) => setDateTo(e.target.value)} className="!w-40" aria-label="To" />
            <button onClick={() => run(cash).then((ok) => ok && toast(`Cash Flow updated: ${fmtDate(dateFrom)} – ${fmtDate(dateTo)}`))} className="btn btn-primary">Run</button>
            <SaveReportButton path={`/reports/cash-flow?from=${ran.dateFrom}&to=${ran.dateTo}`} />
          </div>
        }
      />
      {error && <div className="mb-3 px-3 py-2 bg-red-50 border border-red-200 text-red-700 text-sm rounded">{error}</div>}

      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 mb-3 text-sm">
        <span className="text-xs font-semibold text-gray-600">Cash and bank accounts:</span>
        {assets.filter((a) => allAssets || isMoney(a) || cash.has(a.id)).map((a) => (
          <label key={a.id} className="flex items-center gap-1.5">
            <input type="checkbox" checked={cash.has(a.id)} onChange={() => toggle(a.id)} />
            {a.code} {a.name}
          </label>
        ))}
        <button type="button" className="btn-link text-xs" onClick={() => setAllAssets(!allAssets)}>
          {allAssets ? 'Show only bank and cash' : 'Show other asset accounts'}
        </button>
      </div>

      {data && (
        <div className="max-w-3xl space-y-3">
          {/* D96: on screen only; Export keeps writing the tables below. */}
          <ChartCard title="How cash moved" note={`${fmtDate(ran.dateFrom)} – ${fmtDate(ran.dateTo)}`} testId="cashflow-chart">
            <WaterfallChart
              label="Cash at the start, the change from operating, investing and financing activities, and cash at the end"
              steps={[
                { label: 'Cash at the start', value: Number(data.openingCash), total: true },
                { label: 'Operating', value: Number(data.operating.total) },
                { label: 'Investing', value: Number(data.investing.total) },
                { label: 'Financing', value: Number(data.financing.total) },
                { label: 'Cash at the end', value: Number(data.closingCash), total: true },
              ]}
            />
          </ChartCard>
          <ReportTable title="Cash at the start" rows={[
            ...(Number(data.broughtIn ?? 0) !== 0 ? [
              { key: 'before', label: `Cash and bank on ${fmtDate(ran.dateFrom)}`, amount: Number(data.openingCash) - Number(data.broughtIn) },
              { key: 'brought', label: 'Balances brought in from your old system', amount: Number(data.broughtIn) },
            ] : []),
            { key: 'opening', label: Number(data.broughtIn ?? 0) !== 0 ? 'Cash at the start' : `Cash and bank on ${fmtDate(ran.dateFrom)}`, amount: Number(data.openingCash), total: true },
          ]} />
          <ReportTable title="Operating activities" rows={rows('Operating', data.operating)} />
          <ReportTable title="Investing activities" rows={rows('Investing', data.investing)} />
          <ReportTable title="Financing activities" rows={rows('Financing', data.financing)} />
          <ReportTable title="Summary" rows={[
            { key: 'net', label: 'Net change in cash', amount: Number(data.netChange), total: true },
            { key: 'closing', label: `Cash and bank on ${fmtDate(ran.dateTo)}`, amount: Number(data.closingCash), total: true },
          ]} />
          <p className="text-xs text-gray-500 px-1">
            Each line is the account on the other side of the cash entries. Assets and liabilities count as operating
            unless their subtype marks them long-term (fixed, non_current, long_term, investment, loan); equity is financing.
          </p>
        </div>
      )}
    </div>
  );
}
