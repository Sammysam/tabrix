import { useEffect, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import api from '../api/client';
import PageHeader from '../components/PageHeader';
import { useCommand } from '../lib/commands';
import Table from '../components/Table';
import ActionMenu from '../components/ActionMenu';
import { useOpenBalances } from '../lib/openBalances';
import { money } from '../lib/money';
import { toast } from '../lib/toast';
import { askConfirm } from '../lib/confirm';
import { useAuth } from '../contexts/AuthContext';

interface Customer { id: string; name: string; email: string; phone: string; address: string }

export default function Customers() {
  const [rows, setRows] = useState<Customer[]>([]);
  // What each one still owes / is owed (from the ageing report).
  const balances = useOpenBalances('AR');
  const navigate = useNavigate();
  const { hasPermission } = useAuth();
  const [showForm, setShowForm] = useState(false);
  // Ctrl+N / Esc and the toolbar, via the desktop shell.
  useCommand('new', () => setShowForm(true));
  useCommand('close', () => setShowForm(false));
  const [form, setForm] = useState({ name: '', email: '', phone: '', address: '' });
  // The customer being edited (null = adding a new one).
  const [editingId, setEditingId] = useState<string | null>(null);

  const [loaded, setLoaded] = useState(false);
  const load = () => api.get('/customers').then((r) => setRows(r.data)).finally(() => setLoaded(true));
  useEffect(() => { load(); }, []);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (editingId) {
      const id = editingId;
      await api.patch(`/customers/${id}`, form);
      toast(`${form.name} saved`, 'success', [{ label: 'Open', onClick: () => navigate(`/customers/${id}`) }]);
    } else {
      const { data } = await api.post('/customers', form);
      toast(`${form.name} added`, 'success', data?.id ? [{ label: 'Open', onClick: () => navigate(`/customers/${data.id}`) }] : undefined);
    }
    setShowForm(false);
    setEditingId(null);
    setForm({ name: '', email: '', phone: '', address: '' });
    load();
  };

  const remove = async (row: Customer) => {
    if (!(await askConfirm(`Delete customer "${row.name}"? This cannot be undone.`))) return;
    try {
      await api.delete(`/customers/${row.id}`);
      load();
    } catch (err: any) {
      toast(err?.response?.data?.message ?? 'Failed to delete customer');
    }
  };

  return (
    <div>
      <PageHeader
        title="Customers"
        action={<button onClick={() => setShowForm(!showForm)} className="btn btn-primary">+ New Customer</button>}
      />

      {showForm && (
        <div className="card mb-5">
          {/* D76: a heading and visible labels, so a filled form still says what each box is. */}
          <h3 className="text-sm font-semibold text-gray-800 mb-2">{editingId ? `Edit ${form.name || 'customer'}` : 'New customer'}</h3>
          <form onSubmit={submit} className="form-grid" style={{ gridTemplateColumns: '1fr 1fr' }}>
            <label className="text-xs font-medium text-gray-600">Name
              <input className="mt-1 w-full" required placeholder="Full Name" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} />
            </label>
            <label className="text-xs font-medium text-gray-600">Email (optional)
              <input className="mt-1 w-full" type="email" placeholder="Email" value={form.email} onChange={(e) => setForm({ ...form, email: e.target.value })} />
            </label>
            <label className="text-xs font-medium text-gray-600">Phone (optional)
              <input className="mt-1 w-full" placeholder="Phone" value={form.phone} onChange={(e) => setForm({ ...form, phone: e.target.value })} />
            </label>
            <label className="text-xs font-medium text-gray-600">Address (optional)
              <input className="mt-1 w-full" placeholder="Address" value={form.address} onChange={(e) => setForm({ ...form, address: e.target.value })} />
            </label>
            <div className="flex gap-2" style={{ gridColumn: '1 / -1' }}>
              <button type="submit" className="btn btn-primary">Save</button>
              <button type="button" onClick={() => { setShowForm(false); setEditingId(null); setForm({ name: '', email: '', phone: '', address: '' }); }} className="btn btn-secondary">Cancel</button>
            </div>
          </form>
        </div>
      )}

      <Table data={rows} loading={!loaded}
        empty={{ title: 'No customers yet', text: 'Add the people and businesses you sell to. Each one gets a page with what they owe, their invoices and a statement.', action: { label: '+ New Customer', onClick: () => setShowForm(true) } }}
        columns={[
        { header: 'Name',    accessor: (r) => <Link to={`/customers/${r.id}`} className="font-medium text-[#1b1b1b] hover:text-orange-700 hover:underline">{r.name}</Link> },
        { header: 'Email',   accessor: (r) => r.email   || '—' },
        { header: 'Phone',   accessor: (r) => r.phone   || '—' },
        { header: 'Address', accessor: (r) => r.address || '—' },
        ...(balances ? [
          { header: 'Open balance', accessor: (r: Customer) => { const b = balances.get(r.name); return b && b.open !== 0 ? money(b.open) : '—'; } },
          { header: 'Overdue', className: 'text-right tabular-nums', accessor: (r: Customer) => {
            const b = balances.get(r.name);
            return b && b.overdue > 0 ? <span className="text-red-600 font-medium">{money(b.overdue)}</span> : '—';
          } },
        ] : []),
        { header: '', accessor: (r) => (
          <ActionMenu items={[
            ...(hasPermission('invoices') ? [{ label: 'Statement', onSelect: () => navigate(`/customers/${r.id}/statement`) }] : []),
            { label: 'Edit', onSelect: () => { setForm({ name: r.name ?? '', email: r.email ?? '', phone: r.phone ?? '', address: r.address ?? '' }); setEditingId(r.id); setShowForm(true); window.scrollTo(0, 0); } },
            { label: 'Delete', onSelect: () => remove(r), danger: true },
          ]} />
        )},
      ]} />
    </div>
  );
}
