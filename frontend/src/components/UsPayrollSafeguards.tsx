import { useEffect, useState } from 'react';
import api, { errMsg } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { todayIso } from '../lib/region';
import { useSafeguards, type Safeguards } from '../lib/usSafeguards';

/**
 * D85: from 1 December, warns while next year's federal tables aren't in this version; during a
 * year without tables, says pay runs are refused.
 */
export function UsYearBanner({ taxYears }: { taxYears: number[] | undefined }) {
  if (!taxYears) return null;
  const today = todayIso();
  const year = Number(today.slice(0, 4));
  if (!taxYears.includes(year)) {
    return (
      <div className="card mb-4 border-red-300 bg-red-50 text-sm text-red-800" role="alert" data-testid="us-year-banner">
        This version of Tabrix has no {year} US payroll tax tables. Pay runs dated {year} are refused until you
        update Tabrix.
      </div>
    );
  }
  if (today.slice(5) >= '12-01' && !taxYears.includes(year + 1)) {
    return (
      <div className="card mb-4 border-amber-300 bg-amber-50 text-sm text-amber-900" role="status" data-testid="us-year-banner">
        Tabrix doesn't have the {year + 1} US payroll tax tables yet. Pay runs dated {year + 1} will be refused
        until you install the update that adds them.
      </div>
    );
  }
  return null;
}

/** The banner for screens that don't load the US settings themselves. */
export function UsYearBannerLoaded() {
  const [years, setYears] = useState<number[] | undefined>();
  useEffect(() => {
    api.get<{ taxYears: number[] }>('/payroll/us/settings').then((r) => setYears(r.data.taxYears)).catch(() => {});
  }, []);
  return <UsYearBanner taxYears={years} />;
}

const when = (iso: string) => iso.slice(0, 10);

/**
 * D85: "Before you run payroll" — the yearly notice an Administrator accepts, and the figures the
 * company confirms against its own notices before a pay run using them can post.
 */
export function UsPayrollSafeguards({ year }: { year: number }) {
  const { user } = useAuth();
  const isAdmin = user?.role === 'Admin';
  const { data, error, load } = useSafeguards();
  const [ticked, setTicked] = useState(false);
  const [busy, setBusy] = useState('');
  const [actionError, setActionError] = useState('');

  if (error) return <div className="card mb-4 text-sm text-red-600">{error}</div>;
  if (!data) return null;

  const accepted = data.accepted[String(year)];
  const open = data.needed.filter((n) => n.year === year && !n.confirmed);
  const done = data.needed.filter((n) => n.year === year && n.confirmed);
  if (accepted && open.length === 0 && done.length === 0) {
    return (
      <p className="text-xs text-gray-500 mb-4" data-testid="us-notice-accepted">
        US payroll notice for {year} accepted by {accepted.username} on {when(accepted.acceptedAt)}.
      </p>
    );
  }

  const accept = async () => {
    setBusy('notice');
    setActionError('');
    try {
      await api.post(`/payroll/us/acknowledgement/${year}`);
      await load();
    } catch (err) {
      setActionError(errMsg(err, 'Could not record the acceptance'));
    } finally {
      setBusy('');
    }
  };

  const confirm = async (kind: string, code: string) => {
    setBusy(`${kind}:${code}`);
    setActionError('');
    try {
      await api.post(`/payroll/us/confirmations/${kind}/${encodeURIComponent(code)}/${year}`);
      await load();
    } catch (err) {
      setActionError(errMsg(err, 'Could not record the confirmation'));
    } finally {
      setBusy('');
    }
  };

  const what = (n: Safeguards['needed'][number]) =>
    n.kind === 'suta'
      ? n.reason === 'unverified'
        ? `${n.name}: unemployment rate and wage base. Tabrix's built-in figures for this state could not be checked against the state's own page.`
        : `${n.name}: your ${n.year} unemployment rate and wage base (they change every year).`
      : n.reason === 'unverified'
        ? `${n.name}: Tabrix's built-in rates are marked "to be checked".`
        : `${n.name}: your ${n.year} local tax rates.`;

  return (
    <div className="card mb-5" data-testid="us-safeguards">
      <h3 className="text-sm font-semibold text-gray-700 mb-2">Before you run payroll ({year})</h3>

      {accepted ? (
        <p className="text-xs text-gray-500 mb-3">
          Notice accepted by {accepted.username} on {when(accepted.acceptedAt)}.
        </p>
      ) : (
        <div className="mb-4">
          <div className="text-sm text-gray-700 whitespace-pre-line border rounded p-3 bg-gray-50 mb-2" data-testid="us-notice-text">
            {data.notice.text}
          </div>
          {isAdmin ? (
            <div className="flex flex-wrap items-center gap-3">
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={ticked} onChange={(e) => setTicked(e.target.checked)} />
                I have read this and accept it for {year}
              </label>
              <button className="btn btn-primary" disabled={!ticked || busy === 'notice'} onClick={accept}>
                {busy === 'notice' ? 'Saving…' : 'Accept'}
              </button>
            </div>
          ) : (
            <p className="text-sm text-amber-700">An administrator must accept this notice before {year} pay runs can be made.</p>
          )}
        </div>
      )}

      {open.length > 0 && (
        <div className="mb-2">
          <p className="text-xs font-semibold text-amber-800 mb-1">
            Check these against your own notices. A pay run that uses them can't be posted until they are confirmed.
          </p>
          <ul className="space-y-1">
            {open.map((n) => (
              <li key={`${n.kind}:${n.code}`} className="flex flex-wrap items-center gap-2 text-sm text-amber-900">
                <span>⚠ {what(n)}</span>
                <button
                  className="btn btn-secondary text-xs"
                  disabled={busy === `${n.kind}:${n.code}`}
                  onClick={() => confirm(n.kind, n.code)}
                >
                  I checked it against my {n.kind === 'suta' ? 'state' : 'local'} notice
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {done.length > 0 && (
        <ul className="text-xs text-gray-500 space-y-0.5">
          {done.map((n) => (
            <li key={`${n.kind}:${n.code}`}>
              ✓ {n.name} ({n.kind === 'suta' ? 'unemployment' : 'local tax'}) confirmed by {n.confirmed!.username} on{' '}
              {when(n.confirmed!.confirmedAt)}
            </li>
          ))}
        </ul>
      )}
      {actionError && <p className="text-sm text-red-600 mt-2">{actionError}</p>}
    </div>
  );
}

/** D85: the short notice at the foot of every US tax form screen. */
export function FormsFootNotice() {
  return (
    <p className="text-xs text-gray-500 mt-6 border-t pt-3" data-testid="forms-foot-notice">
      Figures for your filing — check before you file. Tabrix does not file returns or pay taxes for you.
    </p>
  );
}
