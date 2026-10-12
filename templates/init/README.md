# Evals

Unit tests for an LLM orchestration: run your function, grade the output with LLM graders, let a
judge decide pass or fail.

```sh
# first, open lib/llm.ts: choose your provider's harness and set the model, base URL and key variable
evalthis run                 # every eval
evalthis run example         # one eval, by name
```

Without the CLI: `{{run_cmd}} [name]` (Node 22.18+, no dependencies, no build step). It exits 1 if any
case fails.

## Make it yours

1. **Add an eval.** `evalthis add eval <name>` writes `<name>.eval.ts`. Point `run` at your
   orchestration: any function from a case `input` to an output.
2. **Write cases.** An `input` and, usually, what you `expected`. Both can be any JSON value;
   `input` reaches `run` unchanged.
3. **Write graders.** Each is one question about one aspect of the output. A grader sees the input
   and the output. `evalthis add grader <name>`.
4. **Write the judge.** It reads the grades, the output and the expected output, and returns
   `{ pass, score, reason }`. `evalthis add judge <name>`. Leave `judge` out and a case passes when
   every grader passes.
5. **Run and read.** Failures print the reasons, and the run ends with the tokens and cost per model.
   Everything else is in `results/`: see below.

## Seeing everything

`results/<timestamp>.md` is the transcript to read; `results/<timestamp>.json` is the same record for
programs. For every case: the input, expected output, output, grades and verdict. For every session
(the run function, each grader, the judge): every model call with the model asked for and the model
that answered, the full request and response, tokens (input, cached, cache write, output, reasoning),
cost in USD, latency and errors. Totals are given per session, case, eval and model.

- Calls are recorded by wrapping the global `fetch`, so the model calls your own orchestration makes
  appear in the `run` session. Clients that do not use the global `fetch` are not seen; streamed
  responses are kept as raw events, without token counts.
- Only chat-completions, responses and messages requests are recorded, never headers.
- Costs come from `lib/pricing.ts`. A model that is not listed shows as unpriced, not as free.

Write everything inline in the eval file; move it to `cases/`, `graders/` or `judges/` when a second
eval needs it. `evalthis add cases|grader|judge <name>` prints the import line to paste.

## What is here

```
example.eval.ts      an eval: wires a run function, cases, graders and a judge
cases/               inputs and expected outputs
graders/             one grader per file
judges/              one judge per file
lib/evalthis.ts      evaluate() and the types an eval file imports; runs one eval
lib/run.ts           the entry point: finds the evals, reports, writes results
lib/trace.ts         records every model call: transcript, tokens, cost
lib/pricing.ts       USD per million tokens; edit it for the models you use
lib/transcript.ts    the Markdown transcript and the token summary
lib/llm.ts           the default model for graders and judges: you set it
lib/harnesses.ts     how to call a provider: openAICompatible, anthropic, or your own
models/              one model + harness per file (evalthis add model <name>)
results/             <time>.json and <time>.md per run (git-ignored)
```

## Changing things

| I want to... | Do this |
| --- | --- |
| Choose the default model or provider | `lib/llm.ts`: pick a harness from `lib/harnesses.ts` and set `model`, `baseUrl`, `apiKeyEnv` |
| Use a provider with its own API | Write a function `(prompt, schema) => Promise<object>` (see `lib/harnesses.ts`) and use it as the `llm` |
| Use a different model for one grader or the judge | `evalthis add model <name>`, then `llm: thatModel` on the grader or judge |
| Get a score or category from a grader | Give it a `schema` (JSON Schema); keep `pass: boolean`. Extra fields go to the judge |
| Run cases concurrently | Edit `lib/evalthis.ts`; everything runs one at a time |
| Get editor type-checking | `npm i -D typescript @types/node` |

If `run` throws, the case fails and is not graded. If a grader's LLM call fails, that grade is a
fail with the error as its reason.

Everything here was generated once and is yours to edit.
