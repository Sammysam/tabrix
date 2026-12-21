// D98: control accounts — Accounts Receivable (1100), Accounts Payable (2000)
// and the stock accounts of counted products. They change only through their documents, so
// account lists that would post to them directly leave them out (the server refuses them too).
import { useEffect, useState } from 'react';
import api from '../api/client';

export type ControlKind = 'RECEIVABLE' | 'PAYABLE' | 'INVENTORY';

/** The ids of today's control accounts (empty until loaded, or when the request fails). */
export function useControlAccounts(): Set<string> {
  const [ids, setIds] = useState<Set<string>>(new Set());
  useEffect(() => {
    let live = true;
    api
      .get<{ id: string; kind: ControlKind }[]>('/books/control-accounts')
      .then((r) => { if (live) setIds(new Set(r.data.map((x) => x.id))); })
      .catch(() => { /* the server still refuses them; the lists just stay longer */ });
    return () => { live = false; };
  }, []);
  return ids;
}

/** Leaves control accounts out, but always keeps the one already chosen. */
export function notControl<T extends { id: string }>(all: T[], control: Set<string>, chosen?: string | null): T[] {
  return all.filter((a) => !control.has(a.id) || a.id === chosen);
}
