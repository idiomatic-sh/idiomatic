# ryo-fmx3.1.13.23.4.166.21: edges/cli
OWNS: the `ryo` program: it turns one command line (`ryo query run ...`) into one call of a use case, prints the answer in the chosen format, and exits with the right code.
INJECTED TODAY: nothing. The command line is an edge, and it composes its own use cases (the two edges share nothing). `ryo_cli::resources::run(RootPath, WorkerCount) -> ExitCode` (edges/cli/api.txt:51) is the one entry. The two commands compose per run (api.txt:78-103; sheet 5r):
- `query run`: `RowsUseCaseImpl::new(RowsPorts { lint: LintPorts<CliLint>, memory: Arc::new(sysinfo(budget)) })`, with `WorkersToStartUseCaseImpl`, `LoadService::new(parse, lower)`, `SyntaxService::new(OperatorCatalogService::new())`, `Stores::new()`, `BindService`, `PrepareScreensUseCaseImpl::new()`, `LocateService::default()`, `SpreadUseCaseImpl::new(..)` and `CliRefusal`;
- `query validate`: `ValidateUseCaseImpl::new(ValidatePorts { .. })`.

## Parts (one row each; every candidate considered, including the ones that stay private)
TIP paths are under `crates/ryo/cli/`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| one run of `ryo` (root point) | crates/ryo/cli/src/resources.rs:87 (`run`); :100 (`run_from`) | run | point | `cli.run` (`CliPoint::Run`) | - | - |
| parse the command line (start-up, P4) | crates/ryo/cli/src/resources.rs:108 (`try_get_matches_from`) | run | point | `cli.parse` (`CliPoint::Parse`) | - | - |
| `query run` (root point) | crates/ryo/cli/src/resources/query/run/command.rs:66 | run | point | `cli.query.run` (`CliPoint::QueryRun`) | in: queries; out: rows shown | L45 |
| `query run`'s composition | crates/ryo/cli/src/resources/query/run/command.rs:50 (today `ryo_sdk::query::run`; after, the command composes `RowsUseCaseImpl` itself) | run | point | `cli.query.run.compose` (`CliPoint::QueryRunCompose`) | - | - |
| render the table (`rendering::write`) | crates/ryo/cli/src/resources/query/run/rendering.rs:33 | run | point | `cli.query.run.render` (`CliPoint::QueryRunRender`) | in: rows shown | - |
| one cell rendered | crates/ryo/cli/src/resources/query/run/rendering.rs:18 (`cell`) | per cell | none: per-cell | - | - | - |
| `query validate` (root point) | crates/ryo/cli/src/resources/query/validate/command.rs:35 | run | point | `cli.query.validate` (`CliPoint::QueryValidate`) | - | - |
| `query validate`'s composition | crates/ryo/cli/src/resources/query/validate/composition.rs:22 (`build`) | run | point | `cli.query.validate.compose` (`CliPoint::QueryValidateCompose`) | - | - |
| the kit the command line composes | crates/ryo/cli/Cargo.toml:82 (`[features]`: no measurement switch today) | process | inject (swappable) | `ryo_measure::Instruments`, alias `ActiveInstruments` | - | L18 |
| `--timings` tree (the user's own timing view, a tracing subscriber) | crates/ryo/cli/src/timings.rs:71 (`install`); crates/ryo/cli/src/resources.rs:105 (`Instant::now`), :116 | run | inject (swappable) | stays the command line's own feature, as build 139 has it (an edge, outside `no-local-timing`); the kit's trace tool is a second way to the same spans | - | - |
| the global allocator | crates/ryo/cli/src/main.rs:22 (`tikv_jemallocator`) | process | inject (swappable) | the binary picks it (perf row 37); a metered `ryo` wraps it in profile_tools' counting allocator (bead .23) | - | L35 |

## Constructors after
The public surface does not change: `pub fn ryo_cli::resources::run(ryo_language::RootPath, ryo_scheduler::WorkerCount) -> std::process::ExitCode` (api.txt:51) and `pub fn ryo_cli::resources::command() -> clap::Command` (api.txt:50) keep their text. The kit is chosen by the feature `metered`, never by an argument. Changed lines, all private compositions:
```
pub fn ryo_cli::resources::run(ryo_language::RootPath, ryo_scheduler::WorkerCount) -> std::process::ExitCode  [changed: PROFILING-DI 29 Nov: text unchanged; builds the one kit (`active_instruments()`), enters `cli.run` and `cli.parse`, puts the kit in the private `Edge` (so each command composes with `edge.instruments.clone()`), and with `metered` writes `instruments.lines()` to stderr before it returns the exit code]
pub(crate) struct ryo_cli::edge::Edge { .., pub(crate) instruments: ActiveInstruments }  [changed: PROFILING-DI 29 Nov: + the kit; private (SURFACE: Edge is a helper)]
pub(crate) fn ryo_cli::resources::query::run::command::run(RunArguments, &Edge) -> Outcome  [changed: PROFILING-DI 29 Nov: composes `RowsUseCaseImpl::new(RowsPorts { lint: LintPorts { .., instruments: edge.instruments.clone() }, memory })` with `edge.instruments.clone()` in every service `new`; enters `cli.query.run`, `cli.query.run.compose`, `cli.query.run.render`]
pub(crate) fn ryo_cli::resources::query::validate::command::run(ValidateArguments, &Edge) -> Outcome  [changed: PROFILING-DI 29 Nov: composes `ValidateUseCaseImpl::new(ValidatePorts { .., instruments: edge.instruments.clone() })`; enters `cli.query.validate`, `cli.query.validate.compose`]
```

## Traits added
None. The command line's marker type `CliLint` (and its other environment markers) gains `type Instruments = ActiveInstruments`, as the SDK's do (bead .20).

## Composition (the edge)
```rust
// src/edge/types.rs (the command line's wiring types): the one place it names the kit's type
#[cfg(not(feature = "metered"))]
pub(crate) type ActiveInstruments = ryo_measure::AllOff;
#[cfg(feature = "metered")]
pub(crate) type ActiveInstruments = profile_tools::instruments::types::MeteredKit;

// the one factory-naming file (factory-calls):
#[cfg(not(feature = "metered"))]
fn active_instruments() -> ActiveInstruments { ryo_measure::Kit::all_off() }
#[cfg(feature = "metered")]
fn active_instruments() -> ActiveInstruments { profile_tools::instruments::factory::metered() }

// query validate
let validate = ValidateUseCaseImpl::new(ValidatePorts { check: .., judge: .., language: .., instruments: edge.instruments.clone() });
// query run
let rows = RowsUseCaseImpl::new(RowsPorts { lint: LintPorts { /* sheet 5r */, instruments: edge.instruments.clone() }, memory: Arc::new(sysinfo(budget)) });
```
`Cargo.toml` changes:
- `[features] metered = ["dep:profile_tools"]`.
- `profile_tools = { package = "idiomatic-sh-profile-tools", path = "../../../tools/profile_tools", optional = true }`.
- The release `ryo` and `cargo install` never enable `metered`. Only `benchmark-collector profile image:ryo` builds the metered `ryo` (bead .23).

## Points (the crate's point type, api.txt form)
Private: the command line's listing holds only `run`, `command` and the two test-support functions.
```
pub(crate) enum ryo_cli::edge::types::CliPoint  [new: PROFILING-DI 29 Nov: the command line's points]
pub(crate) enum ryo_cli::edge::types::CliPoint::Run  [new: PROFILING-DI 29 Nov: "cli.run"]
pub(crate) enum ryo_cli::edge::types::CliPoint::Parse  [new: PROFILING-DI 29 Nov: "cli.parse"]
pub(crate) enum ryo_cli::edge::types::CliPoint::QueryRun  [new: PROFILING-DI 29 Nov: "cli.query.run"]
pub(crate) enum ryo_cli::edge::types::CliPoint::QueryRunCompose  [new: PROFILING-DI 29 Nov: "cli.query.run.compose"]
pub(crate) enum ryo_cli::edge::types::CliPoint::QueryRunRender  [new: PROFILING-DI 29 Nov: "cli.query.run.render"]
pub(crate) enum ryo_cli::edge::types::CliPoint::QueryValidate  [new: PROFILING-DI 29 Nov: "cli.query.validate"]
pub(crate) enum ryo_cli::edge::types::CliPoint::QueryValidateCompose  [new: PROFILING-DI 29 Nov: "cli.query.validate.compose"]
impl core::convert::From<ryo_cli::edge::types::CliPoint> for ryo_measure::PointName  [new: PROFILING-DI 29 Nov: a const match]
```
Outcomes at `cli.run`: the `Outcome` (`success`, `failure`, `error`) the run exits with.

## Landing-gate lines
None. Every point is crossed once per run. Start-up for Python, TypeScript and Rust (`window-nine.sh`) holds at build 139 or better beyond noise with AllOff (the cli brief's gate cells, unchanged).

## Removed profiling code
- api.txt:36 and :85-86: the load "took operators' `ProfileService::new()` until PROFILING 29 Nov (O2: dropped)", and `LoadService::new(E::Parse, E::Lower, E::Profile)`. `E::Profile` is gone, and the load takes the kit as programs' bead writes it.
- brief.md:13 (REVIEW line): "`LoadService::new(parse, lower, ProfileService::new())`" becomes `LoadService::new(parse, lower, ..)` with the kit.
- api.txt:102: "(PROFILING 29 Nov, O2: no `ProfileService` any more)". It stays true and is joined by `instruments.clone()`.
- Design A (profiling.md 6.2, row edges/cli): "entries: each command's run (root spans)", "`metered_composition_type_checks`", and the `Wrap<T>` alias. These are replaced by `CliPoint` and `ActiveInstruments`. The design-A bench "one bench per command (decision O4)" is not restored: the owner removed the `commands` bench (cli spec 0.13.0, "owner, option 1"), and the cli brief's DO NOT forbids restoring it. The metered `ryo` under the collector stands in for it.

## Done when
- `cargo public-api -p idiomatic-sh-ryo --all-features -ss` equals edges/cli/api.txt (no public line changed by this bead).
- `cargo tree -p idiomatic-sh-ryo -e normal | grep -c idiomatic-sh-profile-tools` prints 0. With `--features metered` it prints 1.
- `cargo check -p idiomatic-sh-ryo` and `cargo check -p idiomatic-sh-ryo --features metered` both pass.
- `cargo test -p idiomatic-sh-ryo` passes as drafted, including the 45 frozen `query run` answers. Their stdout and stderr are unchanged (AllOff writes nothing).
- `cargo test -p idiomatic-sh-ryo --features metered metered_ryo_prints_a_meter_line_per_point`: `ryo query validate --text ..` and `ryo query run ..` on a two-file fixture write `METER\tclock\tcli.<point>` for each of the seven points, after the answer.
- `nm --defined-only <release ryo> | grep -cE 'profile_tools|ThreadClock|CountingAllocations|RowCounts|TracingTrace|CallgrindInstructions|PerfSamples|HeapSnapshots|HardwareCounters'` prints 0. This is gate G4 on the release `ryo` (bead .23).
- `tm check` over `crates/ryo/crates/edges/idiomatic-sh-ryo` reports 0 violations of `instruments-composed-at-edge`: real tool types are named only in the wiring types and the factory-naming file. `service-takes-instruments` and `no-local-timing` do not apply, because the command line is an edge. `--timings` stays its own.

## Not checked
- The same publishing problem as the SDK. The command line is published (`cargo install`), and an optional path dependency on unpublished `profile_tools` blocks `cargo publish` (bead .20, "Not checked").
- Whether `--timings` should be rebuilt over the kit's trace tool. That is left as build 139 has it: move, don't redesign.
- The private paths `ryo_cli::edge::types` and `ryo_cli::edge::Edge.instruments` are my placement. The cli sheet's 5t file list may want a different file for the wiring types.
