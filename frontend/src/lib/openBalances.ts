import { useEffect, useState } from 'react';
import api from '../api/client';
import { useAuth } from '../contexts/AuthContext';

const OVERDUE = ['days1_30', 'days31_60', 'days61_90', 'days90plus'];

export interface OpenBalance { open: number; overdue: number }

/**
 * What each customer (AR) or vendor (AP) still owes, and how much of it is overdue, by name, from
 * the ageing report (home currency). Empty without the reports right.
 */
export function useOpenBalances(kind: 'AR' | 'AP'): Map<string, OpenBalance> | null {
  const { hasPermission } = useAuth();
  const allowed = hasPermission('reports');
  const [map, setMap] = useState<Map<string, OpenBalance> | null>(null);
  useEffect(() => {
    if (!allowed) return;
    api.get(kind === 'AR' ? '/reports/ar-aging' : '/reports/ap-aging')
      .then((r) => {
        const m = new Map<string, OpenBalance>();
        for (const key of ['current', ...OVERDUE]) {
          for (const it of (r.data?.[key]?.items ?? []) as { name: string; amount: number }[]) {
            const b = m.get(it.name) ?? { open: 0, overdue: 0 };
            b.open += Number(it.amount ?? 0);
            if (OVERDUE.includes(key)) b.overdue += Number(it.amount ?? 0);
            m.set(it.name, b);
          }
        }
        setMap(m);
      })
      .catch(() => setMap(null));
  }, [kind, allowed]);
  return allowed ? map : null;
}
