// The entry point: loads every *.eval.ts, runs the evals, prints the report, writes the results
// (results/<time>.json is the full record, results/<time>.md the same thing to read).
//
//   node evals/lib/run.ts [name]
//
// Eval files import evalthis.ts, never this file, so imports only ever point one way.
import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import process from 'node:process';
import { pathToFileURL } from 'node:url';
import { registered } from './evalthis.ts';
import type { CaseResult, EvalResult, Judge, RunResult } from './evalthis.ts';
import { byModel, callsOf, installTap, totals } from './trace.ts';
import { summary, transcript } from './transcript.ts';

const paint = (code: number, text: string) => (process.stdout.isTTY && !process.env.NO_COLOR ? `\x1b[${code}m${text}\x1b[0m` : text);
const mark = (pass: boolean) => (pass ? paint(32, '✓') : paint(31, '✗'));

function report(name: string, results: CaseResult[], judged: Judge | undefined) {
  console.log(name);
  const width = Math.max(...results.map((r) => r.name.length));
  for (const r of results) {
    console.log(`  ${mark(r.verdict.pass)} ${r.name.padEnd(width)}    ${r.grades.map((g) => `${g.grader} ${mark(g.pass)}`).join('  ')}`);
    if (r.verdict.pass) continue;
    if (r.error) console.log(`      run: ${r.error}`);
    for (const g of r.grades.filter((g) => !g.pass)) console.log(`      ${g.grader}: ${g.reason}`);
    if (judged && !r.error) console.log(`      ${judged.name}: ${r.verdict.reason}`);
  }
  console.log();
}

function findEvalFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true })
    .sort((a, b) => a.name.localeCompare(b.name))
    .flatMap((entry) => {
      if (entry.isDirectory()) return entry.name === 'node_modules' || entry.name === 'results' ? [] : findEvalFiles(join(dir, entry.name));
      return entry.name.endsWith('.eval.ts') ? [join(dir, entry.name)] : [];
    });
}

async function main(filter?: string) {
  if (existsSync('.env')) process.loadEnvFile('.env');
  installTap(); // before the evals load, so clients built at import time use the recording fetch
  const startedAt = new Date();
  const root = resolve(import.meta.dirname, '..');
  for (const file of findEvalFiles(root)) await import(pathToFileURL(file).href);

  const evals = registered();
  const selected = filter ? evals.filter((e) => e.name === filter) : evals;
  if (selected.length === 0) {
    const known = evals.map((e) => e.name).join(', ') || 'none';
    console.error(filter ? `no eval named "${filter}" (found: ${known})` : `no *.eval.ts files under ${relative(process.cwd(), root) || '.'}`);
    process.exit(1);
  }

  const results: EvalResult[] = [];
  for (const e of selected) {
    const cases = await e.run();
    results.push({ name: e.name, graders: e.graders, judge: e.judge ?? null, totals: totals(cases.flatMap((c) => callsOf(c.sessions))), cases });
    report(e.name, cases, e.judge);
  }

  const cases = results.flatMap((e) => e.cases);
  const calls = cases.flatMap((c) => callsOf(c.sessions));
  const passed = cases.filter((c) => c.verdict.pass).length;
  const run: RunResult = {
    startedAt: startedAt.toISOString(),
    finishedAt: new Date().toISOString(),
    durationMs: Date.now() - startedAt.getTime(),
    node: process.version,
    filter: filter ?? null,
    totals: totals(calls),
    models: byModel(calls),
    evals: results,
  };

  console.log(`${passed} passed, ${cases.length - passed} failed`);
  console.log(summary(run.totals));
  for (const [model, t] of Object.entries(run.models)) console.log(`  ${model}: ${summary(t)}`);

  const base = join(root, 'results', run.startedAt.replace(/[:.]/g, '-'));
  mkdirSync(join(root, 'results'), { recursive: true });
  writeFileSync(`${base}.json`, JSON.stringify(run, null, 2) + '\n');
  writeFileSync(`${base}.md`, transcript(run));
  console.log(`Full results: ${relative(process.cwd(), base)}.json`);
  console.log(`Transcript:   ${relative(process.cwd(), base)}.md`);
  if (passed < cases.length) process.exitCode = 1;
}

await main(process.argv[2]);
