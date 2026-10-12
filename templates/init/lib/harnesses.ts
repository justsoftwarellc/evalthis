// How to call a provider. A harness turns (prompt, schema) into one model call and returns the
// parsed object. Pick the one that speaks your provider's API:
//
//   openAICompatible  chat completions: OpenAI, OpenRouter, LiteLLM, Ollama, vLLM, Azure, most gateways
//   anthropic         Anthropic's Messages API
//
// Another API (Gemini, Bedrock, an SDK)? Write a function with the `Llm` signature and use it the
// same way; either harness below is a template. Calls made with `fetch` are recorded in the results.
import process from 'node:process';

/** Ask `prompt`, get back an object shaped like the JSON Schema `schema`. */
export type Llm = <T>(prompt: string, schema: object) => Promise<T>;

export interface HarnessOptions {
  /** The provider's name for the model. */
  model: string;
  /** Where the API lives, up to its version: https://api.openai.com/v1, http://localhost:11434/v1 */
  baseUrl: string;
  /** NAME of the environment variable that holds the API key. Leave empty for servers that need none. */
  apiKeyEnv?: string;
}

export function openAICompatible(options: HarnessOptions): Llm {
  return async <T>(prompt: string, schema: object) => {
    const apiKey = apiKeyFor('openAICompatible', options);
    const res = await fetch(`${options.baseUrl.replace(/\/+$/, '')}/chat/completions`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', ...(apiKey ? { authorization: `Bearer ${apiKey}` } : {}) },
      body: JSON.stringify({
        model: options.model,
        messages: [{ role: 'user', content: prompt }],
        response_format: { type: 'json_schema', json_schema: { name: 'result', strict: true, schema } },
      }),
    });
    const body = (await ok(res)) as { choices: { message: { content: string } }[] };
    return JSON.parse(body.choices[0].message.content) as T;
  };
}

export function anthropic(options: Omit<HarnessOptions, 'baseUrl'> & { baseUrl?: string; maxTokens?: number }): Llm {
  const { baseUrl = 'https://api.anthropic.com/v1', apiKeyEnv = 'ANTHROPIC_API_KEY', maxTokens = 4096 } = options;
  return async <T>(prompt: string, schema: object) => {
    const apiKey = apiKeyFor('anthropic', { ...options, baseUrl, apiKeyEnv });
    // Structured output: force a call to a tool whose input is the schema.
    const res = await fetch(`${baseUrl.replace(/\/+$/, '')}/messages`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'anthropic-version': '2023-06-01', ...(apiKey ? { 'x-api-key': apiKey } : {}) },
      body: JSON.stringify({
        model: options.model,
        max_tokens: maxTokens,
        messages: [{ role: 'user', content: prompt }],
        tools: [{ name: 'result', description: 'Return the result.', input_schema: schema }],
        tool_choice: { type: 'tool', name: 'result' },
      }),
    });
    const body = (await ok(res)) as { content: { type: string; input?: unknown }[] };
    const call = body.content.find((block) => block.type === 'tool_use');
    if (!call) throw new Error('the model did not return a result');
    return call.input as T;
  };
}

function apiKeyFor(harness: string, { model, baseUrl, apiKeyEnv }: HarnessOptions): string | undefined {
  if (!model || !baseUrl) throw new Error(`${harness}() needs a model and a baseUrl: set them where it is called (the default model is in lib/llm.ts)`);
  if (!apiKeyEnv) return undefined;
  const apiKey = process.env[apiKeyEnv];
  if (!apiKey) throw new Error(`${apiKeyEnv} is not set: export it or put it in .env`);
  return apiKey;
}

async function ok(res: Response): Promise<unknown> {
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}: ${(await res.text()).slice(0, 300)}`);
  return res.json();
}
