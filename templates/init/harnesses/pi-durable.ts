// Pi Durable (https://github.com/earendil-works/pi/tree/main/packages/durable): the default harness.
// Each call is a one-question conversation on a durable agent harness, through pi-ai, so the model can
// come from any pi-ai provider. OpenRouter is the default: `OPENROUTER_API_KEY`, and any model it lists.
//
// Structured output is a `result` tool whose parameters are the schema. The call ends when the model
// uses it, and the arguments (which Pi Durable validates against the schema) are the answer.
//
// Every question is its own conversation in its own SQLite file (000001.sqlite and so on), kept while
// the run lasts as a durable record of what Pi did. The files live in a directory made for this
// process alone, in the OS temp folder, and it is deleted when the process exits. So nothing is shared
// between questions, evals or runs, runs side by side never meet, and no conversation is reopened.
// (After a hard kill the directory stays in the temp folder, evalthis-pi-durable-*, until the OS clears it.)
//
// It composes: pass `providers` (another provider, or several), `extensions` (tools, sections and hooks
// for the model to use while it works), `storage` (somewhere else to keep the conversations) and
// `instructions`.
//
//   piDurable({ model: 'openai/gpt-5-mini' })
//   piDurable({ provider: 'anthropic', model: 'claude-sonnet-5-5', providers: [anthropicProvider()] })
//
// The packages are loaded on the first call, so a project that uses another harness never needs them:
// `npm install` in the evals folder installs them.
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import process from 'node:process';
import type { Provider } from '@earendil-works/pi-ai/models';
import type { AgentChange, Extension, Storage } from '@earendil-works/pi-durable';
import { need } from './http.ts';
import type { Harness } from './types.ts';

export interface PiDurableOptions {
  /** The model as the provider names it, e.g. 'openai/gpt-5-mini' on OpenRouter. */
  model: string;
  /** The pi-ai provider that owns the model. Default: 'openrouter'. */
  provider?: string;
  /** Providers to register, from '@earendil-works/pi-ai/providers/*'. Default: OpenRouter. */
  providers?: Provider[];
  thinkingLevel?: AgentChange['thinkingLevel'];
  /** Added to the instructions the model gets. */
  instructions?: string;
  /** Tools, sections and hooks the model can use besides `result`. */
  extensions?: Extension[];
  /** Where a question's conversation is kept; called once per question and given a store of its own.
   *  Default: a SQLite file in a temporary directory that is deleted when the run ends. */
  storage?: () => Storage | Promise<Storage>;
}

// The default storage: a directory made on first use, so unique to this process, and removed on exit.
let stores: string | undefined;
let questions = 0;

function nextStore(): string {
  if (!stores) {
    const dir = mkdtempSync(join(tmpdir(), 'evalthis-pi-durable-'));
    process.on('exit', () => {
      try {
        rmSync(dir, { recursive: true, force: true });
      } catch {
        // Nothing to do at exit; the OS clears the temp folder.
      }
    });
    stores = dir;
  }
  return join(stores, `${String(++questions).padStart(6, '0')}.sqlite`);
}

const INSTRUCTIONS = 'Answer by calling the `result` tool exactly once, with arguments that follow its schema. Do not answer in prose.';

export const piDurable: Harness<PiDurableOptions> = (options) => {
  return async <T>(prompt: string, schema: object) => {
    need('piDurable', 'model', options.model);
    const pi = await load();
    const providerId = options.provider ?? 'openrouter';

    const models = pi.createModels();
    for (const provider of options.providers ?? [pi.openrouterProvider()]) models.setProvider(provider);
    if (!(await models.getAuth(providerId))) {
      const hint = providerId === 'openrouter' ? 'export OPENROUTER_API_KEY or put it in .env' : "see the provider's page in @earendil-works/pi-ai";
      throw new Error(`no credentials for the "${providerId}" provider: ${hint}`);
    }

    let answer: unknown;
    let answered = false;
    const result = pi.defineTool({
      name: 'result',
      description: 'Return your answer. Call it exactly once.',
      parameters: pi.Type.Unsafe(schema),
      execute: async (args) => {
        answer = args;
        answered = true;
        return { output: [{ type: 'text', text: 'Recorded.' }], control: { terminate: true } };
      },
    });
    const registry = pi.createRegistry();
    registry.install(pi.defineExtension({ name: 'evalthis', tools: [result] }));
    for (const extension of options.extensions ?? []) registry.install(extension);

    const context = pi.BACKGROUND_CONTEXT;
    const storage = await (options.storage ? options.storage() : pi.openNodeSqliteStorage(nextStore()));
    const harness = await pi.Harness.open(storage, { models, registry }, context);
    try {
      // A new conversation, never root(): that would be the one every earlier question used.
      const conversation = await harness.createConversation(
        {
          ownership: { kind: 'ownerless' },
          agent: {
            model: { provider: providerId, modelId: options.model },
            thinkingLevel: options.thinkingLevel,
            instructions: [INSTRUCTIONS, options.instructions].filter(Boolean).join('\n'),
          },
        },
        context,
      );
      const submission = await conversation.submit({ type: 'input', content: prompt }, context);
      const settled = await submission.wait(context);
      if (settled.status === 'unanswered') throw new Error(`the model did not answer: ${settled.reason}${settled.detail === undefined ? '' : ` ${JSON.stringify(settled.detail)}`}`);
    } finally {
      await harness.close(context);
    }
    if (!answered) throw new Error('the model finished without calling the `result` tool (the transcript in results/ shows what it said)');
    return answer as T;
  };
};

async function load() {
  try {
    const [context, ai, models, openrouter, durable, sqlite] = await Promise.all([
      import('@earendil-works/chord/context'),
      import('@earendil-works/pi-ai'),
      import('@earendil-works/pi-ai/models'),
      import('@earendil-works/pi-ai/providers/openrouter'),
      import('@earendil-works/pi-durable'),
      import('@earendil-works/pi-durable/storage/sqlite/node'),
    ]);
    return {
      ...durable,
      openNodeSqliteStorage: sqlite.openNodeSqliteStorage,
      BACKGROUND_CONTEXT: context.BACKGROUND_CONTEXT,
      Type: ai.Type,
      createModels: models.createModels,
      openrouterProvider: openrouter.openrouterProvider,
    };
  } catch (err) {
    if ((err as { code?: string }).code !== 'ERR_MODULE_NOT_FOUND') throw err;
    throw new Error(`the piDurable harness needs its packages: run \`npm install\` in the evals folder (${(err as Error).message})`);
  }
}
