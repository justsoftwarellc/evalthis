import type { Llm } from '../lib/evalthis.ts';
import { openAICompatible } from '../lib/harnesses.ts';

// One model and the harness that knows how to call its provider. Use a different harness if
// yours is not OpenAI-compatible: `anthropic(...)`, or your own function (see lib/harnesses.ts).
export const {{ident}}: Llm = openAICompatible({
  model: '', // the provider's name for the model
  baseUrl: '', // up to the version: https://api.openai.com/v1, https://openrouter.ai/api/v1, http://localhost:11434/v1
  apiKeyEnv: '', // NAME of the environment variable holding the key (set it, or put it in .env); '' if none is needed
});
