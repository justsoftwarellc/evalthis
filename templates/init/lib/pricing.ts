// USD per million tokens, used to put a dollar cost on every model call in the results.
// Check your provider's price list and add the models you use: the longest key that
// starts the model name wins, so 'gpt-5-mini' also prices 'gpt-5-mini-2025-08-07' and, on OpenRouter,
// 'openai/gpt-5-mini' (the vendor prefix is ignored). When the provider reports the cost itself, as
// OpenRouter does, that is used instead and this table is only the fallback.
// A model that is not listed still gets its tokens recorded, but its cost shows as unpriced.
export interface Price {
  input: number;
  output: number;
  /** Cached input tokens. Defaults to `input`. */
  cachedInput?: number;
  /** Tokens written to a prompt cache. Defaults to `input`. */
  cacheWrite?: number;
}

export const PRICES: Record<string, Price> = {
  'gpt-5-mini': { input: 0.25, cachedInput: 0.025, output: 2 },
  'gpt-4o-mini': { input: 0.15, cachedInput: 0.075, output: 0.6 },
  'gpt-4o': { input: 2.5, cachedInput: 1.25, output: 10 },
};
