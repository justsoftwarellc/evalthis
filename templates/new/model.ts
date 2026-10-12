import type { Llm } from '../lib/evalthis.ts';
import { piDurable } from '../harnesses/pi-durable.ts';

// One model and the harness that calls it. piDurable goes through OpenRouter by default; swap in
// `openai({ model })` or `anthropic({ model })` from harnesses/, or your own harness.
export const {{ident}}: Llm = piDurable({
  model: '', // the provider's name for the model, e.g. 'openai/gpt-5-mini' on OpenRouter
});
