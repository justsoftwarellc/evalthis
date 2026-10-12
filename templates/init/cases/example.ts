import type { Case } from '../lib/evalthis.ts';

export const examples: Case<string>[] = [
  {
    name: 'council vote',
    input: 'The council voted 7-2 to approve the new bus lanes. Work starts in March.',
    expected: 'One sentence naming the vote and its outcome.',
  },
  {
    name: 'product launch',
    input: 'Acme released its first electric scooter on Tuesday. It costs $499 and ships in May.',
    expected: 'One sentence saying that Acme released an electric scooter.',
  },
];
