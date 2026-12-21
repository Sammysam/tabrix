/** Shared values of the app's own charts (`components/Charts.tsx`). */

/** Fixed colours, so the same thing looks the same everywhere. */
export const CHART = {
  revenue: '#f97316',
  expenses: '#94a3b8',
  profit: '#0f766e',
  loss: '#dc2626',
  compare: '#fdba74',
  /** Donut slices, biggest first; "Other" is always the grey last one. */
  slices: ['#f97316', '#0ea5e9', '#8b5cf6', '#10b981', '#f59e0b'],
  other: '#cbd5e1',
  /** Current → 90+ days: green to dark red. */
  ageing: ['#10b981', '#facc15', '#fb923c', '#ef4444', '#991b1b'],
};

/** Three round steps for a value axis, from 0 to at least `peak`. */
export function axisSteps(peak: number): number[] {
  const raw = Math.max(peak, 1) / 3;
  const mag = 10 ** Math.floor(Math.log10(Math.max(raw, 1)));
  const step = [1, 2, 2.5, 5, 10].map((f) => f * mag).find((v) => v >= raw) ?? raw;
  return [step, step * 2, step * 3];
}
