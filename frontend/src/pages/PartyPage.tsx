import { useEffect, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { ArrowLeft, Mail, MapPin, Phone } from 'lucide-react';
import api, { errMsg } from '../api/client';
import PageHeader from '../components/PageHeader';
import StatusBadge from '../components/StatusBadge';
import { useAuth } from '../contexts/AuthContext';
import { money, moneyIn } from '../lib/money';
import { fmtDate } from '../lib/region';
import { docStatusLabel, docStatusTone, todayIso } from '../lib/docStatus';
import { BarChart, ChartCard, Legend } from '../components/Charts';
import { CHART } from '../lib/charts';

interface Party { id: string; name: string; email?: string | null; phone?: string | null; address?: string | null; taxId?: string | null }
interface OpenDoc { id: string; number: string; date: string; dueDate?: string | null; amount: number }
interface StatementLine { date: string; type: string; number: string; reference?: string | null; charge: number; credit: number; balance: number }
interface Bill { id: string; billNumber: string; vendorId: string; date: string; dueDate?: string | null; status: string; totalAmount: number; currency?: string | null; exchangeRate?: number | string | null }
interface VendorPayment { vendorId?: string | null; billId?: string | null; date: string; amount: number; baseAmount?: number | null; status?: string; type?: string }

const MONTH_NAMES = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
/** The last 12 months, oldest first, as YYYY-MM keys with short labels. */
function lastTwelveMonths(today: string): { key: string; label: string }[] {
  const [y, m] = today.split('-').map(Number);
  return Array.from({ length: 12 }, (_, i) => {
    const d = new Date(y, m - 1 - 11 + i, 1);
    return { key: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`, label: `${MONTH_NAMES[d.getMonth()]} ${String(d.getFullYear()).slice(2)}` };
  });
}

const BUCKETS = ['current', 'days1_30', 'days31_60', 'days61_90', 'days90plus'];
const KIND_WORD: Record<string, string> = { INVOICE: 'Invoice', PAYMENT: 'Payment', CREDIT_NOTE: 'Credit note' };

/** Every page of a list (the API gives at most 100 rows a page). */
async function allPages<T>(path: string): Promise<T[]> {
  const out: T[] = [];
  for (let page = 1; page <= 50; page++) {
    const r = await api.get(path, { params: { page, limit: 100 } });
    out.push(...(r.data.data as T[]));
    if (page >= Number(r.data.totalPages ?? 1)) break;
  }
  return out;
}

function Figure({ label, value, tone = 'text-[#1b1b1b]', note }: { label: string; value: string; tone?: string; note?: string }) {
  return (
    <div className="bg-white border border-[#e0e0e0] rounded-md px-4 py-2.5">
      <p className="text-xs text-gray-600">{label}</p>
      <p className={`text-xl font-semibold tabular-nums ${tone}`}>{value}</p>
      {note && <p className="text-[11px] text-gray-500">{note}</p>}
    </div>
  );
}

/**
 * One customer's or vendor's page: contact card, what is owed and overdue, the open documents with
 * a button to receive or make the payment, and the history (the customer's statement lines, or the
 * vendor's bills). Opened by clicking a name on the Customers or Vendors list.
 */
export default function PartyPage({ kind }: { kind: 'customer' | 'vendor' }) {
  const { id = '' } = useParams();
  const navigate = useNavigate();
  const { hasPermission } = useAuth();
  const isCustomer = kind === 'customer';
  const [party, setParty] = useState<Party | null>(null);
  const [open, setOpen] = useState<OpenDoc[] | null>(null);
  const [history, setHistory] = useState<StatementLine[] | null>(null);
  const [bills, setBills] = useState<Bill[] | null>(null);
  const [vendorPayments, setVendorPayments] = useState<VendorPayment[] | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    setError('');
    api.get(`/${kind}s/${id}`).then((r) => setParty(r.data)).catch((e) => setError(errMsg(e, `This ${kind} could not be opened`)));
  }, [kind, id]);

  useEffect(() => {
    if (!party) return;
    // Open documents come from the ageing report (by name, as the report groups them).
    if (hasPermission('reports')) {
      api.get(isCustomer ? '/reports/ar-aging' : '/reports/ap-aging')
        .then((r) => setOpen(BUCKETS.flatMap((k) => (r.data?.[k]?.items ?? []) as (OpenDoc & { name: string })[])
          .filter((d) => d.name === party.name)
          .sort((a, b) => (a.dueDate ?? a.date).localeCompare(b.dueDate ?? b.date))))
        .catch(() => setOpen([]));
    }
    if (isCustomer && hasPermission('invoices')) {
      api.get(`/customers/${party.id}/statement`).then((r) => setHistory(r.data.lines ?? [])).catch(() => setHistory([]));
    }
    if (!isCustomer && hasPermission('bills')) {
      allPages<Bill>('/bills').then((all) => setBills(all.filter((b) => b.vendorId === party.id))).catch(() => setBills([]));
    }
    if (!isCustomer && hasPermission('payments')) {
      allPages<VendorPayment>('/payments')
        // A payment of a bill names the bill, not always the vendor (found by the senior-accountant test).
        .then((all) => setVendorPayments(all.filter((p) => p.type === 'AP' && p.status !== 'VOID')))
        .catch(() => setVendorPayments([]));
    }
  }, [party, isCustomer, hasPermission]);

  if (error) {
    return (
      <div>
        <PageHeader title={isCustomer ? 'Customer' : 'Vendor'} />
        <div className="px-4 py-2.5 bg-red-50 border border-red-200 text-red-700 text-sm rounded-md">{error}</div>
      </div>
    );
  }
  if (!party) return <div className="h-40" aria-busy />;

  const today = todayIso();
  const owed = open?.reduce((t, d) => t + Number(d.amount), 0) ?? 0;
  const overdueDocs = open?.filter((d) => d.dueDate && d.dueDate < today) ?? [];
  const overdue = overdueDocs.reduce((t, d) => t + Number(d.amount), 0);
  const paidThisYear = history
    ?.filter((l) => l.type === 'PAYMENT' && l.date.slice(0, 4) === today.slice(0, 4))
    .reduce((t, l) => t + Number(l.credit), 0);
  // D96: the last 12 months, invoiced or billed against paid, in the home currency.
  const months = lastTwelveMonths(today);
  const monthOf = (date: string) => months.findIndex((m) => m.key === date.slice(0, 7));
  const charged = months.map(() => 0);
  const paid = months.map(() => 0);
  if (history) {
    for (const l of history) {
      const i = monthOf(l.date);
      if (i < 0) continue;
      if (l.type === 'INVOICE') charged[i] += Number(l.charge);
      if (l.type === 'PAYMENT') paid[i] += Number(l.credit);
    }
  }
  if (bills) {
    for (const b of bills) {
      const i = monthOf(b.date);
      if (i >= 0 && b.status !== 'DRAFT' && b.status !== 'VOID') charged[i] += Number(b.totalAmount) * (Number(b.exchangeRate ?? 1) || 1);
    }
  }
  const billIds = new Set((bills ?? []).map((b) => b.id));
  for (const p of vendorPayments ?? []) {
    if (p.vendorId !== party.id && !(p.billId && billIds.has(p.billId))) continue;
    const i = monthOf(p.date);
    if (i >= 0) paid[i] += Number(p.baseAmount ?? p.amount);
  }
  const chargedWord = isCustomer ? 'Invoiced' : 'Billed';
  // Shown once there is something in the last 12 months.
  const showTrend = charged.some((v) => v !== 0) || paid.some((v) => v !== 0);

  const payPath = (docId: string) => (isCustomer ? `/payments?invoice=${docId}` : `/payments?bill=${docId}`);

  return (
    <div>
      <PageHeader
        title={party.name}
        subtitle={isCustomer ? 'Customer' : 'Vendor'}
        action={
          <div className="flex gap-2">
            <button className="btn btn-secondary" onClick={() => navigate(isCustomer ? '/customers' : '/vendors')}>
              <ArrowLeft size={14} className="inline -mt-0.5 mr-1" />{isCustomer ? 'Customers' : 'Vendors'}
            </button>
            {isCustomer && hasPermission('invoices') && (
              <button className="btn btn-secondary" onClick={() => navigate(`/customers/${party.id}/statement`)}>Statement</button>
            )}
            {isCustomer && hasPermission('invoices') && (
              <button className="btn btn-primary" onClick={() => navigate('/invoices', { state: { command: 'new' } })}>+ New invoice</button>
            )}
            {!isCustomer && hasPermission('bills') && (
              <button className="btn btn-primary" onClick={() => navigate('/bills', { state: { command: 'new' } })}>+ New bill</button>
            )}
          </div>
        }
      />

      <div className="grid grid-cols-1 lg:grid-cols-4 gap-3 mb-3">
        <div className="bg-white border border-[#e0e0e0] rounded-md px-4 py-3 text-sm space-y-1.5" data-testid="party-contact">
          <div className="flex items-center gap-3 mb-1">
            <span className="w-10 h-10 rounded-full bg-orange-100 text-orange-800 font-semibold flex items-center justify-center" aria-hidden>
              {party.name.split(/\s+/).slice(0, 2).map((w) => w[0]).join('').toUpperCase()}
            </span>
            <span className="font-semibold text-[#1b1b1b]">{party.name}</span>
          </div>
          <p className="flex items-center gap-2 text-gray-700"><Mail size={13} className="text-gray-400" />{party.email || <span className="text-gray-400">No email</span>}</p>
          <p className="flex items-center gap-2 text-gray-700"><Phone size={13} className="text-gray-400" />{party.phone || <span className="text-gray-400">No phone</span>}</p>
          <p className="flex items-start gap-2 text-gray-700"><MapPin size={13} className="text-gray-400 mt-0.5" />{party.address || <span className="text-gray-400">No address</span>}</p>
        </div>
        {open && (
          <>
            <Figure label={isCustomer ? 'Owes you' : 'You owe'} value={money(owed)} note={`${open.length} open ${isCustomer ? 'invoice' : 'bill'}${open.length === 1 ? '' : 's'}`} />
            <Figure label="Overdue" value={money(overdue)} tone={overdue > 0 ? 'text-red-600' : 'text-emerald-700'}
              note={overdueDocs.length ? `${overdueDocs.length} past due` : 'Nothing overdue'} />
          </>
        )}
        {paidThisYear != null && <Figure label="Paid this year" value={money(paidThisYear)} note="Payments received" />}
      </div>

      {showTrend && (
        <ChartCard title="Last 12 months" note={`${chargedWord} and paid, in your currency`} className="mb-3" testId="party-trend">
          <Legend items={[{ label: chargedWord, color: CHART.revenue }, { label: 'Paid', color: CHART.profit }]} />
          <BarChart
            label={`${chargedWord} and paid by month, last 12 months`}
            height={150}
            categories={months.map((m) => m.label)}
            series={[
              { name: chargedWord, color: CHART.revenue, values: charged.map((v) => Math.round(v * 100) / 100) },
              { name: 'Paid', color: CHART.profit, values: paid.map((v) => Math.round(v * 100) / 100) },
            ]}
          />
        </ChartCard>
      )}

      {open && (
        <section className="bg-white border border-[#e0e0e0] rounded-md mb-3">
          <h2 className="text-sm font-semibold px-4 py-2 border-b border-[#ececec] bg-[#fafafa] rounded-t-md">
            Open {isCustomer ? 'invoices' : 'bills'}
          </h2>
          {open.length === 0 ? (
            <p className="px-4 py-4 text-sm text-gray-600">Nothing open. {isCustomer ? 'This customer owes you nothing.' : 'You owe this vendor nothing.'}</p>
          ) : (
            <table className="w-full text-sm" data-testid="party-open">
              <thead className="text-xs text-gray-600 text-left">
                <tr><th className="px-4 py-1.5">Number</th><th>Date</th><th>Due</th><th className="text-right pr-4">Owed</th><th>Status</th><th /></tr>
              </thead>
              <tbody>
                {open.map((d) => (
                  <tr key={d.id} className="border-t border-[#efefef]">
                    <td className="px-4 py-2">{d.number}</td>
                    <td>{fmtDate(d.date)}</td>
                    <td>{d.dueDate ? fmtDate(d.dueDate) : '—'}</td>
                    <td className="text-right pr-4 tabular-nums">{money(d.amount)}</td>
                    <td><StatusBadge status={docStatusTone('POSTED', d.dueDate)} label={docStatusLabel('POSTED', d.dueDate)} /></td>
                    <td className="text-right pr-4">
                      {hasPermission('payments') && (
                        <Link className="btn-link text-xs" to={payPath(d.id)}>{isCustomer ? 'Receive payment' : 'Pay bill'}</Link>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}

      {history && (
        <section className="bg-white border border-[#e0e0e0] rounded-md">
          <h2 className="text-sm font-semibold px-4 py-2 border-b border-[#ececec] bg-[#fafafa] rounded-t-md">History</h2>
          {history.length === 0 ? (
            <p className="px-4 py-4 text-sm text-gray-600">No invoices or payments yet.</p>
          ) : (
            <table className="w-full text-sm" data-testid="party-history">
              <thead className="text-xs text-gray-600 text-left">
                <tr><th className="px-4 py-1.5">Date</th><th>Type</th><th>Number</th><th>Reference</th><th className="text-right">Charged</th><th className="text-right">Paid / credited</th><th className="text-right pr-4">Balance</th></tr>
              </thead>
              <tbody>
                {[...history].reverse().map((l, i) => (
                  <tr key={`${l.number}-${i}`} className="border-t border-[#efefef]">
                    <td className="px-4 py-2">{fmtDate(l.date)}</td>
                    <td>{KIND_WORD[l.type] ?? l.type}</td>
                    <td>{l.number}</td>
                    <td className="text-gray-600">{l.reference || '—'}</td>
                    <td className="text-right tabular-nums">{l.charge ? money(l.charge) : '—'}</td>
                    <td className="text-right tabular-nums">{l.credit ? money(l.credit) : '—'}</td>
                    <td className="text-right pr-4 tabular-nums">{money(l.balance)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}

      {bills && (
        <section className="bg-white border border-[#e0e0e0] rounded-md">
          <h2 className="text-sm font-semibold px-4 py-2 border-b border-[#ececec] bg-[#fafafa] rounded-t-md">Bills</h2>
          {bills.length === 0 ? (
            <p className="px-4 py-4 text-sm text-gray-600">No bills from this vendor yet.</p>
          ) : (
            <table className="w-full text-sm" data-testid="party-bills">
              <thead className="text-xs text-gray-600 text-left">
                <tr><th className="px-4 py-1.5">Number</th><th>Date</th><th>Due</th><th className="text-right pr-4">Amount</th><th>Status</th></tr>
              </thead>
              <tbody>
                {bills.map((b) => (
                  <tr key={b.id} className="border-t border-[#efefef]">
                    <td className="px-4 py-2">{b.billNumber}</td>
                    <td>{fmtDate(b.date)}</td>
                    <td>{b.dueDate ? fmtDate(b.dueDate) : '—'}</td>
                    <td className="text-right pr-4 tabular-nums">{moneyIn(Number(b.totalAmount), b.currency)}</td>
                    <td><StatusBadge status={docStatusTone(b.status, b.dueDate)} label={docStatusLabel(b.status, b.dueDate)} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}
    </div>
  );
}
