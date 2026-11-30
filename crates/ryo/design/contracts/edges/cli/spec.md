# edges/cli: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.26 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.24 | the crate's build | open |

## 1. Purpose

`edges/cli` (package `idiomatic-sh-ryo`, library `ryo_cli`, binaries `ryo` and `ryo-profile`) is the `ryo` program. It
turns one command line (`ryo query run ...` or `ryo query validate ...`) into one call of an inbound use case, prints the
answer in the format the line chose and exits with the code the outcome sets. It is its own crate because it is an edge:
the agreed rule puts composition at the edges ("the worker pool, the memory probe, the file walker, the store and the
cache are built in the SDK and again in the command line, and handed in", Appendix A section 2), and the two edges, this
one and the SDK, share nothing. It composes; it computes nothing of its own, and no other crate may import it. Its
code at build 139 is `crates/ryo/cli`: 3,319 lines of Rust plus 2,272 lines of unit tests.

## 2. Scope

| In | Out |
|---|---|
| parsing the command line (clap) and the two commands `query run` and `query validate` | the `operator` and `relation` commands (dropped with inbound/describe: owner, "crate? delete both.") |
| composing lint's `RowsUseCaseImpl`, validate's `ValidateUseCaseImpl` and scheduler's `WorkersToStartUseCaseImpl` in each command's `composition.rs` | shaping `query run`'s table (inbound/lint's `rows` answers the finished `RunReport`) |
| the one language list of the nine languages this build links (`languages.rs`, written by `build.rs`) | knowing any language's kinds or relations (outbound/language and the language crates) |
| printing: the four private renders (terminal, JSON, Markdown, quiet), the pager, the progress line, dry runs | any SDK type in the program (the SDK is a dev-dependency, for the replay suite only) |
| exit codes and remedies (`Outcome`, `ExitStatus`, `Next`, `Remedy`) | timing a run inside `ryo`: there is no `--timings` (its 14 tests are dropped); the `ryo-profile` binary prints its adapter's lines |
| picking the measuring adapter in each binary's `main` and the global allocator (jemalloc) | building a measuring tool (outbound/profile owns the real tools) |
| the crate's `performance` bench, its contract tests and the replay suite | the six distribution tests (kept in `crates/ryo/distribution`, decision 7) |

## 3. Definitions

| Term | Meaning |
|---|---|
| edge | a crate that composes use cases from their factories and hands them to a caller; here the command line. |
| composition | the private `composition.rs` of a command: the one file that names factories and builds the use cases it calls. |
| `Edge` | the private value every command takes: start and current roots, store directory, skipped directories, format, machine workers. |
| render | a private adapter (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked once from `--format`. |
| progress line | the terminal progress bar on stderr: `ProgressLine::Drawn(layer)` or `ProgressLine::Silent`. |
| remedy | the next step an error prints: `Next::Fix(RemedyText)`, `Next::Run(RemedyText)` or `Next::Report`. |
| the 45 frozen answers | `src/resources/query/run/command_test/frozen/00.txt` to `44.txt` and `index.txt`: build 139's `query run` output, the byte gate. |
| replay suite | the 61 integration tests in `tests/replay/` and `tests/fixtures/replay/spans.rs` that lint through the SDK (decision 5). |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in `ryo`. |
| marker types | the private `Cli*` types that fill the environment traits of the domain `*Service`s (PATTERN.md section 7). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| main | release 0.2.0, commit f4ae3bd802. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, tree, screen, execute, project (`idiomatic-sh-ryo-cross_file`), relations, table, measure; profile (the `ryo-profile` binary only); the nine language crates | anstream, clap, indicatif, serde, serde_json, tracing, tracing-subscriber, thiserror, tikv-jemallocator (build 139's versions); dev: idiomatic-sh-ryo-sdk, divan | the `ryo` and `ryo-profile` binaries, the crate's own tests | request (one command run) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_cli::resources: the edge's entries, called once per run by each binary's `main` and by the contract tests
pub mod resources;
pub fn command() -> clap::Command;
pub fn run<I: ryo_measure::instruments::interface::Instruments>(
    here: ryo_language::RootPath,
    machine: ryo_scheduler::WorkerCount,
    instruments: I,
) -> std::process::ExitCode;
```

### 5.2 Ports (what the crate needs or implements)

```rust
// none: the command line declares no port.
// It implements, privately: ryo_lint::RefusalPort (CliRefusal, over its ValidateUseCaseImpl) and the environment
// traits SyntaxEnv, CheckEnv, LowerEnv, LoadEnv, BindEnv, ScanEnv, CrossFileEnv, LintEnv (one Cli* marker type each).
```

### 5.3 Factories (how an edge builds it)

```rust
// No adapter factory. Test support only, public behind the test-only `fixtures` feature
// (the replay suite is a separate test target that a pub(crate) item cannot reach):
pub fn linked() -> ryo_language::Languages;                         // ryo_cli::linked: the one language list
pub fn store_directory() -> ryo_cache::CacheDirectory;              // ryo_cli::resources::store_directory
```

### 5.4 Key types

```rust
// all private (pub(crate)); written by the idiomatic.arch/cli 0.14.0 templates
pub(crate) struct Edge {
    pub start: ryo_language::RootPath,
    pub here: ryo_language::RootPath,
    pub store: ryo_cache::CacheDirectory,
    pub skipped: ryo_corpus::SkippedDirectories,
    pub format: Format,
    pub machine: ryo_scheduler::WorkerCount,
}
pub(crate) enum Outcome { Success, Failure, Error }        // Outcome::code(self) -> ExitStatus; From<Outcome> for ExitCode
pub(crate) struct ExitStatus(pub u8);                      // 0, 1, 2
pub(crate) enum Next { Fix(RemedyText), Run(RemedyText), Report }
pub(crate) trait Remedy { fn next(&self) -> Next; }        // for ryo_lint::LintError, ryo_validate::ValidateError,
                                                           // tracing::subscriber::SetGlobalDefaultError
pub(crate) enum ProgressLine<L> { Drawn(L), Silent }
pub(crate) enum DryRun { Planned, Performed }
pub(crate) trait Render: Send + Sync {
    fn answer(&self, answer: &dyn std::fmt::Display) -> std::io::Result<()>;
    fn writer(&self) -> Box<dyn std::io::Write + Send>;
    fn progress_shown(&self) -> ProgressShown;             // ProgressShown { Drawn, Silent }
}
pub(crate) fn render(format: Format) -> Box<dyn Render>;   // the one place the format flag is matched
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-CLI-1 | Each run MUST build one use case per command, call it once and print its answer once; nothing in the crate runs per file. | test `query_run_crosses_lint_once` |
| REQ-CLI-2 | `query run` MUST hand lint the request and print the finished `RunReport` lint answers; the crate MUST NOT shape the table. | tests `succeeds` (command and schemas) |
| REQ-CLI-3 | The program MUST NOT depend on the SDK; the SDK is a dev-dependency used by the replay suite only. | test `query_run_names_no_sdk_type`; `cargo tree` (section 5 of the brief) |
| REQ-CLI-4 | Every error MUST print its next step (`Fix`, `Run` or `Report`), and the exit code MUST follow the outcome (0 success, 1 failure, 2 error). | tests `next_run_succeeds_as_the_command_to_run`, `a_refused_query_is_fixed_in_the_query_text`, `success_succeeds_with_exit_code_zero`, `outcomes_succeed_with_distinct_exit_codes` |
| REQ-CLI-5 | `query run` MUST print the 45 recorded answers byte for byte. | test `succeeds` over the 45 frozen answers |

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

  Scenario: a refused rule is worded by validate
    Given rows answers LintError::Unrunnable with id "2" over two texts
    And validate answers Refused for the second text
    When query run finishes
    Then the error is LintError::Rule with id "2"
    And the remedy tells the user to fix the query text

  Scenario: an unrunnable rule validate does not refuse
    Given rows answers LintError::Unrunnable with id "2"
    And validate answers UnknownKind, Uncompilable or a report
    When query run finishes
    Then the error stays LintError::Unrunnable with id "2"

  Scenario: a blank query text
    Given an empty --text
    When query run checks its arguments
    Then nothing is built
    And the remedy names the --text flag

  Scenario: one scheduler per process
    Given a recording SchedulerPort handed to the composition
    When the composition builds the lint ports
    Then the scheduler is shared by LintPorts and the cross-file use case (strong count 3)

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
    Then its main passes InstrumentsOff to resources::run
    And it prints no timings and links no profile code

  Scenario: the profiling binary
    When `ryo-profile --tool clock query run ...` runs
    Then its main passes the clock adapter to resources::run
    And it prints that adapter's lines after the run
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 37, allocator swap (jemalloc, -14 to -17% whole process) | `#[global_allocator]` statics in `src/main.rs` and `tests/replay/main.rs`; the `cli-main` template requires them | the binaries pick the allocator; no library does |
| perf row 54, per-worker memory budget (`PoolBudget::for_workers`) | one `Stores::new(ColumnPoolService::new(), kit.clone())` handed to the scan (a clone) and the cross-file use case; lint hands each job's active worker count | the `query run` composition |
| perf row 52, teardown skipped (room, not carried) | `query run` composes `ryo_cache::discard()` and `kept_run::factory::off()`, so nothing waits on a teardown | each command composes and drops its own use case |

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
| `resources::run` | `RootPath`, `WorkerCount`, `I: ryo_measure::instruments::interface::Instruments` | `src/main.rs` (`InstrumentsOff::new()`), `src/bin/ryo_profile/entry.rs` (`ryo_profile::outbound::instruments::factory::on()` or the `--tool` adapter) |
| `query run` composition | `pool(edge)`: `WorkersToStartUseCaseImpl::new(edge.machine)`, one `Arc<dyn SchedulerPort>`; `build(edge, budget, pool)`: the language port, one `Stores`, `LintPorts<CliLint>`, `RowsUseCaseImpl`, `ValidateUseCaseImpl` | `query run`'s `command.rs` |
| `query validate` composition | `ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })` over `CliSyntax`, `CliLower`, `CliCheck` | `query validate`'s `command.rs` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an SDK type, a second language list, a global or static (`QUIET`), a session, cache or hash of its own | each command's composition builds the use cases it calls from their factories |
| a clock read or a `tracing` span of its own (`no-local-timing`) | the adapter each binary's `main` passes to `run` |
| `ryo_profile` outside `src/bin/ryo_profile/entry.rs` | `ryo-profile`'s `main` picks the adapter |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F8 `static QUIET: AtomicBool` | `layer` and `planned` take the render; `Silent` for quiet or a non-terminal stderr |
| F9 `Format` matched at five sites | one private `Render` picked by `render(Format)` at composition |
| F10 `--timings` (`Timings`, `TimingsGuard`, the `phase-diagnostic` feature) | nothing in `ryo`; `ryo-profile` passes a `ryo_profile` adapter (`tree` -> `--tool clock`, `chrome` -> `--tool trace`, `phases` -> `--tool run_counters`) |
| F17 nine per-language cargo features | all nine languages always linked; a per-registry build is its own binary |
| the `profile` feature and `--profile` flag | the second binary `ryo-profile` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate composes the kit and has no point of its own; it is measured out of process by crate and by its bench | no |

Places with deliberately no point: one cell rendered (per cell).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Compose `query run` here, or call the SDK | the command line builds `query run` itself, as the released version did | Accepted | the two edges share nothing (`edges-apart`); the cost is a `LintParts` change made in both edges |
| 2 | Where `query run`'s table is shaped | lint's `rows` takes `RunRequest { root, queries, limit }` and answers the finished `RunReport`; this crate prints | Settled | one place shapes the table; both edges only print |
| 3 | Keep the surface the cli spec writes, or cut it with a new spec version | keep the surface the cli spec writes; superseded by decision 9 | Accepted | the spec is shared by three command lines; decision 9 gives Ryo its own version |
| 4 | One language list or three | one list: `connections()` builds `ryo_language::Languages`, skips read from each connection's walk engine, one test-support `linked()` | Accepted | three lists of one thing, two of them public for tests |
| 5 | Where the replay suite lives | it stays in the command line, restated only where it names `linked_sdk`; no later move | Made | no spec change and no move; the cost is a dev-dependency on the SDK |
| 6 | `ryo_lint::LintError` exhaustive or not | `LintError` stays `#[non_exhaustive]`; `remedy.rs` keeps one catch-all arm; a test names every variant known today | Accepted | SDK users keep additive variants |
| 7 | The distribution proof at build 139 | its six tests stay in `crates/ryo/distribution` until release work | Accepted | they prove what the smoke test does not; no runtime cost |
| 8 | The three cargo smoke tests | release-only, in main's `tests/smoke.rs` (`test = false`) | Accepted | the cli spec places them so |
| 9 | The `idiomatic.arch/cli` version the listing needs | a new version 0.14.0 whose templates write this listing's shapes (`ProgressLine`, `ExitStatus`, `DryRun`, `RemedyText`, typed `Edge`, every item but `resources::{command, run}` `pub(crate)`), locked by Ryo's `tastemaker.lock` alone | Accepted | the owner's general rules (no Option, no bare types, only use cases public) fail under 0.13.0; Tastemaker's and Asymptote's command lines keep 0.13.0 |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| whether `RowsUseCase::rows`'s table matches the 45 frozen answers byte for byte | builder of inbound/lint, integrator | not run until the crates compile together (lint sheet section 11) |
| whether `ryo_store::Stores` implements what `LintParts` needs (the store's `Store` is not `Send`) | builder of outbound/store | unproven until the table spike passes; type-checks on paper only |
| whether Tastemaker passes on the new tree (`edges-apart`, cli 0.14.0, allowlist) | integrator | `tm check` runs at integration (brief section 5) |
