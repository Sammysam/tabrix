import { useCallback, useEffect, useState } from 'react';
import api, { errMsg } from '../../api/client';
import ConfirmDialog from '../ConfirmDialog';
import { formatSize, type AssistantStatus, type DownloadSource } from '../../lib/assistant';
import ModelChoice from '../desktop/ModelChoice';
import SourceChoice from '../desktop/SourceChoice';
import { toast } from '../../lib/toast';

/** D86: Settings → AI. Downloads or removes the assistant's model; D94: chooses between the two models. */
export default function AiPanel() {
  const [status, setStatus] = useState<AssistantStatus | null>(null);
  const [error, setError] = useState('');
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [working, setWorking] = useState(false);
  const [pickedSource, setSource] = useState<DownloadSource>('huggingface');

  const load = useCallback(() => {
    api.get('/assistant')
      .then((r) => { setStatus(r.data); setError(''); })
      .catch((err) => setError(errMsg(err, 'Could not read the AI status')));
  }, []);

  useEffect(load, [load]);
  // While the model downloads, the progress is read every second.
  useEffect(() => {
    if (!status?.download) return;
    const t = window.setInterval(load, 1000);
    return () => window.clearInterval(t);
  }, [status?.download, load]);

  const act = async (fn: () => Promise<unknown>, done?: string) => {
    setWorking(true);
    setError('');
    try {
      await fn();
      if (done) toast(done);
    } catch (err) {
      setError(errMsg(err, 'That did not work'));
    } finally {
      setWorking(false);
      load();
    }
  };

  if (!status) return error ? <p className="text-sm text-red-600">{error}</p> : <p className="text-sm text-gray-500">Loading…</p>;
  const current = status.models.find((m) => m.id === status.modelId);
  const source: DownloadSource = (current?.sources ?? ['huggingface']).includes(pickedSource) ? pickedSource : 'huggingface';
  const pct = status.download ? Math.floor((status.download.received / status.download.total) * 100) : 0;

  // Not chosen yet but the model is there: the assistant is in use, so it shows as on.
  const on = status.enabled === true || (status.enabled === null && status.installed);
  return (
    <div className="space-y-4">
      <section className="card">
        <div className="flex items-start justify-between gap-4">
          <div>
            <h3 className="text-sm font-semibold text-gray-800">Use Ask Tabby (AI assistant)</h3>
            <p className="text-xs text-gray-500 mt-0.5">
              {status.enabled === false
                ? 'Off: the Ask Tabby button is hidden and nobody can use the assistant. The downloaded model is kept.'
                : on ? 'On: Ask Tabby is on the toolbar (Ctrl+K).' : 'Not chosen yet: Tabrix asks when Ask Tabby is first clicked, and downloads the model if you agree.'}
            </p>
          </div>
          <label className="inline-flex items-center gap-2 text-sm shrink-0">
            <input type="checkbox" role="switch" checked={on} disabled={!status.canManage || working} data-testid="ai-enabled"
              onChange={(e) => act(() => api.put('/assistant/preference', { enabled: e.target.checked }),
                e.target.checked ? 'Ask Tabby turned on.' : 'Ask Tabby turned off.')} />
            {on ? 'On' : 'Off'}
          </label>
        </div>
      </section>

      <section className="card">
        <h3 className="text-sm font-semibold text-gray-800">AI model</h3>
        <p className="text-xs text-gray-500 mt-0.5 mb-4">
          Tabrix's own AI model, trained on Tabrix questions, in two sizes ({status.license} license). It runs on this PC's
          processor: questions and answers never leave the PC. Only the model itself is downloaded once, from Tabrix's
          repository on Hugging Face or from Cloudflare, whichever you choose.
        </p>
        <div className="mb-4">
          <ModelChoice status={status} selected={status.modelId} disabled={!status.canManage || working || !!status.download}
            onSelect={(id) => act(() => api.put('/assistant/model/choose', { id }),
              `${status.models.find((m) => m.id === id)?.name ?? 'Model'} chosen.`)} />
        </div>
        <table className="text-sm mb-4">
          <tbody>
            <tr><td className="pr-6 py-1 text-gray-500">In use</td><td>{status.model}</td></tr>
            <tr>
              <td className="pr-6 py-1 text-gray-500">Status</td>
              <td data-testid="ai-status">
                {status.download ? `Downloading… ${pct}% (${formatSize(status.download.received)} of ${formatSize(status.download.total)})`
                  : status.installed ? (status.loaded ? 'Ready (loaded in memory)' : 'Ready') : 'Not downloaded'}
              </td>
            </tr>
          </tbody>
        </table>

        {status.download && (
          <div className="h-2 bg-gray-100 rounded mb-4 overflow-hidden" aria-hidden>
            <div className="h-full bg-orange-500 transition-all" style={{ width: `${pct}%` }} />
          </div>
        )}

        {status.lastError && <p className="text-sm text-red-600 mb-3">{status.lastError}</p>}
        {error && <p className="text-sm text-red-600 mb-3">{error}</p>}

        {!status.canManage ? (
          <p className="text-sm text-gray-600">Only an administrator on the main PC can choose, download or remove the model.</p>
        ) : status.download ? (
          <button type="button" className="btn btn-secondary" disabled={working}
            onClick={() => act(() => api.post('/assistant/model/cancel'), 'Download cancelled.')}>Cancel download</button>
        ) : status.installed ? (
          <button type="button" className="btn btn-secondary" disabled={working} onClick={() => setConfirmRemove(true)}>Remove {status.model}</button>
        ) : (
          <div className="space-y-3">
            <SourceChoice model={current} value={source} onChange={setSource} disabled={working || status.enabled === false} />
            <button type="button" className="btn btn-primary" disabled={working || status.enabled === false} data-testid="ai-download"
              title={status.enabled === false ? 'Turn the assistant on first' : undefined}
              onClick={() => act(() => api.post('/assistant/model/download', { source }))}>Download {status.model} ({formatSize(status.sizeBytes)})</button>
          </div>
        )}
      </section>

      {status.canManage && (
        <section className="card">
          <h3 className="text-sm font-semibold text-gray-800">Answer ratings</h3>
          <p className="text-xs text-gray-500 mt-0.5 mb-3">
            The thumbs up / down people give answers are saved only on this PC, without user names. Export them to see
            which questions the assistant gets wrong.
          </p>
          <button type="button" className="btn btn-secondary" onClick={async () => {
            try {
              const { data } = await api.get<{ count: number; items: unknown[] }>('/assistant/feedback');
              const blob = new Blob([JSON.stringify(data.items, null, 2)], { type: 'application/json' });
              const a = document.createElement('a');
              a.href = URL.createObjectURL(blob);
              a.download = 'tabrix-ai-ratings.json';
              a.click();
              URL.revokeObjectURL(a.href);
              toast(`${data.count} rating${data.count === 1 ? '' : 's'} exported.`);
            } catch (err) {
              setError(errMsg(err, 'Could not export the ratings'));
            }
          }}>Export ratings</button>
        </section>
      )}

      <section className="card">
        <h3 className="text-sm font-semibold text-gray-800">What it can do now</h3>
        <ul className="text-sm text-gray-700 list-disc pl-5 mt-2 space-y-1">
          <li>Open it with the <b>Ask Tabby</b> button on the toolbar (or Ctrl+K).</li>
          <li>Answers from your books: what customers owe, what you owe, profit and loss, bank balances, bank lines to match. The real figures show in a table under each answer.</li>
          <li>Each person sees only what their role allows (figures need the Reports permission).</li>
          <li>Explains accounting words and how to do things in Tabrix.</li>
          <li>Can prepare a new customer or vendor: it shows a card, and it is saved only when you click Add.</li>
          <li>It never posts, pays, voids or deletes anything.</li>
        </ul>
      </section>

      {confirmRemove && (
        <ConfirmDialog title={`Remove ${status.model}`} confirmLabel="Remove" danger
          onConfirm={() => { setConfirmRemove(false); act(() => api.delete('/assistant/model'), 'AI model removed.'); }}
          onCancel={() => setConfirmRemove(false)}>
          <p>The assistant stops working until the model is downloaded again ({formatSize(status.sizeBytes)}). Your books are not affected.</p>
        </ConfirmDialog>
      )}
    </div>
  );
}
