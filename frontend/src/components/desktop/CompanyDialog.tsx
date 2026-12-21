import { useEffect, useState, type FormEvent } from 'react';
import { Building2, Check } from 'lucide-react';
import Dialog from './Dialog';
import { errMsg } from '../../api/client';
import { addCompany, listCompanies, openCompany, type Company } from '../../lib/companies';

/**
 * D95: the companies the signed-in person works in, to open another one; an Administrator can
 * also add a company here (it gets its own books and opens in the setup wizard).
 */
export default function CompanyDialog({ canAdd, adding: startAdding = false, onClose }: {
  canAdd: boolean;
  /** Open straight on "Add a company". */
  adding?: boolean;
  onClose: () => void;
}) {
  const [companies, setCompanies] = useState<Company[] | null>(null);
  const [adding, setAdding] = useState(startAdding && canAdd);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    listCompanies().then(setCompanies).catch((e) => setError(errMsg(e, 'Could not load your companies')));
  }, []);

  const open = async (c: Company) => {
    if (c.current) return onClose();
    setBusy(true);
    setError('');
    try {
      await openCompany(c.id);
    } catch (e) {
      setError(errMsg(e, 'Could not open that company'));
      setBusy(false);
    }
  };

  const add = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!name.trim()) {
      setError("Enter the new company's name");
      return;
    }
    setBusy(true);
    setError('');
    try {
      await addCompany(name.trim());
    } catch (err) {
      setError(errMsg(err, 'Could not add the company'));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={adding ? 'Add a company' : 'Companies'}
      onClose={onClose}
      width={440}
      buttons={
        adding ? (
          <>
            <button type="button" className="btn btn-primary" disabled={busy} onClick={() => add()}>
              {busy ? 'Adding…' : 'Add and set it up'}
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => (startAdding ? onClose() : setAdding(false))}>
              Cancel
            </button>
          </>
        ) : (
          <>
            {canAdd && (
              <button type="button" className="btn btn-secondary" onClick={() => { setError(''); setAdding(true); }}>
                + Add a company…
              </button>
            )}
            <button type="button" className="btn btn-primary" onClick={onClose}>Close</button>
          </>
        )
      }
    >
      {adding ? (
        <form onSubmit={add} className="space-y-3">
          <p className="text-sm text-gray-600">
            The new company gets its own books, separate from your other companies. You will be its
            administrator, and its setup opens next (address, country and currency, backups).
          </p>
          <label className="block text-xs font-medium text-gray-600">
            Company name
            <input
              autoFocus
              className="mt-1 w-full"
              value={name}
              maxLength={200}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Example Trading LLC"
            />
          </label>
        </form>
      ) : (
        <>
          <p className="text-sm text-gray-600 mb-3">The companies you work in. Open another one to switch to its books.</p>
          {!companies && !error && <p className="text-sm text-gray-500">Loading…</p>}
          <ul className="space-y-1.5" data-testid="company-list">
            {companies?.map((c) => (
              <li key={c.id}>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => open(c)}
                  className={`w-full flex items-center gap-2.5 px-3 py-2 text-left text-sm border rounded ${
                    c.current ? 'border-orange-300 bg-orange-50' : 'border-gray-300 hover:border-orange-400 hover:bg-orange-50'
                  }`}
                >
                  <Building2 size={16} className="text-orange-600 shrink-0" />
                  <span className="flex-1 truncate">{c.name || 'Company without a name yet'}</span>
                  {c.current ? (
                    <span className="flex items-center gap-1 text-[11px] text-orange-700"><Check size={12} /> Open now</span>
                  ) : (
                    <span className="text-[11px] text-gray-500">Open</span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {error && <p className="mt-3 text-xs text-red-600 bg-red-50 px-3 py-2 rounded">{error}</p>}
    </Dialog>
  );
}
