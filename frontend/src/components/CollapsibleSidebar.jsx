import { useState } from 'react';
import { NavLink, useLocation } from 'react-router-dom';
import {
  LayoutDashboard,
  Database,
  ArrowLeftRight,
  Calculator,
  BarChart2,
  ShieldCheck,
  Users,
  ChevronRight,
  ArrowDownUp,
  Banknote,
  BookOpen,
  Bookmark,
  ClipboardList,
  Clock,
  Columns,
  Contact,
  CreditCard,
  FileMinus,
  FilePlus,
  FileText,
  History,
  Hourglass,
  KeyRound,
  Landmark,
  LayoutGrid,
  List,
  ListChecks,
  Package,
  Percent,
  Receipt,
  Repeat,
  Scale,
  Settings,
  TrendingUp,
  Truck,
  Upload,
  UserCog,
  UserRound,
  Wallet,
} from 'lucide-react';
import { useAuth } from '../contexts/AuthContext';

// ─── Navigation definition (also used by the menu bar and status bar) ───────
export const navigation = [
  { id: 'dashboard', label: 'Dashboard', icon: LayoutDashboard, to: '/', standalone: true, permission: 'dashboard' },
  {
    id: 'master-data',
    label: 'Master Data',
    icon: Database,
    items: [
      { label: 'Accounts', icon: List,  to: '/accounts',  permission: 'accounts' },
      { label: 'Customers', icon: UserRound, to: '/customers', permission: 'customers' },
      { label: 'Vendors', icon: Truck,   to: '/vendors',   permission: 'vendors' },
      // D38: everyone who raises invoices or bills picks products.
      { label: 'Products & Services', icon: Package, to: '/items', permission: ['invoices', 'bills'] },
    ],
  },
  {
    id: 'people',
    label: 'People',
    icon: Users,
    items: [
      { label: 'Employees', icon: Contact, to: '/employees', permission: 'employees' },
      { label: 'Payroll', icon: Banknote,   to: '/payroll',   permission: 'payroll' },
    ],
  },
  {
    id: 'transactions',
    label: 'Transactions',
    icon: ArrowLeftRight,
    items: [
      { label: 'Estimates', icon: ClipboardList, to: '/estimates', permission: 'invoices' },
      { label: 'Invoices', icon: FileText, to: '/invoices', permission: 'invoices' },
      { label: 'Recurring Invoices', icon: Repeat, to: '/recurring-invoices', permission: 'invoices' },
      { label: 'Bills', icon: Receipt,    to: '/bills',    permission: 'bills' },
      { label: 'Expenses', icon: Wallet, to: '/expenses', permission: 'expenses' },
      { label: 'Payments', icon: CreditCard, to: '/payments', permission: 'payments' },
      { label: 'Credit Notes', icon: FileMinus, to: '/credit-notes', permission: 'invoices' },
      { label: 'Debit Notes', icon: FilePlus,  to: '/debit-notes',  permission: 'bills' },
    ],
  },
  {
    id: 'accounting',
    label: 'Accounting',
    icon: Calculator,
    items: [
      { label: 'Ledger', icon: BookOpen, to: '/ledger', permission: 'ledger' },
      { label: 'Bank Reconciliation', icon: ListChecks, to: '/reconcile', permission: 'ledger' },
      { label: 'Bank Transactions', icon: Landmark, to: '/bank-transactions', permission: 'banking' },
      // D37: open to anyone who may import at least one kind of record.
      { label: 'Import from File', icon: Upload, to: '/import', permission: ['banking', 'invoices', 'customers', 'vendors', 'ledger:post'] },
    ],
  },
  {
    id: 'reports',
    label: 'Reports',
    icon: BarChart2,
    items: [
      { label: 'Trial Balance', icon: Scale, to: '/reports/trial-balance', permission: 'ledger' },
      { label: 'Profit & Loss', icon: TrendingUp, to: '/reports/profit-loss',   permission: 'reports' },
      { label: 'Balance Sheet', icon: Columns, to: '/reports/balance-sheet', permission: 'reports' },
      { label: 'Cash Flow', icon: ArrowDownUp,     to: '/reports/cash-flow',     permission: 'reports' },
      { label: 'Tax Return', icon: Percent,    to: '/reports/tax',           permission: 'reports' },
      { label: 'AR Aging', icon: Clock,      to: '/reports/ar-aging',      permission: 'reports' },
      { label: 'AP Aging', icon: Hourglass,      to: '/reports/ap-aging',      permission: 'reports' },
      { label: 'Saved Reports', icon: Bookmark, to: '/reports/saved',         permission: 'reports' },
    ],
  },
  {
    id: 'administration',
    label: 'Administration',
    icon: ShieldCheck,
    items: [
      { label: 'Admin Centre', icon: LayoutGrid, to: '/admin', permission: 'users' },
      { label: 'Users', icon: UserCog, to: '/users', permission: 'users' },
      { label: 'Roles', icon: KeyRound, to: '/roles', permission: 'users' },
      { label: 'Activity Log', icon: History, to: '/audit', permission: 'audit' },
      { label: 'Taxes', icon: Percent, to: '/taxes', permission: 'settings' },
      { label: 'Settings', icon: Settings, to: '/settings', permission: 'settings' },
    ],
  },
];

/** [section, page] for the current path, for the status bar. */
export function pageTrail(pathname) {
  for (const group of navigation) {
    if (group.standalone) {
      if (pathname === group.to) return [null, group.label];
      continue;
    }
    const item = group.items.find((i) => pathname === i.to || pathname.startsWith(i.to + '/'));
    if (item) return [group.label, item.label];
  }
  if (pathname.startsWith('/2fa')) return [null, 'Two-factor sign-in'];
  return [null, ''];
}

export function initialsOf(name) {
  const parts = (name || '?').split(/[\s._-]+/).filter(Boolean);
  return ((parts[0]?.[0] ?? '?') + (parts[1]?.[0] ?? '')).toUpperCase();
}

// ─── Permission filtering ───────────────────────────────────────────────────
/** A nav item's permission: one key, or a list of which any one is enough (D37). */
export function canSee(permission, hasPermission) {
  return Array.isArray(permission) ? permission.some((p) => hasPermission(p)) : hasPermission(permission);
}

function filterNavigation(items, hasPermission) {
  return items
    .map((group) => {
      if (group.standalone) return group;
      const visibleItems = group.items.filter((item) => canSee(item.permission, hasPermission));
      return { ...group, items: visibleItems };
    })
    .filter((group) => (group.standalone ? hasPermission(group.permission) : group.items.length > 0));
}

function groupIsActive(group, pathname) {
  if (group.standalone) return pathname === group.to;
  return group.items?.some((item) => pathname === item.to || pathname.startsWith(item.to + '/'));
}

// Only the section of the open screen starts unfolded, so the pane stays short. Sections the user
// opens or folds by hand are remembered between sessions, like a tree in Explorer.
function loadSet(key) {
  try {
    return new Set(JSON.parse(localStorage.getItem(key) || '[]'));
  } catch {
    return new Set();
  }
}
function saveSet(key, set) {
  try {
    localStorage.setItem(key, JSON.stringify([...set]));
  } catch {
    /* only a convenience */
  }
}

const rowClass = (isActive) =>
  `desk-nav-row ${isActive ? 'is-active' : ''}`;

// ─── Navigation pane ─────────────────────────────────────────────────────────
export default function CollapsibleSidebar() {
  const { pathname } = useLocation();
  const { hasPermission } = useAuth();
  // `folded`: the open screen's sections the user folded; `opened`: other sections the user opened.
  const [folded, setFolded] = useState(() => loadSet('navFolded'));
  const [opened, setOpened] = useState(() => loadSet('navOpened'));
  const flip = (setter, key, id) =>
    setter((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      saveSet(key, next);
      return next;
    });
  const toggle = (group) =>
    groupIsActive(group, pathname) ? flip(setFolded, 'navFolded', group.id) : flip(setOpened, 'navOpened', group.id);

  return (
    <aside className="desk-nav" aria-label="Navigation pane">
      <nav className="nav-scroll flex-1 overflow-y-auto py-1.5">
        {filterNavigation(navigation, hasPermission).map((group) => {
          const Icon = group.icon;
          if (group.standalone) {
            return (
              <NavLink key={group.id} to={group.to} end className={({ isActive }) => rowClass(isActive)}>
                <span className="w-3.5" />
                <Icon size={15} strokeWidth={1.75} className="desk-nav-icon" />
                {group.label}
              </NavLink>
            );
          }
          const open = groupIsActive(group, pathname) ? !folded.has(group.id) : opened.has(group.id);
          return (
            <div key={group.id}>
              <button type="button" className="desk-nav-row desk-nav-group" onClick={() => toggle(group)} aria-expanded={open}>
                <ChevronRight size={13} className={`text-gray-500 transition-transform ${open ? 'rotate-90' : ''}`} />
                <Icon size={15} strokeWidth={1.75} className="desk-nav-icon" />
                {group.label}
              </button>
              {open &&
                group.items.map((item) => (
                  <NavLink key={item.to} to={item.to} className={({ isActive }) => `${rowClass(isActive)} pl-[2.1rem]`}>
                    {item.icon && <item.icon size={14} strokeWidth={1.75} className="desk-nav-icon opacity-80" />}
                    {item.label}
                  </NavLink>
                ))}
            </div>
          );
        })}
      </nav>
      <div className="desk-nav-brand">
        <img src="/tabrix-mark.png" alt="" className="h-5 w-auto" />
        <span>Tab<span className="brand-gradient">rix</span></span>
      </div>
    </aside>
  );
}
