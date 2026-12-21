import { Fragment, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { Download, Send, Sparkles, Square, SquarePen, ThumbsDown, ThumbsUp, X } from 'lucide-react';
import api, { errMsg } from '../../api/client';
import { amount } from '../../lib/money';
import { exportExcel } from '../../lib/exportXlsx';
import { exportPdf } from '../../lib/exportPdf';
import { isSavable } from '../../lib/savedReports';
import SaveReportButton from '../SaveReportButton';
import { toast } from '../../lib/toast';
import { fmtDate, region } from '../../lib/region';
import { useAuth } from '../../contexts/AuthContext';
import { ACTION_PATHS, CHAT_STORE, LOOKING, streamChat, type AssistantStatus, type ChatCard, type ChatMessage } from '../../lib/assistant';

/** D86: the chat pane on the right of the window. Chats stay in this window only. */

/** The latest turns sent with each question (the server accepts 40). */
const RECENT_TURNS = 20;

const SUGGESTIONS = [
  'Who owes us money?',
  'What was our profit last month?',
  'How much is in the bank?',
  'How do I import a bank statement?',
];

/** The chat kept for this window, only if it belongs to the person signed in now. */
function loadChat(owner: string): ChatMessage[] {
  try {
    const saved = JSON.parse(sessionStorage.getItem(CHAT_STORE) ?? 'null');
    return saved && saved.owner === owner && Array.isArray(saved.messages) ? saved.messages : [];
  } catch {
    return [];
  }
}

function saveChat(owner: string, messages: ChatMessage[]) {
  try {
    sessionStorage.setItem(CHAT_STORE, JSON.stringify({ owner, messages }));
  } catch {
    /* the chat is only kept for convenience */
  }
}

/** **bold** inside a line. */
function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*)/g).map((part, i) =>
    part.startsWith('**') && part.endsWith('**') && part.length > 4 ? <strong key={i}>{part.slice(2, -2)}</strong> : <Fragment key={i}>{part}</Fragment>,
  );
}

/** The few bits of Markdown a small model writes: paragraphs, bullet and numbered lists, bold. */
function Answer({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  let list: { ordered: boolean; items: string[] } | null = null;
  const flush = () => {
    if (!list) return;
    const items = list.items.map((it, i) => <li key={i}>{inline(it)}</li>);
    blocks.push(list.ordered ? <ol key={blocks.length}>{items}</ol> : <ul key={blocks.length}>{items}</ul>);
    list = null;
  };
  for (const raw of text.split('\n')) {
    const line = raw.trim();
    const bullet = /^[-*•]\s+(.*)$/.exec(line);
    const numbered = /^\d+[.)]\s+(.*)$/.exec(line);
    if (bullet || numbered) {
      const ordered = !!numbered;
      if (!list || list.ordered !== ordered) {
        flush();
        list = { ordered, items: [] };
      }
      list.items.push((bullet ?? numbered)![1]);
    } else {
      flush();
      if (line) blocks.push(<p key={blocks.length}>{inline(line.replace(/^#+\s*/, ''))}</p>);
    }
  }
  flush();
  return <>{blocks}</>;
}

/** The card's button: sends the app's normal request with the person's own sign-in. */
function CardAction({ action }: { action: NonNullable<ChatCard['action']> }) {
  const [state, setState] = useState<'idle' | 'saving' | 'done' | 'cancelled'>('idle');
  const [error, setError] = useState('');
  if (!ACTION_PATHS.includes(action.path)) return null;
  if (state === 'done') {
    return <Link to={action.done[1]} className="desk-assistant-card-done">✓ {action.done[0]} →</Link>;
  }
  if (state === 'cancelled') return <p className="text-xs text-gray-500 mt-1">Cancelled. Nothing was saved.</p>;
  const save = async () => {
    setState('saving');
    setError('');
    try {
      await api.post(action.path, action.body);
      setState('done');
    } catch (err) {
      setError(errMsg(err, 'Could not save it'));
      setState('idle');
    }
  };
  return (
    <div className="mt-2">
      <div className="flex gap-2">
        <button type="button" className="btn btn-primary" disabled={state === 'saving'} onClick={save} data-testid="assistant-action">
          {state === 'saving' ? 'Saving…' : action.label}
        </button>
        <button type="button" className="btn btn-secondary" disabled={state === 'saving'} onClick={() => setState('cancelled')}>Cancel</button>
      </div>
      {error && <p className="text-xs text-red-600 mt-1">{error}</p>}
      <p className="text-[11px] text-gray-500 mt-1">Nothing is saved until you click {action.label}.</p>
    </div>
  );
}

/** A lookup's figures as a small table, with a link to the full report. */
/** A table cell as people read it: dates in the company's style, amounts in its number format
 * (the currency is named once, in the card's title, so narrow columns stay readable). */
function cell(v: string): string {
  const t = v.trim();
  if (/^\d{4}-\d{2}-\d{2}$/.test(t)) return fmtDate(t);
  if (/^-?[\d,]+\.\d{2}$/.test(t)) return amount(Number(t.replace(/,/g, '')));
  return v;
}

/** What Export writes for a cell: ISO dates and plain numbers, so Excel can sort and add them. */
function rawValue(v: string): string | undefined {
  const t = v.trim();
  if (/^\d{4}-\d{2}-\d{2}$/.test(t)) return t;
  if (/^-?[\d,]+\.\d{2}$/.test(t)) return t.replace(/,/g, '');
  return undefined;
}

function DataCard({ card }: { card: ChatCard }) {
  const tableRef = useRef<HTMLDivElement>(null);
  const [exported, setExported] = useState<{ ok: boolean; text: string } | null>(null);
  const exportCard = (kind: 'xlsx' | 'pdf') => {
    const save = kind === 'pdf' ? exportPdf : exportExcel;
    const saved = tableRef.current ? save(tableRef.current, card.title) : null;
    setExported(saved ? { ok: true, text: `Saved "${saved}" to your Downloads folder.` } : { ok: false, text: 'Nothing to export' });
    if (saved) toast(`Saved "${saved}" to your Downloads folder`);
  };
  const numeric = (s: string) => /^-?[\d,]+(\.\d+)?$/.test(s.trim());
  const headed = card.columns.some((c) => c.trim());
  const hasAmounts = card.rows.some((r) => r.some((v) => /^-?[\d,]+\.\d{2}$/.test(v.trim())));
  return (
    <div className="desk-assistant-card" data-testid="assistant-card">
      <div className="desk-assistant-card-title">
        {card.title}
        {hasAmounts && <span className="desk-assistant-card-currency"> ({region().currency})</span>}
      </div>
      <div className="desk-assistant-card-scroll" ref={tableRef}>
      <table>
        {headed && (
          <thead>
            <tr>{card.columns.map((c, i) => <th key={i}>{c}</th>)}</tr>
          </thead>
        )}
        <tbody>
          {card.rows.map((r, i) => (
            <tr key={i}>{r.map((v, j) => <td key={j} className={/^\d+\.$/.test(v) ? 'step' : numeric(v) ? 'num' : ''} data-value={rawValue(v)}>{cell(v)}</td>)}</tr>
          ))}
        </tbody>
      </table>
      </div>
      {card.note && <div className="desk-assistant-card-note">{card.note}</div>}
      {(card.link || hasAmounts) && (
        <div className="desk-assistant-card-footer">
          {card.link && <Link to={card.link[1]} className="desk-assistant-card-link">{card.link[0]} →</Link>}
          {hasAmounts && !card.action && (
            <button type="button" onClick={() => exportCard('xlsx')} className="desk-assistant-card-export" title="Save this table as an Excel file (.xlsx)" data-testid="assistant-card-export">
              <Download size={12} aria-hidden="true" /> Excel
            </button>
          )}
          {hasAmounts && !card.action && (
            <button type="button" onClick={() => exportCard('pdf')} className="desk-assistant-card-export" title="Save this table as a PDF report" data-testid="assistant-card-pdf">
              <Download size={12} aria-hidden="true" /> PDF
            </button>
          )}
          {card.link && isSavable(card.link[1]) && <SaveReportButton path={card.link[1]} small />}
        </div>
      )}
      {exported && <p className={`text-xs mt-1 ${exported.ok ? 'text-green-700' : 'text-red-600'}`} data-testid="assistant-card-exported">{exported.text}</p>}
      {card.action && <CardAction action={card.action} />}
    </div>
  );
}

export default function AssistantPanel({ onClose, pending }: {
  onClose: () => void;
  /** A question asked from another screen (askTabby); `n` changes with each new one. */
  pending?: { text: string; n: number } | null;
}) {
  const owner = useAuth().user?.id ?? '';
  const [status, setStatus] = useState<AssistantStatus | null>(null);
  const [statusError, setStatusError] = useState('');
  const [messages, setMessages] = useState<ChatMessage[]>(() => loadChat(owner));
  const [input, setInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [loadingModel, setLoadingModel] = useState(false);
  const [looking, setLooking] = useState('');
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    api.get('/assistant')
      .then((r) => {
        setStatus(r.data);
        // Start loading the AI now, so it is ready by the time the question is typed.
        if (r.data.installed && !r.data.download) api.post('/assistant/warm').catch(() => {});
      })
      .catch((err) => setStatusError(errMsg(err, 'The assistant is not available')));
    box.current?.focus();
    return () => abort.current?.abort();
  }, []);

  useEffect(() => saveChat(owner, messages), [owner, messages]);
  useEffect(() => {
    scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [messages, loadingModel, error]);

  // How long the current question has waited without any answer, for the "starting up" note.
  const [waited, setWaited] = useState(0);
  useEffect(() => {
    if (!busy) return;
    const started = Date.now();
    const t = window.setInterval(() => setWaited(Math.floor((Date.now() - started) / 1000)), 1000);
    return () => window.clearInterval(t);
  }, [busy]);

  const ask = async (question: string) => {
    const q = question.trim();
    if (!q || busy) return;
    setError('');
    setInput('');
    setWaited(0);
    const sent: ChatMessage[] = [...messages, { role: 'user', content: q }];
    // D86: only the latest turns go to the AI (it reads a few back for follow-ups), so a long
    // chat never runs into the server's limit.
    const recent = sent.slice(-RECENT_TURNS);
    setMessages([...sent, { role: 'assistant', content: '' }]);
    setBusy(true);
    const controller = new AbortController();
    abort.current = controller;
    let answer = '';
    const cards: ChatCard[] = [];
    let warning: string | undefined;
    let links: [string, string][] = [];
    const show = () => setMessages([...sent, { role: 'assistant', content: answer, cards: [...cards], warning, links }]);
    try {
      await streamChat(
        recent,
        (e) => {
          if (e.type === 'loading') setLoadingModel(true);
          else if (e.type === 'reset') {
            answer = '';
            show();
          }
          else if (e.type === 'looking') {
            setLoadingModel(false);
            setLooking(LOOKING[e.tool] ?? 'Looking it up…');
          } else if (e.type === 'data') {
            cards.push(e.card);
            show();
          } else if (e.type === 'text') {
            setLoadingModel(false);
            setLooking('');
            answer += e.text;
            show();
          } else if (e.type === 'links') {
            links = e.links;
            show();
          } else if (e.type === 'warning') {
            warning = e.message;
            show();
          } else if (e.type === 'error') setError(e.message);
        },
        controller.signal,
      );
    } catch (err) {
      if (!controller.signal.aborted) setError(err instanceof Error ? err.message : 'The assistant could not answer.');
    } finally {
      setBusy(false);
      setLoadingModel(false);
      setLooking('');
      abort.current = null;
      // An answer that never started is taken off again, so the chat can be asked again
      // (a table that was looked up stays, with a short line).
      if (!answer.trim()) setMessages(cards.length ? [...sent, { role: 'assistant', content: 'Here is what the books show:', cards }] : sent);
      box.current?.focus();
    }
  };

  /** Thumbs up / down: saved only on this PC, to see which answers need work. */
  const rate = (i: number, rating: 'up' | 'down') => {
    const m = messages[i];
    const question = messages.slice(0, i).reverse().find((x) => x.role === 'user')?.content ?? '';
    api.post('/assistant/feedback', {
      rating,
      question,
      answer: m.content,
      lookups: (m.cards ?? []).map((c) => c.title),
    }).catch(() => {});
    setMessages(messages.map((x, j) => (j === i ? { ...x, rated: rating } : x)));
  };

  const stop = () => abort.current?.abort();
  const newChat = () => {
    stop();
    setMessages([]);
    setError('');
    box.current?.focus();
  };

  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      ask(input);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      if (busy) stop();
      else onClose();
    }
  };

  const ready = status?.installed && !status.download;

  // A question asked from another screen: sent once the model is ready and nothing is running.
  const askedN = useRef(0);
  const askLatest = useRef(ask);
  askLatest.current = ask;
  useEffect(() => {
    if (!pending || pending.n === askedN.current || !ready || busy) return;
    askedN.current = pending.n;
    askLatest.current(pending.text);
  }, [pending, ready, busy]);

  return (
    <aside className="desk-assistant" aria-label="Ask Tabby" data-testid="assistant-panel">
      <header className="desk-assistant-head">
        <Sparkles size={16} className="text-orange-500" />
        <span className="font-semibold text-sm text-gray-800 flex-1">Ask Tabby</span>
        <button type="button" className="desk-assistant-newchat" title="Start a new chat" onClick={newChat} disabled={!messages.length}>
          <SquarePen size={14} /> New chat
        </button>
        <button type="button" className="desk-assistant-icon" title="Close (Esc)" onClick={onClose}>
          <X size={16} />
        </button>
      </header>

      <div ref={scroller} className="desk-assistant-body">
        {statusError && <p className="text-sm text-red-600">{statusError}</p>}
        {status && !ready && (
          <div className="desk-assistant-note" data-testid="assistant-not-installed">
            {status.download ? (
              <p>The AI model is being downloaded ({Math.round((status.download.received / status.download.total) * 100)}%). Try again when it has finished.</p>
            ) : (
              <p>The AI model is not downloaded yet ({status.model}, about 1.1 GB, used offline on this PC).</p>
            )}
            {status.canManage ? (
              <Link to="/settings?tab=ai" className="btn btn-primary mt-2 inline-block">Open Settings → AI</Link>
            ) : (
              <p className="mt-1">An administrator can download it under Settings → AI on the main PC.</p>
            )}
          </div>
        )}

        {ready && messages.length === 0 && (
          <div className="desk-assistant-welcome">
            <p className="text-sm text-gray-700 mb-1">Ask about your books, accounting, or how to do something in Tabrix.</p>
            <p className="text-xs text-gray-500 mb-3">It runs on this PC, offline, and only reads your books. It never posts, pays or deletes.</p>
            {SUGGESTIONS.map((s) => (
              <button key={s} type="button" className="desk-assistant-suggest" onClick={() => ask(s)}>{s}</button>
            ))}
          </div>
        )}

        {messages.map((m, i) =>
          m.role === 'user' ? (
            <div key={i} className="desk-assistant-you">{m.content}</div>
          ) : (
            <div key={i} className="desk-assistant-ai" data-testid="assistant-answer">
              {m.content ? <Answer text={m.content} /> : (
                <p className="text-gray-500" data-testid="assistant-waiting">
                  {loadingModel || waited >= 8
                    ? `Starting the AI on this PC… The first answer after opening Tabrix can take 1 to 3 minutes; the next ones are much faster. (${waited} s)`
                    : looking || 'Thinking…'}
                </p>
              )}
              {m.warning && <p className="desk-assistant-warn" role="note">⚠ {m.warning}</p>}
              {m.cards?.map((c, j) => <DataCard key={j} card={c} />)}
              {m.content && !(busy && i === messages.length - 1) && (
                <div className="desk-assistant-rate" data-testid="assistant-rate">
                  {m.rated ? (
                    <span>{m.rated === 'up' ? 'Thanks!' : 'Thanks: this helps improve the answers.'}</span>
                  ) : (
                    <>
                      <button type="button" title="Good answer" onClick={() => rate(i, 'up')}><ThumbsUp size={12} /></button>
                      <button type="button" title="Wrong or unhelpful answer" onClick={() => rate(i, 'down')}><ThumbsDown size={12} /></button>
                    </>
                  )}
                </div>
              )}
              {!!m.links?.length && (
                <div className="flex flex-wrap gap-1.5 mt-2" data-testid="assistant-links">
                  {m.links.map(([label, path]) => (
                    <Link key={path} to={path} className="desk-assistant-chip">{label} →</Link>
                  ))}
                </div>
              )}
            </div>
          ),
        )}
        {error && (
          <div role="alert">
            <p className="text-sm text-red-600">{error}</p>
            {/too long/i.test(error) && (
              <button type="button" className="btn btn-secondary mt-2" onClick={newChat}>Start a new chat</button>
            )}
          </div>
        )}
      </div>

      <footer className="desk-assistant-foot">
        <textarea
          ref={box}
          rows={2}
          value={input}
          maxLength={4000}
          placeholder={ready ? 'Type a question… (Enter to send)' : 'The AI model is not ready'}
          disabled={!ready}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={onKey}
          aria-label="Your question"
        />
        {busy ? (
          <button type="button" className="desk-assistant-send" title="Stop" onClick={stop}><Square size={15} /></button>
        ) : (
          <button type="button" className="desk-assistant-send" title="Send (Enter)" disabled={!ready || !input.trim()} onClick={() => ask(input)}>
            <Send size={15} />
          </button>
        )}
      </footer>
      <p className="desk-assistant-fine">AI answers can be wrong. Check figures in the reports.</p>
    </aside>
  );
}
