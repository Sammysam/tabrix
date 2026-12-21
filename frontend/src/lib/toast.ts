/**
 * D36: small notices in the corner instead of the browser's alert() boxes. `toast()` from
 * anywhere; <ToastHost /> in the Layout shows them for a few seconds.
 */
export type ToastKind = 'success' | 'error' | 'info';
/** A button on the notice, e.g. "View" or "Post now"; clicking it closes the notice. */
export interface ToastAction { label: string; onClick: () => void }
export interface Toast { id: number; kind: ToastKind; text: string; actions?: ToastAction[] }

let toasts: Toast[] = [];
let nextId = 1;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());

export function toast(text: string, kind: ToastKind = 'success', actions?: ToastAction[]) {
  const t = { id: nextId++, kind, text, actions: actions?.length ? actions : undefined };
  toasts = [...toasts, t];
  emit();
  // A notice with buttons stays longer, so there is time to use them.
  setTimeout(() => dismiss(t.id), kind === 'error' ? 7000 : t.actions ? 9000 : 4000);
}

export function dismiss(id: number) {
  toasts = toasts.filter((t) => t.id !== id);
  emit();
}

export const subscribeToasts = (l: () => void) => {
  listeners.add(l);
  return () => { listeners.delete(l); };
};
export const currentToasts = () => toasts;
