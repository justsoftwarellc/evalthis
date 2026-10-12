# Refactor plan: evals as unit tests for LLM orchestrations

## Goal

A user has an LLM orchestration (a function in their own code). They want to know whether, given
an input, it produces the right kind of output, and they want that check automated.

evalthis should satisfy exactly that and nothing more. An eval should read like a unit test:

1. **Run** the user's function on a case input.
2. **Grade** the output with several LLM graders, each checking one aspect.
3. **Judge**: one final LLM call reads the grades, the output and the expected output, and returns
   pass or fail with a score.

"Lightweight" decides every trade-off. If a feature is not needed for the three steps above, it is
out.

## Vocabulary

| Term | What it is |
| --- | --- |
| **Eval** | A `*.eval.ts` file. Wires a run function, cases, graders and a judge together. |
| **Run function** | The user's orchestration. Takes a case `input`, returns an output. evalthis never generates or edits it. |
| **Case** | `{ name, input, expected? }`. `input` and `expected` are any JSON-serializable value. |
| **Grader** | One LLM call about one aspect: the input + the output + the grader's `prompt` + the schema of the grade. |
| **Grade** | What a grader returns. Default schema `{ pass: boolean, reason: string }`. |
| **Judge** | One LLM call: the grades + the output + the expected output + the judge's `prompt`. |
| **Verdict** | What the judge returns: `{ pass: boolean, score: number, reason: string }`. |
| **llm** | The single function graders and judges call. The only code that knows a provider, model or API key. |

There are no models, harnesses, subjects, agents, orchestrators, cost graders or config files.

## What the user writes

```ts
// evals/summarize.eval.ts
import { evaluate } from './lib/evalthis.ts';
import { summarize } from '../src/summarize.ts';
import { articles } from './cases/articles.ts';
import { faithful } from './graders/faithful.ts';
import { maxSentences } from './graders/max-sentences.ts';
import { strict } from './judges/strict.ts';

evaluate('summarize', {
  run: summarize,
  cases: articles,
  graders: [faithful, maxSentences(2)],
  judge: strict,
});
```

Everything can also be written inline in the eval file, and moved to its folder when a second
eval needs it:

```ts
evaluate('summarize', {
  run: (input) => summarize(input),
  cases: [{ name: 'short article', input: 'The council voted...', expected: 'Two sentences naming the vote and its outcome.' }],
  graders: [{ name: 'faithful', prompt: 'Does the summary state only facts present in the input?' }],
  judge: { name: 'strict', prompt: 'Faithfulness is mandatory. Fail if any grader failed.' },
});
```

## Contract

```ts
type Llm = <T>(prompt: string, schema: object) => Promise<T>;

interface Case<Input, Expected = unknown> {
  name: string;
  input: Input;
  expected?: Expected;
}

interface Grader {
  name: string;
  prompt: string;
  schema?: object; // JSON Schema of the grade; must include `pass: boolean`
  llm?: Llm; //       a different model for this grader
}

interface Judge {
  name: string;
  prompt: string;
  llm?: Llm;
}

interface Grade { pass: boolean; reason: string; [extra: string]: unknown }
interface Verdict { pass: boolean; score: number; reason: string }

function evaluate<Input, Output>(name: string, spec: {
  run: (input: Input) => Output | Promise<Output>;
  cases: Case<Input>[];
  graders: Grader[];
  judge?: Judge;
}): void;
```

Rules:

- `evaluate` infers `Input` from `run`, so a malformed case is a type error in the editor.
- `input` is passed to `run` unchanged. Objects are serialized to JSON only when they go into a
  grading prompt.
- Graders see the input and the output. Without the input, checks such as "faithful to the source"
  cannot work.
- A custom grade schema may add fields (a score, a category) but must keep `pass: boolean`. The
  extra fields are passed to the judge.
- With no `judge`, the verdict is "every grader passed" and no extra LLM call is made.
- If `run` throws, the case fails and is not graded. If a grader's LLM call fails, that grade is a
  fail with the error as its reason.

## Folder structure

```
evals/
  summarize.eval.ts      an eval: imports a run function, cases, graders and a judge
  reply.eval.ts

  cases/                 inputs and expected outputs, reusable across evals
    articles.ts          export const articles: Case<string>[]
    fixtures/            large inputs kept as files

  graders/               one grader per file
    faithful.ts
    max-sentences.ts     a parameterized grader: maxSentences(2)

  judges/                one judge per file
    strict.ts

  lib/                   the framework; generated once, owned by the user
    evalthis.ts          evaluate(): run, grade, judge, report
    llm.ts               the one LLM call; model and provider are set here

  results/               one JSON file per run, git-ignored
  package.json           marks the folder as ES modules
  tsconfig.json          editor type-checking
```

Composition rules:

- Wiring happens only in `*.eval.ts`. Cases, graders and judges never import each other.
- There is no config file and no registry. `evalthis run` finds every `*.eval.ts` under `evals/`.
- No folder per eval: it makes sharing cases and graders awkward.

## CLI

| Command | Does |
| --- | --- |
| `evalthis init` | Writes `lib/`, one working example of each piece, `package.json`, `tsconfig.json`, `.gitignore`. Adds `npm run eval`. |
| `evalthis run [name]` | Runs every eval, or the one named. Exits 1 if any case fails. |
| `evalthis add eval <name>` | Writes `evals/<name>.eval.ts`. |
| `evalthis add cases <name>` | Writes `evals/cases/<name>.ts`. |
| `evalthis add grader <name>` | Writes `evals/graders/<name>.ts`. |
| `evalthis add judge <name>` | Writes `evals/judges/<name>.ts`. |

`add` writes one file and prints the import line to paste into an eval. `--force` and `--dry-run`
stay as they are.

Expected output:

```
$ evalthis init
Evals in evals/

  + example.eval.ts        a working eval to copy
  + cases/example.ts       its inputs and expected outputs
  + graders/example.ts     one aspect of the output, checked by an LLM
  + judges/example.ts      reads the grades, decides pass or fail
  + lib/evalthis.ts        the framework: run, grade, judge, report
  + lib/llm.ts             the one LLM call; set your model here

Next
  1. export OPENAI_API_KEY=...   or put it in .env
  2. evalthis run
  3. evalthis add eval <name>    an eval for your own orchestration
```

```
$ evalthis run
summarize
  ✓ short article    faithful ✓  max-2-sentences ✓
  ✗ long report      faithful ✓  max-2-sentences ✗
      max-2-sentences: four sentences, the limit is two
      strict: fails, the length limit is a hard requirement

1 passed, 1 failed
Full results: evals/results/2026-10-12T01-20-00-000Z.json
```

```
$ evalthis add grader polite-tone
  + evals/graders/polite-tone.ts

Next
  1. Open evals/graders/polite-tone.ts   write the question the grader answers
  2. Add it to an eval:
       import { politeTone } from './graders/polite-tone.ts';
       graders: [..., politeTone],
```

## Generated framework

`lib/llm.ts`, about 25 lines: one function, `llm(prompt, schema)`, that calls an OpenAI-compatible
chat-completions endpoint with `response_format: json_schema` and returns the parsed object. Three
constants at the top: `MODEL`, `BASE_URL`, `API_KEY_ENV`. Any other provider is a rewrite of that
one function body.

`lib/evalthis.ts`, about 150 lines:

1. `evaluate()` registers an eval.
2. When run as the entry point (`node evals/lib/evalthis.ts [name]`), it loads `.env` if present,
   imports every `*.eval.ts`, and runs the registered evals.
3. Per case: call `run`, call each grader, call the judge (or apply "every grader passed").
4. Print the report, write `results/<timestamp>.json` with every input, output, grade and verdict.
5. Exit 1 if any case failed.

It is TypeScript that Node runs directly (Node 22.18+, no dependencies, no build step). The CLI's
`run` is that command plus the Node version check.

## What changes in this repo

The working tree currently holds an uncommitted intermediate design (TypeScript templates with
`models/`, `orchestrators/`, quality and cost graders, `eval.config.ts`, `status`, `rubric`). This
refactor replaces it.

Removed:

- Templates: `eval.config.ts`, `models/`, `orchestrators/`, `graders/quality/`, `graders/cost/`,
  `graders/final.ts`, `runner/`, `RUBRIC.md`, and all of `templates/new/` as it stands.
- Rust: `src/status.rs`, `src/config.rs` (no config file to read or edit), the `status` and
  `rubric` commands, the Markdown renderer in `src/ui.rs`.
- Concepts: pricing, token and cost tracking, cost grading, sessions, tool-call tracking, repeats,
  `minPassRate`.

Kept:

- `src/scaffold.rs` (no overwrite, `--dry-run`, the `package.json` script).
- `src/node.rs` (Node version check) and the color helpers in `src/ui.rs`.
- `install.sh`, `banner.sh`, the Node 22.18+ requirement.

New:

- `templates/init/`: `lib/evalthis.ts`, `lib/llm.ts`, `example.eval.ts`, `cases/example.ts`,
  `graders/example.ts`, `judges/example.ts`, `README.md`, `package.json`, `tsconfig.json`,
  `gitignore`.
- `templates/new/`: `eval.ts`, `cases.ts`, `grader.ts`, `judge.ts`.
- `add` subcommands: `eval`, `cases`, `grader`, `judge`.
- `run [name]`: an optional positional filter instead of pass-through runner flags.

## Steps

1. Write `lib/evalthis.ts` and `lib/llm.ts`; type-check them under `tsc --strict`.
2. Write the example eval, cases, grader and judge; run them against a mocked `fetch`.
3. Write the four `templates/new/` files.
4. Replace the template list in `src/templates.rs`; rewrite `init` and `add` in `src/commands.rs`;
   simplify `run`; delete `status`, `rubric`, `src/status.rs`, `src/config.rs`.
5. Rewrite `tests/cli.rs`. LLM calls are mocked by preloading a module that replaces
   `globalThis.fetch`. Cover: all pass, a failing grader, the judge overriding, no judge, `run`
   throwing, a grader call failing, object inputs, a custom grade schema, the name filter, exit
   codes.
6. Rewrite `README.md`, `HOW_TO_GUIDE.md` and the generated `README.md`.

## Open decisions

1. **The first run needs an API key.** Graders are LLM calls, so the example cannot pass offline as
   it does today. Without a key it fails with a message naming the variable to set. The alternative
   is an offline stand-in `llm`, which adds a concept; not recommended.
2. **Code graders.** Allowing `check: (output, input) => boolean` in place of `prompt` would make
   exact checks (valid JSON, max length) free and deterministic. It is outside the stated scenario,
   so it is not in this plan. Recommended as a follow-up.
3. **The example judge is an LLM judge** (`judges/example.ts`). An earlier sketch had
   `judges/all-must-pass.ts`; that rule is now what happens when `judge` is left out, so it does
   not need a file.
4. **Vendored framework.** `lib/` is copied into the project, so users can edit it, and upgrades
   are a manual diff. The alternative is an npm package.
5. **Sequential execution.** Cases and graders run one at a time. Parallelism is an edit to
   `lib/evalthis.ts` and can become an option later.
