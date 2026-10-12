// Anthropic's Messages API. Structured output is a forced call to a tool whose input is the schema.
//
//   anthropic({ model: 'claude-sonnet-5-5' })
import { apiKey, json, need } from './http.ts';
import type { Harness } from './types.ts';

export interface AnthropicOptions {
  /** The provider's name for the model. */
  model: string;
  /** Up to the version. Default: Anthropic. */
  baseUrl?: string;
  /** NAME of the environment variable holding the key. Default: ANTHROPIC_API_KEY. */
  apiKeyEnv?: string;
  maxTokens?: number;
}

export const anthropic: Harness<AnthropicOptions> = ({ model, baseUrl = 'https://api.anthropic.com/v1', apiKeyEnv = 'ANTHROPIC_API_KEY', maxTokens = 4096 }) => {
  return async <T>(prompt: string, schema: object) => {
    need('anthropic', 'model', model);
    const key = apiKey(apiKeyEnv);
    const res = await fetch(`${baseUrl.replace(/\/+$/, '')}/messages`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'anthropic-version': '2023-06-01', ...(key ? { 'x-api-key': key } : {}) },
      body: JSON.stringify({
        model,
        max_tokens: maxTokens,
        messages: [{ role: 'user', content: prompt }],
        tools: [{ name: 'result', description: 'Return the result.', input_schema: schema }],
        tool_choice: { type: 'tool', name: 'result' },
      }),
    });
    const body = (await json(res)) as { content: { type: string; input?: unknown }[] };
    const call = body.content.find((block) => block.type === 'tool_use');
    if (!call) throw new Error('the model did not return a result');
    return call.input as T;
  };
};
