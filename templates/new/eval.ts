import { evaluate } from './lib/evalthis.ts';

evaluate('{{name}}', {
  // TODO: your orchestration. Import it and pass it here; it takes a case `input` and returns the output.
  run: (input: string) => input,
  cases: [{ name: 'first case', input: 'TODO: an input', expected: 'TODO: what a good output looks like' }],
  graders: [{ name: 'on-topic', prompt: 'TODO: one question about the output, e.g. does it answer what the input asked?' }],
  judge: { name: 'strict', prompt: 'TODO: how to turn the grades into pass or fail. Leave `judge` out to require every grader to pass.' },
});
