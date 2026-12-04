// D85: the US payroll safeguards (yearly notice, confirmations of figures) from the server.
import { useCallback, useEffect, useState } from 'react';
import api, { errMsg } from '../api/client';

/** D85: what `GET /payroll/us/safeguards` answers. */
export interface Safeguards {
  notice: { text: string; version: string; draft: boolean };
  accepted: Record<string, { username: string; acceptedAt: string }>;
  confirmations: Record<string, { username: string; confirmedAt: string }>;
  needed: {
    kind: 'suta' | 'local';
    code: string;
    name: string;
    year: number;
    reason: 'unverified' | 'yearly';
    confirmed: { username: string; confirmedAt: string } | null;
  }[];
  taxYears: number[];
  yearlyFrom: number;
}

export function useSafeguards() {
  const [data, setData] = useState<Safeguards | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(
    () =>
      api.get<Safeguards>('/payroll/us/safeguards')
        .then((r) => { setData(r.data); setError(''); })
        .catch((err) => setError(errMsg(err, 'Could not load the US payroll safeguards'))),
    [],
  );
  useEffect(() => { load(); }, [load]);
  return { data, error, load, setData };
}

