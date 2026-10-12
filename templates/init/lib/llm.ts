// The default model for graders and judges: every grader and judge without an `llm` of its own uses it.
// Choose the harness for your provider (see lib/harnesses.ts) and fill in the model. To give a grader
// or the judge a different model, `evalthis add model <name>`.
import { openAICompatible } from './harnesses.ts';
import type { Llm } from './harnesses.ts';

export const llm: Llm = openAICompatible({
  model: '', // the provider's name for the model
  baseUrl: '', // up to the version: https://api.openai.com/v1, https://openrouter.ai/api/v1, http://localhost:11434/v1
  apiKeyEnv: '', // NAME of the environment variable holding the key (set it, or put it in .env); '' if none is needed
});
