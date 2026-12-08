import { useCallback, useEffect, useState } from 'react';
import { CheckCircle2, Cpu, Download, ShieldCheck, Sparkles, TriangleAlert, WifiOff } from 'lucide-react';
import Dialog from './Dialog';
import api, { errMsg } from '../../api/client';
import { formatSize, type AssistantStatus } from '../../lib/assistant';

/**
 * D86: introduces the assistant and installs its model, with the person's consent.
 * `intro` is shown once after installing (first sign-in of an Administrator); `install` when
 * Ask AI is clicked before the model is there. Nothing is downloaded until they agree.
 */
export default function AiSetupDialog({
  mode,
  initial,
  onClose,
  onChanged,
  onReady,
}: {
  mode: 'intro' | 'install';
  initial: AssistantStatus;
  onClose: () => void;
  /** The status changed (turned on / off, downloaded). */
  onChanged: (s: AssistantStatus) => void;
  /** The model is installed and the person wants to start. */
  onReady: () => void;
}) {
  const [status, setStatus] = useState(initial);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async () => {
    const { data } = await api.get<AssistantStatus>('/assistant');
    setStatus(data);
    onChanged(data);
    return data;
  }, [onChanged]);

  // While downloading, the progress is read every second.
  useEffect(() => {
    if (!status.download) return;
    const t = window.setInterval(() => { reload().catch(() => {}); }, 1000);
    return () => window.clearInterval(t);
  }, [status.download, reload]);

  const turnOnAndInstall = async () => {
    setBusy(true);
    setError('');
    try {
      await api.put('/assistant/preference', { enabled: true });
      if (!status.installed) await api.post('/assistant/model/download');
      await reload();
    } catch (err) {
      setError(errMsg(err, 'Could not start the download'));
    } finally {
      setBusy(false);
    }
  };

  const turnOff = async () => {
    setBusy(true);
    try {
      await api.put('/assistant/preference', { enabled: false });
      await reload();
      onClose();
    } catch (err) {
      setError(errMsg(err, 'Could not save the choice'));
      setBusy(false);
    }
  };

  const pct = status.download ? Math.floor((status.download.received / status.download.total) * 100) : 0;
  const ready = status.installed && !status.download && status.enabled !== false;
  const pc = status.pc;
  const fit = pc?.fits ?? 'minimum';
  const yourPc = pc
    ? [
        `${pc.threads} processor threads`,
        pc.memoryGb != null ? `${pc.memoryGb} GB memory` : null,
        pc.freeDiskGb != null ? `${pc.freeDiskGb} GB free disk` : null,
        pc.avx2 === false ? 'no AVX2' : null,
      ].filter(Boolean).join(' · ')
    : 'Could not be checked';

  const buttons = ready ? (
    <>
      <button type="button" className="btn btn-primary" onClick={onReady} data-testid="ai-setup-start">Open Ask Tabby</button>
      <button type="button" className="btn btn-secondary" onClick={onClose}>Close</button>
    </>
  ) : status.download ? (
    <>
      <button type="button" className="btn btn-secondary" onClick={() => api.post('/assistant/model/cancel').then(reload).catch(() => {})}>
        Cancel download
      </button>
      <button type="button" className="btn btn-secondary" onClick={onClose}>Continue in the background</button>
    </>
  ) : !status.canManage ? (
    <button type="button" className="btn btn-primary" onClick={onClose}>OK</button>
  ) : (
    <>
      <button type="button" className="btn btn-primary" disabled={busy} onClick={turnOnAndInstall} data-testid="ai-setup-install">
        <Download size={14} className="inline -mt-0.5 mr-1" />
        {status.installed ? 'Turn on' : `Turn on and download (${formatSize(status.sizeBytes)})`}
      </button>
      <button type="button" className="btn btn-secondary" disabled={busy} onClick={onClose}>{mode === 'intro' ? 'Later' : 'Cancel'}</button>
      <button type="button" className="btn btn-secondary" disabled={busy} onClick={turnOff} data-testid="ai-setup-no">No, don't use AI</button>
    </>
  );

  return (
    <Dialog
      title={mode === 'intro' ? 'New in Tabrix: Ask Tabby, the AI assistant (experimental)' : 'Install Ask Tabby?'}
      onClose={onClose}
      width={620}
      buttons={buttons}
    >
      <div className="text-sm text-gray-700 space-y-4" data-testid="ai-setup-dialog">
        <div className="flex gap-3">
          <Sparkles className="text-orange-500 shrink-0 mt-0.5" size={20} />
          <div>
            <p className="font-medium text-gray-900">Ask questions about your books in plain words.</p>
            <p className="mt-1 text-gray-600">
              For example "Who owes us money?", "What was our profit last month?" or "Add a customer Silva Stores".
              It answers from your own figures and shows them in a table. It never posts, pays or deletes anything:
              new customers and vendors are saved only when you click Add.
            </p>
          </div>
        </div>

        <div className="grid gap-2" style={{ gridTemplateColumns: '1fr 1fr' }}>
          <p className="flex gap-2 text-xs text-gray-600"><WifiOff size={15} className="shrink-0 text-gray-500" /> Runs on this PC, offline. Your questions and books never leave the computer.</p>
          <p className="flex gap-2 text-xs text-gray-600"><ShieldCheck size={15} className="shrink-0 text-gray-500" /> Internet is needed only once, to download the AI model ({status.model}, {formatSize(status.sizeBytes)}).</p>
        </div>

        <table className="w-full text-xs border border-gray-200 rounded">
          <tbody>
            <tr className="border-b border-gray-100">
              <td className="px-3 py-2 font-medium text-gray-600 w-32">Minimum</td>
              <td className="px-3 py-2">{status.specs?.minimum} <span className="text-gray-500">(works, answers are slower)</span></td>
            </tr>
            <tr className="border-b border-gray-100">
              <td className="px-3 py-2 font-medium text-gray-600">Recommended</td>
              <td className="px-3 py-2">{status.specs?.recommended} <span className="text-gray-500">(smooth)</span></td>
            </tr>
            <tr>
              <td className="px-3 py-2 font-medium text-gray-600"><Cpu size={13} className="inline -mt-0.5 mr-1" />This PC</td>
              <td className="px-3 py-2" data-testid="ai-setup-pc">
                {yourPc}
                <span className={`ml-2 inline-flex items-center gap-1 font-medium ${fit === 'recommended' ? 'text-green-700' : fit === 'minimum' ? 'text-amber-700' : 'text-red-700'}`}>
                  {fit === 'recommended' ? <><CheckCircle2 size={13} /> Recommended</> : fit === 'minimum' ? <><TriangleAlert size={13} /> Minimum: answers will be slower</> : <><TriangleAlert size={13} /> Below the minimum: the AI may be very slow</>}
                </span>
              </td>
            </tr>
          </tbody>
        </table>

        {status.download && (
          <div>
            <p className="text-xs text-gray-600 mb-1">Downloading… {pct}% ({formatSize(status.download.received)} of {formatSize(status.download.total)})</p>
            <div className="h-2 bg-gray-100 rounded overflow-hidden"><div className="h-full bg-orange-500 transition-all" style={{ width: `${pct}%` }} /></div>
          </div>
        )}
        {ready && (
          <p className="flex items-center gap-2 text-green-700 font-medium" data-testid="ai-setup-ready">
            <CheckCircle2 size={16} /> Ask Tabby is ready. Open it any time with Ask Tabby on the toolbar (Ctrl+K).
          </p>
        )}
        {status.lastError && !status.download && <p className="text-xs text-red-600">{status.lastError}</p>}
        {error && <p className="text-xs text-red-600">{error}</p>}
        {!status.canManage && !ready && (
          <p className="text-xs text-gray-600 bg-gray-50 px-3 py-2 rounded">An administrator on the main PC can turn the assistant on and download it.</p>
        )}
        {status.canManage && !ready && !status.download && (
          <p className="text-xs text-gray-500">You can change this later under Settings → AI. This feature is experimental.</p>
        )}
      </div>
    </Dialog>
  );
}
