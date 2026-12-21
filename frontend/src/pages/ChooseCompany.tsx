import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Building2, ChevronRight } from 'lucide-react';
import AuthShell from '../components/AuthShell';
import { useAuth } from '../contexts/AuthContext';
import { errMsg } from '../api/client';
import { listCompanies, openCompany, type Company } from '../lib/companies';

/** D95: after signing in, someone who works in several companies picks the one to open. */
export default function ChooseCompany() {
  const { logout } = useAuth();
  const navigate = useNavigate();
  const [companies, setCompanies] = useState<Company[] | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    listCompanies()
      .then((list) => {
        // Only one company: nothing to choose.
        if (list.length <= 1) navigate('/', { replace: true });
        else setCompanies(list);
      })
      .catch((e) => setError(errMsg(e, 'Could not load your companies')));
  }, [navigate]);

  const choose = async (c: Company) => {
    setError('');
    if (c.current) {
      navigate('/', { replace: true });
      return;
    }
    setOpening(c.id);
    try {
      await openCompany(c.id);
    } catch (e) {
      setError(errMsg(e, 'Could not open that company'));
      setOpening(null);
    }
  };

  return (
    <AuthShell>
      <div className="mb-4">
        <h1 className="text-lg font-semibold text-gray-900">Choose a company</h1>
        <p className="text-sm text-gray-500 mt-1">You work in more than one company. Which one do you want to open?</p>
      </div>
      {!companies && !error && <p className="text-sm text-gray-500">Loading…</p>}
      {companies && (
        <ul className="space-y-2" data-testid="company-choices">
          {companies.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => choose(c)}
                disabled={opening !== null}
                className="w-full flex items-center gap-3 px-3 py-2.5 text-left border border-gray-300 rounded-lg hover:border-orange-400 hover:bg-orange-50 disabled:opacity-60"
              >
                <Building2 size={18} className="text-orange-600 shrink-0" />
                <span className="flex-1 min-w-0">
                  <span className="block text-sm font-medium text-gray-900 truncate">{c.name || 'Company without a name yet'}</span>
                  {c.current && <span className="block text-[11px] text-gray-500">Opened last time</span>}
                </span>
                {opening === c.id ? (
                  <span className="w-3.5 h-3.5 border-2 border-orange-500 border-t-transparent rounded-full animate-spin" />
                ) : (
                  <ChevronRight size={16} className="text-gray-400" />
                )}
              </button>
            </li>
          ))}
        </ul>
      )}
      {error && <p className="mt-3 text-xs text-red-600 bg-red-50 px-3 py-2 rounded-lg">{error}</p>}
      <button
        type="button"
        onClick={() => {
          logout();
          navigate('/login', { replace: true });
        }}
        className="mt-4 text-xs text-gray-500 hover:underline"
      >
        Sign out
      </button>
    </AuthShell>
  );
}
