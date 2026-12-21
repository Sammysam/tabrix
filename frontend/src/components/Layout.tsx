import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
// eslint-disable-next-line @typescript-eslint/ban-ts-comment
// @ts-ignore
import CollapsibleSidebar, { canSee, navigation, pageTrail } from './CollapsibleSidebar';
import { useAuth } from '../contexts/AuthContext';
import { useLocation, useNavigate } from 'react-router-dom';
import {
  ArrowLeft,
  ArrowRight,
  BarChart2,
  CreditCard,
  FileSpreadsheet,
  FileText,
  Home,
  Printer,
  Receipt,
  RefreshCw,
  Sparkles,
  Truck,
  UserRound,
  Users,
  Wallet,
} from 'lucide-react';
import MenuBar, { type Menu, type MenuEntry } from './desktop/MenuBar';
import Toolbar, { type ToolbarButton } from './desktop/Toolbar';
import StatusBar from './desktop/StatusBar';
import Dialog from './desktop/Dialog';
import UpdateDialog from './desktop/UpdateDialog';
import CompanyDialog from './desktop/CompanyDialog';
import { listCompanies } from '../lib/companies';
import AssistantPanel from './desktop/AssistantPanel';
import AiSetupDialog from './desktop/AiSetupDialog';
import { ASK_EVENT, type AssistantStatus } from '../lib/assistant';
import GlobalSearch, { SEARCH_SHORTCUT } from './desktop/GlobalSearch';
import { useAvailableUpdate } from '../lib/updates';
import { WHATS_NEW, whatsNewPending, whatsNewSeen } from '../lib/whatsNew';
import { hasCommand, isUnsaved, runCommand, setUnsaved, subscribeCommands } from '../lib/commands';
import { exportScreen } from '../lib/exportCsv';
import { exportExcel } from '../lib/exportXlsx';
import { exportPdf } from '../lib/exportPdf';
import { toast } from '../lib/toast';
import { company, companyIsSetUp, region, SETUP_LATER, regionFromSettings, setRegion, subscribeRegion } from '../lib/region';
import api from '../api/client';
import ToastHost from './ToastHost';
import ConfirmHost from './ConfirmHost';
import { keyLabel } from '../lib/platform';

declare const __APP_VERSION__: string;

interface NavItem { label: string; to: string; permission: string | string[] }
interface NavGroup { id: string; label: string; standalone?: boolean; items?: NavItem[] }

const SHORTCUTS: [string, string][] = [
  ['Ctrl+N', 'New record on this screen'],
  ['Ctrl+S', 'Save the open form'],
  ['Esc', 'Close the open form'],
  ['Ctrl+F', 'Find (jump to the search box)'],
  ['Ctrl+P', 'Print this screen'],
  ['Ctrl+E', 'Export the tables on this screen to Excel'],
  ['F5', 'Refresh this screen'],
  ['Ctrl+B', 'Show or hide the navigation pane'],
  ['Ctrl+K', 'Ask Tabby (AI assistant)'],
  [SEARCH_SHORTCUT, 'Search customers, vendors and invoices'],
  ['Alt+Left / Alt+Right', 'Back / forward'],
  ['Alt+letter', 'Open a menu (Alt+F opens File)'],
  ['F1', 'This list'],
];

/** Browser keys that make no sense in a desktop window: zoom, view source, history, downloads… */
const BROWSER_KEYS = ['+', '=', '-', '_', '0', 'u', 'g', 'h', 'j', 'l', 'd', 'o', 'e', 'k', 't', 'w'];

const isTextField = (el: EventTarget | null) =>
  el instanceof HTMLElement && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));

export default function Layout({ children }: { children: ReactNode }) {
  const { user, logout, hasPermission } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const { pathname } = location;
  const [section, page] = pageTrail(pathname) as [string | null, string];
  const [paneOpen, setPaneOpen] = useState(() => {
    try {
      return localStorage.getItem('navPane') !== 'hidden';
    } catch {
      return true;
    }
  });
  // D86: the chat pane on the right.
  const [assistantOpen, setAssistantOpen] = useState(() => {
    try {
      return localStorage.getItem('assistantPane') === 'shown';
    } catch {
      return false;
    }
  });
  // D86: whether the assistant is on, installed and suits this PC; and its setup window.
  const [ai, setAi] = useState<AssistantStatus | null>(null);
  const [aiDialog, setAiDialog] = useState<'intro' | 'install' | null>(null);
  // A question asked from a screen (askTabby), handed to the chat pane.
  const [aiQuestion, setAiQuestion] = useState<{ text: string; n: number } | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const [dialog, setDialog] = useState<'shortcuts' | 'about' | 'discard' | 'nothing-to-export' | 'update' | 'whats-new' | 'companies' | 'add-company' | null>(
    // D78: the first start after an update says what changed (once per version on this PC).
    () => (whatsNewPending(__APP_VERSION__) ? 'whats-new' : null),
  );
  const mainRef = useRef<HTMLElement>(null);
  // Menu items grey out when the screen has no "New" / "Close".
  const canNew = useSyncExternalStore(subscribeCommands, () => hasCommand('new'));
  const canClose = useSyncExternalStore(subscribeCommands, () => hasCommand('close'));

  const isAdmin = user?.role === 'Admin';
  // D45: an Administrator is told when a newer Tabrix is published.
  const [update] = useAvailableUpdate(isAdmin);

  // D25: the company's details and currency, loaded once; every screen formats with them.
  const [regionReady, setRegionReady] = useState(false);
  useSyncExternalStore(subscribeRegion, region);
  useEffect(() => {
    api.get('/settings')
      .then((r) => {
        setRegion(regionFromSettings(r.data));
        // A new installation: the administrator enters the company before anything else.
        if (!companyIsSetUp(r.data) && hasPermission('settings') && !sessionStorage.getItem(SETUP_LATER)) navigate('/company-setup', { replace: true });
      })
      .catch(() => {})
      .finally(() => setRegionReady(true));
  }, [hasPermission, navigate]);

  // D95: the open company's name in the window title and status bar; how many companies there are.
  const companyName = company().name;
  const [companyCount, setCompanyCount] = useState(1);
  useEffect(() => {
    listCompanies().then((list) => setCompanyCount(list.length)).catch(() => {});
  }, []);
  useEffect(() => {
    document.title = companyName ? `${companyName} – Tabrix` : 'Tabrix';
  }, [companyName]);

  // ── Actions shared by the menu bar, toolbar and keyboard ───────────────
  const newRecord = useCallback(() => {
    setUnsaved(false);
    runCommand('new');
  }, []);

  /** Goes to a list and opens its "New" form, as the toolbar's Invoice/Bill/… buttons do. */
  const openNew = (to: string) => {
    if (pathname === to) newRecord();
    else navigate(to, { state: { command: 'new' } });
  };

  const save = useCallback(() => {
    const main = mainRef.current;
    if (!main) return;
    const focused = document.activeElement?.closest('form');
    const form =
      (focused && main.contains(focused) ? focused : null) ??
      [...main.querySelectorAll('form')].find((f) => f.querySelector('button[type=submit], button:not([type])'));
    form?.requestSubmit();
  }, []);

  const closeForm = useCallback(() => {
    if (!hasCommand('close')) return;
    if (isUnsaved()) setDialog('discard');
    else runCommand('close');
  }, []);

  const find = useCallback(() => {
    const box = mainRef.current?.querySelector<HTMLInputElement>(
      'input[type=search], input[placeholder*="search" i], input[placeholder*="filter" i]',
    );
    box?.focus();
    box?.select();
  }, []);

  // D23 / D88: every table on the screen into one Excel workbook (or CSV) named after the screen.
  const exportAs = useCallback((kind: 'xlsx' | 'csv' | 'pdf') => {
    const main = document.querySelector<HTMLElement>('main.desk-main');
    // Named after the screen's own heading ("Customer Statement", "Profit & Loss", …).
    const title = main?.querySelector('h1')?.textContent?.trim() || pageTrail(window.location.pathname)[1] || 'Export';
    // The heading's own line below it holds the period ("Oct 1, 2026 – Oct 31, 2026 · click an account…").
    const subtitle = (main?.querySelector('h1')?.nextElementSibling?.textContent ?? '').split(' · ')[0].trim();
    const saved = !main ? null
      : kind === 'xlsx' ? exportExcel(main, title, subtitle)
        : kind === 'pdf' ? exportPdf(main, title, subtitle)
          : exportScreen(main, title);
    if (saved) toast(`Saved "${saved}" to your Downloads folder`);
    else setDialog('nothing-to-export');
  }, []);
  const exportTables = useCallback(() => exportAs('xlsx'), [exportAs]);

  const refresh = useCallback(() => {
    setUnsaved(false);
    setRefreshKey((k) => k + 1);
  }, []);

  const togglePane = useCallback(() => {
    setPaneOpen((open) => {
      try {
        localStorage.setItem('navPane', open ? 'hidden' : 'shown');
      } catch {
        /* the pane state is only a convenience */
      }
      return !open;
    });
  }, []);

  const setPane = useCallback((open: boolean) => {
    setAssistantOpen(open);
    try {
      localStorage.setItem('assistantPane', open ? 'shown' : 'hidden');
    } catch {
      /* the pane state is only a convenience */
    }
  }, []);

  /** Ask AI: opens the chat, or first the setup window when the model is not there yet. */
  const askAi = useCallback(() => {
    if (assistantOpen) return setPane(false);
    if (ai?.enabled === false) return;
    // Only a PC without the model is asked first; with the model there, Ask AI just opens.
    if (ai && (!ai.installed || ai.download)) return setAiDialog('install');
    setPane(true);
  }, [assistantOpen, ai, setPane]);

  // askTabby(question) from any screen: open the chat and ask it (the setup window first without the model).
  useEffect(() => {
    const onAsk = (e: Event) => {
      const text = String((e as CustomEvent).detail ?? '').trim();
      if (!text || ai?.enabled === false) return;
      if (ai && (!ai.installed || ai.download)) return setAiDialog('install');
      setAiQuestion((q) => ({ text, n: (q?.n ?? 0) + 1 }));
      setPane(true);
    };
    window.addEventListener(ASK_EVENT, onAsk);
    return () => window.removeEventListener(ASK_EVENT, onAsk);
  }, [ai, setPane]);

  const closeAiDialog = () => {
    // "Later" on the introduction: asked again at the next sign-in (and when Ask AI is clicked).
    if (aiDialog === 'intro' && ai?.enabled == null) {
      try {
        sessionStorage.setItem('aiIntroLater', '1');
      } catch {
        /* only a convenience */
      }
    }
    setAiDialog(null);
  };

  const signOut = () => {
    logout();
    navigate('/login');
  };

  // A "New …" asked for from another screen runs once that screen has mounted.
  useEffect(() => {
    setUnsaved(false);
    const state = location.state as { command?: 'new' } | null;
    if (state?.command === 'new') {
      runCommand('new');
      navigate(location.pathname + location.search, { replace: true, state: null });
    }
  }, [location, navigate]);

  // Typing in a form marks it unsaved; saving it clears that.
  useEffect(() => {
    const main = mainRef.current;
    if (!main) return;
    const onInput = (e: Event) => {
      if ((e.target as HTMLElement).closest('form')) setUnsaved(true);
    };
    const onSubmit = () => {
      setUnsaved(false);
    };
    main.addEventListener('input', onInput);
    main.addEventListener('submit', onSubmit);
    return () => {
      main.removeEventListener('input', onInput);
      main.removeEventListener('submit', onSubmit);
    };
  }, [refreshKey, regionReady]);

  // ── Keyboard: desktop shortcuts on, browser shortcuts off ──────────────
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const ctrl = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      const plain = ctrl && !e.shiftKey && !e.altKey;
      const act = (fn: () => void) => {
        e.preventDefault();
        fn();
      };
      if (ctrl && e.shiftKey && k === 'r') return act(() => window.location.reload());
      if (e.key === 'F5' || (plain && k === 'r')) return act(refresh);
      if (plain && k === 'n') return act(newRecord);
      if (plain && k === 's') return act(save);
      if (plain && k === 'p') return act(() => window.print());
      if (plain && k === 'e') return act(exportTables);
      if (plain && k === 'f') return act(find);
      if (plain && k === 'b') return act(togglePane);
      if (plain && k === 'k') return act(askAi);
      if (e.key === 'F1') return act(() => setDialog('shortcuts'));
      if (e.key === 'F3' || e.key === 'F7') return e.preventDefault();
      if (e.altKey && e.key === 'ArrowLeft') return act(() => navigate(-1));
      if (e.altKey && e.key === 'ArrowRight') return act(() => navigate(1));
      if (e.key === 'Escape' && !document.querySelector('.action-menu')) return act(closeForm);
      if (ctrl && !e.altKey && BROWSER_KEYS.includes(k)) e.preventDefault();
    };
    // Ctrl+wheel would zoom the page like a browser.
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey) e.preventDefault();
    };
    // Right-click keeps Cut/Copy/Paste in text boxes and on selected text, and nothing else.
    const onContext = (e: MouseEvent) => {
      if (isTextField(e.target) || String(window.getSelection() ?? '').trim()) return;
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('wheel', onWheel, { passive: false });
    window.addEventListener('contextmenu', onContext);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('wheel', onWheel);
      window.removeEventListener('contextmenu', onContext);
    };
  }, [refresh, newRecord, save, find, togglePane, askAi, closeForm, exportTables, navigate]);

  // D86: read the assistant's state once the app is ready.
  useEffect(() => {
    if (!regionReady) return;
    api.get<AssistantStatus>('/assistant').then((r) => setAi(r.data)).catch(() => {});
  }, [regionReady]);

  // After installing: introduce the assistant to an Administrator on the main PC, once — only on a
  // new installation that does not have the model yet.
  useEffect(() => {
    if (!ai || ai.enabled !== null || ai.installed || !ai.canManage || aiDialog || pathname === '/company-setup') return;
    let later = false;
    try {
      later = !!sessionStorage.getItem('aiIntroLater');
    } catch {
      /* only a convenience */
    }
    // Shown once after the app reads the assistant's state from the server.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    if (!later) setAiDialog('intro');
  }, [ai, aiDialog, pathname]);

  // ── Menus ──────────────────────────────────────────────────────────────
  const go = (to: string) => () => navigate(to);
  const navMenus: Menu[] = (navigation as NavGroup[])
    .filter((g) => !g.standalone)
    .map((g) => ({
      label: g.label === 'Master Data' ? 'Lists' : g.label === 'Administration' ? 'Admin' : g.label,
      items: (g.items ?? [])
        .filter((i) => canSee(i.permission, hasPermission))
        .map((i): MenuEntry => ({ label: i.label, onSelect: go(i.to) })),
    }))
    .filter((m) => m.items.length > 0);

  const fileItems: MenuEntry[] = [
    { label: 'New', shortcut: 'Ctrl+N', onSelect: newRecord, disabled: !canNew },
    { label: 'Save', shortcut: 'Ctrl+S', onSelect: save },
    { label: 'Close form', shortcut: 'Esc', onSelect: closeForm, disabled: !canClose },
    'separator',
    // D95: several companies on one PC.
    ...(companyCount > 1 ? [{ label: 'Switch company…', onSelect: () => setDialog('companies') }] : []),
    ...(isAdmin ? [{ label: 'Add a company…', onSelect: () => setDialog('add-company') }] : []),
    ...(companyCount > 1 || isAdmin ? ['separator' as const] : []),
    { label: 'Print…', shortcut: 'Ctrl+P', onSelect: () => window.print() },
    { label: 'Export to Excel…', shortcut: 'Ctrl+E', onSelect: exportTables },
    { label: 'Save as PDF…', onSelect: () => exportAs('pdf') },
    { label: 'Export as CSV…', onSelect: () => exportAs('csv') },
    // N5: only roles that can import something see Import from File (opening balances need ledger:post).
    ...(['banking', 'invoices', 'customers', 'vendors', 'ledger:post'].some((p) => hasPermission(p))
      ? [{ label: 'Import from file…', onSelect: go('/import') }]
      : []),
    'separator',
    ...(isAdmin ? [{ label: 'Move books in from another system…', onSelect: go('/move-books') }] : []),
    'separator',
    ...(isAdmin
      ? [{ label: 'Backup and restore…', onSelect: go('/settings?tab=backup') }, 'separator' as const]
      : []),
    ...(user?.twoFactorEnabled === false ? [{ label: 'Turn on two-factor sign-in…', onSelect: go('/2fa/setup') }] : []),
    { label: 'Password recovery key…', onSelect: go('/recovery-key') },
    { label: 'Sign out', onSelect: signOut },
  ];

  const viewItems: MenuEntry[] = [
    ...(hasPermission('dashboard') ? [{ label: 'Dashboard', onSelect: go('/') }, 'separator' as const] : []),
    { label: 'Back', shortcut: 'Alt+Left', onSelect: () => navigate(-1) },
    { label: 'Forward', shortcut: 'Alt+Right', onSelect: () => navigate(1) },
    { label: 'Refresh', shortcut: 'F5', onSelect: refresh },
    'separator',
    { label: paneOpen ? 'Hide navigation pane' : 'Show navigation pane', shortcut: 'Ctrl+B', onSelect: togglePane },
    ...(ai?.enabled === false
      ? []
      : [{ label: assistantOpen ? 'Hide Ask Tabby' : 'Show Ask Tabby', shortcut: 'Ctrl+K', onSelect: askAi }]),
    { label: 'Reload window', shortcut: 'Ctrl+Shift+R', onSelect: () => window.location.reload() },
  ];

  const menus: Menu[] = [
    { label: 'File', items: fileItems },
    {
      label: 'Edit',
      items: [
        { label: 'Find', shortcut: 'Ctrl+F', onSelect: find },
        'separator',
        { label: 'Cut', shortcut: 'Ctrl+X', onSelect: () => document.execCommand('cut') },
        { label: 'Copy', shortcut: 'Ctrl+C', onSelect: () => document.execCommand('copy') },
        { label: 'Select all', shortcut: 'Ctrl+A', onSelect: () => document.execCommand('selectAll') },
      ],
    },
    { label: 'View', items: viewItems },
    ...navMenus,
    {
      label: 'Help',
      items: [
        { label: 'Keyboard shortcuts', shortcut: 'F1', onSelect: () => setDialog('shortcuts') },
        'separator',
        ...(isAdmin ? [{ label: 'Check for updates…', onSelect: () => setDialog('update') }] : []),
        { label: "What's new", onSelect: () => setDialog('whats-new') },
        { label: 'About Tabrix', onSelect: () => setDialog('about') },
      ],
    },
  ];

  // ── Toolbar ────────────────────────────────────────────────────────────
  const tool = (permission: string, b: ToolbarButton) => (hasPermission(permission) ? [b] : []);
  const toolbar: (ToolbarButton | null)[] = [
    { label: 'Back', title: keyLabel('Back (Alt+Left)'), icon: ArrowLeft, onClick: () => navigate(-1) },
    { label: 'Forward', title: keyLabel('Forward (Alt+Right)'), icon: ArrowRight, onClick: () => navigate(1) },
    ...tool('dashboard', { label: 'Home', title: 'Dashboard', icon: Home, onClick: go('/') }),
    null,
    ...tool('invoices', { label: 'Invoice', title: 'Create an invoice', icon: FileText, onClick: () => openNew('/invoices') }),
    ...tool('bills', { label: 'Bill', title: 'Enter a vendor bill', icon: Receipt, onClick: () => openNew('/bills') }),
    ...tool('expenses', { label: 'Expense', title: 'Record an expense', icon: Wallet, onClick: () => openNew('/expenses') }),
    ...tool('payments', { label: 'Payment', title: 'Record a payment', icon: CreditCard, onClick: () => openNew('/payments') }),
    null,
    ...tool('customers', { label: 'Customers', title: 'Customer list', icon: Users, onClick: go('/customers') }),
    ...tool('vendors', { label: 'Vendors', title: 'Vendor list', icon: Truck, onClick: go('/vendors') }),
    ...tool('employees', { label: 'Employees', title: 'Employee list', icon: UserRound, onClick: go('/employees') }),
    ...tool('reports', { label: 'Reports', title: 'Profit & Loss', icon: BarChart2, onClick: go('/reports/profit-loss') }),
    null,
    { label: 'Refresh', title: 'Refresh (F5)', icon: RefreshCw, onClick: refresh },
    { label: 'Print', title: keyLabel('Print (Ctrl+P)'), icon: Printer, onClick: () => window.print() },
    { label: 'Export', title: keyLabel('Export the tables on this screen to Excel (Ctrl+E)'), icon: FileSpreadsheet, onClick: exportTables },
    { label: 'PDF', title: 'Save the report on this screen as a PDF', icon: FileText, onClick: () => exportAs('pdf') },
    ...(ai?.enabled === false
      ? []
      : [null, { label: 'Ask Tabby', title: keyLabel('Ask Tabby, the AI assistant (Ctrl+K)'), icon: Sparkles, onClick: askAi }]),
  ];
  // No divider twice in a row when a whole group is hidden by permissions.
  const tools = toolbar.filter((b, i, all) => b !== null || (i > 0 && all[i - 1] !== null));

  const closeDialog = () => setDialog(null);

  if (!regionReady) return <div className="desk-shell" />;

  return (
    <div className="desk-shell">
      <div className="desk-chrome">
        <MenuBar menus={menus} />
        <Toolbar buttons={tools} end={<GlobalSearch />} />
      </div>

      <div className="flex-1 flex min-h-0">
        {paneOpen && <CollapsibleSidebar />}
        <main ref={mainRef} className="desk-main" key={refreshKey}>
          {children}
        </main>
        {assistantOpen && ai?.enabled !== false && <AssistantPanel onClose={() => setPane(false)} pending={aiQuestion} />}
      </div>

      <StatusBar
        location={section ? `${section}  ›  ${page}` : page}
        user={user?.username ?? ''}
        role={user?.role ?? ''}
        offerTwoFactor={user?.twoFactorEnabled === false}
        onTwoFactor={go('/2fa/setup')}
        updateVersion={update?.available?.version ?? null}
        onUpdate={() => setDialog('update')}
        onVersion={() => setDialog('whats-new')}
        company={companyName}
        onCompany={() => setDialog('companies')}
      />

      {(dialog === 'companies' || dialog === 'add-company') && (
        <CompanyDialog canAdd={isAdmin} adding={dialog === 'add-company'} onClose={closeDialog} />
      )}

      {dialog === 'update' && <UpdateDialog initial={update} onClose={closeDialog} />}

      {dialog === 'whats-new' && (
        <Dialog
          title={`What's new in Tabrix ${__APP_VERSION__}`}
          onClose={() => { whatsNewSeen(); closeDialog(); }}
          width={500}
          buttons={<button type="button" className="btn btn-primary" onClick={() => { whatsNewSeen(); closeDialog(); }}>OK</button>}
        >
          {WHATS_NEW[__APP_VERSION__] ? (
            <ul className="text-sm text-gray-700 list-disc pl-5 space-y-1.5">
              {WHATS_NEW[__APP_VERSION__].map((line) => <li key={line}>{line}</li>)}
            </ul>
          ) : (
            <p className="text-sm text-gray-700">You have Tabrix {__APP_VERSION__}. The full list of changes is in the release notes on the Tabrix GitHub page (Help → About has the link).</p>
          )}
        </Dialog>
      )}
      {aiDialog && ai && (
        <AiSetupDialog
          mode={aiDialog}
          initial={ai}
          onClose={closeAiDialog}
          onChanged={setAi}
          onReady={() => {
            setAiDialog(null);
            setPane(true);
          }}
        />
      )}

      {dialog === 'shortcuts' && (
        <Dialog
          title="Keyboard shortcuts"
          onClose={closeDialog}
          width={460}
          buttons={<button type="button" className="btn btn-primary" onClick={closeDialog}>OK</button>}
        >
          <table className="w-full text-sm">
            <tbody>
              {SHORTCUTS.map(([keys, what]) => (
                <tr key={keys} className="border-b border-gray-100 last:border-0">
                  <td className="py-1.5 pr-4 whitespace-nowrap"><kbd className="desk-kbd">{keyLabel(keys)}</kbd></td>
                  <td className="py-1.5 text-gray-700">{what}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Dialog>
      )}

      {dialog === 'about' && (
        <Dialog
          title="About Tabrix"
          onClose={closeDialog}
          buttons={<button type="button" className="btn btn-primary" onClick={closeDialog}>OK</button>}
        >
          <div className="flex items-center gap-4">
            <img src="/favicon-96x96.png" alt="" className="w-12 h-12" />
            <div className="text-sm">
              <p className="font-semibold text-gray-900">Tabrix</p>
              <p className="text-gray-600">Version {__APP_VERSION__}</p>
              <p className="text-gray-500 mt-1">Offline accounting, employees and payroll.</p>
            </div>
          </div>
          <div className="text-xs text-gray-600 mt-4 space-y-1.5">
            <p>Copyright © 2026 Zen Ventures Group LLC.</p>
            <p>
              Licensed under the MIT License or the Apache License 2.0, at your option. It comes with no warranty.
              The names Tabrix and Cenango and their logos are not covered by these licenses.
            </p>
            <p>
              The licenses (LICENSE-MIT.txt, LICENSE-APACHE.txt), NOTICE.txt and the third-party notices are in the program
              folder. Source code:
              <br />
              <span className="select-all">https://github.com/Sammysam/tabrix</span>
            </p>
          </div>
        </Dialog>
      )}

      {dialog === 'nothing-to-export' && (
        <Dialog
          title="Export to Excel"
          onClose={closeDialog}
          buttons={<button type="button" className="btn btn-primary" onClick={closeDialog}>OK</button>}
        >
          <p className="text-sm text-gray-700">There is no table on this screen to export.</p>
        </Dialog>
      )}

      {dialog === 'discard' && (
        <Dialog
          title="Tabrix"
          onClose={closeDialog}
          buttons={
            <>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => {
                  setDialog(null);
                  setUnsaved(false);
                  runCommand('close');
                }}
              >
                Close without saving
              </button>
              <button type="button" className="btn btn-secondary" onClick={closeDialog}>Keep editing</button>
            </>
          }
        >
          <p className="text-sm text-gray-700">This form has changes that are not saved. Close it anyway?</p>
        </Dialog>
      )}
      <ToastHost />
      <ConfirmHost />
    </div>
  );
}
