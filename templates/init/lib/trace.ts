// Observability: every model call made while an eval runs, who made it, what was said, what it cost.
// installTap() wraps fetch once; inSession() says which part of the eval the calls belong to.
// Only chat-completions, responses and messages requests are recorded; headers (so API keys)
// never are. A client that does not use the global fetch is not seen.
import { AsyncLocalStorage } from 'node:async_hooks';
import { PRICES } from './pricing.ts';

export interface Usage {
  /** Input tokens that were not served from the cache. */
  inputTokens: number;
  cachedInputTokens: number;
  cacheWriteTokens: number;
  /** Output tokens, not counting reasoning. */
  outputTokens: number;
  reasoningTokens: number;
}

export interface Call {
  startedAt: string;
  url: string;
  /** The model that was asked for. */
  model: string | null;
  /** The model that answered; a gateway may route elsewhere. */
  modelUsed: string | null;
  /** The request body as sent. */
  request: unknown;
  /** HTTP status; null when there was no response. */
  status: number | null;
  /** The response body: JSON when it parses, the raw text otherwise. */
  response: unknown;
  /** Server-sent events: `response` is the raw text; model and usage are read from the events. */
  streamed: boolean;
  error?: string;
  latencyMs: number;
  usage: Usage | null;
  /** What the provider reported (OpenRouter does), else priced from pricing.ts; null when neither. */
  costUsd: number | null;
}

export interface Totals {
  calls: number;
  usage: Usage;
  costUsd: number;
  /** Calls that succeeded but have no cost: add their model to pricing.ts. */
  unpricedCalls: number;
}

/** The model calls made by one part of a case: the run function, one grader or the judge. */
export interface Session {
  kind: 'run' | 'grader' | 'judge';
  name: string;
  startedAt: string;
  durationMs: number;
  calls: Call[];
  totals: Totals;
}

interface Context {
  session: Session;
  pending: Promise<void>[];
}

const context = new AsyncLocalStorage<Context>();
const ENDPOINT = /\/(chat\/completions|responses|messages)$/;

const message = (err: unknown) => (err instanceof Error ? err.message : String(err));
const parse = (text: string | undefined): unknown => {
  try {
    return text === undefined ? undefined : JSON.parse(text);
  } catch {
    return text;
  }
};

/** Run `fn`; every model call it makes lands in a new session, pushed onto `sessions` when `fn` ends. */
export async function inSession<T>(sessions: Session[], kind: Session['kind'], name: string, fn: () => Promise<T>): Promise<T> {
  const session: Session = { kind, name, startedAt: new Date().toISOString(), durationMs: 0, calls: [], totals: totals([]) };
  const pending: Promise<void>[] = [];
  const started = performance.now();
  try {
    return await context.run({ session, pending }, fn);
  } finally {
    await Promise.all(pending);
    session.durationMs = Math.round(performance.now() - started);
    session.totals = totals(session.calls);
    sessions.push(session);
  }
}

/** Wrap the global fetch so model calls inside a session are recorded. Call once, before loading any evals. */
export function installTap(): void {
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (input, init) => {
    const ctx = context.getStore();
    const url = input instanceof Request ? input.url : String(input);
    if (!ctx || !ENDPOINT.test(url.split('?')[0])) return realFetch(input, init);

    const call: Call = { startedAt: new Date().toISOString(), url, model: null, modelUsed: null, request: undefined, status: null, response: undefined, streamed: false, latencyMs: 0, usage: null, costUsd: null };
    ctx.session.calls.push(call);
    const started = performance.now();
    const body = typeof init?.body === 'string' ? init.body : input instanceof Request ? await input.clone().text() : undefined;
    call.request = parse(body);
    call.model = (call.request as { model?: string } | undefined)?.model ?? null;

    let res: Response;
    try {
      res = await realFetch(input, init);
    } catch (err) {
      call.error = message(err);
      call.latencyMs = Math.round(performance.now() - started);
      throw err;
    }
    call.status = res.status;
    ctx.pending.push(finish(call, res.clone(), started));
    return res;
  };
}

// Read the response on a copy, so the caller's stream is untouched. Never throws.
async function finish(call: Call, res: Response, started: number) {
  try {
    const text = await res.text();
    call.streamed = (res.headers.get('content-type') ?? '').includes('event-stream');
    call.response = call.streamed ? text : parse(text);
    const { model, usage } = call.streamed ? readEvents(text) : (call.response as { model?: unknown; usage?: unknown } | undefined) ?? {};
    call.modelUsed = typeof model === 'string' ? model : null;
    call.usage = readUsage(usage);
    const reported = (usage as { cost?: unknown } | undefined)?.cost;
    call.costUsd = typeof reported === 'number' ? reported : call.usage ? price(call.modelUsed ?? call.model, call.usage) : null;
    if (!res.ok) call.error = `${res.status} ${res.statusText}`;
  } catch (err) {
    call.error = message(err);
  } finally {
    call.latencyMs = Math.round(performance.now() - started);
  }
}

// The model and usage of a streamed response, from its `data:` events: the last chunk of a chat
// completion, the `response.completed` event of the responses API, and for Anthropic the input side in
// `message_start` and the output side in `message_delta`, merged.
function readEvents(text: string): { model?: unknown; usage?: unknown } {
  let model: unknown;
  let usage: object | undefined;
  for (const line of text.split('\n')) {
    if (!line.startsWith('data:')) continue;
    const event = parse(line.slice(5).trim()) as { message?: { model?: unknown; usage?: object }; response?: { model?: unknown; usage?: object }; model?: unknown; usage?: object } | string;
    if (!event || typeof event !== 'object') continue; // [DONE]
    const inner = event.message ?? event.response ?? event;
    model = inner.model ?? model;
    const chunk = event.usage ?? inner.usage;
    if (chunk && typeof chunk === 'object') usage = { ...usage, ...chunk };
  }
  return { model, usage };
}

// OpenAI chat completions, OpenAI responses and Anthropic messages, in one shape.
// OpenAI counts cached tokens inside the input and reasoning tokens inside the output;
// Anthropic reports cache reads and writes separately from the input.
function readUsage(u: any): Usage | null {
  if (!u || typeof u !== 'object') return null;
  const input = u.prompt_tokens ?? u.input_tokens ?? 0;
  const output = u.completion_tokens ?? u.output_tokens ?? 0;
  const anthropic = 'cache_read_input_tokens' in u || 'cache_creation_input_tokens' in u;
  const cached = anthropic ? (u.cache_read_input_tokens ?? 0) : (u.prompt_tokens_details?.cached_tokens ?? u.input_tokens_details?.cached_tokens ?? 0);
  const reasoning = u.completion_tokens_details?.reasoning_tokens ?? u.output_tokens_details?.reasoning_tokens ?? 0;
  return {
    inputTokens: anthropic ? input : input - cached,
    cachedInputTokens: cached,
    cacheWriteTokens: u.cache_creation_input_tokens ?? 0,
    outputTokens: output - reasoning,
    reasoningTokens: reasoning,
  };
}

// OpenRouter names models 'vendor/model': price those by the part after the slash.
function price(model: string | null, u: Usage): number | null {
  const name = model?.split('/').pop();
  const key = Object.keys(PRICES)
    .filter((k) => name?.startsWith(k))
    .sort((a, b) => b.length - a.length)[0];
  const rate = key ? PRICES[key] : undefined;
  if (!rate) return null;
  const perToken = u.inputTokens * rate.input + u.cachedInputTokens * (rate.cachedInput ?? rate.input) + u.cacheWriteTokens * (rate.cacheWrite ?? rate.input) + (u.outputTokens + u.reasoningTokens) * rate.output;
  return perToken / 1_000_000;
}

export function totals(calls: Call[]): Totals {
  const sum: Totals = { calls: calls.length, usage: { inputTokens: 0, cachedInputTokens: 0, cacheWriteTokens: 0, outputTokens: 0, reasoningTokens: 0 }, costUsd: 0, unpricedCalls: 0 };
  for (const call of calls) {
    for (const key of Object.keys(sum.usage) as (keyof Usage)[]) sum.usage[key] += call.usage?.[key] ?? 0;
    if (call.costUsd !== null) sum.costUsd += call.costUsd;
    else if (!call.error) sum.unpricedCalls++;
  }
  return sum;
}

/** Totals per model, keyed by the model that answered (or was asked, if it did not say). */
export function byModel(calls: Call[]): Record<string, Totals> {
  const groups: Record<string, Call[]> = {};
  for (const call of calls) (groups[call.modelUsed ?? call.model ?? 'unknown'] ??= []).push(call);
  return Object.fromEntries(Object.entries(groups).map(([model, list]) => [model, totals(list)]));
}

export const callsOf = (sessions: Session[]): Call[] => sessions.flatMap((s) => s.calls);
