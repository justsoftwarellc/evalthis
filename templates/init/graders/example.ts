import type { Grader } from '../lib/evalthis.ts';

export const faithful: Grader = {
  name: 'faithful',
  prompt: 'Does the output state only facts that are present in the input?',
};
