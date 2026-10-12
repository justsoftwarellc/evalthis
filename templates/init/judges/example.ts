import type { Judge } from '../lib/evalthis.ts';

export const strict: Judge = {
  name: 'strict',
  prompt: `Decide whether the output is a good answer to the input.
Faithfulness is mandatory: fail if any grader failed.
Otherwise pass if the output matches the expected output in substance.
Score from 0 (useless) to 1 (perfect).`,
};
