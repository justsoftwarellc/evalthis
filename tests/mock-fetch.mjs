// Preloaded with NODE_OPTIONS=--import: replaces fetch so no test reaches a provider.
// Answers three shapes of request: OpenAI chat completions with a response_format (the openai
// harness), the same with a `result` tool (Pi Durable, which always streams), and Anthropic messages.
// Every such request is appended to $MOCK_LOG. Markers in a prompt steer the answer:
//   [fail]         the grader says pass: false
//   [http-error]   the call fails with a 500
//   [override]     the judge passes whatever the grades say
//   [other-model]  the answer comes from a model that is not in lib/pricing.ts
//   [stream]       the answer is server-sent events
// Each answer reports 100 input tokens (40 cached) and 20 output tokens (5 reasoning); the Pi Durable
// ones also report a cost, as OpenRouter does.
import { appendFileSync } from 'node:fs';

globalThis.fetch = async (url, init) => {
  const path = new URL(String(url)).pathname;
  const anthropic = path.endsWith('/messages');
  if (!anthropic && !path.endsWith('/chat/completions')) return new Response('{"not":"a model"}');
  const body = JSON.parse(init.body);
  const last = body.messages.at(-1).content;
  const prompt = typeof last === 'string' ? last : last.map((block) => block.text ?? '').join('');
  const resultTool = body.tools?.find((tool) => tool.function?.name === 'result');
  const schema = anthropic ? body.tools[0].input_schema : resultTool ? resultTool.function.parameters : body.response_format.json_schema.schema;
  const headers = new Headers(init.headers);
  const auth = headers.get('authorization') ?? headers.get('x-api-key');
  appendFileSync(process.env.MOCK_LOG, JSON.stringify({ url: String(url), auth, model: body.model, prompt, turns: body.messages.length, schema, tool_choice: body.tool_choice, stream: body.stream === true }) + '\n');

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
  if (anthropic && body.stream) {
    // What Pi Durable's Anthropic provider reads: the input side arrives first, the output side last.
    const event = (type, data) => `event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`;
    const usage = { input_tokens: 100, cache_read_input_tokens: 40, cache_creation_input_tokens: 10, output_tokens: 1 };
    return new Response(
      event('message_start', { message: { id: 'msg_1', type: 'message', role: 'assistant', model: body.model, content: [], stop_reason: null, usage } }) +
        event('content_block_start', { index: 0, content_block: { type: 'tool_use', id: 'toolu_1', name: 'result', input: {} } }) +
        event('content_block_delta', { index: 0, delta: { type: 'input_json_delta', partial_json: JSON.stringify(answer) } }) +
        event('content_block_stop', { index: 0 }) +
        event('message_delta', { delta: { stop_reason: 'tool_use' }, usage: { output_tokens: 20 } }) +
        event('message_stop', {}),
      { headers: { 'content-type': 'text/event-stream' } },
    );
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
  const model = prompt.includes('[other-model]') ? 'mystery-model-1' : resultTool ? body.model : 'gpt-5-mini-2025-08-07';
  const usage = { prompt_tokens: 100, completion_tokens: 20, prompt_tokens_details: { cached_tokens: 40 }, completion_tokens_details: { reasoning_tokens: 5 } };
  if (resultTool) {
    const call = { id: 'call_1', type: 'function', function: { name: 'result', arguments: JSON.stringify(answer) } };
    const chunk = (data) => `data: ${JSON.stringify({ id: 'gen-1', model, ...data })}\n\n`;
    const events =
      chunk({ choices: [{ index: 0, delta: { role: 'assistant', tool_calls: [{ index: 0, id: call.id, type: 'function', function: { name: 'result', arguments: '' } }] } }] }) +
      chunk({ choices: [{ index: 0, delta: { tool_calls: [{ index: 0, function: { arguments: call.function.arguments } }] } }] }) +
      chunk({ choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }] }) +
      chunk({ choices: [], usage: { ...usage, cost: 0.000123 } }) +
      'data: [DONE]\n\n';
    return new Response(events, { headers: { 'content-type': 'text/event-stream' } });
  }
  const completion = { model, choices: [{ message: { content: JSON.stringify(answer) } }], usage };
  if (prompt.includes('[stream]')) {
    return new Response(`data: ${JSON.stringify(completion)}\n\ndata: [DONE]\n\n`, { headers: { 'content-type': 'text/event-stream' } });
  }
  return new Response(JSON.stringify(completion));
};
