// The default model for graders and judges: every grader and judge without an `llm` of its own uses it.
// Harnesses live in harnesses/: piDurable (Pi Durable on OpenRouter, needs OPENROUTER_API_KEY and
// `npm install` in this folder), openai and anthropic. Swap the one below, or change the model.
// To give a grader or the judge a different model, `evalthis add model <name>`.
import { piDurable } from '../harnesses/pi-durable.ts';
import type { Llm } from '../harnesses/types.ts';

export const llm: Llm = piDurable({ model: 'openai/gpt-5-mini' });
