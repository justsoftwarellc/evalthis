/** Ask `prompt`, get back an object shaped like the JSON Schema `schema`. */
export type Llm = <T>(prompt: string, schema: object) => Promise<T>;

/** A harness turns options (at least a model) into an `Llm`. Write your own to use another provider. */
export type Harness<Options> = (options: Options) => Llm;
