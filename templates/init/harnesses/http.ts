// What the harnesses that make plain HTTP calls share. Reuse it in your own.
import process from 'node:process';

/** The key held by the environment variable `name`; undefined when `name` is empty (no key needed). */
export function apiKey(name: string): string | undefined {
  if (!name) return undefined;
  const key = process.env[name];
  if (!key) throw new Error(`${name} is not set: export it or put it in .env`);
  return key;
}

/** The parsed JSON body, or an error carrying the start of the provider's message. */
export async function json(res: Response): Promise<unknown> {
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}: ${(await res.text()).slice(0, 300)}`);
  return res.json();
}

export function need(harness: string, option: string, value: string): void {
  if (!value) throw new Error(`${harness}() needs a ${option}: set it where the harness is used (the default model is in lib/llm.ts)`);
}
