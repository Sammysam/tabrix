// D86: talking to the local assistant (`/api/assistant`).

export interface AssistantModel {
  id: string;
  name: string;
  label: string;
  note: string;
  sizeBytes: number;
  memoryGb: number;
  /** The specs shown for it (D94). */
  minimum: string;
  recommended: string;
  installed: boolean;
  /** How this PC suits it; absent when the PC could not be checked. */
  fits?: 'recommended' | 'minimum' | 'below' | null;
  /** Where it can be downloaded from. */
  sources?: DownloadSource[];
}

/** The sites the model can be downloaded from; the files are checked the same way from either. */
export type DownloadSource = 'huggingface' | 'cloudflare';

export const SOURCE_NAMES: Record<DownloadSource, string> = { huggingface: 'Hugging Face', cloudflare: 'Cloudflare' };

export interface AssistantStatus {
  modelId: string;
  model: string;
  models: AssistantModel[];
  recommendedModel: string;
  license: string;
  sizeBytes: number;
  installed: boolean;
  loaded: boolean;
  download: { received: number; total: number } | null;
  lastError: string | null;
  canManage: boolean;
  /** The installation's choice: on, off, or not asked yet (null). */
  enabled: boolean | null;
  /** This PC compared with the specs; null when it could not be checked. */
  pc: { threads: number; avx2: boolean | null; memoryGb: number | null; freeDiskGb: number | null; fits: 'recommended' | 'minimum' | 'below' } | null;
  specs: { minimum: string; recommended: string };
}

/** A lookup's figures, exactly as the books give them, shown under the answer. */
export interface ChatCard {
  title: string;
  columns: string[];
  rows: string[][];
  note: string | null;
  /** [label, path] of the screen with the full report. */
  link: [string, string] | null;
  /** A button that saves something, only when clicked. */
  action: { label: string; path: string; body: Record<string, unknown>; done: [string, string] } | null;
}

/** The only requests a card's button may send. */
/** sessionStorage key of the chat kept for this window (D86: chats are never stored on the server). */
export const CHAT_STORE = 'assistantChat';

/** Forget the chat kept in this window, so the next person to sign in never sees it. */
export function clearAssistantChat() {
  try {
    sessionStorage.removeItem(CHAT_STORE);
  } catch {
    /* nothing kept */
  }
}

export const ACTION_PATHS = ['/customers', '/vendors'];

export interface ChatMessage {
  role: 'user' | 'assistant';
  content: string;
  /** Shown only; not sent back to the server. */
  cards?: ChatCard[];
  /** Buttons to the screens the answer names. */
  links?: [string, string][];
  /** The person's thumbs up / down, once given. */
  rated?: 'up' | 'down';
  warning?: string;
}

/** What the person sees while a lookup runs. */
export const LOOKING: Record<string, string> = {
  customer_balances: 'Looking up what customers owe…',
  vendor_balances: 'Looking up what you owe vendors…',
  profit_and_loss: 'Reading the Profit & Loss…',
  bank_balances: 'Reading bank and cash balances…',
  bank_lines_to_review: 'Counting bank lines to match…',
  how_to: 'Finding the steps…',
  search_guide: 'Searching the user guide…',
  sales_by_customer: 'Adding up sales by customer…',
  sales_by_product: 'Adding up sales by product…',
  monthly_trend: 'Working out each month…',
  find_documents: 'Searching invoices and bills…',
  cash_flow: 'Reading the cash flow…',
  compare_profit: 'Comparing the two periods…',
  list_customers: 'Looking up your customers…',
  list_vendors: 'Looking up your vendors…',
  prepare_new_customer: 'Preparing the new customer…',
  prepare_new_vendor: 'Preparing the new vendor…',
};

export type ChatEvent =
  | { type: 'loading' }
  | { type: 'reset' }
  | { type: 'links'; links: [string, string][] }
  | { type: 'warning'; message: string }
  | { type: 'looking'; tool: string }
  | { type: 'data'; card: ChatCard }
  | { type: 'text'; text: string }
  | { type: 'done'; tokens: number; seconds: number }
  | { type: 'error'; message: string };

/** Window event that opens Ask Tabby with a question (detail: the question text). */
export const ASK_EVENT = 'tabrix:ask';

/** Opens Ask Tabby from any screen and asks `question` (the setup window first when the model is missing). */
export function askTabby(question: string) {
  window.dispatchEvent(new CustomEvent(ASK_EVENT, { detail: question }));
}

export const formatSize = (bytes: number) =>
  bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;

/**
 * Sends the chat and calls `onEvent` for each piece of the answer as it is written. The server
 * answers one JSON event per line. Rejects with the server's message when it refuses the chat.
 */
export async function streamChat(messages: ChatMessage[], onEvent: (e: ChatEvent) => void, signal: AbortSignal) {
  const token = localStorage.getItem('accessToken');
  const res = await fetch('/api/assistant/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    body: JSON.stringify({ messages: messages.map(({ role, content }) => ({ role, content })) }),
    signal,
  });
  if (!res.ok || !res.body) {
    let message = 'The assistant could not answer. Try again.';
    try {
      const body = await res.json();
      if (typeof body?.message === 'string') message = body.message;
      else if (Array.isArray(body?.message)) message = body.message.join(' ');
    } catch {
      /* keep the general message */
    }
    throw new Error(message);
  }
  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    let nl: number;
    while ((nl = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, nl).trim();
      buffer = buffer.slice(nl + 1);
      if (line) onEvent(JSON.parse(line) as ChatEvent);
    }
  }
}
