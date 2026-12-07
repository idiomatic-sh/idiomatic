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
| printing: the four private renders (terminal, JSON, Markdown, quiet), the pager, the progress line | any SDK type in the program |
| exit codes and remedies (`Outcome`, `ExitStatus`, `Next`, `Remedy`) | timing a run inside `ryo`: there is no `--timings` (its 14 tests are dropped); the tools package's `ryo-profile` prints its adapter's lines |
| passing `InstrumentsOff` in `ryo`'s `main` and the global allocator (jemalloc; mimalloc on Windows) | building a measuring tool or the `ryo-profile` binary (outbound/profile and the tools package `tools/profiler`) |
| the crate's `performance` bench, its own command and adapter tests | the six distribution tests (kept in `crates/ryo/distribution`, decision 7) |

## 3. Definitions

| Term | Meaning |
|---|---|
| edge | a crate that composes use cases from their factories and hands them to a caller; here the command line. |
| composition | the private `composition.rs` of a command: the one file that names factories and builds the use cases it calls. |
| `Edge` | the private value every command takes: resolved start root, skipped directories, the render, machine workers. |
| render | a private adapter (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked once from `--format`. |
| progress line | the terminal progress bar on stderr: `ProgressLine::Drawn(layer)` or `ProgressLine::Silent`. |
| remedy | the next step an error prints: `Next::Fix(RemedyText)`, or `Next::Report`. |
| the 45 frozen answers | `src/resources/query/run/command_test/frozen/00.txt` to `44.txt` and `index.txt`: build 139's `query run` output, the byte gate. |
| the kit | the injected measuring adapter `I: instrumentation::Instruments`; `InstrumentsOff` in `ryo`, a `ryo_profile` adapter in the tools package's `ryo-profile`. |
| the command line | `CommandLine`: the arguments `run` parses, the program's name first; `ryo`'s `main` hands `std::env::args_os()`. |
| marker types | the private environment types that fill the environment traits of the services `query run` composes, each generic over the kit `I` (and the cross-file's per-rule budget `B`). |
| progress slot | `ProgressSlot`: the run's one progress line, made by `run`, drawn by the progress layer and taken down by the render. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| main | release 0.2.0, commit f4ae3bd802. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, tree, screen, execute, project (`idiomatic-sh-ryo-cross_file`), relations, table, measure; the nine language crates | anstream, clap, indicatif, serde, serde_json, tracing, tracing-subscriber, thiserror, tikv-jemallocator, mimalloc on Windows (build 139's versions); dev: divan, tempfile, sha2, trycmd, snapbox, toml | the `ryo` binary, the tools package's `ryo-profile` (`resources::run` only), the crate's own tests | request (one command run) |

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
pub fn run<I: instrumentation::Instruments>(here: ryo_language::RootPath, machine: ryo_scheduler::WorkerCount, arguments: CommandLine, instruments: I) -> std::process::ExitCode;

/// The arguments `run` parses, the program's name first: `ryo` hands `std::env::args_os()`, `ryo-profile` the same less
/// its own `--tool <name>`. A named type, so no caller hands a bare vector.
pub struct CommandLine(pub Vec<std::ffi::OsString>);
```

### 5.2 Ports (what the crate needs or implements)

```rust
// CliRegistration pairs metadata and the typed worker before erasure. ScanEnv::Openers selects the same ordinal.
// ScanUseCaseImpl::new receives the registered opener vector before the kit. The CLI forwards the file and retained reader to WorkerFile::visit_with.
// ScopeConfiguration owns the walk identity via From<String>. AsRef<str> gives its exact bytes to the scope frame.
// Headings<I> implements ryo_lint::QueryHeadingsPort for the independent headings preflight.
// PassEnv and PopEnv implement ScreeningPassEnv and ProjectPopulationEnv.
// The command line declares no port. It implements, privately: ryo_lint::RefusalPort (CliRefusal<V>, over V: ValidateUseCase;
// production supplies ValidateUseCaseImpl<ValidatePorts<C, J, L, I>>) and the environment traits SyntaxEnv (CliSyntax<I>), CheckEnv (CliCheck<I>), LowerEnv
// (CliLower<I>), LoadEnv (CliLoad<I>), BindEnv (CliBind<I>), ScanEnv (CliScan<I>), CrossFileEnv (CliCrossFile<I, B>)
// PrepareScreensEnv (CliScreens<I>) and LintEnv (CliLint<I, B, D, G>): one marker each, generic over the kit `I` of `run<I>`; `B` is the per-rule budget
// lint's `resident_memory` answers (an `impl RuleBudget`, so the marker names it by a parameter).
```

### 5.3 Factories (how an edge builds it)

```rust
// No public factories. Test code stays private.
```

### 5.4 Key types

```rust
// All private (pub(crate)); written by the idiomatic.arch/cli 0.14.1 templates.

/// What every command takes about where and how it runs; built once per run by `edge_at`.
pub(crate) struct Edge {
    /// The directory the command line names as its root.
    pub start: ryo_language::RootPath,
    /// Directories the walk never enters: the linked languages’ ordered exclusions; the off store adds none.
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
    /// The command ran and found a problem, such as blank input (exit 1).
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

/// How a command prints; one adapter per format (terminal, JSON, Markdown, quiet), picked once at composition so no
/// other code matches on the format.
pub(crate) trait Render: Send + Sync {
    /// Prints one answer as the format prints it: its text, its JSON (`Encoded::json`) or nothing; fails only when the
    /// output cannot be written.
    fn answer(&self, answer: &dyn Encoded) -> std::io::Result<()>;
    /// Run the body, close its stream and return the pager wait result to the command.
    fn write_with(&self, body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>) -> std::io::Result<()>;
    /// Whether the progress line is drawn, and the slot it is drawn into (`ProgressShown::Silent` for the quiet
    /// render).
    fn progress_shown(&self) -> ProgressShown;
    /// How an answer reaches stdout: `Document::Whole` for JSON, which `written` holds until the run ends well and
    /// `RowsSchema` writes as one document; `Document::Lines` for the others.
    fn document(&self) -> Document;
    /// Takes the progress line down, so an answer, an error starts on a clean line.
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
| REQ-CLI-8 | Compose the shared-scan service of upgrades.md section 4. Bind and prepare admitted screens once per target and compatible load, including unclaimed. Workers borrow the frozen set. | fastapi six-shard bindings 412; ten-worker prep target 0.351 CPU-s |
| REQ-CLI-3 | The CLI package MUST omit SDK dependencies in every dependency section. | test `query_run_names_no_sdk_type`; `cargo tree` (section 5 of the brief) |
| REQ-CLI-4 | Every error MUST print its next step (`Fix` or `Report`), and the exit code MUST follow the outcome (0 success, 1 failure, 2 error). | tests `a_refused_query_is_fixed_in_the_query_text`, `success_succeeds_with_exit_code_zero`, `outcomes_succeed_with_distinct_exit_codes` |
| REQ-CLI-5 | Each recorded(steady(result)) MUST match its frozen bytes. Check unnormalized stdout, stderr, remedy and exit separately. | test `the_executor_answers_as_the_old_engine_does` over the 45 frozen answers |
| REQ-CLI-6 | Lowering MissingParameter and UnknownKind MUST return MissingParameter and Unrunnable directly. For any other lowering refusal lint asks CliRefusal once. Successful validation preserves the original reason; a typed refusal produces Rule. | test `the_refusal_port_spans_every_validate_refusal` |
| REQ-CLI-7 | A `--json` answer MUST be one whole JSON document, written only when the run ends well; the other formats write row by row. | tests `written_leaves_nothing_when_the_body_stops`, `json_succeeds_as_the_json_format`, the 19 `--json` frozen answers |

## 7. Behaviour

```gherkin
Feature: one command line, one call

  Scenario: query run prints lint's finished table
    Given a root and two query texts
    When `ryo query run --text <a> --text <b>` runs
    Then the selected render opens the stream before its callback builds the pool and calls rows once
    And it prints the RunReport in the callback and waits for output completion before returning the outcome
    And it exits with status 0

  Scenario: the answers stay the same
    Given the 45 recorded queries of build 139
    When query run answers each
    Then recorded(steady(result)) equals its frozen file byte for byte
    And process output contains actual byte counts and no harness tags

  Scenario: a rule validate refuses is worded as a spanned rule
    Given CliRefusal over a validate that answers Refused, Uncompilable or UnknownKind for a text
    When lint asks the refusal port for that text
    Then the port answers Refusal::Spanned with the refusal
    And lint answers LintError::Rule for the rule

  Scenario: early lowering refusal
    Given a lowering MissingParameter or UnknownKind
    When lint admits the rule
    Then MissingParameter or Unrunnable respectively is returned without calling CliRefusal

  Scenario: a rule validate accepts stays unrunnable
    Given CliRefusal over a validate that answers a report for a text
    When lint asks the refusal port for that text
    Then the port answers Refusal::Unspanned
    And lint answers LintError::Unrunnable for the rule

  Scenario: a blank query text
    Given an empty --text
    When query run checks its arguments
    Then progress installation and language linking have succeeded before the blank-text refusal
    And the pool and rows use case are never constructed
    And stderr is "error: the query text is empty" then "help: pass the query with `--text`", exit 1

  Scenario: one scheduler per process
    Given a recording SchedulerPort handed to the composition
    When the test calls rows_ports and invokes its lint factory
    Then the returned lint ports hold the injected scheduler

Feature: query validate

  Scenario: a valid query
    Given a query that checks and judges
    When `ryo query validate` runs
    Then text prints ok, relations: <names>, operators: <names> on three newline-terminated lines
    And names are comma-space joined; JSON contains only relations and operators arrays
    And it exits with status 0

  Scenario: an invalid query
    Given nonblank input that the validate service refuses
    When `ryo query validate` runs
    Then it prints the refusal and its remedy
    And it exits with status 2

  Scenario: blank validate argument
    Given whitespace-only text and successful startup
    When query validate parses the standalone query
    Then it prints the --text remedy and exits with status 1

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
| perf row 37, allocator swap (jemalloc, -14 to -17% whole process) | `#[global_allocator]` statics in `src/main.rs` (jemalloc; mimalloc on Windows, as build 139); the `cli-main` template requires them | the binary picks the allocator; no library does |
| perf row 54, per-worker memory budget (`PoolBudget::for_workers`) | one `Stores::new(ColumnPoolService::new(kit.clone()), kit.clone())`: a clone to the scan, a clone to the population, the original moved into the cross-file use case; lint hands each job's active worker count | the `query run` composition |
| perf row 52, teardown skipped (room, not carried) | `query run` is one call per process and composes lint's one keep-nothing adapter `kept_run::factory::off(kit.clone())` (owner D4), so nothing waits on a teardown | each command composes and drops its own use case |

| Mechanism it must not change | Why |
|---|---|
| M19: the owner-thread session is lint's | the command line holds no session of its own |
| M48: the command line admits nothing | admission is the engine's |
| one language list | three lists of one thing were a source of drift (decision 4) |
| the binary picks the allocator | perf row 37 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_cli` | measured beside the new tree (`PRICE_BY_CRATE=1`) | +0.2% when non-std share is at least 1% on fastapi, dagster, hono, ripgrep and root; smaller shares count in TOTAL |
| FrozenScan (upgrades.md 4.4) | fastapi six-shard bindings 2,472; ten-worker prep 1.637 CPU-s | 412 bindings; 0.351 CPU-s; ten-worker wall, CPU and heap improve beyond NF on eight benches |
| G1 program total | TOTAL line of the same run | +0.2% or less |
| G3 allocator calls | `price-malloc-calls.py` | +0.5% or less |
| start-up wall and CPU (P4, owned) | re-measured in the same window, medians of three passes | no worse than build 139 x (1 + noise floor) |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `resources::run` | `RootPath`, `WorkerCount`, `CommandLine`, `I: instrumentation::Instruments` | `src/main.rs` (`instrumentation::Off`, `args_os()`); outside the package, the tools package `tools/profiler` (a `ryo_profile` adapter, the arguments less `--tool <name>`) |
| `query run` composition | `pool(edge, kit)`: `WorkersToStartUseCaseImpl::new(edge.machine, kit)`, one `Arc<dyn SchedulerPort>` = `rayon(workers, kit)`; `build(edge, registered, memory, pool, kit) -> Box<dyn RowsUseCase>`: the language port `linked(languages, kit)`, one `Stores`, `LintPorts<CliLint<I, B, D, G>>` (`kept_run: off(kit.clone())`, `session_report: off(kit.clone())`, `refusal: CliRefusal(validate)`, `spread`, the cross-file budget `resident_memory(sysinfo(memory, kit.clone()), bytes, kit.clone())`), `RowsUseCaseImpl` (sheet 5r) | `query run`'s `command.rs` |
| `query validate` composition | `ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })` over `CliSyntax<I>`, `CliLower<I>`, `CliCheck<I>`, the same `validate(port, kit)` `CliRefusal` holds | `query validate`'s `command.rs` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an SDK type, a second language list, a global or static (`QUIET`, `PROGRESS`), a session, cache store or hash of its own | each command's composition builds the use cases it calls from their factories; `run` makes the run's `ProgressSlot` and hands it to the render |
| a clock read or a `tracing` span of its own (`no-local-timing`) | the adapter each binary's `main` passes to `run` |
| `ryo_profile` anywhere in the package (no dependency on it) | the tools package's `ryo-profile` picks the adapter and calls `run` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F8 `static QUIET: AtomicBool` | `layer` takes the render; `Silent` for quiet or a non-terminal stderr |
| F9 `Format` matched at five sites | one private `Render` picked by `render(format, slot)` at composition |
| F10 `--timings` (`Timings`, `TimingsGuard`, the `phase-diagnostic` feature) | nothing in `ryo`; the tools package's `ryo-profile` passes a `ryo_profile` adapter (`tree` -> `--tool clock`, `chrome` -> `--tool trace`, `phases` -> `--tool run_counters`) |
| F17 nine per-language cargo features | all nine languages always linked; a per-registry build is its own binary |
| the `profile` feature and `--profile` flag | the tools package's `ryo-profile` binary (owner D5), outside this package |
| pager selection | Inject less -FRX on terminal stdout, direct output otherwise (decision 10). |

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
| 4 | One language list or three | one list: `connections()` builds `ryo_language::Languages`, skips read from each connection's walk engine | Accepted | three lists of one thing, two of them public for tests |
| 5 | Scope of CLI tests | Drop the 39 SDK replay cases from this package. | Accepted | Owner D8: each crate tests itself. |
| 6 | `ryo_lint::LintError` exhaustive or not | `LintError` is exhaustive, as lint lists it; `remedy.rs` names all 16 variants with no wildcard arm, so a new variant does not compile until it has a next step | Made | structure: the listing has no `#[non_exhaustive]` (inbound/lint api.txt), and build 139's remedy refuses a wildcard (`#![deny(clippy::wildcard_enum_match_arm)]`, remedy.rs:6); ledger L58 |
| 7 | The distribution proof at build 139 | its six tests stay in `crates/ryo/distribution` until release work | Accepted | they prove what the smoke test does not; no runtime cost |
| 8 | The three cargo smoke tests | release-only, in main's `tests/smoke.rs` (`test = false`) | Accepted | the cli spec places them so |
| 9 | The `idiomatic.arch/cli` version the listing needs | a new version 0.14.1 whose templates write this listing's shapes (`ProgressLine`, `ExitStatus`, `RemedyText`, typed `Edge`, four production items public, helpers `pub(crate)`), locked by Ryo's `tastemaker.lock` alone | Accepted | the owner's general rules (no Option, no bare types, only use cases public) fail under 0.13.0; Tastemaker's and Asymptote's command lines keep 0.13.0 |
| 10 | Pager selection | The terminal adapter receives less -FRX through construction; a missing executable falls back to stdout. Propagate other spawn and wait errors. | Accepted | U3, owner: "sure default you set". Terminal uses less -FRX; other output streams directly. |
| 11 | How the compositions name the services' environments | private markers, each generic over the kit `I` of `run<I>`; the cross-file's and lint's also over `B`, the per-rule budget `resident_memory` answers as an `impl RuleBudget`; `build` answers `Box<dyn RowsUseCase>`, crossed once per run | Made | structure: a marker with no `I` cannot write `type Instruments = I`; the budget is project decision 5 (Accepted) |
| 12 | Where the progress line lives | a `ProgressSlot` `run` makes and settles after the command, handed to the render (`render(format, slot)`) and drawn by the layer `install` puts over it; no `static PROGRESS` | Made | structure: a dependency handed in for a process static; the same line, the same settle points (before each answer, error, and when the command ends) |
| 13 | How JSON reaches stdout | `Render::answer(&dyn Encoded)` writes `Encoded::json` for JSON, and `Render::document()` answers `Whole` for JSON, which `written` and `RowsSchema` read | Made | structure: build 139's `print` (output.rs:268-270), `written` (output.rs:159-180) and `rows` (output/schemas.rs:147) read the same thing from `Format` |
| 14 | Where `ryo-profile` lives (owner D5) | not in this package: `cargo install idiomatic-sh-ryo` builds and installs `ryo` only and compiles no profiling tool crate; the tools package `tools/profiler` calls `resources::run(here, machine, CommandLine(rest), adapter)` | Accepted | owner decision D5: "5. agreed shouldbnt be part of ryo"; the place is ledger L77 |
| 15 | What `query run` hands lint to keep between calls (owner D4) | the one keep-nothing adapter `kept_run::factory::off(kit.clone())`: `query run` is one call per process; lint asks it on every call and never branches on it | Accepted | owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "we've worked hard to avoid ... many paths and just hve a single one" |
| 16 | Refusals after lowering | Apply REQ-CLI-6. Preserve typed Refused. For Uncompilable and UnknownKind retain named or traced attribution only; plain root and absent origin use whole-root Invalid. | Made | reading of the code: sdk lint/session/entry.rs:181-203 and validate/schemas.rs:229-268 |
| 17 | How `query run`'s failure is printed | Forward the RunError returned by rows. At printing use `map_err(\|error\| error.to_string())` | Made | structure: build 139's SDK mapping (query/run/schemas.rs:39-69) moved to lint (ledger L54); the texts are lint's |
| 18 | CLI test inputs (D8) | Test CLI implementations directly with local mocks. Export no tests or features and import no shared cases. | Accepted | Owner: "crates should be self contained" / "you can just mock the fixutr". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| whether `RowsUseCase::rows`'s table matches the 45 frozen recorded(steady(result)) snapshots byte for byte | builder of inbound/lint, integrator | not run until the crates compile together (lint sheet section 11) |
| whether `ryo_store::Stores` implements what `LintPorts` needs at run time | builder of outbound/store | the composition type-checks in this crate's `tests/fit.rs` against the stubs; the table spike proves the bodies |
| whether Tastemaker passes on the new tree (`edges-apart`, cli 0.14.1, allowlist) | integrator | `tm check` runs at integration (brief section 5) |
| Frozen scan on TypeScript, Rust and cross-file rules | integrator | Ten-worker cells must hold build 139; prototype cross-file evidence covers only the vec driver. Layered dictionaries and shared constant tables are outside section 4. |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Edge layout](../../PATTERN.md#64-which-namespace-uses-which-crate-spec)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
