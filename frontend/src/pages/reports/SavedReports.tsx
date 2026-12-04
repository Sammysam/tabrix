import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { errMsg } from '../../api/client';
import PageHeader from '../../components/PageHeader';
import { useAuth } from '../../contexts/AuthContext';
import { askConfirm } from '../../lib/confirm';
import { fmtDate } from '../../lib/region';
import { deleteSavedReport, describe, listSavedReports, type SavedReport } from '../../lib/savedReports';
import { toast } from '../../lib/toast';

/** D88: Reports → Saved Reports. Each opens its report on its dates with today's figures. */
export default function SavedReports() {
  const { user } = useAuth();
  const [items, setItems] = useState<SavedReport[] | null>(null);
  const [error, setError] = useState('');
  const load = () => listSavedReports().then(setItems).then(() => setError('')).catch((e) => setError(errMsg(e, 'Could not load the saved reports')));
  useEffect(() => { load(); }, []);

  const isAdmin = user?.role === 'Admin';
  const remove = async (r: SavedReport) => {
    if (!(await askConfirm(`Delete the saved report "${r.name}"? The report itself and the books are not changed.`, { title: 'Delete saved report', confirmLabel: 'Delete', danger: true }))) return;
    try {
      await deleteSavedReport(r.id);
      toast(`Deleted "${r.name}"`);
      load();
    } catch (e) {
      toast(errMsg(e, 'Could not delete the saved report'), 'error');
    }
  };

  return (
    <div>
      <PageHeader title="Saved Reports" subtitle="Reports saved from the report screens or the AI assistant. Opening one shows the figures as they are today, for the dates it was saved with." />
      {error && <p className="text-sm text-red-600 mb-2">{error}</p>}
      {items && items.length === 0 && (
        <p className="text-sm text-gray-600">
          No saved reports yet. Open a report (for example <Link className="report-link" to="/reports/profit-loss">Profit &amp; Loss</Link>),
          choose its dates and click <strong>Save report</strong> — or click <strong>Save</strong> under an answer in the AI assistant.
        </p>
      )}
      {items && items.length > 0 && (
        <table className="report-table" data-testid="saved-reports">
          <thead>
            <tr>
              <th>Name</th>
              <th>Report</th>
              <th>Dates</th>
              <th>Saved by</th>
              <th>Saved on</th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {items.map((r) => {
              const { report, period } = describe(r.path);
              return (
                <tr key={r.id}>
                  <td><Link to={r.path} className="report-link">{r.name}</Link></td>
                  <td>{report}</td>
                  <td>{period}</td>
                  <td>{r.createdBy ?? ''}</td>
                  <td data-value={r.createdAt.slice(0, 10)}>{fmtDate(r.createdAt.slice(0, 10))}</td>
                  <td className="whitespace-nowrap">
                    <Link to={r.path} className="btn btn-primary !py-0.5 !px-2 text-xs">Open</Link>
                    {(isAdmin || r.createdById === user?.id) && (
                      <button type="button" onClick={() => remove(r)} className="btn btn-secondary !py-0.5 !px-2 text-xs ml-2">Delete</button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
