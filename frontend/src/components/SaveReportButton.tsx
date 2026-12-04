import { useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import { Bookmark } from 'lucide-react';
import { errMsg } from '../api/client';
import { defaultName, saveReport } from '../lib/savedReports';
import { toast } from '../lib/toast';

/** D88: "Save report" — keeps this report and its dates under Reports → Saved Reports. */
export default function SaveReportButton({ path, small = false }: { path: string; small?: boolean }) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(false);

  const start = () => {
    setName(defaultName(path));
    setError('');
    setSaved(false);
    setOpen(true);
  };
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    e.stopPropagation(); // Ctrl+S / Enter here must not submit the screen's own form
    if (!name.trim()) return setError('Give the report a name');
    setBusy(true);
    try {
      await saveReport(name.trim(), path);
      setOpen(false);
      setSaved(true);
      toast(`Saved "${name.trim()}" — find it under Reports → Saved Reports`);
    } catch (err) {
      setError(errMsg(err, 'Could not save the report'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <span className="relative inline-block">
      <button
        type="button"
        onClick={open ? () => setOpen(false) : start}
        className={small ? 'desk-assistant-card-export' : 'btn btn-secondary'}
        title="Keep this report and its dates under Reports → Saved Reports"
        data-testid="save-report"
      >
        <Bookmark size={small ? 12 : 14} aria-hidden="true" className="inline -mt-0.5" /> Save{small ? '' : ' report'}
      </button>
      {saved && !small && <Link to="/reports/saved" className="ml-2 text-xs report-link">Saved Reports</Link>}
      {open && (
        <form
          onSubmit={submit}
          className="absolute right-0 z-30 mt-1 w-72 rounded border border-gray-300 bg-white p-3 shadow-lg text-left"
          data-testid="save-report-form"
        >
          <label className="block text-xs font-medium text-gray-700" htmlFor="save-report-name">Name</label>
          <input
            id="save-report-name"
            autoFocus
            value={name}
            maxLength={100}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); setOpen(false); } }}
            className="mt-1 w-full text-sm"
          />
          <p className="mt-1 text-[11px] text-gray-500">Opens with the figures as they are on the day you open it.</p>
          {error && <p className="mt-1 text-xs text-red-600">{error}</p>}
          <div className="mt-2 flex justify-end gap-2">
            <button type="button" className="btn btn-secondary" onClick={() => setOpen(false)}>Cancel</button>
            <button type="submit" className="btn btn-primary" disabled={busy}>{busy ? 'Saving…' : 'Save'}</button>
          </div>
        </form>
      )}
    </span>
  );
}
