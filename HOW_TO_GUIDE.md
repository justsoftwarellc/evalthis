# How to install and develop evalthis

`evalthis` is the CLI. This guide covers installing it, then working on it locally.

## 1. Install

From a clone of this repo:

```sh
./install.sh
evalthis --help
```

`install.sh` checks for everything needed to build and run `evalthis`, and installs what is missing
(it asks first; pass `--yes` to skip the prompt):

| Dependency | Why | How it is installed |
| --- | --- | --- |
| `curl` | fetches rustup | system package manager (apt, dnf, pacman, apk, brew) |
| C compiler (`cc`) | Rust links the binary with it | `build-essential` / `gcc` / `base-devel`; on macOS run `xcode-select --install` yourself |
| Rust (`cargo`) | builds the binary | rustup |
| Node.js 22.18+ | runs the evals `evalthis` generates (TypeScript, executed by Node itself), and the integration tests | NodeSource (apt) or your package manager |

Then it runs the tests, builds in release mode and copies the binary to `~/.local/bin/evalthis`.

```sh
./install.sh --prefix /usr/local    # install to /usr/local/bin (may need sudo)
./install.sh --yes                  # install missing dependencies without asking
./install.sh --uninstall            # remove the binary
```

If `~/.local/bin` is not on your `PATH`, the script prints the line to add to your shell profile.
Installing with cargo directly also works (`cargo install --path .`, puts `evalthis` in `~/.cargo/bin`),
but it will not install the other dependencies for you.

Quick check in any Node project:

```sh
cd my-node-project
evalthis init                       # says what it wrote and what to do next
npm install --prefix evals          # the default harness's packages
export OPENROUTER_API_KEY=...       # graders and judges are LLM calls
evalthis run                        # runs the example eval
```

## 2. Local development

You need the same dependencies as above. Run `./install.sh` once to get them, or install them yourself.

### Where things are

```
src/main.rs         CLI definition (clap) and dispatch
src/commands.rs     init, run, add: what each prints and writes
src/scaffold.rs     file writing (no overwrite, --dry-run) and the package.json edit
src/templates.rs    the list of files init writes, with a one-line note each; embeds templates/
src/node.rs         the Node version check (the evals need 22.18+)
src/ui.rs           colors (terminals only)
templates/init/     files written by `evalthis init`, exactly as the user will see them
templates/new/      files written by `evalthis add ...`
tests/cli.rs        integration tests: scaffold a temp project, run the generated evals with node
tests/mock-fetch.mjs  replaces fetch in those runs, so no test reaches a provider
install.sh          install dependencies, build and install the binary
```

The generated framework is plain files under `templates/`. To change what users get, edit those files
(`{{name}}`, `{{dir}}` and `{{run_cmd}}` are the only placeholders). Add a new generated file by creating
it under `templates/init/` and listing it in `src/templates.rs` with a note saying what it is for.

Two things hold the experience together, so keep them true when you change templates:

- The templates are TypeScript that Node runs by stripping types: erasable syntax only (no enums,
  no parameter properties), `import type` for types, and `.ts` in every relative import.
- Imports point one way: `lib/run.ts` (the entry point) imports `lib/evalthis.ts`, `lib/trace.ts`
  and `lib/transcript.ts` and loads the `*.eval.ts` files; those import `lib/evalthis.ts`, which
  imports `lib/llm.ts` (which uses `harnesses/`, which import nothing from `lib/`) and
  `lib/trace.ts` (which reads `lib/pricing.ts`); nothing imports
  `lib/run.ts`. Keep it that way; an import cycle through a top-level `await` deadlocks.
- Observability has one capture point: `installTap()` in `lib/trace.ts` wraps `fetch`, and
  `inSession()` says which grader, judge or run function a call belongs to. Do not record calls
  anywhere else; add the field to `Call` and everything (JSON, Markdown, totals) follows.
  `lib/transcript.ts` reads those types and must stay a formatter.

### Build, run, test

```sh
cargo build                         # debug build -> target/debug/evalthis
cargo test                          # unit + integration tests
cargo run -- init /tmp/demo         # run the CLI without installing
cargo run -- add grader polite-tone --dir /tmp/demo/evals
```

Try your change end to end in a scratch project:

```sh
mkdir /tmp/demo && cd /tmp/demo && echo '{"name":"demo"}' > package.json
/path/to/repo/target/debug/evalthis init
npm install --prefix evals && export OPENROUTER_API_KEY=...
/path/to/repo/target/debug/evalthis run
```

Template edits require a rebuild (they are embedded in the binary). Results land in
`evals/results/*.json`. The integration tests set `NODE_OPTIONS=--import tests/mock-fetch.mjs` so the
evals talk to a mock (it answers with token usage, so cost and totals can be asserted); add a marker
there when a test needs the "LLM" to answer differently.

To build the release binary by hand: `cargo build --release` (`target/release/evalthis`). It is
self-contained, so you can copy it anywhere on your `PATH`. Re-run `./install.sh` to update the
installed copy.

### Before you commit

```sh
cargo fmt && cargo test
```

To type-check the templates, scaffold a project, `npm install --prefix evals` and run
`npx --prefix evals tsc -p evals`. The Pi Durable integration tests install its packages once into
`target/pi-durable-modules` (network needed the first time; they skip if that fails).

The default harness is loaded lazily (`import()` inside the call), so that a project on another harness
needs no `npm install`; keep it that way. Keep it isolated too: `piDurable` opens a new conversation in a
new SQLite file per question (never `root()`, never a reopened store), in a `mkdtemp` directory that is
unique to the process and deleted on exit. The Pi Durable test asserts that every request carries only its own two messages,
because a shared store makes them grow (2, 5, 8, ...) and carry into the next run. Its dependencies are pinned because Pi Durable is
experimental and its API changes between releases.
