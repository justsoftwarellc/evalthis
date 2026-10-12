// OpenAI's chat completions API, which most gateways and local servers also speak: OpenRouter,
// LiteLLM, Ollama, vLLM, Azure... Point `baseUrl` (and `apiKeyEnv`) at them.
//
//   openai({ model: 'gpt-5-mini' })
//   openai({ model: 'llama3.1', baseUrl: 'http://localhost:11434/v1', apiKeyEnv: '' })
import { apiKey, json, need } from './http.ts';
import type { Harness } from './types.ts';

export interface OpenAIOptions {
  /** The provider's name for the model. */
  model: string;
  /** Up to the version. Default: OpenAI. */
  baseUrl?: string;
  /** NAME of the environment variable holding the key. Default: OPENAI_API_KEY. '' sends no key. */
  apiKeyEnv?: string;
}

export const openai: Harness<OpenAIOptions> = ({ model, baseUrl = 'https://api.openai.com/v1', apiKeyEnv = 'OPENAI_API_KEY' }) => {
  return async <T>(prompt: string, schema: object) => {
    need('openai', 'model', model);
    const key = apiKey(apiKeyEnv);
    const res = await fetch(`${baseUrl.replace(/\/+$/, '')}/chat/completions`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', ...(key ? { authorization: `Bearer ${key}` } : {}) },
      body: JSON.stringify({
        model,
        messages: [{ role: 'user', content: prompt }],
        response_format: { type: 'json_schema', json_schema: { name: 'result', strict: true, schema } },
      }),
    });
    const body = (await json(res)) as { choices: { message: { content: string } }[] };
    return JSON.parse(body.choices[0].message.content) as T;
  };
};
