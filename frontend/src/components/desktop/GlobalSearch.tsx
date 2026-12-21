import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useNavigate } from 'react-router-dom';
import { Search } from 'lucide-react';
import api from '../../api/client';
import { useAuth } from '../../contexts/AuthContext';
import { moneyIn } from '../../lib/money';

interface Hit { key: string; group: string; label: string; note?: string; to: string }
interface Named { id: string; name: string; email?: string | null }
interface InvoiceRow { id: string; invoiceNumber: string; customer?: { name: string } | null; billToName?: string | null; totalAmount: number; currency?: string | null; journalEntryId?: string | null }

/** Ctrl+Shift+F focuses the search box (Ctrl+F filters the list on screen). */
export const SEARCH_SHORTCUT = 'Ctrl+Shift+F';

/**
 * One box in the toolbar that finds customers, vendors, products and invoices by name or number,
 * with the right of the person signed in; Enter or a click opens the first / chosen result.
 */
export default function GlobalSearch() {
  const { hasPermission } = useAuth();
  const navigate = useNavigate();
  const box = useRef<HTMLInputElement>(null);
  const [q, setQ] = useState('');
  const [hits, setHits] = useState<Hit[]>([]);
  const [active, setActive] = useState(0);
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState({ top: 0, left: 0, width: 320 });
  // Names change rarely: read once per session of the box, then filtered as typed.
  const lists = useRef<{ customers?: Named[]; vendors?: Named[]; items?: Named[] }>({});

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        box.current?.focus();
        box.current?.select();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    const text = q.trim().toLowerCase();
    if (text.length < 2) { setHits([]); return; }
    let stale = false;
    const t = window.setTimeout(async () => {
      const load = async (key: 'customers' | 'vendors' | 'items', path: string, right: string) => {
        if (!hasPermission(right)) return [];
        if (!lists.current[key]) lists.current[key] = await api.get(path).then((r) => (Array.isArray(r.data) ? r.data : r.data.data ?? [])).catch(() => []);
        return lists.current[key]!.filter((x) => x.name?.toLowerCase().includes(text) || x.email?.toLowerCase().includes(text)).slice(0, 5);
      };
      const [customers, vendors, items, invoices] = await Promise.all([
        load('customers', '/customers', 'customers'),
        load('vendors', '/vendors', 'vendors'),
        load('items', '/items', 'invoices'),
        hasPermission('invoices')
          ? api.get('/invoices', { params: { q: q.trim(), page: 1, limit: 5 } }).then((r) => r.data.data as InvoiceRow[]).catch(() => [])
          : Promise.resolve([] as InvoiceRow[]),
      ]);
      if (stale) return;
      setHits([
        ...customers.map((c) => ({ key: `c${c.id}`, group: 'Customers', label: c.name, note: c.email ?? undefined, to: `/customers/${c.id}` })),
        ...vendors.map((v) => ({ key: `v${v.id}`, group: 'Vendors', label: v.name, note: v.email ?? undefined, to: `/vendors/${v.id}` })),
        ...invoices.map((i) => ({
          key: `i${i.id}`, group: 'Invoices', label: i.invoiceNumber,
          note: `${i.customer?.name ?? i.billToName ?? ''} · ${moneyIn(Number(i.totalAmount), i.currency)}`,
          to: i.journalEntryId ? `/ledger/entries/${i.journalEntryId}` : '/invoices',
        })),
        ...items.map((p) => ({ key: `p${p.id}`, group: 'Products & services', label: p.name, to: '/items' })),
      ]);
      setActive(0);
    }, 200);
    return () => { stale = true; window.clearTimeout(t); };
  }, [q, hasPermission]);

  const place = () => {
    const r = box.current?.getBoundingClientRect();
    if (r) setPos({ top: r.bottom + 4, left: Math.min(r.left, window.innerWidth - 368), width: Math.max(r.width, 360) });
  };

  const go = (h?: Hit) => {
    if (!h) return;
    setOpen(false);
    setQ('');
    box.current?.blur();
    navigate(h.to);
  };

  return (
    <div className="desk-search">
      <Search size={14} className="text-gray-400 shrink-0" />
      <input
        ref={box}
        type="search"
        value={q}
        placeholder="Search customers, vendors, invoices…"
        title={`Search (${SEARCH_SHORTCUT})`}
        aria-label="Search"
        onChange={(e) => { setQ(e.target.value); setOpen(true); place(); }}
        onFocus={() => { setOpen(true); place(); }}
        onBlur={() => window.setTimeout(() => setOpen(false), 150)}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown') { e.preventDefault(); setActive((a) => Math.min(a + 1, hits.length - 1)); }
          else if (e.key === 'ArrowUp') { e.preventDefault(); setActive((a) => Math.max(a - 1, 0)); }
          else if (e.key === 'Enter') { e.preventDefault(); go(hits[active]); }
          else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); setQ(''); box.current?.blur(); }
        }}
      />
      {open && q.trim().length >= 2 && createPortal(
        <div className="desk-search-results" style={{ top: pos.top, left: pos.left, width: pos.width }} role="listbox" data-testid="search-results">
          {hits.length === 0 ? (
            <p className="px-3 py-2 text-sm text-gray-500">Nothing found for “{q.trim()}”.</p>
          ) : hits.map((h, i) => (
            <div key={h.key}>
              {(i === 0 || hits[i - 1].group !== h.group) && <p className="px-3 pt-2 pb-0.5 text-[11px] font-semibold uppercase tracking-wide text-gray-500">{h.group}</p>}
              <button
                type="button"
                role="option"
                aria-selected={i === active}
                className={`w-full text-left px-3 py-1.5 text-sm flex justify-between gap-3 ${i === active ? 'bg-orange-50' : 'hover:bg-gray-50'}`}
                onMouseDown={(e) => e.preventDefault()}
                onMouseEnter={() => setActive(i)}
                onClick={() => go(h)}
              >
                <span className="truncate text-[#1b1b1b]">{h.label}</span>
                {h.note && <span className="truncate text-xs text-gray-500">{h.note}</span>}
              </button>
            </div>
          ))}
        </div>,
        document.body,
      )}
    </div>
  );
}
