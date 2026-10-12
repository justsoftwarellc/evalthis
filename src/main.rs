mod commands;
mod node;
mod scaffold;
mod templates;
mod ui;

use anyhow::Result;
use clap::{Parser, Subcommand};
use scaffold::Writer;
use std::path::PathBuf;
use std::process::ExitCode;

/// Evals for LLM orchestrations, written like unit tests.
///
/// You write a function, cases, LLM graders and a judge; evalthis writes the structure and
/// a short TypeScript framework that plain Node runs: no dependencies, no build.
/// Everything it writes is a file you own.
#[derive(Parser)]
#[command(version, about, long_about = None, after_help = "Start with:  evalthis init && evalthis run")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Args, Clone, Copy)]
struct WriteFlags {
    /// Replace files that already exist (default: leave them alone)
    #[arg(long, global = true)]
    force: bool,
    /// Print what would be written, change nothing
    #[arg(long, global = true)]
    dry_run: bool,
}

impl From<WriteFlags> for Writer {
    fn from(f: WriteFlags) -> Self {
        Writer { force: f.force, dry_run: f.dry_run }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Create the eval framework (default: ./evals) in a Node.js project
    Init {
        /// Project root
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Folder for the evals, relative to the project root
        #[arg(long, default_value = "evals")]
        dir: String,
        /// Do not add an `eval` script to package.json
        #[arg(long)]
        no_package_json: bool,
        #[command(flatten)]
        write: WriteFlags,
    },
    /// Run every eval, or only the one called NAME. Exits 1 if any case fails
    Run {
        /// Only the eval with this name
        name: Option<String>,
        /// The evals folder created by `init`
        #[arg(long, default_value = "evals")]
        dir: PathBuf,
    },
    /// Write a new eval, cases, grader, judge or model
    Add {
        /// The evals folder created by `init`
        #[arg(long, default_value = "evals", global = true)]
        dir: PathBuf,
        #[command(flatten)]
        write: WriteFlags,
        #[command(subcommand)]
        what: Add,
    },
}

#[derive(Subcommand)]
enum Add {
    /// An eval: wires a run function, cases, graders and a judge together
    Eval { name: String },
    /// A list of cases: inputs and expected outputs
    Cases { name: String },
    /// A model: a provider harness plus the model it calls, for one grader or judge
    Model { name: String },
    /// A grader: one LLM check of one aspect of the output
    Grader { name: String },
    /// A judge: turns the grades into pass or fail
    Judge { name: String },
}

fn run() -> Result<ExitCode> {
    match Cli::parse().command {
        Command::Init { root, dir, no_package_json, write } => commands::init(&root, &dir, no_package_json, write.into())?,
        Command::Run { name, dir } => return commands::run(&dir, name.as_deref()),
        Command::Add { dir, write, what } => match what {
            Add::Eval { name } => commands::add_eval(&dir, &name, write.into())?,
            Add::Cases { name } => commands::add_cases(&dir, &name, write.into())?,
            Add::Model { name } => commands::add_model(&dir, &name, write.into())?,
            Add::Grader { name } => commands::add_grader(&dir, &name, write.into())?,
            Add::Judge { name } => commands::add_judge(&dir, &name, write.into())?,
        },
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    run().unwrap_or_else(|err| {
        eprintln!("{} {err:#}", ui::bold("error:"));
        ExitCode::FAILURE
    })
}
