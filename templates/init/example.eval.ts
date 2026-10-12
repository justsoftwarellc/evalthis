import { evaluate } from './lib/evalthis.ts';
import { examples } from './cases/example.ts';
import { faithful } from './graders/example.ts';
import { strict } from './judges/example.ts';

// Your orchestration goes here: any function from a case input to an output. This stand-in
// "summarizes" by keeping the first sentence. Import your own and pass it as `run` instead.
const summarize = (article: string) => article.split(/(?<=[.!?])\s/)[0];

evaluate('example', {
  run: summarize,
  cases: examples,
  graders: [faithful],
  judge: strict,
});
