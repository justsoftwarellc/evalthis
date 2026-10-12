// What an eval file imports: evaluate() registers an eval, and the types describe its parts.
// run.ts reads the registry and reports; nothing in this file imports it.
//
// Per case: run your function, grade the output with each grader, let the judge decide.
// Cases and graders run one at a time; make that concurrent here if it gets slow.
import type { Llm } from '../harnesses/types.ts';
import { llm } from './llm.ts';
import { callsOf, inSession, totals } from './trace.ts';
import type { Session, Totals } from './trace.ts';

export type { Llm };

export interface Case<Input = unknown, Expected = unknown> {
  name: string;
  input: Input;
  expected?: Expected;
}

export interface Grader {
  name: string;
  prompt: string;
  /** JSON Schema of the grade. Add fields if you like, but keep `pass: boolean`. */
  schema?: object;
  /** A different model for this grader (see `evalthis add model`). Default: lib/llm.ts. */
  llm?: Llm;
}

export interface Judge {
  name: string;
  prompt: string;
  llm?: Llm;
}

export interface Grade {
  pass: boolean;
  reason: string;
  [extra: string]: unknown;
}

export interface Verdict {
  pass: boolean;
  score: number;
  reason: string;
}

export interface CaseResult {
  name: string;
  input: unknown;
  expected?: unknown;
  output?: unknown;
  /** Set when `run` threw; the case was not graded. */
  error?: string;
  durationMs: number;
  /** Every model call, grouped by who made it: the run function, each grader, the judge. */
  sessions: Session[];
  totals: Totals;
  grades: (Grade & { grader: string })[];
  verdict: Verdict;
}

const GRADE_SCHEMA = {
  type: 'object',
  properties: { pass: { type: 'boolean' }, reason: { type: 'string' } },
  required: ['pass', 'reason'],
  additionalProperties: false,
};

const VERDICT_SCHEMA = {
  type: 'object',
  properties: { pass: { type: 'boolean' }, score: { type: 'number' }, reason: { type: 'string' } },
  required: ['pass', 'score', 'reason'],
  additionalProperties: false,
};

interface Spec<Input, Output> {
  run: (input: Input) => Output | Promise<Output>;
  cases: Case<Input>[];
  graders: Grader[];
  judge?: Judge;
}

export interface EvalResult {
  name: string;
  graders: Grader[];
  judge: Judge | null;
  totals: Totals;
  cases: CaseResult[];
}

/** The results file: everything about one run of `run.ts`. */
export interface RunResult {
  startedAt: string;
  finishedAt: string;
  durationMs: number;
  node: string;
  /** The eval name given on the command line, if any. */
  filter: string | null;
  totals: Totals;
  /** Totals per model that answered. */
  models: Record<string, Totals>;
  evals: EvalResult[];
}

export interface RegisteredEval {
  name: string;
  graders: Grader[];
  judge?: Judge;
  run: () => Promise<CaseResult[]>;
}

const evals: RegisteredEval[] = [];

/** Every eval registered so far. */
export const registered = (): readonly RegisteredEval[] => evals;

export function evaluate<Input, Output>(name: string, spec: Spec<Input, Output>): void {
  evals.push({ name, graders: spec.graders, judge: spec.judge, run: () => runCases(spec) });
}

async function runCases<Input, Output>(spec: Spec<Input, Output>): Promise<CaseResult[]> {
  const results: CaseResult[] = [];
  for (const c of spec.cases) {
    const started = performance.now();
    const sessions: Session[] = [];
    const finish = (rest: Pick<CaseResult, 'grades' | 'verdict'> & { output?: unknown; error?: string }): CaseResult => ({
      name: c.name,
      input: c.input,
      expected: c.expected,
      ...rest,
      durationMs: Math.round(performance.now() - started),
      sessions,
      totals: totals(callsOf(sessions)),
    });

    let output: Output;
    try {
      output = await inSession(sessions, 'run', 'run', async () => spec.run(c.input));
    } catch (err) {
      const error = message(err);
      results.push(finish({ error, grades: [], verdict: { pass: false, score: 0, reason: `run threw: ${error}` } }));
      continue;
    }
    const grades: CaseResult['grades'] = [];
    for (const g of spec.graders) {
      grades.push({ grader: g.name, ...(await inSession(sessions, 'grader', g.name, () => grade(g, c.input, output))) });
    }
    const j = spec.judge;
    const verdict = j ? await inSession(sessions, 'judge', j.name, () => judge(j, grades, output, c.expected)) : everyGraderPassed(grades);
    results.push(finish({ output, grades, verdict }));
  }
  return results;
}

async function grade(g: Grader, input: unknown, output: unknown): Promise<Grade> {
  try {
    const prompt = `${g.prompt}\n\nInput:\n${show(input)}\n\nOutput:\n${show(output)}`;
    const result = await (g.llm ?? llm)<Grade>(prompt, g.schema ?? GRADE_SCHEMA);
    if (typeof result?.pass !== 'boolean') throw new Error(`the grade has no boolean \`pass\`: ${JSON.stringify(result)}`);
    return result;
  } catch (err) {
    return { pass: false, reason: message(err) };
  }
}

async function judge(j: Judge, grades: unknown[], output: unknown, expected: unknown): Promise<Verdict> {
  try {
    const prompt = `${j.prompt}\n\nGrades:\n${show(grades)}\n\nOutput:\n${show(output)}\n\nExpected output:\n${expected === undefined ? '(none given)' : show(expected)}`;
    return await (j.llm ?? llm)<Verdict>(prompt, VERDICT_SCHEMA);
  } catch (err) {
    return { pass: false, score: 0, reason: message(err) };
  }
}

function everyGraderPassed(grades: Grade[]): Verdict {
  const failed = grades.filter((g) => !g.pass).length;
  const pass = failed === 0;
  return { pass, score: pass ? 1 : 0, reason: pass ? 'every grader passed' : `${failed} of ${grades.length} graders failed` };
}

// Strings go in as they are, everything else as JSON.
const show = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value, null, 2));
const message = (err: unknown) => (err instanceof Error ? err.message : String(err));
