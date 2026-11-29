# ryo-fmx3.1.13.23.4.166.20: edges/sdk
OWNS: the composed calls a user of Ryo makes: it builds every port and use case once in `Linter::new` (or once per call for the two query calls), hands each call to the crate that does the work, and does no linting itself.
INJECTED TODAY: nothing. The SDK is the edge, so it is where injection happens. `Linter::new(Languages, WorkerPool, Cache) -> Self` (edges/sdk/api.txt:47) composes everything; `query::run(Languages, &WorkerPool, MemoryBudget, RunRequest)` (api.txt:127) and `query::validate(&Languages, ValidateRequest)` (api.txt:128) compose per call. Sheet 5r lists the composition: the six environment marker types (`SdkSyntax`, `SdkLower`, `SdkLoad`, `SdkCheck`, `SdkScan`, `SdkLint`) plus `BindEnv` and `CrossFileEnv`; `Stores::new()`; lint's `LintPorts`; `SdkRefusal` over `ValidateUseCaseImpl`. Feature `bench-hooks` adds `print_measurement` (api.txt:121, a re-export of `ryo_lint::print_measurement`).

## Parts (one row each; every candidate considered, including the ones that stay private)
TIP paths are under `crates/ryo/crates/sdk/`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `Linter::new`: compose every part once (root point) | crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:18; crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:17 (`build_engine`) | linter | point | `sdk.linter.new` (`SdkPoint::LinterNew`) | - | - |
| `Linter::lint`: one call (root point) | crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:31 | call | point | `sdk.linter.lint` (`SdkPoint::LinterLint`) | in: requests; out: reports | L42 |
| `query::run` (root point) | crates/ryo/crates/sdk/src/resources/query/run/entry.rs:20 | call | point | `sdk.query.run` (`SdkPoint::QueryRun`) | in: queries; out: rows shown | L45 |
| `query::run`'s per-call composition | crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69 (`Linter::new` per call) | call | point | `sdk.query.run.compose` (`SdkPoint::QueryRunCompose`) | - | - |
| `query::validate` (root point) | crates/ryo/crates/sdk/src/resources/query/validate/entry.rs:17 | call | point | `sdk.query.validate` (`SdkPoint::QueryValidate`) | - | - |
| `query::validate`'s per-call composition | crates/ryo/crates/sdk/src/resources/query/validate/composition.rs:30 (`build`) | call | point | `sdk.query.validate.compose` (`SdkPoint::QueryValidateCompose`) | - | - |
| the kit the SDK composes (AllOff or the real kit) | crates/ryo/crates/sdk/Cargo.toml:50 (`bench-hooks = []`, the only measurement switch today) | process | inject (swappable) | `ryo_measure::Instruments`, alias `ActiveInstruments` | - | L18 |
| `print_measurement`: build 139's lines, then the kit's METER lines | crates/ryo/crates/sdk/src/resources/linter.rs:12 (re-export); crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:47 | run (once, at the end) | inject (swappable) | not a point: the one reader of the injected kit's `Instruments::lines` | - | - |
| `SdkRefusal` (lint's `RefusalPort` over validate) | crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200 | refused rule | inject (swappable) | `ryo_lint::RefusalPort` (already injected into lint) | - | - |
| the scheduler pool | crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:32 (`build_pool`) | linter | inject (swappable) | `ryo_scheduler::SchedulerPort` (already injected) | - | L10 |
| the walk of a request's corpus | crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:42 (`walk::listed`) | request | inject (swappable) | moves to corpus' `inventory`, behind lint's `disk_corpus` factory (already injected) | - | - |
| the owner-thread hop | crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:62 (`on_owner`) | call | inject (swappable) | moves to lint (M19), through `SchedulerPort` | - | L42 |
| one report's findings mapped per row | crates/ryo/crates/sdk/src/resources/query/run/entry.rs:75 (`.map(|finding| ..)` per finding) | per row | none: per-row | moves to lint's `Decode` (decision 1, B8) | - | L43 |

## Constructors after
The public constructors keep their text. The caller never picks the kit: the build does, through the SDK's feature `metered`.
```
pub struct ryo::linter::Linter  [changed: PROFILING-DI 29 Nov: + a private field `instruments: ActiveInstruments` beside the `Box<dyn ryo_lint::LintUseCase>`; it opens the two root points; a clone of it went to every service `new` composed]
pub fn ryo::linter::Linter::new(ryo::linter::Languages, ryo::linter::WorkerPool, ryo::linter::Cache) -> Self  [changed: PROFILING-DI 29 Nov: text unchanged; builds the one kit (`ActiveInstruments`), hands `instruments.clone()` to every service it composes (load, syntax, lower, bind, prepare screens, screen, run, scan, receive, cross-file, project population, spread, validate, lint), and enters `sdk.linter.new` around the composition]
pub fn ryo::linter::Linter::lint(&self, Vec<ryo::linter::LintRequest>) -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>>  [changed: PROFILING-DI 29 Nov: text unchanged; enters `sdk.linter.lint`, rows in = requests, rows out = reports]
pub fn ryo::query::run(ryo::linter::Languages, &ryo::linter::WorkerPool, ryo::linter::MemoryBudget, ryo::query::RunRequest) -> Result<ryo::query::RunReport, ryo::query::RunError>  [changed: PROFILING-DI 29 Nov: text unchanged; enters `sdk.query.run` and, around its composition of `RowsUseCaseImpl::new(RowsPorts { .. })`, `sdk.query.run.compose`]
pub fn ryo::query::validate(&ryo::linter::Languages, ryo::query::ValidateRequest) -> Result<ryo::query::ValidateReport, ryo::query::ValidateError>  [changed: PROFILING-DI 29 Nov: text unchanged; enters `sdk.query.validate` and `sdk.query.validate.compose`]
pub fn ryo::linter::print_measurement()  [changed: PROFILING-DI 29 Nov: was `pub use ryo::linter::print_measurement = ryo_lint::print_measurement`; now the SDK's own function behind `bench-hooks`: it calls `ryo_lint::print_measurement()` (build 139's `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live` lines, unchanged and first), then writes each `MeterLine` of `active_instruments().lines()` to stderr, one per line; with AllOff it writes nothing more, so every gate image's stderr is build 139's]
```
The two query calls do not hold the kit across calls. Each composes its own with `active_instruments()`. The real kit's tools keep one process-wide table inside `tools/profile_tools`, as build 139's `MEASURED` static does (crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:26), so every handle reports into the same lines.

## Traits added
None. The SDK implements nothing new. Its eight environment marker types gain one associated type each, `type Instruments = ActiveInstruments` (`LintEnv` here; `ScanEnv`, `CrossFileEnv`, `LoadEnv`, `LowerEnv`, `SyntaxEnv`, `CheckEnv` and `BindEnv` wherever their beads add the same slot).

## Composition (the edge)
```rust
// src/domain/wiring/types.rs (sheet 5r's marker-type file): the one place the SDK names the kit's type
#[cfg(not(feature = "metered"))]
pub(crate) type ActiveInstruments = ryo_measure::AllOff;
#[cfg(feature = "metered")]
pub(crate) type ActiveInstruments = profile_tools::instruments::types::MeteredKit;

// src/resources/linter/lint/composition.rs (the one file that names a factory; factory-calls):
#[cfg(not(feature = "metered"))]
fn active_instruments() -> ActiveInstruments { ryo_measure::Kit::all_off() }
#[cfg(feature = "metered")]
fn active_instruments() -> ActiveInstruments { profile_tools::instruments::factory::metered() }

// Linter::new
let instruments = active_instruments();
let start = instruments.enter(SdkPoint::LinterNew.into());
let ports = LintPorts { /* sheet 5r item 4, each service built with instruments.clone() */, instruments: instruments.clone() };
let linter = Linter { lint: Box::new(LintUseCaseImpl::new(ports)), instruments };
linter.instruments.leave(start, RowsIn(0), RowsOut(0));

// Linter::lint
let start = self.instruments.enter(SdkPoint::LinterLint.into());
let reports = self.lint.lint(requests);   // `requests.len()` read before the move
self.instruments.leave(start, RowsIn(asked), RowsOut(reports.len() as u64));
```
`Cargo.toml` changes:
- `[features] metered = ["bench-hooks", "dep:profile_tools"]`.
- `profile_tools = { package = "idiomatic-sh-profile-tools", path = "../../../../tools/profile_tools", optional = true }`.
- `bench-hooks` itself still adds only `print_measurement`, and `metered` is enabled only by the images package (bead .23).

## Points (the crate's point type, api.txt form)
The type is private to the SDK (the SDK's listing holds only re-exports and its own surface). It is written here so `tm` and the review can check it:
```
pub(crate) enum ryo::domain::wiring::types::SdkPoint  [new: PROFILING-DI 29 Nov: the SDK's root points]
pub(crate) enum ryo::domain::wiring::types::SdkPoint::LinterNew  [new: PROFILING-DI 29 Nov: "sdk.linter.new"]
pub(crate) enum ryo::domain::wiring::types::SdkPoint::LinterLint  [new: PROFILING-DI 29 Nov: "sdk.linter.lint"]
pub(crate) enum ryo::domain::wiring::types::SdkPoint::QueryRun  [new: PROFILING-DI 29 Nov: "sdk.query.run"]
pub(crate) enum ryo::domain::wiring::types::SdkPoint::QueryRunCompose  [new: PROFILING-DI 29 Nov: "sdk.query.run.compose"]
pub(crate) enum ryo::domain::wiring::types::SdkPoint::QueryValidate  [new: PROFILING-DI 29 Nov: "sdk.query.validate"]
pub(crate) enum ryo::domain::wiring::types::SdkPoint::QueryValidateCompose  [new: PROFILING-DI 29 Nov: "sdk.query.validate.compose"]
impl core::convert::From<ryo::domain::wiring::types::SdkPoint> for ryo_measure::PointName  [new: PROFILING-DI 29 Nov: a const match]
```

## Landing-gate lines
None. Every SDK point is crossed once per linter or once per call. Start-up (P4) holds at build 139 or better beyond noise on the zero-file request of `vec`, `vec_ts` and `vec_rust` with AllOff (gate cells `startup_wall`, `startup_cpu`, `startup_rss`).

## Removed profiling code
- `pub fn ryo::linter::Linter::ledger(&self, &std::path::Path) -> Result<(), std::io::Error>` (api.txt:222, already NO LONGER PUBLIC). Its design-A note ("from the edge's `Timed<T>` around the injected collaborators (edges/measure) .. the metered images print METER lines instead, edges/measure") is now replaced by this page: the kit, not `Timed`.
- `Linter::lint`'s PICKS pick 7 tag (api.txt:46: "appends `LintRound.ledger` to its file") and brief.md:2 (pick 7: "`Linter::ledger` creates the step-ledger file and calls `Profile::open`; `Linter::lint` appends each `LintRound.ledger`").
- brief.md:3 RECONCILE line: "the composition adds .. `ProfileService` ..". So does api.txt:210's note "(PROFILING 29 Nov, O2: no `ProfileService` any more)". The note stays true and is joined by `instruments.clone()` in every `new`.
- design A (profiling.md 6.2, row edges/sdk): the `Wrap<T>` alias in every composition, `metered_composition_type_checks`, and the root "spans" through `MeterClock`. They are replaced by `ActiveInstruments` and points.
- edges/measure/api.txt (design A): every `Timed::new(x, spans.clone())` the SDK would have composed. Nothing is wrapped.
- Build 139: the step-ledger flush the SDK's session ran (crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:407) goes, not moved (bead .18).

## Done when
- `cargo public-api -p idiomatic-sh-ryo-sdk --all-features -ss | grep -cx 'pub fn ryo::linter::print_measurement()'` prints 1, and the listing line (api.txt:121) is changed from the `pub use` re-export to the SDK's own `pub fn`.
- The listing is otherwise unchanged by this bead. `cargo public-api -p idiomatic-sh-ryo-sdk --all-features -ss` diffs against edges/sdk/api.txt with only that line changed. `metered` adds no public item.
- `cargo tree -p idiomatic-sh-ryo-sdk -e normal | grep -c idiomatic-sh-profile-tools` prints 0. `cargo tree -p idiomatic-sh-ryo-sdk -e normal --features metered | grep -c idiomatic-sh-profile-tools` prints 1.
- `cargo test -p idiomatic-sh-ryo-sdk --features bench-hooks print_measurement_prints_no_meter_line_with_all_off`: stderr holds build 139's four line kinds and no line starting `METER`.
- `cargo test -p idiomatic-sh-ryo-sdk --features metered metered_lint_prints_a_meter_line_per_root_point`: after one `Linter::new` plus `lint`, one `query::run` and one `query::validate`, stderr holds `METER\tclock\tsdk.<point>` for the six SDK points.
- `cargo check -p idiomatic-sh-ryo-sdk` and `cargo check -p idiomatic-sh-ryo-sdk --features metered` both pass, which shows the composition type-checks with both kits.
- `tm check` over `crates/ryo/crates/edges/idiomatic-sh-ryo-sdk` reports 0 violations of `instruments-composed-at-edge`. The SDK is an edge, so real tool types are allowed here, and only in `src/domain/wiring/types.rs` and `composition.rs`. `service-takes-instruments` and `no-local-timing` do not apply: the SDK is not an engine crate and has no `<Concept>Service`.
- The `nm` check of gate G4 (bead .23) passes on `vec`, `vec_ts` and `vec_rust`, which link the SDK without `metered`.

## Not checked
- UNRESOLVED: publishing. The SDK is `publish = true` (TIP Cargo.toml:8). An optional dependency on `idiomatic-sh-profile-tools` (`publish = false`, a path package) blocks `cargo publish` of the SDK, because cargo strips only path-only dev-dependencies. Options:
  - (a) version and publish profile_tools (distribution is last; the owner makes accounts);
  - (b) put the real-kit composition in the images package and give the SDK a hidden metered constructor, which breaks the owner's "extremely limit the methods";
  - (c) keep `metered` out of the published manifest.
  My pick is (a), when distribution comes.
- Whether one process-wide table inside profile_tools (needed because `print_measurement` takes no argument, as build 139's does) is acceptable under "children are DI'd through parents". The kit is still injected everywhere. Only the tools' storage is global, as build 139's `MEASURED` is.
- The marker types' `type Instruments` slot assumes the other beads add it to `ScanEnv`, `CrossFileEnv`, `LoadEnv`, `LowerEnv`, `SyntaxEnv`, `CheckEnv` and `BindEnv`, or take the kit as a `new` argument instead. Either fits this composition. I did not reconcile with beads .1-.17.
