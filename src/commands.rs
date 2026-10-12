use crate::scaffold::{add_npm_script, Outcome, ScriptOutcome, Writer};
use crate::templates::{self, render};
use crate::{node, ui};
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::{Command, ExitCode};

pub fn init(root: &Path, dir: &str, skip_package_json: bool, writer: Writer) -> Result<()> {
    validate_dir(dir)?;
    let evals = root.join(dir);
    let run_cmd = format!("node {dir}/lib/run.ts");
    let vars = [("dir", dir), ("run_cmd", run_cmd.as_str())];

    println!("{}\n", ui::bold(&format!("Evals in {}/", ui::path(&evals))));
    let width = templates::INIT.iter().map(|t| t.path.len()).max().unwrap_or(0).max("package.json".len());
    let mut kept = 0;
    for t in templates::INIT {
        let outcome = writer.write(&evals.join(t.path), &render(t.contents, &vars))?;
        kept += usize::from(outcome == Outcome::Kept);
        println!("  {} {:<width$}  {}", outcome.mark(), t.path, ui::dim(t.note));
    }

    if !skip_package_json {
        println!();
        match add_npm_script(root, "eval", &run_cmd, writer.dry_run)? {
            ScriptOutcome::Added => println!("  {} {:<width$}  {}", ui::yellow("~"), "package.json", ui::dim("added the script `npm run eval`")),
            ScriptOutcome::AlreadySet => println!("  {} {:<width$}  {}", ui::dim("="), "package.json", ui::dim("already has `npm run eval`")),
            ScriptOutcome::Conflict(existing) => println!("  {} {:<width$}  {}", ui::dim("="), "package.json", ui::dim(&format!("`npm run eval` already runs \"{existing}\"; left alone"))),
            ScriptOutcome::NoPackageJson => println!("  {} {:<width$}  {}", ui::dim("="), "package.json", ui::dim("none here, so no npm script was added")),
        }
    }

    if kept > 0 {
        println!("\n  {} already existed and {} left alone ({} replaces).", plural(kept, "file"), if kept == 1 { "was" } else { "were" }, ui::cyan("--force"));
    }
    if writer.dry_run {
        println!("\nDry run: nothing was written.");
        return Ok(());
    }

    // `add` and `run` take the evals folder relative to where they are run.
    let evals_from_root = Path::new(dir);
    let mut steps = Vec::new();
    if root != Path::new(".") {
        steps.push((format!("cd {}", ui::path(root)), ""));
    }
    steps.push((format!("Open {}", ui::path(&evals.join("lib/llm.ts"))), "choose the provider and model that grade and judge"));
    steps.push((cli(evals_from_root, "run", ""), ""));
    steps.push((cli(evals_from_root, "add", "eval <name>"), "an eval for your own orchestration"));
    steps.push((cli(evals_from_root, "add", "model <name>"), "another model, for one grader or the judge"));
    print_steps(&steps);

    match node::version() {
        Some(v) if node::runs_typescript(v) => {}
        found => println!("\n  {} These evals need Node {}+: {}.", ui::yellow("!"), node::MIN, node::problem(found)),
    }
    if !root.join("node_modules/@types/node").exists() {
        println!("  {}", ui::dim("Optional, for type-checking in your editor: npm i -D typescript @types/node"));
    }
    Ok(())
}

/// Run the evals with Node: every one, or only the eval called `name`.
pub fn run(evals: &Path, name: Option<&str>) -> Result<ExitCode> {
    let entry = evals.join("lib/run.ts");
    if !entry.exists() {
        bail!("no {} here: run `evalthis init` first (or pass --dir)", ui::path(&entry));
    }
    match node::version() {
        Some(v) if node::runs_typescript(v) => {}
        found => bail!("cannot run the evals: {}", node::problem(found)),
    }
    let status = Command::new("node").arg(&entry).args(name).status().context("starting node")?;
    Ok(ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1)))
}

/// Which folder a new file goes in, and what it is.
struct Kind {
    /// What the file holds, e.g. "grader"; also the suffix that disambiguates reserved words.
    label: &'static str,
    /// Relative to the evals folder; empty for evals.
    subdir: &'static str,
    suffix: &'static str,
    template: &'static str,
}

pub fn add_eval(evals: &Path, name: &str, writer: Writer) -> Result<()> {
    let kind = Kind { label: "eval", subdir: "", suffix: ".eval.ts", template: templates::NEW_EVAL };
    let Some(file) = add(evals, &kind, name, writer)? else { return Ok(()) };
    print_steps(&[
        (format!("Open {file}"), "point `run` at your orchestration and write real cases"),
        (cli(evals, "run", name), "run just this eval"),
    ]);
    Ok(())
}

pub fn add_cases(evals: &Path, name: &str, writer: Writer) -> Result<()> {
    let kind = Kind { label: "cases", subdir: "cases", suffix: ".ts", template: templates::NEW_CASES };
    let Some(file) = add(evals, &kind, name, writer)? else { return Ok(()) };
    print_import(&file, &kind, name, "replace the placeholder with real inputs and expected outputs", "cases: {},");
    Ok(())
}

pub fn add_model(evals: &Path, name: &str, writer: Writer) -> Result<()> {
    let kind = Kind { label: "model", subdir: "models", suffix: ".ts", template: templates::NEW_MODEL };
    let Some(file) = add(evals, &kind, name, writer)? else { return Ok(()) };
    print_import(&file, &kind, name, "pick the harness for its provider, then set the model, base URL and key variable", "llm: {},   // on a grader or the judge");
    Ok(())
}

pub fn add_grader(evals: &Path, name: &str, writer: Writer) -> Result<()> {
    let kind = Kind { label: "grader", subdir: "graders", suffix: ".ts", template: templates::NEW_GRADER };
    let Some(file) = add(evals, &kind, name, writer)? else { return Ok(()) };
    print_import(&file, &kind, name, "write the question the grader answers", "graders: [..., {}],");
    Ok(())
}

pub fn add_judge(evals: &Path, name: &str, writer: Writer) -> Result<()> {
    let kind = Kind { label: "judge", subdir: "judges", suffix: ".ts", template: templates::NEW_JUDGE };
    let Some(file) = add(evals, &kind, name, writer)? else { return Ok(()) };
    print_import(&file, &kind, name, "say how the grades turn into pass or fail", "judge: {},");
    Ok(())
}

/// Write the new file. Returns the path to show the user, or `None` when there is
/// nothing for them to do next.
fn add(evals: &Path, kind: &Kind, name: &str, writer: Writer) -> Result<Option<String>> {
    validate_name(name)?;
    let framework = evals.join("lib/evalthis.ts");
    if !framework.exists() {
        bail!("no {} here: run `evalthis init` first (or pass --dir)", ui::path(&framework));
    }
    let file = evals.join(kind.subdir).join(format!("{name}{}", kind.suffix));
    let shown = ui::path(&file);
    let outcome = writer.write(&file, &render(kind.template, &[("name", name), ("ident", &ident(name, kind.label))]))?;
    println!("  {} {shown}", outcome.mark());
    if outcome == Outcome::Kept {
        println!("\n  It already exists and was left alone ({} replaces it).", ui::cyan("--force"));
        return Ok(None);
    }
    if writer.dry_run {
        println!("\nDry run: nothing was written.");
        return Ok(None);
    }
    Ok(Some(shown))
}

/// The steps after adding a cases, grader or judge file: open it, then import it in an eval.
/// `usage` is the line to paste into the eval, with `{}` standing for the imported name.
fn print_import(file: &str, kind: &Kind, name: &str, todo: &str, usage: &str) {
    let ident = ident(name, kind.label);
    println!("\n{}", ui::bold("Next"));
    println!("  1. {}  {}", ui::cyan(&format!("Open {file}")), ui::dim(todo));
    println!("  2. Add it to an eval:");
    println!("       import {{ {ident} }} from './{}/{name}.ts';", kind.subdir);
    println!("       {}", usage.replace("{}", &ident));
}

fn print_steps(steps: &[(String, &str)]) {
    let width = steps.iter().map(|(what, _)| what.len()).max().unwrap_or(0);
    println!("\n{}", ui::bold("Next"));
    for (i, (what, why)) in steps.iter().enumerate() {
        println!("  {}. {}", i + 1, format!("{}  {}", ui::cyan(&format!("{what:<width$}")), ui::dim(why)).trim_end());
    }
}

/// `evalthis <sub> <rest>`, with `--dir` when the folder is not the default.
fn cli(evals: &Path, sub: &str, rest: &str) -> String {
    let dir = if evals == Path::new("evals") { String::new() } else { format!(" --dir {}", ui::path(evals)) };
    let rest = if rest.is_empty() { String::new() } else { format!(" {rest}") };
    format!("evalthis {sub}{dir}{rest}")
}

fn plural(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// The name a file is imported under: its camelCased file name, or with the kind
/// appended (`newGrader`) when that is a JavaScript reserved word.
fn ident(name: &str, label: &str) -> String {
    const RESERVED: &[&str] = &[
        "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "function", "if",
        "implements", "import", "in", "instanceof", "interface", "let", "new", "null", "package", "private", "protected", "public", "return", "static", "super", "switch", "this", "throw", "true",
        "try", "typeof", "var", "void", "while", "with", "yield",
    ];
    let base = camel_case(name);
    if RESERVED.contains(&base.as_str()) {
        format!("{base}{}{}", label[..1].to_uppercase(), &label[1..])
    } else {
        base
    }
}

/// Names become file names and JS identifiers, so keep them boring.
fn validate_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        bail!("invalid name \"{name}\": use lowercase letters, digits, '-' and '_', starting with a letter");
    }
    Ok(())
}

fn validate_dir(dir: &str) -> Result<()> {
    let p = Path::new(dir);
    if dir.is_empty() || p.is_absolute() || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        bail!("--dir must be a relative path inside the project, got \"{dir}\"");
    }
    Ok(())
}

fn camel_case(name: &str) -> String {
    let mut out = String::new();
    for (i, part) in name.split(['-', '_']).filter(|p| !p.is_empty()).enumerate() {
        if i == 0 {
            out.push_str(part);
        } else {
            let mut cs = part.chars();
            if let Some(first) = cs.next() {
                out.extend(first.to_uppercase());
                out.push_str(cs.as_str());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camel_cases() {
        assert_eq!(camel_case("max-sentences_2"), "maxSentences2");
        assert_eq!(camel_case("exact-match"), "exactMatch");
        assert_eq!(camel_case("a"), "a");
    }

    #[test]
    fn idents_avoid_reserved_words() {
        assert_eq!(ident("polite-tone", "grader"), "politeTone");
        assert_eq!(ident("new", "grader"), "newGrader");
        assert_eq!(ident("default", "judge"), "defaultJudge");
    }

    #[test]
    fn names() {
        assert!(validate_name("my-model_2").is_ok());
        for bad in ["", "2fast", "Upper", "../x", "a b", "a.js"] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn dirs() {
        assert!(validate_dir("evals").is_ok());
        assert!(validate_dir("test/evals").is_ok());
        assert!(validate_dir("../evals").is_err());
        assert!(validate_dir("/evals").is_err());
    }
}
