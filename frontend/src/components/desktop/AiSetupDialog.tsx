import { useCallback, useEffect, useState } from 'react';
import { CheckCircle2, Download, ShieldCheck, Sparkles, WifiOff } from 'lucide-react';
import Dialog from './Dialog';
import api, { errMsg } from '../../api/client';
import { formatSize, type AssistantStatus, type DownloadSource } from '../../lib/assistant';
import ModelChoice from './ModelChoice';
import SourceChoice from './SourceChoice';

/**
 * D86: introduces the assistant and installs its model, with the person's consent.
 * `intro` is shown once after installing (first sign-in of an Administrator); `install` when
 * Ask AI is clicked before the model is there. Nothing is downloaded until they agree.
 * D94: the person chooses one of the two models; the one recommended for this PC is preselected.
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
  // A model already on the PC, else the one recommended for it, else the first this PC can run.
  const [selected, setSelected] = useState(() => {
    const ok = initial.models.filter((m) => m.fits !== 'below');
    return (initial.models.find((m) => m.installed && m.id === initial.modelId)
      ?? ok.find((m) => m.id === initial.recommendedModel) ?? ok[0] ?? initial.models[0])?.id ?? initial.modelId;
  });
  const choice = status.models.find((m) => m.id === selected);
  const [pickedSource, setSource] = useState<DownloadSource>('huggingface');
  // A site the chosen model isn't on falls back to Hugging Face in the choice shown.
  const source: DownloadSource = (choice?.sources ?? ['huggingface']).includes(pickedSource) ? pickedSource : 'huggingface';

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
      if (selected !== status.modelId) await api.put('/assistant/model/choose', { id: selected });
      if (!choice?.installed) await api.post('/assistant/model/download', { source });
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
        {choice?.installed ? 'Turn on' : `Turn on and download (${formatSize(choice?.sizeBytes ?? status.sizeBytes)})`}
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
          <p className="flex gap-2 text-xs text-gray-600"><ShieldCheck size={15} className="shrink-0 text-gray-500" /> Internet is needed only once, to download the AI model you choose below.</p>
        </div>

        {!ready && (
          <div>
            <p className="font-medium text-gray-900 mb-2">Choose the AI model</p>
            <ModelChoice status={status} selected={status.download ? status.modelId : selected} onSelect={setSelected}
              disabled={busy || !!status.download || !status.canManage} />
          </div>
        )}
        {!ready && !status.download && status.canManage && !choice?.installed && (
          <SourceChoice model={choice} value={source} onChange={setSource} disabled={busy} />
        )}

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
