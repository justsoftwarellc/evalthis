use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

fn evalthis(cwd: &Path, args: &[&str]) -> Output {
    // No API key, whatever the developer's shell has: nothing here may reach a real provider.
    Command::new(env!("CARGO_BIN_EXE_evalthis")).args(args).current_dir(cwd).env_remove("OPENAI_API_KEY").env_remove("OPENROUTER_API_KEY").output().unwrap()
}

/// Like `evalthis`, but every `fetch` in the evals is answered by tests/mock-fetch.mjs.
fn evalthis_mocked(cwd: &Path, args: &[&str]) -> Output {
    mocked_command(cwd, args).output().unwrap()
}

fn mocked_command(cwd: &Path, args: &[&str]) -> Command {
    let mock = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mock-fetch.mjs");
    let mut command = Command::new(env!("CARGO_BIN_EXE_evalthis"));
    command
        .args(args)
        .current_dir(cwd)
        .env("OPENAI_API_KEY", "test-key")
        .env("OPENROUTER_API_KEY", "test-key")
        .env("ANTHROPIC_API_KEY", "test-key")
        .env("NODE_OPTIONS", format!("--import {}", mock.display()))
        .env("MOCK_LOG", cwd.join("requests.jsonl"))
        .env("NO_COLOR", "1");
    command
}

fn ok(out: &Output) -> String {
    assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Stdout of a run that is expected to exit 1.
fn fails(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The generated evals are TypeScript run by Node itself; older Nodes cannot.
fn node_available() -> bool {
    let Ok(out) = Command::new("node").arg("-p").arg("process.versions.node").output() else { return false };
    let version = String::from_utf8_lossy(&out.stdout);
    let mut parts = version.trim().split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    major >= 24 || (major == 22 && minor >= 18) || (major == 23 && minor >= 6)
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}

/// A project with `init` done and the example eval removed, so each test runs only its own evals.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    configure(dir.path());
    fs::remove_file(dir.path().join("evals/example.eval.ts")).unwrap();
    dir
}

/// Use the openai harness for the default model, so a project needs no npm packages.
fn configure(dir: &Path) {
    fs::write(
        dir.join("evals/lib/llm.ts"),
        "import { openai } from '../harnesses/openai.ts';\nimport type { Llm } from '../harnesses/types.ts';\nexport const llm: Llm = openai({ model: 'gpt-5-mini' });\n",
    )
    .unwrap();
}

/// The npm packages of the default harness, installed once for all tests (needs the network the first
/// time). None when they cannot be installed; the tests that need them then skip.
fn pi_modules() -> Option<&'static Path> {
    static MODULES: OnceLock<Option<PathBuf>> = OnceLock::new();
    MODULES
        .get_or_init(|| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/pi-durable-modules");
            let installed = |name: &str| dir.join("node_modules/@earendil-works").join(name).join("package.json").exists();
            if !(installed("pi-durable") && installed("pi-ai") && installed("chord")) {
                fs::create_dir_all(&dir).ok()?;
                fs::write(dir.join("package.json"), include_str!("../templates/init/package.json")).ok()?;
                let status = Command::new("npm").args(["install", "--omit=dev", "--ignore-scripts", "--no-audit", "--no-fund"]).current_dir(&dir).status().ok()?;
                if !status.success() {
                    eprintln!("skipping: could not install the Pi Durable packages");
                    return None;
                }
            }
            Some(dir)
        })
        .as_deref()
}

/// Make the installed packages visible to a project's evals, as `npm install --prefix evals` would.
#[cfg(unix)]
fn install_pi_packages(dir: &Path) -> bool {
    let Some(modules) = pi_modules() else { return false };
    std::os::unix::fs::symlink(modules.join("node_modules"), dir.join("evals/node_modules")).unwrap();
    true
}

#[cfg(not(unix))]
fn install_pi_packages(_dir: &Path) -> bool {
    false
}

fn write_eval(dir: &Path, file: &str, body: &str) {
    fs::write(dir.join("evals").join(file), format!("import {{ evaluate }} from './lib/evalthis.ts';\n{body}")).unwrap();
}

/// What the evals sent to the (mocked) provider.
fn requests(dir: &Path) -> Vec<serde_json::Value> {
    let Ok(log) = fs::read_to_string(dir.join("requests.jsonl")) else { return Vec::new() };
    log.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn is_judge(request: &serde_json::Value) -> bool {
    request["prompt"].as_str().unwrap().contains("\n\nGrades:\n")
}

/// The files of a run's results: the JSON and Markdown.
fn result_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir.join("evals/results")) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries.map(|f| f.unwrap().path()).filter(|p| p.is_file()).collect();
    files.sort();
    files
}

fn result_md(dir: &Path) -> String {
    read(result_files(dir).iter().find(|p| p.extension().is_some_and(|e| e == "md")).expect("a .md transcript"))
}

fn results_text(dir: &Path) -> String {
    result_files(dir).iter().map(read).collect()
}

fn only_result(dir: &Path) -> serde_json::Value {
    let files: Vec<PathBuf> = result_files(dir).into_iter().filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    assert_eq!(files.len(), 1);
    serde_json::from_str(&read(&files[0])).unwrap()
}

#[test]
fn init_creates_framework_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), "{\n  \"name\": \"app\",\n  \"scripts\": { \"test\": \"jest\" }\n}\n").unwrap();

    let out = ok(&evalthis(dir.path(), &["init"]));
    for f in ["example.eval.ts", "cases/example.ts", "graders/example.ts", "judges/example.ts", "lib/evalthis.ts", "lib/run.ts", "lib/llm.ts", "harnesses/pi-durable.ts", "harnesses/openai.ts", "harnesses/anthropic.ts", "harnesses/compose.ts", "harnesses/http.ts", "harnesses/types.ts", "lib/trace.ts", "lib/pricing.ts", "lib/transcript.ts", "README.md", "package.json", "tsconfig.json", ".gitignore"] {
        let path = dir.path().join("evals").join(f);
        assert!(path.exists(), "missing {f}");
        assert!(!read(&path).contains("{{"), "unrendered placeholder in {f}");
        assert!(out.contains(f), "init did not mention {f}");
    }
    assert!(out.contains("npm install --prefix evals") && out.contains("OPENROUTER_API_KEY") && out.contains("evalthis run") && out.contains("evalthis add eval <name>") && out.contains("evalthis add model <name>"), "init must say what to do next:\n{out}");
    let pkg: serde_json::Value = serde_json::from_str(&read(dir.path().join("evals/package.json"))).unwrap();
    assert_eq!(pkg["dependencies"]["@earendil-works/pi-durable"], "1.1.0", "the default harness's packages are pinned");
    assert!(read(dir.path().join("evals/.gitignore")).contains("node_modules/"));
    assert!(read(dir.path().join("evals/lib/llm.ts")).contains("piDurable({ model: 'openai/gpt-5-mini' })"), "Pi Durable on OpenRouter is the default");
    let pkg = read(dir.path().join("package.json"));
    assert!(pkg.contains("\"eval\": \"node evals/lib/run.ts\""));
    assert!(pkg.contains("\"test\": \"jest\""), "existing scripts must survive");

    // Imports point one way: eval files -> evalthis.ts <- run.ts. Nothing imports the entry point.
    for f in ["evalthis.ts", "llm.ts", "trace.ts", "pricing.ts", "transcript.ts"] {
        assert!(!read(dir.path().join("evals/lib").join(f)).contains("/run.ts'"), "lib/{f} must not import lib/run.ts");
    }
    assert!(read(dir.path().join("evals/example.eval.ts")).contains("./lib/evalthis.ts"));

    for f in ["pi-durable.ts", "openai.ts", "anthropic.ts", "compose.ts", "http.ts", "types.ts"] {
        let harness = read(dir.path().join("evals/harnesses").join(f));
        assert!(!harness.contains("from '../lib/"), "harnesses/{f} must not import from lib/");
    }

    // Second run must not clobber user edits.
    fs::write(dir.path().join("evals/lib/llm.ts"), "// mine").unwrap();
    let out = ok(&evalthis(dir.path(), &["init"]));
    assert!(out.contains("left alone"), "{out}");
    assert_eq!(read(dir.path().join("evals/lib/llm.ts")), "// mine");

    ok(&evalthis(dir.path(), &["init", "--force"]));
    assert_ne!(read(dir.path().join("evals/lib/llm.ts")), "// mine");
}

#[test]
fn removed_concepts_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    for gone in ["eval.config.ts", "models", "orchestrators", "runner", "RUBRIC.md", "tasks"] {
        assert!(!dir.path().join("evals").join(gone).exists(), "{gone} should not be written");
    }
    for command in ["status", "rubric"] {
        assert!(!evalthis(dir.path(), &[command]).status.success(), "`{command}` should not exist");
    }
}

#[test]
fn dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init", "--dry-run"]));
    assert!(!dir.path().join("evals").exists());

    ok(&evalthis(dir.path(), &["init"]));
    ok(&evalthis(dir.path(), &["add", "grader", "ghost", "--dry-run"]));
    assert!(!dir.path().join("evals/graders/ghost.ts").exists());
}

#[test]
fn custom_dir_and_no_package_json() {
    let dir = tempfile::tempdir().unwrap();
    let out = ok(&evalthis(dir.path(), &["init", "--dir", "qa/evals"]));
    assert!(dir.path().join("qa/evals/lib/evalthis.ts").exists());
    assert!(out.contains("evalthis run --dir qa/evals") && out.contains("npm install --prefix qa/evals"), "{out}");
    assert!(read(dir.path().join("qa/evals/README.md")).contains("node qa/evals/lib/run.ts"));

    let out = ok(&evalthis(dir.path(), &["add", "--dir", "qa/evals", "eval", "summarize"]));
    assert!(dir.path().join("qa/evals/summarize.eval.ts").exists());
    assert!(out.contains("evalthis run --dir qa/evals summarize"), "{out}");
}

#[test]
fn add_writes_one_file_and_prints_the_import() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!evalthis(dir.path(), &["add", "grader", "foo"]).status.success(), "add needs init first");

    ok(&evalthis(dir.path(), &["init"]));
    let out = ok(&evalthis(dir.path(), &["add", "grader", "polite-tone"]));
    assert!(out.contains("+ evals/graders/polite-tone.ts"), "{out}");
    assert!(out.contains("import { politeTone } from './graders/polite-tone.ts';") && out.contains("graders: [..., politeTone],"), "{out}");
    assert!(read(dir.path().join("evals/graders/polite-tone.ts")).contains("export const politeTone: Grader"));

    let out = ok(&evalthis(dir.path(), &["add", "model", "gpt5-mini"]));
    assert!(out.contains("import { gpt5Mini } from './models/gpt5-mini.ts';") && out.contains("llm: gpt5Mini,"), "{out}");
    let model = read(dir.path().join("evals/models/gpt5-mini.ts"));
    assert!(model.contains("export const gpt5Mini: Llm = piDurable({") && model.contains("model: ''"), "{model}");
    let out = ok(&evalthis(dir.path(), &["add", "judge", "lenient"]));
    assert!(out.contains("import { lenient } from './judges/lenient.ts';") && out.contains("judge: lenient,"), "{out}");
    let out = ok(&evalthis(dir.path(), &["add", "cases", "articles"]));
    assert!(out.contains("import { articles } from './cases/articles.ts';") && out.contains("cases: articles,"), "{out}");
    assert!(read(dir.path().join("evals/cases/articles.ts")).contains("export const articles: Case<string>[]"));
    let out = ok(&evalthis(dir.path(), &["add", "eval", "reply"]));
    assert!(out.contains("evalthis run reply"), "{out}");
    assert!(read(dir.path().join("evals/reply.eval.ts")).contains("evaluate('reply'"));

    // Reserved words still make valid TypeScript.
    ok(&evalthis(dir.path(), &["add", "grader", "new"]));
    assert!(read(dir.path().join("evals/graders/new.ts")).contains("export const newGrader: Grader"));

    // Existing files are left alone unless --force; bad names are refused.
    fs::write(dir.path().join("evals/graders/polite-tone.ts"), "// mine").unwrap();
    let out = ok(&evalthis(dir.path(), &["add", "grader", "polite-tone"]));
    assert!(out.contains("left alone"), "{out}");
    assert_eq!(read(dir.path().join("evals/graders/polite-tone.ts")), "// mine");
    ok(&evalthis(dir.path(), &["add", "grader", "polite-tone", "--force"]));
    assert_ne!(read(dir.path().join("evals/graders/polite-tone.ts")), "// mine");
    assert!(!evalthis(dir.path(), &["add", "grader", "../evil"]).status.success());
}

#[test]
fn run_needs_init() {
    let dir = tempfile::tempdir().unwrap();
    let out = evalthis(dir.path(), &["run"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("evalthis init"));
}

#[test]
fn the_default_harness_asks_for_its_packages_until_they_are_installed() {
    if !node_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    let stdout = fails(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("the piDurable harness needs its packages") && stdout.contains("npm install"), "{stdout}");
    assert!(stdout.contains("0 passed, 2 failed"), "{stdout}");
    assert!(requests(dir.path()).is_empty(), "nothing is sent without the packages");
}

#[test]
fn the_openai_harness_without_its_api_key_fails_naming_the_variable() {
    if !node_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    configure(dir.path());
    let stdout = fails(&evalthis(dir.path(), &["run"]));
    assert!(stdout.contains("OPENAI_API_KEY is not set"), "{stdout}");
    assert!(stdout.contains("0 passed, 2 failed"), "{stdout}");
}

#[test]
fn the_example_passes_and_writes_results() {
    if !node_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    configure(dir.path());
    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("✓ council vote") && stdout.contains("faithful ✓"), "{stdout}");
    assert!(stdout.contains("2 passed, 0 failed") && stdout.contains("Full results: evals/results/"), "{stdout}");

    let r = only_result(dir.path());
    let case = &r["evals"][0]["cases"][0];
    assert_eq!(r["evals"][0]["name"], "example");
    assert_eq!(case["name"], "council vote");
    assert_eq!(case["input"], "The council voted 7-2 to approve the new bus lanes. Work starts in March.");
    assert_eq!(case["output"], "The council voted 7-2 to approve the new bus lanes.");
    assert_eq!(case["grades"][0]["grader"], "faithful");
    assert_eq!(case["grades"][0]["pass"], true);
    assert_eq!(case["verdict"]["pass"], true);
    assert_eq!(case["verdict"]["score"], 0.9);

    // The grader sees its question, the input and the output; the judge sees the grades and the expectation.
    let sent = requests(dir.path());
    assert_eq!(sent.len(), 4, "one grader and one judge call per case");
    let (grader, judge) = (sent[0]["prompt"].as_str().unwrap(), sent[1]["prompt"].as_str().unwrap());
    assert!(grader.contains("only facts that are present in the input") && grader.contains("Input:\nThe council voted 7-2 to approve the new bus lanes. Work starts in March.\n\nOutput:\nThe council voted 7-2 to approve the new bus lanes."), "{grader}");
    assert!(judge.contains("Grades:") && judge.contains("\"grader\": \"faithful\"") && judge.contains("Expected output:\nOne sentence naming the vote"), "{judge}");
    assert_eq!(sent[0]["url"], "https://api.openai.com/v1/chat/completions");
    assert_eq!(sent[0]["auth"], "Bearer test-key");
    assert_eq!(sent[0]["schema"]["required"], serde_json::json!(["pass", "reason"]));
}

#[test]
fn a_failing_grader_fails_the_case_and_the_exit_code() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "summarize.eval.ts",
        r#"
evaluate('summarize', {
  run: (input: string) => input.toUpperCase(),
  cases: [{ name: 'short', input: 'a' }, { name: 'long', input: 'b' }],
  graders: [
    { name: 'faithful', prompt: 'Is it faithful?' },
    { name: 'brief', prompt: '[fail] Is it brief?' },
  ],
  judge: { name: 'strict', prompt: 'Fail if any grader failed.' },
});
"#,
    );
    let stdout = fails(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("✗ short") && stdout.contains("faithful ✓  brief ✗"), "{stdout}");
    assert!(stdout.contains("      brief: forced failure") && stdout.contains("      strict: a grader failed"), "{stdout}");
    assert!(stdout.contains("0 passed, 2 failed"), "{stdout}");
    let r = only_result(dir.path());
    assert_eq!(r["evals"][0]["cases"][0]["verdict"], serde_json::json!({ "pass": false, "score": 0.1, "reason": "a grader failed" }));
}

#[test]
fn the_judge_can_override_the_grades() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "lenient.eval.ts",
        r#"
evaluate('lenient', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [{ name: 'brief', prompt: '[fail] Is it brief?' }],
  judge: { name: 'lenient', prompt: '[override] One failed grader is fine.' },
});
"#,
    );
    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("✓ only") && stdout.contains("brief ✗"), "grades still show:\n{stdout}");
    assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
}

#[test]
fn without_a_judge_every_grader_must_pass_and_no_extra_call_is_made() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "plain.eval.ts",
        r#"
evaluate('plain', {
  run: (input: string) => input,
  cases: [{ name: 'good', input: 'a' }],
  graders: [{ name: 'one', prompt: 'First?' }, { name: 'two', prompt: 'Second?' }],
});
evaluate('plain-failing', {
  run: (input: string) => input,
  cases: [{ name: 'bad', input: 'a' }],
  graders: [{ name: 'one', prompt: 'First?' }, { name: 'two', prompt: '[fail] Second?' }],
});
"#,
    );
    let out = evalthis_mocked(dir.path(), &["run"]);
    let stdout = fails(&out);
    assert!(stdout.contains("✓ good") && stdout.contains("✗ bad"), "{stdout}");
    assert!(stdout.contains("1 passed, 1 failed"), "{stdout}");
    let sent = requests(dir.path());
    assert_eq!(sent.len(), 4, "graders only");
    assert!(sent.iter().all(|r| !is_judge(r)));

    let r = only_result(dir.path());
    assert_eq!(r["evals"][0]["cases"][0]["verdict"], serde_json::json!({ "pass": true, "score": 1, "reason": "every grader passed" }));
    assert_eq!(r["evals"][1]["cases"][0]["verdict"]["pass"], false);
}

#[test]
fn a_run_function_that_throws_fails_the_case_without_grading() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "boom.eval.ts",
        r#"
evaluate('boom', {
  run: async (input: string) => {
    if (input === 'bad') throw new Error('orchestration exploded');
    return input;
  },
  cases: [{ name: 'throws', input: 'bad' }, { name: 'works', input: 'fine' }],
  graders: [{ name: 'g', prompt: 'Ok?' }],
  judge: { name: 'j', prompt: 'Decide.' },
});
"#,
    );
    let stdout = fails(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("✗ throws") && stdout.contains("run: orchestration exploded") && stdout.contains("✓ works"), "{stdout}");
    assert!(!stdout.contains("      j:"), "a case that never ran has no judge line:\n{stdout}");
    assert!(stdout.contains("1 passed, 1 failed"), "{stdout}");
    let sent = requests(dir.path());
    assert_eq!(sent.len(), 2, "only the case that ran is graded and judged");
    assert!(sent[0]["prompt"].as_str().unwrap().contains("Output:\nfine"));
    let r = only_result(dir.path());
    assert_eq!(r["evals"][0]["cases"][0]["error"], "orchestration exploded");
}

#[test]
fn a_failing_grader_call_is_a_failed_grade_with_the_error() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "flaky.eval.ts",
        r#"
evaluate('flaky', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [{ name: 'ok', prompt: 'Fine?' }, { name: 'broken', prompt: '[http-error] Fine?' }],
});
"#,
    );
    let stdout = fails(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("ok ✓  broken ✗"), "{stdout}");
    assert!(stdout.contains("broken: 500 Internal Server Error: provider exploded"), "{stdout}");
}

#[test]
fn objects_reach_run_unchanged_and_the_prompts_as_json() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "objects.eval.ts",
        r#"
evaluate('objects', {
  run: (input: { items: number[] }) => {
    if (!Array.isArray(input.items)) throw new Error('input was altered');
    return { total: input.items.reduce((a, b) => a + b, 0) };
  },
  cases: [{ name: 'sum', input: { items: [1, 2, 3] }, expected: { total: 6 } }],
  graders: [{ name: 'right', prompt: 'Is the total right?' }],
  judge: { name: 'j', prompt: 'Decide.' },
});
"#,
    );
    ok(&evalthis_mocked(dir.path(), &["run"]));
    let sent = requests(dir.path());
    let grader = sent[0]["prompt"].as_str().unwrap();
    assert!(grader.contains("Input:\n{\n  \"items\": [\n    1,\n    2,\n    3\n  ]\n}"), "{grader}");
    assert!(grader.contains("Output:\n{\n  \"total\": 6\n}"), "{grader}");
    let judge = sent[1]["prompt"].as_str().unwrap();
    assert!(judge.contains("Expected output:\n{\n  \"total\": 6\n}"), "{judge}");
    let r = only_result(dir.path());
    assert_eq!(r["evals"][0]["cases"][0]["input"], serde_json::json!({ "items": [1, 2, 3] }));
}

#[test]
fn a_custom_grade_schema_adds_fields_that_reach_the_judge() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "tone.eval.ts",
        r#"
evaluate('tone', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [{
    name: 'tone',
    prompt: 'Is the tone polite?',
    schema: {
      type: 'object',
      properties: { pass: { type: 'boolean' }, reason: { type: 'string' }, category: { type: 'string' } },
      required: ['pass', 'reason', 'category'],
      additionalProperties: false,
    },
  }],
  judge: { name: 'j', prompt: 'Decide.' },
});
"#,
    );
    ok(&evalthis_mocked(dir.path(), &["run"]));
    let sent = requests(dir.path());
    assert!(sent[0]["schema"]["properties"]["category"].is_object());
    assert!(sent[1]["prompt"].as_str().unwrap().contains("\"category\": \"tone\""), "{}", sent[1]["prompt"]);
    let r = only_result(dir.path());
    assert_eq!(r["evals"][0]["cases"][0]["grades"][0]["category"], "tone");
}

#[test]
fn a_grader_or_judge_can_bring_its_own_llm() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "own.eval.ts",
        r#"
evaluate('own', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [{ name: 'custom', prompt: 'Fine?', llm: async () => ({ pass: true, reason: 'my own model' }) as never }],
  judge: { name: 'j', prompt: 'Decide.', llm: async () => ({ pass: true, score: 1, reason: 'mine too' }) as never },
});
"#,
    );
    ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(requests(dir.path()).is_empty(), "the default llm must not be called");
    assert_eq!(only_result(dir.path())["evals"][0]["cases"][0]["verdict"]["reason"], "mine too");
}

#[test]
fn run_takes_an_optional_eval_name() {
    if !node_available() {
        return;
    }
    let dir = project();
    fs::create_dir_all(dir.path().join("evals/nested")).unwrap();
    for (file, name) in [("alpha.eval.ts", "alpha"), ("nested/beta.eval.ts", "beta")] {
        let import = if file.contains('/') { "../lib/evalthis.ts" } else { "./lib/evalthis.ts" };
        fs::write(
            dir.path().join("evals").join(file),
            format!("import {{ evaluate }} from '{import}';\nevaluate('{name}', {{ run: (i: string) => i, cases: [{{ name: 'c', input: 'a' }}], graders: [{{ name: 'g', prompt: 'Ok?' }}] }});\n"),
        )
        .unwrap();
    }
    let all = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(all.contains("alpha\n") && all.contains("beta\n") && all.contains("2 passed"), "evals in subfolders are found:\n{all}");

    let one = ok(&evalthis_mocked(dir.path(), &["run", "beta"]));
    assert!(one.contains("beta\n") && !one.contains("alpha") && one.contains("1 passed, 0 failed"), "{one}");

    let out = evalthis_mocked(dir.path(), &["run", "gamma"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no eval named \"gamma\"") && stderr.contains("alpha") && stderr.contains("beta"), "{stderr}");
}

#[test]
fn a_new_eval_from_add_runs() {
    if !node_available() {
        return;
    }
    let dir = project();
    ok(&evalthis(dir.path(), &["add", "eval", "fresh"]));
    let stdout = ok(&evalthis_mocked(dir.path(), &["run", "fresh"]));
    assert!(stdout.contains("fresh\n") && stdout.contains("1 passed, 0 failed"), "{stdout}");
}

#[test]
fn the_results_hold_every_session_with_models_transcripts_tokens_and_cost() {
    if !node_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    configure(dir.path());
    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));

    // The terminal summary: totals, then one line per model that answered.
    assert!(stdout.contains("4 calls · in 240 · cached 160 · out 60 · reasoning 20 · $0.0002"), "{stdout}");
    assert!(stdout.contains("  gpt-5-mini-2025-08-07: 4 calls"), "{stdout}");
    assert!(stdout.contains("Full results: evals/results/") && stdout.contains(".json") && stdout.contains("Transcript:   evals/results/") && stdout.contains(".md"), "{stdout}");

    let r = only_result(dir.path());
    assert_eq!(r["node"].as_str().unwrap().chars().next(), Some('v'));
    assert!(r["durationMs"].is_u64() && r["startedAt"].is_string() && r["finishedAt"].is_string());
    assert_eq!(r["models"]["gpt-5-mini-2025-08-07"]["calls"], 4);
    assert_eq!(r["totals"]["usage"], serde_json::json!({ "inputTokens": 240, "cachedInputTokens": 160, "cacheWriteTokens": 0, "outputTokens": 60, "reasoningTokens": 20 }));
    assert_eq!(r["totals"]["unpricedCalls"], 0);

    // gpt-5-mini: (60 * 0.25 + 40 * 0.025 + (15 + 5) * 2) / 1e6 per call.
    let case = &r["evals"][0]["cases"][0];
    let kinds: Vec<_> = case["sessions"].as_array().unwrap().iter().map(|s| (s["kind"].as_str().unwrap(), s["name"].as_str().unwrap())).collect();
    assert_eq!(kinds, [("run", "run"), ("grader", "faithful"), ("judge", "strict")]);
    assert_eq!(case["sessions"][0]["calls"].as_array().unwrap().len(), 0, "the example's run function makes no model call");
    let grader = &case["sessions"][1];
    let call = &grader["calls"][0];
    assert_eq!(call["model"], "gpt-5-mini");
    assert_eq!(call["modelUsed"], "gpt-5-mini-2025-08-07");
    assert_eq!(call["status"], 200);
    assert!(call["request"]["messages"][0]["content"].as_str().unwrap().contains("Does the output state only facts"));
    assert_eq!(call["request"]["response_format"]["json_schema"]["schema"]["required"], serde_json::json!(["pass", "reason"]));
    assert_eq!(call["response"]["choices"][0]["message"]["content"], "{\"pass\":true,\"reason\":\"fine\"}");
    assert_eq!(call["usage"], serde_json::json!({ "inputTokens": 60, "cachedInputTokens": 40, "cacheWriteTokens": 0, "outputTokens": 15, "reasoningTokens": 5 }));
    assert!((call["costUsd"].as_f64().unwrap() - 0.000056).abs() < 1e-12, "{call}");
    assert!(call["latencyMs"].is_u64() && call["startedAt"].is_string());
    assert_eq!(grader["totals"]["calls"], 1);
    assert!(case["sessions"][2]["calls"][0]["request"]["messages"][0]["content"].as_str().unwrap().contains("Grades:"));
    assert_eq!(case["totals"]["calls"], 2);
    assert_eq!(r["evals"][0]["totals"]["calls"], 4);
    assert_eq!(r["evals"][0]["graders"][0]["name"], "faithful");
    assert_eq!(r["evals"][0]["judge"]["name"], "strict");

    // The API key is a header, and headers are never recorded.
    let raw = results_text(dir.path());
    assert!(!raw.contains("test-key") && !raw.contains("Bearer"), "the key leaked into the results");

    // The Markdown transcript is the same data, readable.
    let md = result_md(dir.path());
    for part in [
        "## Models",
        "**gpt-5-mini-2025-08-07**",
        "### ✓ council vote",
        "**Input**",
        "The council voted 7-2 to approve the new bus lanes. Work starts in March.",
        "**Expected**",
        "#### Session: run function",
        "_No model calls seen",
        "#### Session: grader `faithful`",
        "##### Call 1: gpt-5-mini → gpt-5-mini-2025-08-07",
        "HTTP 200",
        "in 60 · cached 40 · out 15 · reasoning 5 · $0.0001",
        "Does the output state only facts that are present in the input?",
        "**response**",
        "{\"pass\":true,\"reason\":\"fine\"}",
        "#### Session: judge `strict`",
    ] {
        assert!(md.contains(part), "the transcript is missing `{part}`:\n{md}");
    }
}

#[test]
fn model_calls_made_by_the_run_function_are_recorded_and_other_requests_are_not() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "orchestration.eval.ts",
        r#"
async function ask(content: string) {
  const res = await fetch('https://api.openai.com/v1/chat/completions', {
    method: 'POST',
    headers: { authorization: 'Bearer secret-orchestration-key' },
    body: JSON.stringify({
      model: 'gpt-5-mini',
      messages: [{ role: 'system', content: 'You answer briefly.' }, { role: 'user', content }],
      response_format: { type: 'json_schema', json_schema: { name: 'r', schema: { type: 'object', properties: {} } } },
    }),
  });
  return (await res.json()).choices[0].message.content as string;
}

async function orchestration(question: string) {
  await fetch('https://example.com/lookup'); // not a model endpoint: not recorded
  const draft = await ask(question);
  return ask(`Improve: ${draft}`);
}

evaluate('orchestration', {
  run: orchestration,
  cases: [{ name: 'two steps', input: 'What is 2+2?' }],
  graders: [{ name: 'g', prompt: 'Fine?' }],
});
"#,
    );
    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("3 calls · in 180"), "two orchestration calls and one grader call:\n{stdout}");

    let r = only_result(dir.path());
    let session = &r["evals"][0]["cases"][0]["sessions"][0];
    assert_eq!(session["kind"], "run");
    let calls = session["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2, "{session}");
    assert_eq!(calls[0]["request"]["messages"][0], serde_json::json!({ "role": "system", "content": "You answer briefly." }));
    assert_eq!(calls[0]["request"]["messages"][1]["content"], "What is 2+2?");
    assert!(calls[1]["request"]["messages"][1]["content"].as_str().unwrap().starts_with("Improve: "));
    assert_eq!(calls[1]["usage"]["cachedInputTokens"], 40);
    assert_eq!(session["totals"]["calls"], 2);

    let md = result_md(dir.path());
    assert!(md.contains("#### Session: run function") && md.contains("**system**") && md.contains("You answer briefly.") && md.contains("##### Call 2: gpt-5-mini"), "{md}");
    let raw = serde_json::to_string(&r).unwrap();
    assert!(!raw.contains("secret-orchestration-key") && !raw.contains("example.com"), "{raw}");
}

#[test]
fn unpriced_streamed_and_failed_calls_are_still_visible() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "odd.eval.ts",
        r#"
evaluate('odd', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [
    { name: 'unpriced', prompt: '[other-model] Fine?' },
    { name: 'streamed', prompt: '[stream] Fine?' },
    { name: 'broken', prompt: '[http-error] Fine?' },
  ],
});
"#,
    );
    let stdout = fails(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("+ 1 unpriced"), "the summary must not pretend unpriced calls were free:\n{stdout}");

    let r = only_result(dir.path());
    let sessions = r["evals"][0]["cases"][0]["sessions"].as_array().unwrap();
    let call = |i: usize| &sessions[i + 1]["calls"][0];

    assert_eq!(call(0)["modelUsed"], "mystery-model-1");
    assert!(call(0)["costUsd"].is_null() && call(0)["usage"]["inputTokens"] == 60, "tokens are kept even when there is no price");
    assert_eq!(r["models"]["mystery-model-1"]["unpricedCalls"], 1);

    assert_eq!(call(1)["streamed"], true);
    assert!(call(1)["response"].as_str().unwrap().contains("data: "), "the raw events are kept");
    assert_eq!(call(1)["usage"]["inputTokens"], 60, "usage is read from the events");
    assert_eq!(call(1)["modelUsed"], "gpt-5-mini-2025-08-07");

    assert_eq!(call(2)["status"], 500);
    assert_eq!(call(2)["error"], "500 Internal Server Error");
    assert_eq!(call(2)["response"], "provider exploded");
    assert_eq!(r["totals"]["unpricedCalls"], 1, "only the unknown model: the failed call has no cost, the streamed one is priced: {}", r["totals"]);
}

#[test]
fn each_grader_and_the_judge_can_use_a_model_on_another_provider() {
    if !node_available() {
        return;
    }
    let dir = project();
    ok(&evalthis(dir.path(), &["add", "model", "claude"]));
    ok(&evalthis(dir.path(), &["add", "model", "local"]));
    fs::write(
        dir.path().join("evals/models/claude.ts"),
        "import { anthropic } from '../harnesses/anthropic.ts';\nimport type { Llm } from '../harnesses/types.ts';\nexport const claude: Llm = anthropic({ model: 'claude-test', apiKeyEnv: 'OPENAI_API_KEY' });\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("evals/models/local.ts"),
        "import { openai } from '../harnesses/openai.ts';\nimport type { Llm } from '../harnesses/types.ts';\nexport const local: Llm = openai({ model: 'llama3', baseUrl: 'http://localhost:11434/v1/', apiKeyEnv: '' });\n",
    )
    .unwrap();

    write_eval(
        dir.path(),
        "providers.eval.ts",
        r#"
import { claude } from './models/claude.ts';
import { local } from './models/local.ts';

evaluate('providers', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [
    { name: 'default', prompt: 'Fine?' },
    { name: 'on-claude', prompt: 'Fine?', llm: claude },
    { name: 'on-local', prompt: 'Fine?', llm: local },
  ],
  judge: { name: 'j', prompt: 'Decide.', llm: claude },
});
"#,
    );
    ok(&evalthis_mocked(dir.path(), &["run"]));
    let sent = requests(dir.path());
    let seen: Vec<_> = sent.iter().map(|r| (r["model"].as_str().unwrap(), r["url"].as_str().unwrap())).collect();
    assert_eq!(
        seen,
        [
            ("gpt-5-mini", "https://api.openai.com/v1/chat/completions"),
            ("claude-test", "https://api.anthropic.com/v1/messages"),
            ("llama3", "http://localhost:11434/v1/chat/completions"),
            ("claude-test", "https://api.anthropic.com/v1/messages"),
        ]
    );
    assert_eq!(sent[1]["auth"], "test-key", "anthropic sends the key as x-api-key");
    assert_eq!(sent[1]["tool_choice"], serde_json::json!({ "type": "tool", "name": "result" }));
    assert!(sent[0]["auth"].as_str().unwrap().starts_with("Bearer "));
    assert!(sent[2]["auth"].is_null(), "a model with no apiKeyEnv sends no credentials");

    // Anthropic counts cache reads and writes apart from the input; the results normalise both.
    let r = only_result(dir.path());
    let sessions = &r["evals"][0]["cases"][0]["sessions"];
    assert_eq!(sessions[2]["calls"][0]["usage"], serde_json::json!({ "inputTokens": 100, "cachedInputTokens": 40, "cacheWriteTokens": 10, "outputTokens": 20, "reasoningTokens": 0 }));
    assert_eq!(sessions[1]["calls"][0]["usage"]["inputTokens"], 60, "OpenAI counts cached tokens inside the input");
    assert_eq!(sessions[4]["calls"][0]["modelUsed"], "claude-test");
    assert_eq!(r["models"]["claude-test"]["calls"], 2);
    assert_eq!(r["models"]["claude-test"]["unpricedCalls"], 2, "claude-test is not in pricing.ts");
}

#[test]
fn the_default_harness_is_pi_durable_on_openrouter() {
    if !node_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    ok(&evalthis(dir.path(), &["init"]));
    if !install_pi_packages(dir.path()) {
        return;
    }

    // Without a key it says which one, before anything is sent.
    let stdout = fails(&evalthis(dir.path(), &["run"]));
    assert!(stdout.contains("no credentials for the \"openrouter\" provider: export OPENROUTER_API_KEY"), "{stdout}");
    for file in result_files(dir.path()) {
        fs::remove_file(file).unwrap();
    }

    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("2 passed, 0 failed"), "{stdout}");
    assert!(stdout.contains("4 calls · in 240 · cached 160 · out 60 · reasoning 20 · $0.0005"), "the provider-reported cost is used:\n{stdout}");
    assert!(stdout.contains("  openai/gpt-5-mini: 4 calls"), "{stdout}");

    // What went over the wire: OpenRouter, streamed, with the schema as the `result` tool.
    let sent = requests(dir.path());
    assert_eq!(sent.len(), 4, "one grader and one judge call per case, no retries");
    assert_eq!(sent[0]["url"], "https://openrouter.ai/api/v1/chat/completions");
    assert_eq!(sent[0]["model"], "openai/gpt-5-mini");
    assert_eq!(sent[0]["auth"], "Bearer test-key");
    assert_eq!(sent[0]["stream"], true);
    assert_eq!(sent[0]["schema"]["required"], serde_json::json!(["pass", "reason"]));
    assert!(sent[0]["prompt"].as_str().unwrap().contains("Does the output state only facts that are present in the input?"));
    assert!(is_judge(&sent[1]));

    // Streams are recorded whole, and their usage is read from the events.
    let r = only_result(dir.path());
    let case = &r["evals"][0]["cases"][0];
    assert_eq!(case["verdict"]["pass"], true);
    assert_eq!(case["verdict"]["reason"], "good enough");
    let call = &case["sessions"][1]["calls"][0];
    assert_eq!(call["streamed"], true);
    assert!(call["response"].as_str().unwrap().contains("data: [DONE]"));
    assert_eq!(call["modelUsed"], "openai/gpt-5-mini");
    assert_eq!(call["usage"], serde_json::json!({ "inputTokens": 60, "cachedInputTokens": 40, "cacheWriteTokens": 0, "outputTokens": 15, "reasoningTokens": 5 }));
    assert_eq!(call["costUsd"], 0.000123);
    assert_eq!(r["models"]["openai/gpt-5-mini"]["calls"], 4);
    assert_eq!(r["totals"]["unpricedCalls"], 0);
    let raw = results_text(dir.path());
    assert!(!raw.contains("test-key") && !raw.contains("Bearer"), "the key leaked into the results");

    // The transcript shows the tool offered and the answer put back together from the stream.
    let md = result_md(dir.path());
    assert!(md.contains("##### Call 1: openai/gpt-5-mini") && md.contains("streamed") && md.contains("**tools offered**") && md.contains("\"name\": \"result\""), "{md}");
    assert!(md.contains("result({\"pass\":true,\"reason\":\"fine\"})"), "{md}");
    assert!(md.contains("Answer by calling the `result` tool exactly once"), "the instructions are part of the request:\n{md}");

    // Nothing carried between questions: every request is a fresh conversation (the instructions and
    // the question), never the history of an earlier one.
    assert!(sent.iter().all(|r| r["turns"] == 2), "a question must not see the history of another: {sent:?}");
    assert!(!dir.path().join("evals/results/pi-durable").exists(), "the stores are not kept in the results");
}

#[test]
fn the_pi_durable_stores_are_unique_to_a_run_and_removed_when_it_ends() {
    if !node_available() {
        return;
    }
    // Two projects, so two runs can be side by side, sharing one temp folder that we can look into.
    let tmp = tempfile::tempdir().unwrap();
    let projects: Vec<_> = (0..2)
        .map(|_| {
            let dir = tempfile::tempdir().unwrap();
            ok(&evalthis(dir.path(), &["init"]));
            fs::remove_file(dir.path().join("evals/example.eval.ts")).unwrap();
            dir
        })
        .collect();
    if !projects.iter().all(|p| install_pi_packages(p.path())) {
        return;
    }
    for project in &projects {
        // The grader reports what the store looks like while the run is going.
        write_eval(
            project.path(),
            "stores.eval.ts",
            r#"
import { readdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { piDurable } from './harnesses/pi-durable.ts';

const pi = piDurable({ model: 'openai/gpt-5-mini' });
const mine = (dir: string) => readdirSync(dir).filter((name) => name.startsWith('evalthis-pi-durable-'));

evaluate('stores', {
  run: (input: string) => input,
  cases: [{ name: 'first', input: 'a' }, { name: 'second', input: 'b' }],
  graders: [{
    name: 'g',
    prompt: 'Fine?',
    llm: async (prompt, schema) => {
      const answer = await pi<any>(prompt, schema);
      const dirs = mine(tmpdir()).map((name) => join(tmpdir(), name));
      const files = dirs.flatMap((dir) => readdirSync(dir).map((file) => join(dir, file)));
      const header = files.length ? readFileSync(files[0]).subarray(0, 15).toString() : '';
      return { ...answer, reason: JSON.stringify({ dirs: dirs.length, files: files.map((file) => file.split('/').pop()), header }) };
    },
  }],
});
"#,
        );
    }

    // One run alone: the files are numbered per question, in one directory, and gone afterwards.
    let out = mocked_command(projects[0].path(), &["run"]).env("TMPDIR", tmp.path()).output().unwrap();
    ok(&out);
    let grades = &only_result(projects[0].path())["evals"][0]["cases"];
    let seen = |case: usize| -> serde_json::Value { serde_json::from_str(grades[case]["grades"][0]["reason"].as_str().unwrap()).unwrap() };
    assert_eq!(seen(0)["dirs"], 1, "{}", seen(0));
    assert_eq!(seen(0)["files"].as_array().unwrap().len(), 1, "the first question has a store of its own");
    assert_eq!(seen(0)["files"], serde_json::json!(["000001.sqlite"]));
    assert_eq!(seen(1)["files"], serde_json::json!(["000001.sqlite", "000002.sqlite"]), "the second adds one, it does not reuse the first");
    assert_eq!(seen(0)["header"], "SQLite format 3");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0, "the run removes its stores when it ends");

    // Two runs at the same time, in one temp folder: neither loses a store to the other, both pass.
    for project in &projects {
        for file in result_files(project.path()) {
            fs::remove_file(file).unwrap();
        }
    }
    let children: Vec<_> = projects.iter().map(|p| mocked_command(p.path(), &["run"]).env("TMPDIR", tmp.path()).spawn().unwrap()).collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    }
    for project in &projects {
        let r = only_result(project.path());
        assert_eq!(r["totals"]["calls"], 2, "one question per case, none lost");
        assert_eq!(r["evals"][0]["cases"].as_array().unwrap().iter().filter(|c| c["verdict"]["pass"] == true).count(), 2);
    }
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0, "both removed their own stores");
}

#[test]
fn pi_durable_composes_with_other_providers_and_storage() {
    if !node_available() {
        return;
    }
    let dir = project();
    if !install_pi_packages(dir.path()) {
        return;
    }
    write_eval(
        dir.path(),
        "composed.eval.ts",
        r#"
import { anthropicProvider } from '@earendil-works/pi-ai/providers/anthropic';
import { MemoryStorage } from '@earendil-works/pi-durable';
import { piDurable } from './harnesses/pi-durable.ts';

let storages = 0;
const claude = piDurable({
  provider: 'anthropic',
  model: 'claude-sonnet-5-5',
  providers: [anthropicProvider()],
  instructions: 'Be strict.',
  storage: () => (storages++, new MemoryStorage()),
});

evaluate('composed', {
  run: (input: string) => input,
  cases: [{ name: 'first', input: 'a' }, { name: 'second', input: 'b' }],
  graders: [{
    name: 'g',
    prompt: 'Fine?',
    llm: async (prompt, schema) => ({ ...(await claude<any>(prompt, schema)), reason: `storages: ${storages}` }),
  }],
});
"#,
    );
    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("2 passed, 0 failed"), "{stdout}");
    let r = only_result(dir.path());
    assert_eq!(r["evals"][0]["cases"][1]["grades"][0]["reason"], "storages: 2", "one storage per question");

    // Another provider goes through its own API: Anthropic messages, with the extra instructions.
    let sent = requests(dir.path());
    assert!(sent[0]["url"].as_str().unwrap().contains("api.anthropic.com") && sent[0]["url"].as_str().unwrap().contains("/messages"), "{}", sent[0]["url"]);
    assert_eq!(sent[0]["model"], "claude-sonnet-5-5");
    assert_eq!(sent[0]["auth"], "test-key");

    // Anthropic's streamed usage: input and cache on message_start, output on message_delta.
    let call = &r["evals"][0]["cases"][0]["sessions"][1]["calls"][0];
    assert_eq!(call["streamed"], true);
    assert_eq!(call["usage"], serde_json::json!({ "inputTokens": 100, "cachedInputTokens": 40, "cacheWriteTokens": 10, "outputTokens": 20, "reasoningTokens": 0 }));
    let md = result_md(dir.path());
    assert!(md.contains("Be strict.") && md.contains("result({\"pass\":true,\"reason\":\"fine\"})"), "{md}");
}

#[test]
fn harnesses_compose_with_retry_and_fallback() {
    if !node_available() {
        return;
    }
    let dir = project();
    write_eval(
        dir.path(),
        "compose.eval.ts",
        r#"
import { fallback, retry } from './harnesses/compose.ts';
import type { Llm } from './harnesses/types.ts';

let attempts = 0;
const flaky: Llm = async <T>() => {
  if (++attempts < 3) throw new Error(`attempt ${attempts} failed`);
  return { pass: true, reason: `worked on attempt ${attempts}` } as T;
};
const broken: Llm = async () => { throw new Error('always broken'); };
const good: Llm = async <T>() => ({ pass: true, reason: 'the fallback answered' }) as T;

evaluate('compose', {
  run: (input: string) => input,
  cases: [{ name: 'only', input: 'a' }],
  graders: [
    { name: 'retried', prompt: 'x', llm: retry(flaky, 2) },
    { name: 'fell-back', prompt: 'x', llm: fallback(broken, good) },
    { name: 'gave-up', prompt: 'x', llm: retry(broken, 1) },
    { name: 'none-left', prompt: 'x', llm: fallback(broken, broken) },
  ],
});
"#,
    );
    let stdout = fails(&evalthis_mocked(dir.path(), &["run"]));
    let grades = &only_result(dir.path())["evals"][0]["cases"][0]["grades"];
    assert_eq!(grades[0]["reason"], "worked on attempt 3");
    assert_eq!(grades[1]["reason"], "the fallback answered");
    assert_eq!((grades[2]["pass"].as_bool(), grades[2]["reason"].as_str()), (Some(false), Some("always broken")));
    assert_eq!(grades[3]["reason"], "always broken");
    assert!(stdout.contains("retried ✓  fell-back ✓  gave-up ✗  none-left ✗"), "{stdout}");
}

#[test]
fn node_modules_are_not_searched_for_evals() {
    if !node_available() {
        return;
    }
    let dir = project();
    fs::create_dir_all(dir.path().join("evals/node_modules/pkg")).unwrap();
    fs::write(dir.path().join("evals/node_modules/pkg/bad.eval.ts"), "throw new Error('loaded from node_modules');").unwrap();
    write_eval(dir.path(), "ok.eval.ts", "evaluate('ok', { run: (i: string) => i, cases: [{ name: 'c', input: 'a' }], graders: [{ name: 'g', prompt: 'Ok?' }] });\n");
    let stdout = ok(&evalthis_mocked(dir.path(), &["run"]));
    assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
}
