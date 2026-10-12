//! Everything the CLI writes is a plain file under `templates/`, embedded at compile
//! time. There is no generation logic beyond `{{placeholder}}` substitution, so what
//! you read in `templates/` is exactly what lands in the user's project.

pub struct Template {
    /// Path relative to the evals directory.
    pub path: &'static str,
    pub contents: &'static str,
    /// What the file is for, in a few words. `init` prints it next to the path.
    pub note: &'static str,
}

macro_rules! file {
    ($path:literal, $note:literal) => {
        file!($path, $path, $note)
    };
    ($path:literal, $src:literal, $note:literal) => {
        Template { path: $path, contents: include_str!(concat!("../templates/init/", $src)), note: $note }
    };
}

/// Files written by `evalthis init`.
pub const INIT: &[Template] = &[
    file!("example.eval.ts", "a working eval to copy"),
    file!("cases/example.ts", "its inputs and expected outputs"),
    file!("graders/example.ts", "one aspect of the output, checked by an LLM"),
    file!("judges/example.ts", "reads the grades, decides pass or fail"),
    file!("lib/evalthis.ts", "evaluate() and the types an eval file imports"),
    file!("lib/run.ts", "runs the evals, prints the report, writes results"),
    file!("lib/trace.ts", "records every model call: transcript, tokens, cost"),
    file!("lib/pricing.ts", "USD per million tokens, for the cost of each call"),
    file!("lib/transcript.ts", "the Markdown transcript and the token summary"),
    file!("lib/llm.ts", "the default model for graders and judges"),
    file!("harnesses/pi-durable.ts", "the default harness: Pi Durable on OpenRouter"),
    file!("harnesses/openai.ts", "harness for OpenAI and OpenAI-compatible APIs"),
    file!("harnesses/anthropic.ts", "harness for Anthropic"),
    file!("harnesses/compose.ts", "retry() and fallback(): wrap a harness"),
    file!("harnesses/http.ts", "what the HTTP harnesses share"),
    file!("harnesses/types.ts", "Llm and Harness: what a harness is"),
    file!("README.md", "the guide"),
    file!("package.json", "ES modules; the dependencies of the default harness"),
    file!("tsconfig.json", "editor type-checking; Node does not read it"),
    file!(".gitignore", "gitignore", "keeps the results out of git"),
];

pub const NEW_EVAL: &str = include_str!("../templates/new/eval.ts");
pub const NEW_CASES: &str = include_str!("../templates/new/cases.ts");
pub const NEW_MODEL: &str = include_str!("../templates/new/model.ts");
pub const NEW_GRADER: &str = include_str!("../templates/new/grader.ts");
pub const NEW_JUDGE: &str = include_str!("../templates/new/judge.ts");

/// Replace every `{{key}}` with its value.
pub fn render(template: &str, vars: &[(&str, &str)]) -> String {
    vars.iter().fold(template.to_string(), |text, (key, value)| {
        text.replace(&format!("{{{{{key}}}}}"), value)
    })
}
