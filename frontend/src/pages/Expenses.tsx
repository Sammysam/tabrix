import { useEffect, useState } from 'react';
import api from '../api/client';
import PageHeader from '../components/PageHeader';
import { useCommand } from '../lib/commands';
import Table from '../components/Table';
import StatusBadge from '../components/StatusBadge';
import Pagination from '../components/Pagination';
import { money } from '../lib/money';
import { todayIso, region } from '../lib/region';
import { lineCodes, taxInGross, useTaxCodes } from '../lib/taxes';
import { isMoney } from '../lib/accountChoices';
import { toast } from '../lib/toast';
import TxnLink from '../components/TxnLink';
import ActionMenu from '../components/ActionMenu';
import { askConfirm } from '../lib/confirm';
import { reversalWhen } from '../lib/reversalDate';

interface Expense { id: string; expenseNumber: string; date: string; description: string; amount: number; status: string; expenseAccountId?: string; paymentAccountId?: string }

export default function Expenses() {
  const [rows, setRows] = useState<Expense[]>([]);
  const [page, setPage] = useState(1);
  const [totalPages, setTotalPages] = useState(1);
  const [total, setTotal] = useState(0);
  const [loaded, setLoaded] = useState(false);
  const limit = 10;

  const [accounts, setAccounts] = useState<any[]>([]);
  const [showForm, setShowForm] = useState(false);
  // Ctrl+N / Esc and the toolbar, via the desktop shell.
  useCommand('new', () => setShowForm(true));
  useCommand('close', () => setShowForm(false));
  const [form, setForm] = useState({ date: todayIso(), description: '', amount: '', expenseAccountId: '', paymentAccountId: '', receiptUrl: '', taxCodeId: region().defaultPurchaseTax });
  const taxCodes = useTaxCodes();
  const chosenTax = taxCodes.find((c) => c.id === form.taxCodeId);
  const [error, setError] = useState('');

  const load = (p = page) =>
    api.get('/expenses', { params: { page: p, limit } }).then((r) => {
      setRows(r.data.data);
      setTotal(r.data.total);
      setTotalPages(r.data.totalPages);
    }).finally(() => setLoaded(true));

  useEffect(() => { load(); }, [page]);
  useEffect(() => { api.get('/accounts').then((r) => setAccounts(r.data)); }, []);

  const expenseAccounts = accounts.filter((a) => a.type === 'EXPENSE');
  const assetAccounts   = accounts.filter((a) => isMoney(a) || a.id === form.paymentAccountId);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError('');
    try {
      const { data: saved } = await api.post('/expenses', { ...form, amount: Number(form.amount), taxCodeId: form.taxCodeId || undefined });
      setShowForm(false);
      setForm({ date: todayIso(), description: '', amount: '', expenseAccountId: '', paymentAccountId: '', receiptUrl: '', taxCodeId: region().defaultPurchaseTax });
      load(1); setPage(1);
      toast(`${saved.expenseNumber ?? 'Expense'} saved as a draft`, 'success', [{ label: 'Post now', onClick: () => action(saved.id, 'post') }]);
    } catch (err: any) {
      setError(err?.response?.data?.message ?? 'Failed to save expense');
    }
  };

  const action = async (id: string, ep: string, number?: string, date?: string) => {
    if (ep === 'void' && !(await askConfirm(`Void ${number ?? 'this expense'}? Its ledger entry is reversed ${await reversalWhen(date)}.`))) return;
    try {
      await api.post(`/expenses/${id}/${ep}`);
      toast(ep === 'post' ? 'Expense posted to the books' : 'Expense voided');
      load();
    }
    catch (err: any) { toast(err?.response?.data?.message ?? 'Action failed', 'error'); }
  };

  const fmt = (v: number) => money(Number(v));

  /** An account's name for the list (the form's account list holds every account). */
  const accountName = (id?: string) => {
    const a = accounts.find((x: { id: string }) => x.id === id);
    return a ? a.name : '—';
  };

  return (
    <div>
      <PageHeader title="Expenses" action={<button onClick={() => setShowForm(!showForm)} className="btn btn-primary">+ New Expense</button>} />

      {error && <div className="mb-4 px-4 py-2.5 bg-red-50 border border-red-200 text-red-700 text-sm rounded-lg">{error}</div>}

      {showForm && (
        <div className="card mb-5">
          <h3 className="text-sm font-semibold text-gray-700 mb-3">New Expense</h3>
          <form onSubmit={submit} className="space-y-3">
            <div className="form-grid" style={{ gridTemplateColumns: '1fr 2fr 1fr' }}>
              <label className="block"><span className="text-xs font-medium text-gray-500">Date</span>
                <input required type="date" value={form.date} onChange={(e) => setForm({ ...form, date: e.target.value })} aria-label="Date" /></label>
              <label className="block"><span className="text-xs font-medium text-gray-500">What was it for?</span>
                <input required placeholder="Description" value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} /></label>
              <label className="block"><span className="text-xs font-medium text-gray-500">Amount paid{taxCodes.length ? ' (including any tax)' : ''}</span>
                <input required type="number" min="0.01" step="0.01" placeholder="Amount" value={form.amount} onChange={(e) => setForm({ ...form, amount: e.target.value })} /></label>
            </div>
            <div className="form-grid" style={{ gridTemplateColumns: taxCodes.length ? '1fr 1fr 1fr' : '1fr 1fr' }}>
              <label className="block"><span className="text-xs font-medium text-gray-500">Expense account</span>
                <select required value={form.expenseAccountId} onChange={(e) => setForm({ ...form, expenseAccountId: e.target.value })}>
                  <option value="">Expense Account</option>
                  {expenseAccounts.map((a) => <option key={a.id} value={a.id}>{a.code} – {a.name}</option>)}
                </select></label>
              <label className="block"><span className="text-xs font-medium text-gray-500">Paid from</span>
                <select required value={form.paymentAccountId} onChange={(e) => setForm({ ...form, paymentAccountId: e.target.value })}>
                  <option value="">Paid From (Bank / Cash)</option>
                  {assetAccounts.map((a) => <option key={a.id} value={a.id}>{a.code} – {a.name}</option>)}
                </select></label>
              {taxCodes.length > 0 && (
                <label className="block"><span className="text-xs font-medium text-gray-500">Tax</span>
                  <select value={form.taxCodeId} onChange={(e) => setForm({ ...form, taxCodeId: e.target.value })} aria-label="Tax">
                    <option value="">No tax</option>
                    {lineCodes(taxCodes).map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
                  </select></label>
              )}
            </div>
            {chosenTax && Number(form.amount) > 0 && (
              <p className="text-xs text-gray-600">
                {/* N1: US sales tax paid is part of the cost (D79); VAT / GST is claimed back. */}
                The amount includes {chosenTax.name}: {fmt(taxInGross(Number(form.amount), chosenTax))} tax,{' '}
                {chosenTax.purchaseTaxRecoverable === false ? 'which stays in the cost of this expense.' : 'claimed back through the tax account.'}
              </p>
            )}
            <input placeholder="Receipt URL (optional)" value={form.receiptUrl} onChange={(e) => setForm({ ...form, receiptUrl: e.target.value })} />
            <div className="flex gap-2">
              <button type="submit" className="btn btn-primary">Save</button>
              <button type="button" onClick={() => setShowForm(false)} className="btn btn-secondary">Cancel</button>
            </div>
          </form>
        </div>
      )}

      <Table data={rows} loading={!loaded}
        empty={{ title: 'No expenses yet', text: 'Record money you spent straight away — rent, fuel, office supplies. For a supplier bill you pay later, use Bills.', action: { label: '+ New Expense', onClick: () => setShowForm(true) } }}
        columns={[
        { header: '#',           accessor: (r) => <TxnLink entryId={(r as { journalEntryId?: string }).journalEntryId}>{r.expenseNumber}</TxnLink> },
        { header: 'Date',        accessor: 'date' },
        { header: 'Description', accessor: 'description' },
        { header: 'Account',     accessor: (r) => <span className="text-gray-700">{accountName(r.expenseAccountId)}</span> },
        { header: 'Paid from',   className: 'text-left', accessor: (r) => <span className="text-gray-700">{accountName(r.paymentAccountId)}</span> },
        { header: 'Amount',      accessor: (r) => fmt(r.amount) },
        { header: 'Status',      accessor: (r) => <StatusBadge status={r.status} label={r.status.charAt(0) + r.status.slice(1).toLowerCase()} /> },
        { header: '',            accessor: (r) => (
          <ActionMenu items={[
            ...(r.status === 'DRAFT' ? [{ label: 'Post', onSelect: () => action(r.id, 'post') }] : []),
            ...(r.status === 'POSTED' ? [{ label: 'Void', onSelect: () => action(r.id, 'void', r.expenseNumber, r.date), danger: true }] : []),
          ]} />
        )},
      ]} />
      <Pagination page={page} totalPages={totalPages} total={total} limit={limit} onPage={(p) => { setPage(p); load(p); }} />
    </div>
  );
}
