# edges/cli: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.26 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.24 | the crate's build | open |

## 1. Purpose

`edges/cli` (package `idiomatic-sh-ryo`, library `ryo_cli`, one binary `ryo`) is the `ryo` program. It turns
one command line (`ryo query run ...` or `ryo query validate ...`) into one call of an inbound use case, prints the
answer in the format the line chose and exits with the code the outcome sets. It is its own crate because it is an
edge: the agreed rule puts composition at the edges ("the worker pool, the memory probe, the file walker, the store and
the cache are built in the SDK and again in the command line, and handed in", the plan's first draft), and the two
edges, this one and the SDK, share nothing. It composes; it computes nothing of its own. No crate of the tree imports
it; the one caller outside the package is the tools package `tools/profiler`, whose `ryo-profile` binary calls
`resources::run` with a real kit (owner D5: "agreed shouldbnt be part of ryo"). Its code at build 139 is
`crates/ryo/cli`: 3,319 lines of Rust plus 2,272 lines of unit tests.

## 2. Scope

| In | Out |
|---|---|
| parsing the command line (clap) and the two commands `query run` and `query validate` | the `operator` and `relation` commands (dropped with inbound/describe: owner, "crate? delete both.") |
| composing lint's `RowsUseCaseImpl`, validate's `ValidateUseCaseImpl` and scheduler's `WorkersToStartUseCaseImpl` in each command's `composition.rs` | shaping `query run`'s table (inbound/lint's `rows` answers the finished `RunReport`) |
| the one language list of the nine languages this build links (`languages.rs`, written by `build.rs`) | knowing any language's kinds or relations (outbound/language and the language crates) |
| printing: the four private renders (terminal, JSON, Markdown, quiet), the pager, the progress line, dry runs | any SDK type in the program (the SDK is a dev-dependency, for the replay suite only) |
| exit codes and remedies (`Outcome`, `ExitStatus`, `Next`, `Remedy`) | timing a run inside `ryo`: there is no `--timings` (its 14 tests are dropped); the tools package's `ryo-profile` prints its adapter's lines |
| passing `InstrumentsOff` in `ryo`'s `main` and the global allocator (jemalloc; mimalloc on Windows) | building a measuring tool or the `ryo-profile` binary (outbound/profile and the tools package `tools/profiler`) |
| the crate's `performance` bench, its contract tests and the replay suite | the six distribution tests (kept in `crates/ryo/distribution`, decision 7) |

## 3. Definitions

| Term | Meaning |
|---|---|
| edge | a crate that composes use cases from their factories and hands them to a caller; here the command line. |
| composition | the private `composition.rs` of a command: the one file that names factories and builds the use cases it calls. |
| `Edge` | the private value every command takes: start and current roots, store directory, skipped directories, the render, machine workers. |
| render | a private adapter (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked once from `--format`. |
| progress line | the terminal progress bar on stderr: `ProgressLine::Drawn(layer)` or `ProgressLine::Silent`. |
| remedy | the next step an error prints: `Next::Fix(RemedyText)`, `Next::Run(RemedyText)` or `Next::Report`. |
| the 45 frozen answers | `src/resources/query/run/command_test/frozen/00.txt` to `44.txt` and `index.txt`: build 139's `query run` output, the byte gate. |
| replay suite | the 40 integration tests in `tests/replay/` and `tests/fixtures/replay/spans.rs` that lint through the SDK (decision 5). |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in `ryo`, a `ryo_profile` adapter in the tools package's `ryo-profile`. |
| the command line | `CommandLine`: the arguments `run` parses, the program's name first; `ryo`'s `main` hands `std::env::args_os()`. |
| marker types | the eight private `Cli*` types that fill the environment traits of the services `query run` composes, each generic over the kit `I` (and the cross-file's per-rule budget `B`). |
| progress slot | `ProgressSlot`: the run's one progress line, made by `run`, drawn by the progress layer and taken down by the render. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| main | release 0.2.0, commit f4ae3bd802. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, tree, screen, execute, project (`idiomatic-sh-ryo-cross_file`), relations, table, measure; the nine language crates | anstream, clap, indicatif, serde, serde_json, tracing, tracing-subscriber, thiserror, tikv-jemallocator, mimalloc on Windows (build 139's versions); dev: idiomatic-sh-ryo-sdk, divan, the crate itself, measure, python, rust and toml with `fixtures`, tempfile, sha2, trycmd, snapbox, toml | the `ryo` binary, the tools package's `ryo-profile` (`resources::run` only), the crate's own tests | request (one command run) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_cli::resources: the edge's entries, called once per run by each binary's `main` and by the contract tests.

/// The module that holds the command tree and the run entry; the only public module, because the binaries and the
/// generated contract tests reach these two items by path.
pub mod resources;

/// Builds the whole `ryo` command tree (`query run`, `query validate`, the global flags). Takes nothing; returns the
/// clap tree. Called once per run, and by the command-line and command-tree contract tests, which compare it with
/// `surface.txt`. Never fails.
pub fn command() -> clap::Command;

/// Runs one command line: parses the `CommandLine` it is handed (it reads no process arguments of its own),
/// composes the one use case the command calls, calls it once, prints its answer in the chosen format. Takes the
/// directory it was started in, the machine's worker count, the command line and the measuring adapter its caller
/// picked (`ryo`: `InstrumentsOff`; the tools package's `ryo-profile`: a `ryo_profile` adapter); returns the process
/// exit code (0 success, 1 failure, 2 error), never panics on bad input.
pub fn run<I: ryo_measure::instruments::interface::Instruments>(here: ryo_language::RootPath, machine: ryo_scheduler::WorkerCount, arguments: CommandLine, instruments: I) -> std::process::ExitCode;

/// The arguments `run` parses, the program's name first: `ryo` hands `std::env::args_os()`, `ryo-profile` the same less
/// its own `--tool <name>`. A named type, so no caller hands a bare vector.
pub struct CommandLine(pub Vec<std::ffi::OsString>);
```

### 5.2 Ports (what the crate needs or implements)

```rust
// None: the command line declares no port. It implements, privately: ryo_lint::RefusalPort (CliRefusal<I>, over its
// ValidateUseCaseImpl<I>) and the environment traits SyntaxEnv (CliSyntax<I>), CheckEnv (CliCheck<I>), LowerEnv
// (CliLower<I>), LoadEnv (CliLoad<I>), BindEnv (CliBind<I>), ScanEnv (CliScan<I>), CrossFileEnv (CliCrossFile<I, B>)
// and LintEnv (CliLint<I, B>): one marker each, generic over the kit `I` of `run<I>`; `B` is the per-rule budget
// lint's `resident_memory` answers (an `impl RuleBudget`, so the marker names it by a parameter).
```

### 5.3 Factories (how an edge builds it)

```rust
// No adapter factory. Test support only, public behind the test-only `fixtures` feature, because the replay suite is
// a separate test target that a pub(crate) item cannot reach.

/// `ryo_cli::linked`: the one list of the languages this build links. Takes nothing; calls the private
/// `languages::connections(InstrumentsOff::new())`, which hands each language's `linked(kit)` the kit, and returns the
/// nine connections as `Languages`, or the `FixedNamesError` of a language whose fixed names are not a valid set
/// (outbound/language decision 13). Called by the replay suite in place of a second list of its own.
pub fn linked() -> Result<ryo_language::Languages, ryo_language::FixedNamesError>;

/// `ryo_cli::resources::store_directory`: the directory beneath a project's root where `ryo` keeps its store
/// (`.ryo_cache`). Takes nothing; returns it from the one private constant, so the replay suite opens the same place.
pub fn store_directory() -> ryo_cache::CacheDirectory;
```

### 5.4 Key types

```rust
// All private (pub(crate)); written by the idiomatic.arch/cli 0.14.0 templates.

/// What every command takes about where and how it runs; built once per run by `edge_at`.
pub(crate) struct Edge {
    /// The directory the command line names as its root.
    pub start: ryo_language::RootPath,
    /// The directory the process was started in.
    pub here: ryo_language::RootPath,
    /// Where the store lives beneath the root.
    pub store: ryo_cache::CacheDirectory,
    /// Directories the walk never enters: the linked languages' and the store's.
    pub skipped: ryo_corpus::SkippedDirectories,
    /// The render the line's format picked, holding the run's progress slot; every command prints through it.
    pub render: Box<dyn Render>,
    /// The machine's worker count, the ceiling for the pool.
    pub machine: ryo_scheduler::WorkerCount,
}

/// How a command ended; it decides the exit code.
pub(crate) enum Outcome {
    /// The command did what was asked (exit 0).
    Success,
    /// The command ran and found a problem, such as a refused query (exit 1).
    Failure,
    /// The command could not run (exit 2).
    Error,
}

/// The process exit status an outcome ends with (0, 1 or 2); a named type, no bare integer.
pub(crate) struct ExitStatus(pub u8);

/// The next step an error prints after its message.
pub(crate) enum Next {
    /// What to fix, in the user's input.
    Fix(RemedyText),
    /// The command to run next.
    Run(RemedyText),
    /// A bug in `ryo`: where to report it.
    Report,
}

/// Gives each error its next step; implemented for `ryo_lint::LintError` (all 16 variants named, decision 6),
/// `ryo_lint::RunError` (what `query run` prints), `ryo_validate::ValidateError`, `ryo_language::FixedNamesError`
/// (`Report`), `tracing::subscriber::SetGlobalDefaultError` and the two commands' `RunSchemaError` and
/// `ValidateSchemaError`, so no error reaches the user without one. No remedy names a dropped command.
pub(crate) trait Remedy {
    /// Answers the error's next step; never fails.
    fn next(&self) -> Next;
}

/// The progress line's two cases, named in place of an `Option`.
pub(crate) enum ProgressLine<L> {
    /// Stderr is a terminal and `--quiet` was not asked: the layer that draws the line.
    Drawn(L),
    /// Stderr is a file or a pipe, or `--quiet` was asked: nothing is installed.
    Silent,
}

/// What `--dry-run` asks, named in place of a bare bool.
pub(crate) enum DryRun {
    /// Print what would be written; write nothing.
    Planned,
    /// Write it.
    Performed,
}

/// How a command prints; one adapter per format (terminal, JSON, Markdown, quiet), picked once at composition so no
/// other code matches on the format.
pub(crate) trait Render: Send + Sync {
    /// Prints one answer as the format prints it: its text, its JSON (`Encoded::json`) or nothing; fails only when the
    /// output cannot be written.
    fn answer(&self, answer: &dyn Encoded) -> std::io::Result<()>;
    /// The stream a command writes into (the pager and styles for the terminal).
    fn writer(&self) -> Box<dyn std::io::Write + Send>;
    /// Whether the progress line is drawn, and the slot it is drawn into (`ProgressShown::Silent` for the quiet
    /// render).
    fn progress_shown(&self) -> ProgressShown;
    /// How an answer reaches stdout: `Document::Whole` for JSON, which `written` holds until the run ends well and
    /// `RowsSchema` writes as one document; `Document::Lines` for the others.
    fn document(&self) -> Document;
    /// Takes the progress line down, so an answer, an error or a planned change starts on a clean line.
    fn settle(&self);
}

/// How an answer reaches stdout.
pub(crate) enum Document {
    /// One JSON document, written only when the run ends well.
    Whole,
    /// Text, written row by row as it comes.
    Lines,
}

/// The run's one progress line, shared by the progress layer that draws it and the render that settles it; `run` makes
/// it and settles it once the command has ended (build 139's `static PROGRESS`, handed in instead).
#[derive(Clone, Debug, Default)]
pub(crate) struct ProgressSlot { /* the line, behind a shared lock */ }

/// Picks the one render for the parsed `--format`, holding the run's progress slot; the one place the format flag is
/// matched.
pub(crate) fn render(format: Format, slot: ProgressSlot) -> Box<dyn Render>;
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-CLI-1 | Each run MUST build one use case per command, call it once and print its answer once; nothing in the crate runs per file. | test `query_run_crosses_lint_once` |
| REQ-CLI-2 | `query run` MUST hand lint the request and print the finished `RunReport` lint answers; the crate MUST NOT shape the table. | tests `succeeds` (command and schemas) |
| REQ-CLI-3 | The program MUST NOT depend on the SDK; the SDK is a dev-dependency used by the replay suite only. | test `query_run_names_no_sdk_type`; `cargo tree` (section 5 of the brief) |
| REQ-CLI-4 | Every error MUST print its next step (`Fix`, `Run` or `Report`), and the exit code MUST follow the outcome (0 success, 1 failure, 2 error). | tests `next_run_succeeds_as_the_command_to_run`, `a_refused_query_is_fixed_in_the_query_text`, `success_succeeds_with_exit_code_zero`, `outcomes_succeed_with_distinct_exit_codes` |
| REQ-CLI-5 | `query run` MUST print the 45 recorded answers byte for byte, its failures in lint's `RunError` wording (frozen 06, 08, 36-38 "the run holds N bytes and the budget is 100000, in the rules 1"; 30-32 the refusal's own text, no `rule` prefix for one query; 39-44 "corpus: .."). | test `the_executor_answers_as_the_old_engine_does` over the 45 frozen answers |
| REQ-CLI-6 | A rule lint could not run MUST be worded through `CliRefusal`: every validate refusal is a spanned rule (`LintError::Rule`) and only a text validate accepts stays `Unrunnable`, as build 139's edge words it. | test `the_refusal_port_spans_every_validate_refusal` |
| REQ-CLI-7 | A `--json` answer MUST be one whole JSON document, written only when the run ends well; the other formats write row by row. | tests `written_leaves_nothing_when_the_body_stops`, `json_succeeds_as_the_json_format`, the 19 `--json` frozen answers |

## 7. Behaviour

```gherkin
Feature: one command line, one call

  Scenario: query run prints lint's finished table
    Given a root and two query texts
    When `ryo query run --text <a> --text <b>` runs
    Then the command builds one RowsUseCaseImpl and calls rows once
    And it prints the RunReport in the chosen format
    And it exits with status 0

  Scenario: the answers stay the same
    Given the 45 recorded queries of build 139
    When query run answers each
    Then every printed answer equals its frozen file byte for byte

  Scenario: a rule validate refuses is worded as a spanned rule
    Given CliRefusal over a validate that answers Refused, Uncompilable or UnknownKind for a text
    When lint asks the refusal port for that text
    Then the port answers Refusal::Spanned with the refusal
    And lint answers LintError::Rule for the rule

  Scenario: a rule validate accepts stays unrunnable
    Given CliRefusal over a validate that answers a report for a text
    When lint asks the refusal port for that text
    Then the port answers Refusal::Unspanned
    And lint answers LintError::Unrunnable for the rule

  Scenario: a blank query text
    Given an empty --text
    When query run checks its arguments
    Then nothing is built
    And the remedy names the --text flag

  Scenario: one scheduler per process
    Given a recording SchedulerPort handed to the composition
    When the composition builds the lint ports
    Then the scheduler is held four times (strong count 4)
    And the four holders are the test, LintPorts.scheduler, lint's spread and the cross-file spread

Feature: query validate

  Scenario: a valid query
    Given a query that checks and judges
    When `ryo query validate` runs
    Then it prints the relations, operators and steps
    And it exits with status 0

  Scenario: an invalid query
    Given a query validate refuses
    When `ryo query validate` runs
    Then it prints the refusal and its remedy
    And it exits with status 1

Feature: measuring adapters, not flags

  Scenario: the product binary
    When `ryo` runs any command
    Then its main passes InstrumentsOff and the process arguments to resources::run
    And it prints no timings and links no profile code

  Scenario: the tools package calls the entry
    When the tools package's `ryo-profile --tool clock query run ...` runs
    Then it hands resources::run its clock adapter and the arguments less `--tool clock`
    And the command line parses them as `ryo query run ...`
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 37, allocator swap (jemalloc, -14 to -17% whole process) | `#[global_allocator]` statics in `src/main.rs` (jemalloc; mimalloc on Windows, as build 139) and `tests/replay/main.rs`; the `cli-main` template requires them | the binary picks the allocator; no library does |
| perf row 54, per-worker memory budget (`PoolBudget::for_workers`) | one `Stores::new(ColumnPoolService::new(), kit.clone())`: a clone to the scan, a clone to the population, the original moved into the cross-file use case; lint hands each job's active worker count | the `query run` composition |
| perf row 52, teardown skipped (room, not carried) | `query run` is one call per process and composes lint's one keep-nothing adapter `kept_run::factory::off()` (owner D4), so nothing waits on a teardown | each command composes and drops its own use case |

| Mechanism it must not change | Why |
|---|---|
| M19: the owner-thread session is lint's | the command line holds no session of its own |
| M48: the command line admits nothing | admission is the engine's |
| one language list | three lists of one thing were a source of drift (decision 4) |
| the binary picks the allocator | perf row 37 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_cli` | measured beside the new tree (`PRICE_BY_CRATE=1`) | +0.2% or less on fastapi, dagster, hono, ripgrep |
| G1 program total | TOTAL line of the same run | +0.2% or less |
| G3 allocator calls | `price-malloc-calls.py` | +0.5% or less |
| start-up wall and CPU (P4, owned) | re-measured in the same window, medians of three passes | no worse than build 139 x (1 + noise floor) |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `resources::run` | `RootPath`, `WorkerCount`, `CommandLine`, `I: ryo_measure::instruments::interface::Instruments` | `src/main.rs` (`InstrumentsOff::new()`, `args_os()`); outside the package, the tools package `tools/profiler` (a `ryo_profile` adapter, the arguments less `--tool <name>`) |
| `query run` composition | `pool(edge, kit)`: `WorkersToStartUseCaseImpl::new(edge.machine, kit)`, one `Arc<dyn SchedulerPort>` = `rayon(workers, kit)`; `build(edge, languages, memory, pool, kit) -> Box<dyn RowsUseCase>`: the language port `linked(languages, kit)`, one `Stores`, `LintPorts<CliLint<I, B>>` (`kept_run: off()`, `session_report: off()`, `refusal: CliRefusal(validate)`, `spread`, the cross-file budget `resident_memory(sysinfo(memory))`), `RowsUseCaseImpl` (sheet 5r) | `query run`'s `command.rs` |
| `query validate` composition | `ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })` over `CliSyntax<I>`, `CliLower<I>`, `CliCheck<I>`, the same `validate(port, kit)` `CliRefusal` holds | `query validate`'s `command.rs` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an SDK type, a second language list, a global or static (`QUIET`, `PROGRESS`), a session, cache store or hash of its own | each command's composition builds the use cases it calls from their factories; `run` makes the run's `ProgressSlot` and hands it to the render |
| a clock read or a `tracing` span of its own (`no-local-timing`) | the adapter each binary's `main` passes to `run` |
| `ryo_profile` anywhere in the package (no dependency on it) | the tools package's `ryo-profile` picks the adapter and calls `run` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F8 `static QUIET: AtomicBool` | `layer` and `planned` take the render; `Silent` for quiet or a non-terminal stderr |
| F9 `Format` matched at five sites | one private `Render` picked by `render(Format)` at composition |
| F10 `--timings` (`Timings`, `TimingsGuard`, the `phase-diagnostic` feature) | nothing in `ryo`; the tools package's `ryo-profile` passes a `ryo_profile` adapter (`tree` -> `--tool clock`, `chrome` -> `--tool trace`, `phases` -> `--tool run_counters`) |
| F17 nine per-language cargo features | all nine languages always linked; a per-registry build is its own binary |
| the `profile` feature and `--profile` flag | the tools package's `ryo-profile` binary (owner D5), outside this package |
| `PAGER` read by `output/pager.rs` | kept as build 139 reads it: the user's own choice of pager program, read at the edge; it picks no Ryo behaviour (decision 10) |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate composes the kit and has no point of its own; it is measured out of process by crate and by its bench | no |

Places with deliberately no point: one cell rendered (per cell).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Compose `query run` here, or call the SDK | the command line builds `query run` itself, as the released version did | Accepted | the two edges share nothing (`edges-apart`); the cost is a `LintPorts` change made in both edges |
| 2 | Where `query run`'s table is shaped | lint's `rows` takes `RunRequest { root, queries, limit }` and answers the finished `RunReport`; this crate prints | Settled | one place shapes the table; both edges only print |
| 3 | Keep the surface the cli spec writes, or cut it with a new spec version | keep the surface the cli spec writes; superseded by decision 9 | Accepted | the spec is shared by three command lines; decision 9 gives Ryo its own version |
| 4 | One language list or three | one list: `connections()` builds `ryo_language::Languages`, skips read from each connection's walk engine, one test-support `linked()` | Accepted | three lists of one thing, two of them public for tests |
| 5 | Where the replay suite lives | it stays in the command line, restated only where it names `linked_sdk`; no later move | Made | no spec change and no move; the cost is a dev-dependency on the SDK |
| 6 | `ryo_lint::LintError` exhaustive or not | `LintError` is exhaustive, as lint lists it; `remedy.rs` names all 16 variants with no wildcard arm, so a new variant does not compile until it has a next step | Made | structure: the listing has no `#[non_exhaustive]` (inbound/lint api.txt), and build 139's remedy refuses a wildcard (`#![deny(clippy::wildcard_enum_match_arm)]`, remedy.rs:6); ledger L58 |
| 7 | The distribution proof at build 139 | its six tests stay in `crates/ryo/distribution` until release work | Accepted | they prove what the smoke test does not; no runtime cost |
| 8 | The three cargo smoke tests | release-only, in main's `tests/smoke.rs` (`test = false`) | Accepted | the cli spec places them so |
| 9 | The `idiomatic.arch/cli` version the listing needs | a new version 0.14.0 whose templates write this listing's shapes (`ProgressLine`, `ExitStatus`, `DryRun`, `RemedyText`, typed `Edge`, every item but `resources::{command, run}` `pub(crate)`), locked by Ryo's `tastemaker.lock` alone | Accepted | the owner's general rules (no Option, no bare types, only use cases public) fail under 0.13.0; Tastemaker's and Asymptote's command lines keep 0.13.0 |
| 10 | The `PAGER` the pager reads | kept as build 139 reads it (`output/pager.rs`): the user's own pager program, read at the edge once per paged answer | Made | a reading of the code: 2a207464c pager.rs:20, :54; it picks no algorithm of Ryo's, only which program shows the text |
| 11 | How the compositions name the services' environments | eight private markers, each generic over the kit `I` of `run<I>`; the cross-file's and lint's also over `B`, the per-rule budget `resident_memory` answers as an `impl RuleBudget`; `build` answers `Box<dyn RowsUseCase>`, crossed once per run | Made | structure: a marker with no `I` cannot write `type Instruments = I`; the budget is project decision 5 (Accepted) |
| 12 | Where the progress line lives | a `ProgressSlot` `run` makes and settles after the command, handed to the render (`render(format, slot)`) and drawn by the layer `install` puts over it; no `static PROGRESS` | Made | structure: a dependency handed in for a process static; the same line, the same settle points (before each answer, error or planned change, and when the command ends) |
| 13 | How JSON reaches stdout | `Render::answer(&dyn Encoded)` writes `Encoded::json` for JSON, and `Render::document()` answers `Whole` for JSON, which `written` and `RowsSchema` read | Made | structure: build 139's `print` (output.rs:268-270), `written` (output.rs:159-180) and `rows` (output/schemas.rs:147) read the same thing from `Format` |
| 14 | Where `ryo-profile` lives (owner D5) | not in this package: `cargo install idiomatic-sh-ryo` builds and installs `ryo` only and compiles no profiling tool crate; the tools package `tools/profiler` calls `resources::run(here, machine, CommandLine(rest), adapter)` | Accepted | owner decision D5: "5. agreed shouldbnt be part of ryo"; the place is ledger L77 |
| 15 | What `query run` hands lint to keep between calls (owner D4) | the one keep-nothing adapter `kept_run::factory::off()`: `query run` is one call per process; lint asks it on every call and never branches on it | Accepted | owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "we've worked hard to avoid ... many paths and just hve a single one" |
| 16 | Which validate answers word a rule lint could not run | `CliRefusal` answers `Spanned` for `Refused` and `Uncompilable` (the refusal) and for `UnknownKind` (the `RefusedQuery` of `CheckError::Invalid` at its origin, or over the whole root text when unlocated); `Unspanned` only for a text validate accepts | Made | a reading of the code: build 139's edge words every validate refusal as `Rule` (sdk lint/session/entry.rs:200-203; validate/schemas.rs:229-260); ledger L87 |
| 17 | How `query run`'s failure is printed | `RunSchemaError::Failed(ryo_lint::RunError)`, made by `RunError::from_lint(error, plurality)`, `Several` when more than one `--text` | Made | structure: build 139's SDK mapping (query/run/schemas.rs:39-69) moved to lint (ledger L54); the texts are lint's |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| whether `RowsUseCase::rows`'s table matches the 45 frozen answers byte for byte | builder of inbound/lint, integrator | not run until the crates compile together (lint sheet section 11) |
| whether `ryo_store::Stores` implements what `LintPorts` needs at run time | builder of outbound/store | the composition type-checks in this crate's `fit.rs` against the stubs; the table spike proves the bodies |
| whether Tastemaker passes on the new tree (`edges-apart`, cli 0.14.0, allowlist) | integrator | `tm check` runs at integration (brief section 5) |
