// Preloaded with NODE_OPTIONS=--import: replaces fetch so no test reaches a provider.
// Answers OpenAI-style chat completions and Anthropic-style messages. Every such request is appended to $MOCK_LOG. Markers in a prompt steer the answer:
//   [fail]         the grader says pass: false
//   [http-error]   the call fails with a 500
//   [override]     the judge passes whatever the grades say
//   [other-model]  the answer comes from a model that is not in lib/pricing.ts
//   [stream]       the answer is server-sent events
// Each answer reports 100 input tokens (40 cached) and 20 output tokens (5 reasoning).
import { appendFileSync } from 'node:fs';

globalThis.fetch = async (url, init) => {
  const anthropic = String(url).endsWith('/messages');
  if (!anthropic && !String(url).endsWith('/chat/completions')) return new Response('{"not":"a model"}');
  const body = JSON.parse(init.body);
  const prompt = body.messages.at(-1).content;
  const schema = anthropic ? body.tools[0].input_schema : body.response_format.json_schema.schema;
  const auth = init.headers.authorization ?? init.headers['x-api-key'];
  appendFileSync(process.env.MOCK_LOG, JSON.stringify({ url, auth, model: body.model, prompt, schema, tool_choice: body.tool_choice }) + '\n');

  if (prompt.includes('[http-error]')) return new Response('provider exploded', { status: 500, statusText: 'Internal Server Error' });
  let answer;
  if (prompt.includes('\n\nGrades:\n')) {
    const pass = prompt.includes('[override]') || !prompt.includes('"pass": false');
    answer = { pass, score: pass ? 0.9 : 0.1, reason: pass ? 'good enough' : 'a grader failed' };
  } else {
    const pass = !prompt.split('\n\nInput:\n')[0].includes('[fail]');
    answer = { pass, reason: pass ? 'fine' : 'forced failure' };
    if (schema.properties.category) answer.category = 'tone';
  }
  if (anthropic) {
    // Anthropic reports cache reads and writes apart from the input tokens.
    return new Response(
      JSON.stringify({
        model: body.model,
        content: [{ type: 'tool_use', name: 'result', input: answer }],
        usage: { input_tokens: 100, cache_read_input_tokens: 40, cache_creation_input_tokens: 10, output_tokens: 20 },
      }),
    );
  }
  const completion = {
    model: prompt.includes('[other-model]') ? 'mystery-model-1' : 'gpt-5-mini-2025-08-07',
    choices: [{ message: { content: JSON.stringify(answer) } }],
    usage: { prompt_tokens: 100, completion_tokens: 20, prompt_tokens_details: { cached_tokens: 40 }, completion_tokens_details: { reasoning_tokens: 5 } },
  };
  if (prompt.includes('[stream]')) {
    return new Response(`data: ${JSON.stringify(completion)}\n\ndata: [DONE]\n\n`, { headers: { 'content-type': 'text/event-stream' } });
  }
  return new Response(JSON.stringify(completion));
};
