# Flags and special cases: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4 | the contract sheets epic, under which F1 to F17 are applied to the listings, the probe and the work orders | open |

## 1. Purpose

Behaviour is chosen by what is injected through `new`, never by a flag. Owner: "feature flags should be different
adapters passed in", and "i dont want flags. i want different adapters". With that come the standing rules: one
execution
path and no fast path, no special cases for benchmarked rules, no exemptions. This page lists every flag and special
case
found across the interfaces and contracts (F1 to F17), the design that replaces each, the test-only `fixtures` pattern
that stays, and the values that look like switches but are data.

## 2. Scope

| In | Out |
|---|---|
| `api.txt`, `sheet.md`, `brief.md`, `moves.tsv` of the 23 crate folders, `languages/` (nine crates) and `benchmarks/`; `PATTERN.md`; `tm-entries.md` | Profiling's own adapters (profiling.md) |
| Every `std::env::var*` and every non-test `cfg(feature)` under `crates/ryo` at build 139, listed by `git grep` and traced to its draft row | Tastemaker's own switches (its work order): the `tm` image's `--tm-batch-retained` and `TM_CORPUS_*` |
| Build 139 code read with `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:<path>` where a drafted row moves it | |

C = `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. `@139:` = `2a207464c:`.

## 3. Definitions

| Term | Meaning |
|---|---|
| Hot path | Per file, per step or per lint call. |
| FEAT | A cargo feature. |
| ENV | An environment read. |
| MODE | A caller-chosen mode or bool. |
| CFG | A compile-time switch. |
| SPEC | A special case or bench-only hook. |
| GLOBAL | A process-global switch. |
| GAP | A check or row that lets a removed switch survive. |
| Adapter | An implementation of a port, chosen once at an edge's composition and passed through `new`. |
| `fixtures` feature | The standard test-only pattern: it gates compiling test adapters and kits, and switches no behaviour. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| inbound/lint, edges/sdk, edges/cli, application/screen, application/execute, application/project, outbound/cache, outbound/scheduler, outbound/language, benchmarks, tm-entries | build 139 at 2a207464c | builders of those crates | finding |

## 5. Contract

### 5.1 Use cases (what the crate offers)

The SDK's constructors take the cache as an adapter (F4, F5); measurement and the session report go through
`instrumented` (F1):

```rust
/// Builds the product's linter: the cache is an injected kept-run adapter, measurement is `InstrumentsOff`, the session
/// report is Off.
pub fn ryo::linter::Linter::new<C: ryo_lint::KeptRunPort + 'static>(ryo::linter::Languages, ryo::linter::WorkerPool, C) -> Self;
/// Builds a measured linter: the caller passes real instruments and a session-report adapter, never the default.
pub fn ryo::linter::Linter::instrumented<C: ryo_lint::KeptRunPort + 'static, K: ryo_measure::instruments::interface::Instruments, R: ryo_lint::SessionReportPort + 'static>(ryo::linter::Languages, ryo::linter::WorkerPool, C, K, R) -> Self;
/// No cache: every lookup misses with no key made and no read (F4's `off()`).
pub fn ryo::linter::cache::off() -> impl ryo_lint::KeptRunPort;
/// The findings-only cache under a directory, the build identity taken once here (F4's `cached(..)`).
pub fn ryo::linter::cache::at(std::path::PathBuf) -> impl ryo_lint::KeptRunPort;
```

Screen's two passes are two methods (F2):

```rust
/// The first screen pass, before execute's fill: decides rules from the file's contents.
fn ryo_screen::ScreenUseCase::contents<F>(&self, &Screens, &[RuleOrdinal], &F, &mut ScreenScratch, &mut [Verdict]);
/// The second screen pass, after the fill: decides rules from the filled relations.
fn ryo_screen::ScreenUseCase::checks<F>(&self, &Screens, &[RuleOrdinal], &F, &mut ScreenScratch, &mut [Verdict]);
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Reports each lint call's tally (F1, F3): replaces the `bench-hooks` feature, `print_measurement` and the `MEASURED`
/// static with an adapter chosen at the edge.
pub trait ryo_lint::outbound::session_report::interface::SessionReportPort: Send + Sync {
    /// Called once at the end of every `lint` call in every build; the Off adapter does nothing.
    fn round(&self, tally: &ryo_lint::RoundTally);
}
/// Lint's keyed replay of an unchanged scope (F4): replaces `CachePort::keeps` and its branch with an Off or a Cached
/// adapter, called unconditionally.
pub trait ryo_lint::outbound::kept_run::interface::KeptRunPort: Send + Sync {
    /// Looks the scope up: makes its key, reads the snapshot once per call; Off answers `Missing` with no read.
    fn lookup(&self, inputs: &ryo_lint::ScopeInputs<'_>) -> ryo_cache::ScopeLookup<'_>;
    /// Keeps this call's round for the next run; Off does nothing.
    fn keep(&self, round: ryo_lint::KeptRound);
}
/// The cross-file rule budget (F6): behaviour injected through `CrossFileEnv`, not a closure in request data.
pub trait ryo_cross_file::domain::budget::interface::RuleBudget: Send + Sync {
    /// Says whether one more rule fits; Unbounded always answers `Fits`, ResidentMemory checks resident bytes.
    fn check(&self, rule: ryo_operators::RuleOrdinal) -> ryo_cross_file::BudgetCheck;
}
```

### 5.3 Factories (how an edge builds it)

| Port | Adapters (factory) | Composed by |
|---|---|---|
| `SessionReportPort` | `SessionReportOffAdapter` (`off()`); `CheckSessionLineAdapter` (`check_session_line()`); `NodeCountersEventAdapter` (`node_counters_event()`) | the product, `query::run` and Tastemaker pass Off; the lint images pass `check_session_line`; tools/benchmark's local engine adapter passes `node_counters_event` |
| `KeptRunPort` | `KeptRunOffAdapter` (`off()`, SDK `cache::off()`); `KeptRunCachedAdapter<C: ryo_cache::CachePort>` (`cached(C)`, SDK `cache::at(path)`) | `query::run` uses `cache::off()`; the cli `cache::at(root.join(..))`; the lint images map `--retain-findings` to `cache::at(root.join(".ryo_cache"))`, else `cache::off()` |
| `RuleBudget` | `UnboundedBudget` (cross_file `domain/budget/service.rs`, always `Fits`); `ResidentMemoryBudget<M: ryo_lint::MemoryPort>` (lint `outbound/budget/`) | the lint edge passes Unbounded; the rows edge passes ResidentMemory |
| cli `Render` (private) | `TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender` | the global flags pick one in `resources.rs` |
| `SchedulerPort` fakes | `SchedulerFake` (runs), `FailingSchedulerFake` (fails) | tests |

### 5.4 Key types

`RoundTally` (lint `types.rs`) holds every CHECK_SESSION key lint already computes: calls, requests, failed_calls,
programs, bindings, sources, reads, parses, distinct_pairs, skipped, evaluated, productive, empty, refused, the
phase-clock keys (zero unless the run-counters adapter is passed; mechanisms.md M18), admission, bound_proofs,
literal_positions, certified_pairs, requirement_programs, requirement_bindings, visit_projects, the UNANSWERED
reasons, reused_binding_entries, round sizes, `step_runs` and `nodes_made`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-FLAG-01 | No crate MUST read an environment variable to change behaviour. | `git grep std::env::var` in the moved code; F11 |
| REQ-FLAG-02 | No crate MUST declare a cargo feature that changes behaviour; only `fixtures` (test-only) is allowed. | moves.tsv Cargo rows; `test-only-features` rule (F15) |
| REQ-FLAG-03 | Two always-run cases MUST be two methods or a named enum, never a mode argument. | F2, F12 |
| REQ-FLAG-04 | A behaviour choice MUST be an adapter passed through `new`, chosen once at an edge. | F1, F3 to F6, F8 to F10, F13 |
| REQ-FLAG-05 | No process-global switch MUST exist. | F1 (`MEASURED`), F8 (`QUIET`) |
| REQ-FLAG-06 | The `ryo` binary MUST have no timing flag; timing a run is the `ryo-profile` binary. | F10; gate-nocopy.md G6 |
| REQ-FLAG-07 | A rule MUST apply to every request whatever its corpus or cache; no special case for one caller shape. | F7 |

## 7. Behaviour

```gherkin
Feature: Behaviour chosen by an injected adapter

  Scenario: The product runs without a session report
    Given Linter::new composes the session report Off
    When a lint call ends
    Then SessionReportPort::round is called and writes nothing

  Scenario: A lint image prints build 139's check-session lines
    Given the image builds its Linter with report::check_session_line()
    When the run ends and the image calls write(&mut stderr)
    Then UNANSWERED, ADMISSION_EPOCH, TM_ROUND_COUNTS and CHECK_SESSION live lines print with build 139's keys and order

  Scenario: No cache
    Given the Linter was built with cache::off()
    When a lint call looks up its scope
    Then lookup answers ScopeLookup::Missing with no key made and no read
    And keep does nothing

  Scenario: Timing a run
    Given the user runs ryo-profile --tool clock
    When the run ends
    Then the clock adapter's lines print
    And the ryo binary has no --timings option
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| None. | | |

Every adapter above is called on every run in every build (one execution path); the Off adapters' methods are empty.

## 9. Dependency injection and measurement

### 9.1 Findings

| ID | Bead title | Kind | Crate | Path | Where (C-relative) |
|---|---|---|---|---|---|
| F1 | Replace lint's `bench-hooks` feature, `print_measurement` and the `MEASURED` static with an injected session-report adapter | FEAT, CFG, SPEC, GLOBAL | inbound/lint, edges/sdk, benchmarks | per lint call | inbound/lint/moves.tsv:3, :4, :16, :17; inbound/lint/api.txt:227; inbound/lint/sheet.md:415, :451-453, :487; edges/sdk/api.txt:123; edges/sdk/moves.tsv:3, :37; edges/sdk/sheet.md:289, :481-482; edges/sdk/brief.md:36, :38; benchmarks/moves.tsv:1070; benchmarks/brief.md:31 |
| F2 | Split `ScreenUseCase::screen(.., ScreenPass, ..)` into `contents` and `checks` methods | MODE | application/screen, application/execute | per file, twice | application/screen/api.txt:50, :67-69; application/screen/sheet.md:307, :535; application/execute/sheet.md:1008 |
| F3 | Emit the `ryo::node_counters` event from an injected adapter, not unconditionally from lint | SPEC | inbound/lint, benchmarks (tools/benchmark) | per lint call | inbound/lint/moves.tsv:3 (`tracing (the ryo::node_counters event)`), :13; inbound/lint/sheet.md:172, :337; application/execute/sheet.md:466, :804 |
| F4 | Remove `CachePort::keeps`/`CacheKeeping`: lint's keyed replay becomes a port with an Off and a Cached adapter | MODE | outbound/cache, inbound/lint | per lint call | outbound/cache/api.txt:67, :102-104; outbound/cache/sheet.md:283-288, :416; inbound/lint/sheet.md:277, :596 |
| F5 | Replace the SDK's `Cache { None, At(PathBuf) }` enum with an injected cache adapter in `Linter::new` | MODE | edges/sdk (+ cli replay test, lint images) | per Linter | edges/sdk/api.txt:48, :51-53; edges/sdk/sheet.md:205-212, :432-433, :526, :545-546; edges/sdk/moves.tsv:74; edges/cli/moves.tsv:158 |
| F6 | Inject the cross-file rule budget through `CrossFileEnv`, not a closure field of `CrossFileRun` | MODE, SPEC | application/project, inbound/lint | per rule per call | application/project/api.txt:65, :87-89, :103, :107; application/project/moves.tsv:24; application/project/sheet.md:802-807 |
| F7 | If the whole-call memo returns, make it an injected adapter, never conditioned on `Corpus::Given` and a discarding cache | SPEC (latent) | inbound/lint | per lint call | inbound/lint/sheet.md:596 (build 139: `@139:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:529`) |
| F8 | Remove the cli's global `QUIET` AtomicBool; pass the progress choice explicitly | GLOBAL | edges/cli | per command | edges/cli/moves.tsv:39 (`layer<S>()` keeps no argument), :34; edges/cli/api.txt:206, :213 (build 139: `output/progress.rs:16, :29`, `output.rs:256`, `output/dry_run.rs:31`) |
| F9 | Replace the cli's `Format` enum matches with one render adapter chosen at composition | MODE | edges/cli | per command | edges/cli/api.txt:185-189; edges/cli/moves.tsv:34 (build 139: `output.rs:118-123, :165, :262, :267-271`, `output/schemas.rs:147`) |
| F10 | Remove `--timings` (`Timings`, `TimingsGuard`, the `phase-diagnostic` cfg and the `TimingsView` adapters) from the `ryo` binary; timing a run is `ryo-profile` passing a `ryo_profile` adapter | MODE, CFG, FEAT | edges/cli | per command | edges/cli/api.txt:216-229; edges/cli/moves.tsv:3, :130-131 (build 139: `timings.rs:8, :32, :54, :125`; `cli/Cargo.toml` `phase-diagnostic = []`) |
| F11 | Replace the conformance kit's `RYO_ROUTES_RECORD`/`RYO_ROUTES_CORPUS(_NAME)` env reads with explicit functions and a recorder binary | ENV | outbound/language (kit), languages | test kit | outbound/language/api.txt:832; outbound/language/moves.tsv:94 (build 139: `sdk/src/resources/languages/contract.rs:177, :187`) |
| F12 | Split `SchedulerFake.outcome: FakeOutcome` into two fakes | MODE | outbound/scheduler | test double | outbound/scheduler/api.txt:76-78; outbound/scheduler/moves.tsv:33 |
| F13 | Replace the benchmark collector's `heap-profile` cargo feature with a second binary | FEAT, CFG | benchmarks (tools/benchmark) | tool | benchmarks/moves.tsv:3, :482, :573 (build 139: `benchmark/Cargo.toml:67`, `src/lib.rs:11, :17`, `outbound/executables/adapters/cargo/adapter.rs:115`) |
| F14 | Name every dropped `pair-diagnostics` block in screen's move rows and widen its DONE WHEN grep | GAP | application/screen | n/a | application/screen/moves.tsv:3, :40, :49; application/screen/brief.md:74 |
| F15 | List every crate's `fixtures` feature in the `test-only-features` entry | GAP | tm-entries | n/a | tm-entries.md:391 |
| F17 | Remove the cli's nine per-language cargo features: the `ryo` composition passes all nine languages | FEAT | edges/cli | per build | edges/cli/moves.tsv:3; edges/cli/brief.md:22 |
| F16 | Drop the harness's `fixtures = ["ryo/fixtures"]` and the SDK dev-dependency's `fixtures`: the SDK has no such feature | GAP | benchmarks (tools/benchmark) | n/a | benchmarks/moves.tsv:3 ("the dev-dependency's `fixtures` feature as today"); edges/sdk/moves.tsv:3 ("no `fixtures` feature (5f)") |

### 9.2 The design per finding

**F1** (lint, SDK, images). At build 139: lint's Cargo row declares `bench-hooks`; `pub fn print_measurement()` exists
only
under it; build 139's `session/measure.rs` (a `static MEASURED: Mutex<Measurement>`, `measure.rs:25`) moves to
`lint/service.rs` "under bench-hooks" (lint moves.tsv:17); build 139 also changes the call path under the cfg
(`session/entry.rs:104, :312-363, :376-411, :619-624`). The SDK forwards the feature and re-exports the function.
Design:

- New lint port `ryo_lint::outbound::session_report::interface::SessionReportPort: Send + Sync` with one method
  `fn round(&self, &ryo_lint::RoundTally)`, called once at the end of every `lint` call in every build.
  `RoundTally` (lint `types.rs`) holds every CHECK_SESSION key lint already computes (calls, requests, failed_calls,
  programs, bindings, sources, reads, parses, distinct_pairs, skipped, evaluated, productive, empty, refused, the
  phase-clock keys (zero unless the run-counters adapter is passed; mechanisms.md M18), admission, bound_proofs,
  literal_positions, certified_pairs, requirement_programs, requirement_bindings, visit_projects, the UNANSWERED
  reasons, reused_binding_entries, round sizes).
- Adapters (lint `outbound/session_report/adapters/`): `SessionReportOffAdapter` (factory `off()`, every method empty;
  the product, `query::run`, Tastemaker) and `CheckSessionLineAdapter` (factory `check_session_line()`; sums rounds
  and writes build 139's `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live` lines, same keys and
  order as `@139:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:47-75`, from
  `fn write(&self, &mut dyn std::io::Write)`). Fixture: `RecordingSessionReport` (lint `fixtures`), which the restated
  test `print_measurement_prints_every_check_session_key` reads.
- `LintPorts` gains `session_report: Arc<dyn SessionReportPort>`; the SDK's `Linter::new` takes it as an argument (with
  F5's cache adapter) and re-exports both factories as `ryo::linter::report::{off, check_session_line}`.
- Removed from: lint moves.tsv:3 "feature `bench-hooks` (print_measurement) and"; moves.tsv:4 "`pub fn
  print_measurement`
  under bench-hooks"; moves.tsv:17 "under bench-hooks" (destination becomes
  `src/outbound/session_report/adapters/check_session_line/adapter.rs`, no static); lint api.txt:227 (replace by the
  port, the two factories and `RoundTally`); lint sheet.md:415, :487 the `bench-hooks` clauses; SDK api.txt:123,
  moves.tsv:3 `feature bench-hooks = [..]`, moves.tsv:37 "print_measurement under bench-hooks", sheet.md:289,
  :481-482, brief.md:36 and :38 (`--features bench-hooks` becomes plain `cargo test`).
- Images: benchmarks/moves.tsv:1070 drops `features [bench-hooks]`; the lint images build their `Linter` with
  `report::check_session_line()` and call its `write(&mut stderr)` where build 139 calls `sdk::print_measurement()`
  (`@139:crates/ryo/crates/executor/benches/lint_image/main.rs:157`); benchmarks/brief.md:31 "its bench-hooks
  print_measurement" becomes "the `check_session_line` report adapter". The `tm` image's call
  (`@139:crates/tastemaker/benchmarks/project/live/tm_main.rs:72`) is Tastemaker's work order (section 11).
- The clock keys come from `ScanCounters.clocks` (RunCounters through the
  injected `Instruments`); F1 moves only the reporting, not the clock source.

**F2** (screen, execute). `ScreenUseCase::screen<F>(&self, &Screens, ScreenPass, &[RuleOrdinal], &F, &mut
ScreenScratch, &mut [Verdict])` takes `ScreenPass { Checks, Contents }` and dispatches to the injected
`Clauses::contents`
or `WitnessRun::checks`. Design: screen api.txt:50 becomes two lines, `ScreenUseCase::contents<F>(&self, &Screens,
&[RuleOrdinal], &F, &mut ScreenScratch, &mut [Verdict])` and `ScreenUseCase::checks<F>(..)` (same arguments); delete
api.txt:67-69 (`ScreenPass`); sheet.md:307, :535 and :595 name the two methods; execute sheet.md:1008 calls `contents`
before the fill and `checks` after it. No adapter is needed: both always run, so they are two methods (decision 1).

**F3** (lint, benchmark harness). Lint emits `tracing::event!(name: "run", target: "ryo::node_counters", ..)` in every
build for one reader, the benchmark harness
(`@139:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:24`,
`application/profile_evidence.rs:325`). Design: `RoundTally` (F1) carries `step_runs` and `nodes_made`; a third adapter
of `SessionReportPort`, `NodeCountersEventAdapter` (factory `node_counters_event()`), emits the same event (target,
name, fields) from `round`; tools/benchmark's local engine adapter composes it (benchmarks moves row for
`outbound/engine/adapters/local/adapter.rs` gains the factory call). Delete `tracing` from lint moves.tsv:3 and the
event from moves.tsv:13 and sheet.md:172, :337; execute sheet.md:466, :804 say "lint's report adapter".

**F4** (cache, lint). Lint asks `CachePort::keeps()` and branches (sheet.md:277 "only when `CachePort::keeps()` says the
cache keeps", :596). Design: new lint port `ryo_lint::outbound::kept_run::interface::KeptRunPort: Send + Sync` with
`fn lookup(&self, &ryo_lint::ScopeInputs<'_>) -> ryo_cache::ScopeLookup<'_>` (makes the scope key with `KeyWriter`,
reads the snapshot once per call, `Kept::find`) and `fn keep(&self, ryo_lint::KeptRound)`; adapters
`KeptRunOffAdapter` (factory `off()`: `lookup` answers `ScopeLookup::Missing` with no key made and no read, `keep` is
empty) and `KeptRunCachedAdapter<C: ryo_cache::CachePort>` (factory `cached(C)`: today's step 2 and the keep, moved
whole). Lint calls both unconditionally. Delete cache api.txt:67 (`keeps`) and :102-104 (`CacheKeeping`), cache
sheet.md:283-288 and :416; lint sheet.md:277 and :596 say "the injected kept-run adapter". `ryo_cache::factory::discard`
stays (a designed contract, the null `CachePort` its own tests use).

**F5** (SDK). At build 139: `Linter::new(Languages, WorkerPool, Cache)` with `#[non_exhaustive] enum Cache { None,
At(PathBuf) }`;
`new` maps the variant to an adapter. Design: `Linter::new<C: ryo_lint::KeptRunPort + 'static>(Languages, WorkerPool,
C)`
takes F4's adapter (section 5.1); `ryo::linter::cache::off()` is F4's `off()` and `ryo::linter::cache::at(PathBuf)` is
F4's `cached(ryo_cache::factory::file(CacheLocation { directory, build }, ..))`, the build identity taken there once.
The
session-report adapter (F1) and the instruments go to `Linter::instrumented`. `query::run` uses `cache::off()`; the cli
`sdk::cache::at(root.join(..))` (cli moves.tsv:158); the lint images map `--retain-findings` to
`cache::at(root.join(".ryo_cache"))`, else `cache::off()` (benchmarks moves row for `lint_image/main.rs`). The SDK sheet
(5b), moves.tsv:74 and the cli moves row state it.

**F6** (cross_file, lint). `CrossFileRun.budget: &dyn Fn(RuleOrdinal) -> BudgetCheck` is behaviour handed in as request
data; the lint path and the rows path differ only by the closure they pass. Design: new
`ryo_cross_file::domain::budget::interface::RuleBudget: Send + Sync` with `fn check(&self, ryo_operators::RuleOrdinal)
-> ryo_cross_file::BudgetCheck`;
`CrossFileEnv::Budget: RuleBudget` (project api.txt:107 block); `CrossFileUseCaseImpl::new(.., E::Budget, ..)`
(api.txt:103);
delete the `budget` field from api.txt:65. Adapters: `UnboundedBudget` (cross_file `domain/budget/service.rs`, always
`Fits`; the lint edge composition) and `ResidentMemoryBudget<M: ryo_lint::MemoryPort>` (lint `outbound/budget/`, main's
`within(memory.resident_bytes()?, ..)` from
`@f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/ordinary/service.rs:34`;
the rows edge composition). project moves.tsv:24 and sheet.md:802-807 name the trait.

**F7** (lint). sheet.md:596: "if one is, the memo comes back inside lint (private)". Build 139's memo applies only when
`unbounded && self.store.is_none() && authority == Authority::Given` (entry.rs:529): a special case for one caller
shape. Change the sentence to: "if one is, the memo comes back as an injected `CallMemoPort` (`CallMemoOffAdapter`,
`RecentCallsAdapter`), applied to every request whatever its corpus or cache".

**F8** (cli). `static QUIET: AtomicBool` (`@139:crates/ryo/cli/src/output/progress.rs:16`) is set by `output.rs:256` and
read by `progress.rs:29` and `dry_run.rs:31`; the draft keeps `layer<S>()` with no argument (cli moves.tsv:39,
api.txt:213),
so the global survives. Design: moves.tsv:39 adds "the `QUIET` static goes"; api.txt:213 becomes
`layer<S>(ryo_cli::output::Format) -> ProgressLine<impl Layer<S>>` (`Silent` for `Format::Quiet` or a non-terminal
stderr); api.txt:206 becomes `planned(ryo_cli::output::Format, &dyn Display)`; moves.tsv:34 adds "no store into
`progress::QUIET`".

**F9** (cli). `Format { Json, Markdown, Quiet, Terminal }` is matched at five sites. Design: private trait
`ryo_cli::output::render::interface::Render` (`fn answer(&self, &dyn Display) -> io::Result<()>`, `fn schema(&self) ->
SchemaForm`,
`fn progress(&self) -> ProgressLine<..>`) with `TerminalRender` (pager and styles), `JsonRender`, `MarkdownRender`,
`QuietRender`; the global flags pick one in `resources.rs`'s composition and every command takes `&dyn Render`.
api.txt:185-189 list the four renders in place of `Format`'s variants; moves.tsv:34 says so. (F8 then takes `&dyn
Render`.)

**F10** (cli).

- The `ryo` binary has no `--timings`: no `Timings`, `TimingsArgs`, `TimingsTree`, `TimingsView` or its four adapters,
  no
  `EventName`, no `src/timings.rs` or `src/timings/phases.rs`, no `Instant::now()` in `resources.rs`, no
  `tracing-chrome`
  dependency, and their 14 tests (cli tests.tsv, dropped). It passes `InstrumentsOff` and prints no timings. What build
  139's `Timings::Off` branch also did, installing the progress line's subscriber (`timings.rs:92-99`), moves to the
  private `output::progress::install(&dyn Render)` (cli api.txt; moves.tsv), which reads no clock.
- Timing a run is the `ryo-profile` binary: its `entry.rs` passes the adapter, chosen once at its edge
  (`ryo_profile::outbound::instruments::factory::on()`, or the one adapter `--tool <name>` names, e.g. `--tool clock`),
  to
  `resources::run`, and its output view prints that adapter's `lines()` after the run. It reads no clock of its own.
- What each build 139 view becomes: `tree` (wall per crate, hex and port method, self time) is `ryo-profile --tool
  clock`
  (thread CPU, wall and self time per point); `chrome` is `ryo-profile --tool trace` (one `tracing` span per point, in
  `ryo_profile`); `phases` is `ryo-profile --tool run_counters` (build 139's printed run clocks). No view behaviour is
  kept
  in the command line; `ryo-profile`'s output prints the adapter's lines as they are, so nothing of the tree's printer
  (`TimingsTree::print`, its overlap arithmetic over its own `Instant` reads) is carried.
- `no-local-timing` (tm-entries.md 10b) includes `crates/edges/idiomatic-sh-ryo/src/**/*.rs` again; only
  `idiomatic-sh-ryo-profile` stays outside.

**F11** (language kit). `routes_frozen` is carried "as the tip has it" (api.txt:832): it reads `RYO_ROUTES_RECORD` to
switch from verifying to rewriting the frozen files, and `RYO_ROUTES_CORPUS`/`RYO_ROUTES_CORPUS_NAME` to add a corpus.
Design: api.txt:832 stays verify-only; add `pub fn ryo_language::contract::record_routes(&LanguageConnection,
ManifestDir, &LanguageName, ryo_language::contract::RecordReason)`
and `pub fn ryo_language::contract::routes_corpus_frozen(&LanguageConnection, ManifestDir, &LanguageName,
ryo_language::contract::CorpusRoots, ryo_language::contract::CorpusName)`;
moves.tsv:94 says no environment read. The recorder (`routes-rerecord.sh`) calls a new tools-workspace binary
`tools/routes_record` (`routes-record <language> <reason> [<corpus roots> <name>]`) that calls `record_routes`.

**F12** (scheduler). `SchedulerFake { outcome: FakeOutcome { Runs, Fails } }`. Design: `SchedulerFake` (runs) and
`FailingSchedulerFake` (fails), both `impl SchedulerPort`; delete api.txt:76-78's `outcome` field and `FakeOutcome`;
moves.tsv:33 says "`fails: bool` becomes two fakes".

**F13** (benchmark harness). `heap-profile = []` picks the system allocator (`lib.rs:11, :17`) and the cargo adapter
passes `--features benchmark/heap-profile` (`adapter.rs:115`). A global allocator is static, so the choice is two
binaries: `benchmark-collector` (shipping allocator) and `benchmark-collector-heap`
(`src/bin/benchmark-collector-heap.rs`,
system allocator); the cargo adapter builds the second by `--bin`. benchmarks moves.tsv:3 drops the feature, :482 the
cfg, :573 the `--features` argument.

**F14** (screen). moves.tsv:3's body still says "feature pair-diagnostics = [] (.. `VEC_PAIR_METER`, `VEC_PAIR_TRACE`,
`VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP` read inside the crate)" under a later `[changed]` that removes it;
moves.tsv:40 does not name `pair_summary.rs:1771-1783` (`VEC_PAIR_METER`, the `PAYREGEX` print) as dropped; moves.tsv:49
(`exact.rs` 713-1025, rewritten) does not name the three `pair-diagnostics` blocks at `exact.rs:776-784`
(`VEC_PAY_PREP`,
`PAYPROOF`), `:898-905` (`VEC_PAIR_TRACE`, `PROVEN`), `:906-921` (`VEC_EXACT_DIAG`, `PROOF`). Design: delete the stale
clause from row 3's body; add "dropped" notes for those ranges to rows 40 and 49; brief.md:74's grep becomes
`'pair-diagnostics|VEC_|PAYREGEX|PAYPROOF|PROVEN|thread_cpu|cpu_time|Instant::now|const PROFILE|Meter\b'`.

**F15** (tm-entries). `test-only-features` (tm-entries.md:391) lists only measure, language, table, tree, relations,
screen and scheduler, but the drafts also give `fixtures` to operators (brief.md:105), plan (:95), ryoql (:90), describe
(:22), validate (:22), lint (:41), corpus (:57), the cli (api.txt:58-61) and the nine languages
(languages/brief.md:78-79).
Design: add `idiomatic-sh-ryo-{operators,plan,ryoql,describe,validate,lint,corpus}/fixtures`,
`idiomatic-sh-ryo/fixtures`
and `idiomatic-sh-ryo-{css,go,html,json,markdown,python,rust,toml,typescript}/fixtures` to `params.features`, and the
same to the description.

**F16** (benchmark harness). Build 139's harness has `fixtures = ["ryo/fixtures"]` and benchmarks moves.tsv:3 keeps "the
dev-dependency's `fixtures` feature as today", but the drafted SDK has no `fixtures` feature (edges/sdk/moves.tsv:3), so
the manifest cannot resolve. Design: moves.tsv:3 drops the harness's `fixtures` feature and the SDK dev-dependency's
`features = ["fixtures"]`; the harness keeps its own `fixtures = []` for its self dev-dependency
(`@139:crates/ryo/crates/benchmark/Cargo.toml:51`). The SDK's only `fixtures` item at build 139, `ryo::cases`, is "read
by no crate outside the SDK at the tip" (edges/sdk/api.txt:306), so nothing in the harness loses a name.

**F17** (cli). Owner: "For now let's just include all the languages" (alpha links every
language), and flags become adapters passed in. Design: the cli's nine per-language cargo features go; `ryo`'s
composition passes all nine languages' `linked(..)` connections to the SDK; a per-registry build later is a separate
composition (its own binary) passing its own language set, never a feature. cli moves.tsv:3 and brief.md:22 say so.

### 9.3 The `fixtures` features (the standard test-only pattern)

None of these switches behaviour: each gates compiling test adapters and kits already passed through `new` or called by
tests. The pattern stays; F12, F15 and F16 adjust it.

| Crate | What `fixtures` holds | Test double? | Verdict |
|---|---|---|---|
| domain/measure | `RecordingInstruments`, `tool_contract`, `reports_every_point` (api.txt) | yes, an `Instruments` adapter | keep |
| outbound/language | the conformance kit `ryo_language::contract::*` (about 60 items, api.txt:741-832); `#[cfg(any(test, feature = "fixtures"))]` fixtures module (moves.tsv:71) | no, a kit | keep (F11 for its env reads) |
| languages (nine) | `fixtures::{walk, expected}`, python's `fixtures::contracts` (languages/api.txt) | no, test data | keep; add to the rule (F15) |
| domain/table | `tables` and `store_factory` fixtures (moves.tsv:25, :27) | yes, `Tables`/`StoreFactory` adapters | keep |
| domain/tree | tree fixtures (moves.tsv:83) | yes | keep |
| domain/relations | `row_writer` fixtures (moves.tsv:425); `cases.rs` under `cfg(test, fixtures)` (moves.tsv:438) | yes / kit | keep |
| application/screen | fake `ScreenFile`, contract cases (moves.tsv:3) | yes, a `ScreenFile` adapter | keep |
| outbound/scheduler | `SchedulerFake`, `CountingSchedulerFake` (with `dhat`) (api.txt:76-78) | yes | keep the feature; F12 for the mode field |
| outbound/corpus | `CorpusFake`, `contract::check` (api.txt:110) | yes, a `CorpusPort` adapter | keep; add to the rule (F15) |
| operators, plan, ryoql, describe, validate, lint | contract cases and fakes their tests name (`--features fixtures` in each brief) | yes | keep; add to the rule (F15) |
| edges/cli | `ryo_cli::linked()`, `resources::store_directory()` public only under it (api.txt:58-61) | no: production functions made public for the replay test target | keep (visibility, not behaviour); add to the rule (F15) |
| outbound/store | `crossings` feature: dropped (moves.tsv:3, brief.md:38) | n/a | confirmed gone |

### 9.4 Data, not switches

- Build 139 switches confirmed left behind: the `sw!` macro and `VEC_OLD_UNION`/`VEC_OLD_ANTIJOIN`/`VEC_OLD_SELECT`
  (operators moves.tsv:587, :642, :651, :682, :734; brief.md:111 greps them); `VEC_STEP_TIME` (operators moves.tsv:588;
  execute moves.tsv:20; execute brief.md:84); `VEC_EMPTY_WHY` (operators moves.tsv:712); `VEC_NO_KNOWN` etc. were
  run-time
  ablation switches, the file-decided stop is now the injected `Stops` (operators api.txt:460); `RYO_X_FILLS` (language
  moves.tsv:50); `pair-diagnostics`, `VEC_PAIR_*`, `VEC_PAY_PREP` (screen moves.tsv:3, :44, :66, brief.md:74, :80; F14
  closes the remaining gaps); the whole-session replay and `TM_CHECK_SESSION=retained` (cache decision 1, cache
  sheet.md:496, :530); `RYO_PROBE_NO_SCREEN`/`RYO_PROBE_NO_WITNESSES` never reached build 139 (screen sheet.md:778).
- `EnabledRule.syntax: SyntaxGate`, `.rows: RowKeeping` (execute api.txt:67, :86-91): each rule's own property
  (build 139's `Program.accepted_only`, `Query.every_row`), set when rules load.
- `Rule.applicability: RuleApplicability`, `LintRequest.source_language: SourceLanguage`,
  `ParameterValue::Flag(FlagState)`
  (lint api.txt): what the rule or request says.
- `Corpus::{Given, Disk}` (lint) and `CorpusListing::{Listed, Walked}` (corpus api.txt): the request's files; both
  corpus
  adapters (`factory::ignore`, `factory::memory`) are injected as factories (sdk sheet.md:428-430).
- `MemoryBudget::{Bytes, Machine}` (lint): the budget value given to the `sysinfo` factory.
- `WalkRequest.{naming, notes, fields}` (`LanguageNaming`, `NoteRequest`, `FieldRequest`; language api.txt:154):
  per-file
  demand from the enabled rules and whether the request named the language.
- Language facts answered by the language: `ProjectUse`, `FillCompleteness`, `TextCarriage`, `Coverage`, `Recognition`,
  `SourceWords` (language api.txt:156-206).
- `ProjectPopulation::per_file -> ProjectReach`, `RequestProject`, `RequestFile` (project api.txt): computed from data.
- `ScreenTarget::{Claimed, Unclaimed}`, `FileLanguage` (screen, execute): whether a language claims the file.
- `Store::write` and `Store::write_retained` (store api.txt:116-117, M47): two methods for two table lifetimes, chosen
  at
  the seven sites build 139 uses `Table::retained`; the owner's rule is two methods for two cases.
- `Expansions`, `TreeCoverage` (relations api.txt:52-53, :137-142): per-language data.
- Operators' plan marks (`ExistsMark`, `ProbeMark`, `CountMark`, `Demand`, `EmptyWhen`): the planner's output; kernels
  and stops are injected (`RunService::new(K, T, I)`, api.txt:460; `KernelsService::with(OperatorName, kernel)` swaps
  one).
- The globset adapter's literal, prefix-range and scan choice (lint moves.tsv:144): decided inside one adapter by the
  patterns' shape, for every caller.
- `ryo_python::linked_with_settings(PythonParserSettings, I)` and `PythonTargetVersion` (languages/api.txt:49-62): the
  language's configuration handed to its constructor.
- `PAGER` (cli `output/pager.rs`, path-only, moves.tsv:37): the user's pager program at the edge, as git and gh read it.
- `RAYON_NUM_THREADS` (outbound/scheduler/sheet.md:373; `asymptote.toml:284`): set by the bench runner for the harness's
  rayon pool, a tool's process input; the engine's pool is sized by `WorkerCount` through `new`.
- The lint images' `--retain-findings` argument (benchmarks/sheet.md:102): a process argument the image maps to a cache
  adapter at its own edge (after F5).
- The cli's `DryRun`/`DryRunSwitch` (api.txt:204-209): private, and no command reads it at build 139 (only its test);
  if a command takes `--dry-run`, it picks a writer adapter (F9's pattern). `QUIET` is gone (F8).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | F2: screen's two passes | two methods, `contents` and `checks`; no `ScreenPass` enum | Made | both passes always run; the enum would only select which injected service is called (owner: "two cases are two methods or a named enum") |
| 2 | F4, F5: the SDK's constructor | `Linter::new(languages, pool, cache)` keeps its shape, `cache` an injected kept-run adapter (`cache::off()` or `cache::at(path)`); the session-report adapter (F1) goes to `Linter::instrumented` | Made | adapters, not an enum, through the constructor |
| 3 | F7: the whole-call memo | the rule is written; nothing is built (M27 drops the memo) | Made | no special case for one caller shape |
| 4 | F10: `--timings` | removed from the `ryo` binary; timing a run is `ryo-profile` | Settled | owner: "i dont want flags. i want different adapters" |
| 5 | F17: per-language cargo features in the cli | removed; `ryo`'s composition passes all nine languages; a per-registry build later is its own composition and binary | Settled | owner: "For now let's just include all the languages"; flags become adapters passed in |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The `tm` image's `--tm-batch-retained` flag (benchmarks/sheet.md:294, :565) and its capture decoder's `TM_CORPUS_INVENTORIES`/`TM_CORPUS_PROJECTS` (build 139 read them in `executor/src/check_session/replay.rs:53, :148, :154`; left behind by application/execute/moves.tsv:103; benchmarks/sheet.md:559 gives the decoder to the bench package) | Tastemaker | Tastemaker's work order (edges/sdk/brief.md:43: "This work order edits nothing under crates/tastemaker"); whether the decoder still reads them from the environment is not confirmed |
| Tastemaker's `Cache::None` on a dry run (outbound/cache/sheet.md:496) | Tastemaker | moves with F5 in Tastemaker's work order |
