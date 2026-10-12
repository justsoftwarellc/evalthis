// Formats a run for people: the one-line token summary and the Markdown transcript that sits
// next to the results JSON. The JSON is the complete record; this is the same data, readable.
import type { RunResult } from './evalthis.ts';
import { totals } from './trace.ts';
import type { Call, Totals } from './trace.ts';

const num = (n: number) => n.toLocaleString('en-US');

/** "6 calls · in 1,240 · cached 300 · out 290 · reasoning 120 · $0.0012" */
export function summary(t: Totals): string {
  const u = t.usage;
  const parts = [`${t.calls} call${t.calls === 1 ? '' : 's'}`, `in ${num(u.inputTokens)}`, `cached ${num(u.cachedInputTokens)}`];
  if (u.cacheWriteTokens) parts.push(`cache write ${num(u.cacheWriteTokens)}`);
  parts.push(`out ${num(u.outputTokens)}`, `reasoning ${num(u.reasoningTokens)}`);
  parts.push(`$${t.costUsd.toFixed(4)}${t.unpricedCalls ? ` + ${t.unpricedCalls} unpriced` : ''}`);
  return parts.join(' · ');
}

export function transcript(run: RunResult): string {
  const out = [`# Eval run ${run.startedAt}`, '', `${run.durationMs} ms on node ${run.node}${run.filter ? `, eval "${run.filter}"` : ''}`, '', summary(run.totals), ''];
  if (Object.keys(run.models).length) out.push('## Models', '', ...Object.entries(run.models).map(([model, t]) => `- **${model}**: ${summary(t)}`), '');
  if (run.totals.unpricedCalls) out.push('_Unpriced calls: add their model to `lib/pricing.ts`._', '');

  for (const e of run.evals) {
    out.push(`## ${e.name}`, '', summary(e.totals), '');
    for (const g of e.graders) out.push(`**Grader \`${g.name}\`**`, block(g.prompt), ...(g.schema ? ['schema:', block(json(g.schema))] : []), '');
    if (e.judge) out.push(`**Judge \`${e.judge.name}\`**`, block(e.judge.prompt), '');

    for (const c of e.cases) {
      out.push(`### ${c.verdict.pass ? '✓' : '✗'} ${c.name}`, '', `${c.durationMs} ms · ${summary(c.totals)}`, '');
      out.push('**Input**', block(show(c.input)), '');
      if (c.expected !== undefined) out.push('**Expected**', block(show(c.expected)), '');
      if (c.error) out.push(`**Run threw:** ${c.error}`, '');
      else out.push('**Output**', block(show(c.output)), '');
      out.push(`**Verdict:** ${c.verdict.pass ? 'pass' : 'fail'}, score ${c.verdict.score}: ${c.verdict.reason}`, '');
      for (const g of c.grades) out.push(`- \`${g.grader}\` ${g.pass ? 'pass' : 'fail'}: ${g.reason}`);
      if (c.grades.length) out.push('');

      for (const s of c.sessions) {
        out.push(`#### Session: ${s.kind === 'run' ? 'run function' : `${s.kind} \`${s.name}\``}`, '', `${s.durationMs} ms · ${summary(s.totals)}`, '');
        if (!s.calls.length) out.push(s.kind === 'run' ? '_No model calls seen: either it made none, or its client does not use the global fetch._' : '_No model calls._', '');
        s.calls.forEach((call, i) => out.push(...callSection(call, i + 1)));
      }
    }
  }
  return out.join('\n') + '\n';
}

function callSection(call: Call, n: number): string[] {
  const model = call.modelUsed && call.modelUsed !== call.model ? `${call.model} → ${call.modelUsed}` : (call.model ?? 'unknown model');
  const lines = [`##### Call ${n}: ${model}`, '', `${call.latencyMs} ms · HTTP ${call.status ?? 'none'}${call.streamed ? ' · streamed' : ''} · ${summary(totals([call]))}`, ''];
  if (call.error) lines.push(`**Error:** ${call.error}`, '');
  for (const [role, content] of messages(call.request)) lines.push(`**${role}**`, block(content), '');
  const request = call.request as any;
  const tools = (request?.tools ?? []).map((t: any) => ({ name: t.function?.name ?? t.name, schema: t.function?.parameters ?? t.input_schema ?? t.parameters }));
  if (tools.length) lines.push('**tools offered**', block(json(tools)), '');
  const schema = request?.response_format?.json_schema?.schema;
  if (schema) lines.push('**response schema**', block(json(schema)), '');
  lines.push('**response**', block(call.streamed && typeof call.response === 'string' ? streamedReply(call.response) : reply(call.response)), '');
  return lines;
}

// Strings as they are, everything else as JSON.
const json = (v: unknown) => JSON.stringify(v, null, 2) ?? '';
const show = (v: unknown) => (typeof v === 'string' ? v : json(v));
const text = (v: any): string => (v == null ? '' : typeof v === 'string' ? v : Array.isArray(v) ? v.map(text).join('\n') : typeof v.text === 'string' ? v.text : json(v));

// A fenced block that the text cannot break out of.
function block(content: string): string {
  const longest = Math.max(0, ...(content.match(/`+/g) ?? []).map((run) => run.length));
  const fence = '`'.repeat(Math.max(3, longest + 1));
  return `${fence}text\n${content}\n${fence}`;
}

// The request as role/text pairs, for chat completions, responses and messages alike.
function messages(request: any): [string, string][] {
  if (!request || typeof request !== 'object') return [['request', text(request)]];
  const pairs: [string, string][] = [];
  const system = request.system ?? request.instructions;
  if (system) pairs.push(['system', text(system)]);
  const list = Array.isArray(request.messages) ? request.messages : Array.isArray(request.input) ? request.input : request.input !== undefined ? [{ role: 'user', content: request.input }] : [];
  for (const m of list) {
    const body = [text(m.content ?? m.output), m.tool_calls ? json(m.tool_calls) : ''].filter(Boolean).join('\n');
    pairs.push([m.role ?? m.type ?? 'message', body]);
  }
  return pairs.length ? pairs : [['request', json(request)]];
}

// The answer of a streamed response, put back together from its deltas: text and tool calls, for
// chat completions, the responses API and Anthropic messages.
function streamedReply(stream: string): string {
  let said = '';
  const calls: Record<string, { name: string; args: string }> = {};
  for (const line of stream.split('\n')) {
    if (!line.startsWith('data:')) continue;
    let event: any;
    try {
      event = JSON.parse(line.slice(5));
    } catch {
      continue; // [DONE]
    }
    const delta = event.choices?.[0]?.delta;
    said += delta?.content ?? '';
    for (const call of delta?.tool_calls ?? []) {
      const slot = (calls[`c${call.index ?? 0}`] ??= { name: '', args: '' });
      slot.name ||= call.function?.name ?? '';
      slot.args += call.function?.arguments ?? '';
    }
    if (event.type === 'response.output_text.delta') said += event.delta;
    if (event.type === 'content_block_start' && event.content_block?.type === 'tool_use') calls[`b${event.index}`] = { name: event.content_block.name, args: '' };
    if (event.type === 'content_block_delta') {
      said += event.delta?.text ?? '';
      if (event.delta?.partial_json) calls[`b${event.index}`].args += event.delta.partial_json;
    }
  }
  return [said, ...Object.values(calls).map((c) => `${c.name}(${c.args})`)].filter(Boolean).join('\n');
}

function reply(response: any): string {
  if (typeof response === 'string') return response;
  const message = response?.choices?.[0]?.message;
  if (message) return [text(message.content), message.tool_calls ? json(message.tool_calls) : ''].filter(Boolean).join('\n');
  if (Array.isArray(response?.content)) return response.content.map((b: any) => (b.type === 'text' ? b.text : json(b))).join('\n');
  if (Array.isArray(response?.output)) return response.output.map((item: any) => (item.type === 'message' ? text(item.content) : json(item))).join('\n');
  return json(response);
}
