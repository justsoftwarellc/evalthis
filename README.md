# evalthis

Evals for LLM orchestrations, written like unit tests. You have a function in your own code that
calls an LLM (or several). Given an input, does it produce the right kind of output? evalthis
automates that check.

An eval is a `*.eval.ts` file:

1. **Run** your function on each case input.
2. **Grade** the output with several LLM graders, each checking one aspect.
3. **Judge**: one final LLM call reads the grades, the output and the expected output, and returns
   pass or fail with a score.

```ts
// evals/summarize.eval.ts
import { evaluate } from './lib/evalthis.ts';
import { summarize } from '../src/summarize.ts';

evaluate('summarize', {
  run: summarize,
  cases: [{ name: 'short article', input: 'The council voted...', expected: 'Two sentences naming the vote and its outcome.' }],
  graders: [{ name: 'faithful', prompt: 'Does the summary state only facts present in the input?' }],
  judge: { name: 'strict', prompt: 'Faithfulness is mandatory. Fail if any grader failed.' },
});
```

```sh
cargo install --path .
cd my-node-project
evalthis init                       # writes ./evals: the framework and one working example
npm install --prefix evals          # Pi Durable, the default harness (skip it if you use another)
export OPENROUTER_API_KEY=...       # or put it in .env; the model is set in evals/lib/llm.ts
evalthis run                        # every eval; `evalthis run summarize` for one. Exits 1 if a case fails
evalthis add eval reply             # also: add cases|grader|judge|model <name>
```

```
summarize
  ✓ short article    faithful ✓  max-2-sentences ✓
  ✗ long report      faithful ✓  max-2-sentences ✗
      max-2-sentences: four sentences, the limit is two
      strict: fails, the length limit is a hard requirement

1 passed, 1 failed
6 calls · in 1,240 · cached 300 · out 290 · reasoning 120 · $0.0012
  gpt-5-mini-2025-08-07: 6 calls · in 1,240 · cached 300 · out 290 · reasoning 120 · $0.0012
Full results: evals/results/2026-10-12T01-20-00-000Z.json
Transcript:   evals/results/2026-10-12T01-20-00-000Z.md
```

`init` and `add` never overwrite existing files unless `--force`; `--dry-run` shows what would be
written. `evalthis run` is `node evals/lib/run.ts [name]` plus a Node version check, so CI needs
only Node 22.18+ (`npm run eval`).

## What it generates

```
evals/
  summarize.eval.ts     an eval: wires a run function, cases, graders and a judge
  cases/                inputs and expected outputs, reusable across evals
  graders/              one grader per file
  judges/               one judge per file
  lib/evalthis.ts       evaluate(), the types, and how one eval runs: run, grade, judge
  lib/run.ts            the entry point: finds the evals, reports, writes results
  lib/trace.ts          records every model call: transcript, tokens, cost
  lib/pricing.ts        USD per million tokens; edit it for the models you use
  lib/transcript.ts     the Markdown transcript and the token summary
  lib/llm.ts            the default model for graders and judges
  harnesses/            how to call a model: pi-durable.ts (default), openai.ts, anthropic.ts,
                        compose.ts (retry, fallback), and what they share
  models/               one model + harness per file, for a grader or judge that needs its own
  results/              one JSON file per run, git-ignored
```

## Observing a run

Every run writes two files, `results/<time>.json` and `results/<time>.md`: the same record, one for
programs and one to read. They hold, for each case, the input, expected output, output, every grade and
the verdict, and for each **session** (the run function, each grader, the judge) every model call:

- the model asked for and the model that answered,
- the full request (all messages, the response schema) and the full response (content, tool calls),
- tokens split into input, cached, cache write, output and reasoning, the cost in USD, latency, HTTP
  status and any error,
- totals per session, per case, per eval, per model and for the run.

Calls are recorded by wrapping the global `fetch` for the duration of the run, so they include the
model calls your own orchestration makes, not just the graders'. Only chat-completions, responses and
messages endpoints are recorded, and never headers, so API keys stay out of the files. A client that
does not use the global `fetch` is not seen (its session says so). Streamed responses are kept as raw
events, with the model and token counts read from them. Cost is what the provider reports (OpenRouter
does) or else comes from `lib/pricing.ts`: add your models there, or the call shows as unpriced rather
than free. The results contain your prompts and outputs, so they are
git-ignored.

## Any provider: harnesses

A **harness** (`harnesses/`) turns options into an `Llm`, a function `(prompt, schema) =>
Promise<object>`. Three come with the project:

- `piDurable` (the default) runs each question on [Pi Durable](https://github.com/earendil-works/pi/tree/main/packages/durable),
  a durable agent harness built on pi-ai, with OpenRouter as the provider (`OPENROUTER_API_KEY`). The
  schema is a `result` tool the model must call, so any model with tool calling works. It composes:
  pass other pi-ai `providers`, `extensions` (tools the model may use while it works), a `storage`,
  `instructions`, a `thinkingLevel`. Its packages are installed with `npm install --prefix evals` and
  loaded on first use, so projects on another harness never need them. Every question is a new
  conversation in its own SQLite file, in a temp directory made for that run alone and deleted when it
  ends. Nothing carries over between questions, evals or runs, and runs side by side never collide.
- `openai` speaks OpenAI's chat completions API, which most gateways and local servers share (set
  `baseUrl`): LiteLLM, Ollama, vLLM, Azure.
- `anthropic` speaks Anthropic's Messages API.

Harnesses are functions, so they compose: `retry(llm, 2)` and `fallback(a, b)` in `harnesses/compose.ts`
wrap one. Any other API is a function with the same signature. Set the default in `lib/llm.ts`, which
every grader and judge uses. `evalthis add model <name>` writes `models/<name>.ts` for one model, and a
grader or the judge uses it with `llm: thatModel`, so each can run on a different model or provider.

Everything is plain TypeScript that Node runs directly, with no build step; the only dependencies are the
default harness's packages. `lib/` and `harnesses/` are copied into your project, so you own them and can
edit them (concurrency, retries, another provider).
Wiring happens only in `*.eval.ts`; cases, graders and judges never import each other.
With no `judge`, a case passes when every grader passes and no extra LLM call is made.

Templates live in `templates/` and are embedded verbatim, so what you read there is what gets written.
