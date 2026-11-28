# cli: one page

**What it does.** The `ryo` program. Turns one command line (`ryo query run ...`) into one call of a use case, prints
the answer in the chosen format and exits with the right code.

**Where that code is today.** `crates/ryo/cli`: 3,319 lines of Rust plus 2,272 lines of unit tests, six commands
(`operator list|describe`, `query run|validate`, `relation list|describe`). Five commands build their use cases
themselves; `query run` calls the SDK instead, which breaks the rule that the two edges share nothing. The new crate
builds all six itself, as the released version did.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// Called by the binary's `main`, once per run.
/// Once per run: parse the arguments, run the one command, return the exit code.
pub fn run(here: RootPath, machine: WorkerCount) -> ExitCode;   // TM 28 Nov: no bare type anywhere in the command line
/// Once per run (and by the contract tests): the whole command tree.
pub fn command() -> clap::Command;
/// Once per run: what every command is handed (roots, store folder, skipped folders, format, thread count).
pub fn edge_at(start: RootPath, here: RootPath, machine: WorkerCount, format: Format) -> Edge;

// One per command, six in all, same shape: e.g. `query run`, `relation describe`.
/// Once per run: build the use case, call it once, print its answer.
pub fn run(arguments: RunArguments, edge: &Edge) -> Outcome;

// How a command ends.
pub enum Outcome { Success, Failure, Error }
pub trait Remedy { fn next(&self) -> Next; }          // every error says what to do next
pub enum Next { Fix(RemedyText), Run(RemedyText), Report }

// Printing, once per run.
pub enum Format { Terminal, Markdown, Json, Quiet }
pub fn present(format: Format, answer: &impl Encoded, outcome: Outcome) -> Outcome;
pub fn fail(error: &(impl Error + Remedy), outcome: Outcome) -> Outcome;
/// Once per run: the progress line, drawn or not.
pub fn layer<S>() -> ProgressLine<impl Layer<S>>;
pub enum ProgressLine<L> { Drawn(L), Silent }         // Silent: stderr is not a terminal, or --quiet

// `--timings`, once per run.
pub enum Timings { Off, Tree, Chrome, Phases }
pub fn install(timings: Timings, started: Instant) -> Result<TimingsGuard, SetGlobalDefaultError>;

// Test support only (feature `fixtures`): the one list of languages this build links.
pub fn linked() -> Languages;
```

No crate may import this one, so these items exist only for its own binary and its own tests. Their shape is written
by the shared Tastemaker spec for command lines, which Tastemaker's and Asymptote's command lines also follow.

## The contract: what it promises

1. **One command, one call.** Each run builds one use case, calls it once and prints its answer once; nothing here
   runs per file.
2. **It composes; it does not compute.** `query run` hands lint the request and prints the finished table lint
   answers; the table is shaped in one place, not here.
3. **It shares nothing with the SDK.** The SDK is used only by the tests, never by the program itself.
4. **Every error says what to do next**, and the exit code follows the outcome.
5. **The answers stay the same**: `query run` prints the 45 recorded answers byte for byte.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `cli` may depend on exactly these: `lint`, `validate`, `describe`, `language`, `corpus`, `cache`, `scheduler`, `store`, `programs`, `ryoql`, `plan`, `operators`, `screen`, `execute`, `project`, `relations`, `table` and the nine language crates; any other import fails to build. The SDK only for tests. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-cli` and `nu-hex-cli`; `edges-apart` (no SDK crate in the program); `import-directions` (no crate imports `ryo_cli`); `library-surface`, `internal-package-allowlist`, `no-negated-feature-cfg`, `no-language-names`, `cli-crate`; the shared command-line spec. | pre-commit and CI |
| Contract tests in the crate | The generated command-line (7) and command-tree (11) tests and the README test (1); unit tests carried as they are (52); tests restated for moved types: error remedies (8), `query run` (5, over the 45 recorded answers) and its arguments (3), `query validate` (4), the language list (2); the replay suite (61). | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Should the command line build `query run` itself, or call the SDK as it does today? **Build it here**, as the
   released version did: the rule says the two edges share nothing. The cost: a change to lint's parts is made in
   both edges.
2. Keep all 59 items the shared spec writes, or cut to the 3 the program needs (`run`, `command`, `edge_at`) with a
   new spec version for all three command lines? The review says cut; I said keep. **You decide.** The progress line's
   two named cases (above, in place of "maybe a layer") need that new spec version too.
3. One language list in place of three generated ones. **One list.**
4. The replay suite (61 tests) proves lint through the SDK, not the command line. Made 28 Nov (owner: make it now): **keep it
   here**, restated only where it names `linked_sdk`; no later move.
5. Lint's error type stays open to new variants (for SDK users), so the command line keeps one catch-all "report it"
   arm. **Keep it open**; a test names every variant known today.

## Callers to update

Applied 28 Nov (reconcile). lint: two named factories `disk_corpus`/`given_corpus` (this sheet's section 5 closure split; `query run` calls only `disk_corpus`). At the build: Tastemaker's cli spec `output-progress` template (0.13.0 `spec.toml:799`) and Tastemaker's and Asymptote's `output/progress.rs:23` take `ProgressLine { Drawn, Silent }` in the new spec version.

Applied 28 Nov (domain reconcile): compositions name the domain `*Service`s (checked against the operators, relations, ryoql, plan and programs listings); `Cells::location`.

**Full detail for a builder:** `sheet.md` (468 lines) and `api.txt` (194 lines). You don't need them to decide.
