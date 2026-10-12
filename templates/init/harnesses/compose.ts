// Harnesses are functions, so they compose: wrap an `Llm` to change how it fails.
//
//   llm: retry(piDurable({ model: 'openai/gpt-5-mini' }), 2)
//   llm: fallback(piDurable({ model: 'openai/gpt-5-mini' }), openai({ model: 'gpt-5-mini' }))
import type { Llm } from './types.ts';

/** Try again up to `times` more times when a call fails. */
export function retry(llm: Llm, times = 2): Llm {
  return async <T>(prompt: string, schema: object) => {
    for (let attempt = 0; ; attempt++) {
      try {
        return await llm<T>(prompt, schema);
      } catch (err) {
        if (attempt >= times) throw err;
      }
    }
  };
}

/** Use the first `Llm` that answers; throws the last error if none does. */
export function fallback(...llms: Llm[]): Llm {
  return async <T>(prompt: string, schema: object) => {
    let last: unknown = new Error('fallback() needs at least one llm');
    for (const llm of llms) {
      try {
        return await llm<T>(prompt, schema);
      } catch (err) {
        last = err;
      }
    }
    throw last;
  };
}
