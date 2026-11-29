# ryo-fmx3.1.13.23.4.166.9: application/screen

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Before a file's rules run, decides for each one whether it can find anything in that file: no (skip it), maybe (run it), only through inputs carried from other files, or "exactly these nodes" (no run needed) (summary.md "What it does").
INJECTED TODAY: nothing. `pub fn ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl::new() -> Self` (api.txt:116) and `pub fn ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl::new() -> Self` (api.txt:119). The fifteen crate-private concept services (sheet 5x) are unit services called statically; relations' `Description::class_of` is called statically (api.txt:132).

Build 139 has no ledger site in the screen; its own phase clock (`phase(..)` under `pair-diagnostics` + `VEC_PAY_PREP`) names the prepare phases, and those are the starting list of points.

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `prepare_screens`, whole call | crates/ryo/crates/executor/src/check_session/pairs.rs:437 (`Retained::merged`), :471 (`Checks::from_roots`) | worker x language | point | `screen.prepare_screens` | in: rules handed; out: rules with a screen | L7, L22 |
| prepare phase "live" (live roots) | crates/ryo/crates/executor/src/pair_summary.rs:1827 | worker x language | point | `screen.prepare.live` | in: target steps | L22 |
| prepare phase "proof" (exact certificates) | crates/ryo/crates/executor/src/pair_summary.rs:1830 (`exact::prepare`), :1834 | worker x language | point | `screen.prepare.proof` | out: certified roots | L22 |
| prepare phase "rows-and-skips" | crates/ryo/crates/executor/src/pair_summary.rs:1875 | worker x language | point | `screen.prepare.rows_and_skips` | out: roots pushed | L22 |
| prepare phase "roots" (precheck schedule) | crates/ryo/crates/executor/src/pair_summary.rs:1768, :1769 | worker x language | point | `screen.prepare.roots` | none | L22 |
| prepare phase "arrange": cost order, then `paths::compile` | crates/ryo/crates/executor/src/pair_summary.rs:1770 (`cost::arrange`, crates/ryo/crates/executor/src/pair_summary/cost.rs:207), :1775, :1776 | worker x language | inject (swappable) | `screen.prepare.arrange`; trait `Price` (domain/price/interface.rs) | none | L22 (cost order) |
| clause binding (`BoundSummary::bind`, words interned) | crates/ryo/crates/executor/src/check_session.rs:966, crates/ryo/crates/executor/src/pair_skip.rs:316 | rule x worker | point | `screen.prepare.bind_clauses` | in: rules bound | L7 |
| atom binding (`Atoms::bind`) | crates/ryo/crates/executor/src/check_session/pairs.rs:472, crates/ryo/crates/executor/src/check_session/pairs/atoms.rs:22 | worker x language | point | `screen.prepare.bind_atoms` | none | L7 |
| engine-relation skip (`Description::class_of`) | crates/ryo/crates/executor/src/check_session/pairs.rs:87 (inside the loop at :82) | relation (element of the plan's bases) | none: per-element | the prepare_screens point covers it | - | - |
| step compiler (`Builder::step`, domains, needs) | crates/ryo/crates/executor/src/pair_summary.rs:1335, :305 | plan step / domain id | none: per-element | covered by `screen.prepare.live` | - | - |
| contents pass (`FileSummary::excludes`) | crates/ryo/crates/executor/src/check_session.rs:1175, crates/ryo/crates/executor/src/pair_skip.rs:446 | file | inject (swappable) | `screen.screen.contents`; trait `Clauses` (domain/clauses/interface.rs) | in: rules screened; out: rules left `Run` | L20 |
| clause projection fill (`Projection::populate`) | crates/ryo/crates/executor/src/pair_skip.rs:381 | file | point | `screen.contents.populate` | none | L20 |
| checks pass (`Checks::exclude`) | crates/ryo/crates/executor/src/check_session.rs:1286, crates/ryo/crates/executor/src/check_session/pairs.rs:168 | file | inject (swappable) | `screen.screen.checks`; trait `WitnessRun` (domain/witness_run/interface.rs) | in: rules not skipped by contents; out: rules left `Run` | L20, L22 |
| row guards (`any_symbol` over a filled column) | crates/ryo/crates/executor/src/check_session/pairs.rs:228, :246 | file (loop over guards; the column scan inside is per word) | point | `screen.checks.row_guards` | in: guards tried | L22 |
| witness evaluation (`selected_columns`, `evaluate`) | crates/ryo/crates/executor/src/check_session/pairs.rs:262, crates/ryo/crates/executor/src/pair_checks.rs:1183, :1212 | file | point | `screen.checks.witness` | out: roots still alive | L21, L22 |
| exact roots and locations | crates/ryo/crates/executor/src/check_session/pairs.rs:302, :312, :371 | file | point | `screen.checks.exact` | out: rules `Answered` | L22 |
| one witness test (`File::pass`, `pass_miss`) | crates/ryo/crates/executor/src/pair_checks.rs:444, :485 | witness id per file | none: per-element | - | - | - |
| node-set evaluation (`nodes_miss`, six domain families) | crates/ryo/crates/executor/src/pair_checks.rs:654 | node set | none: per-element | - | - | - |
| regex and glob tests (`Matcher::is_match`) | crates/ryo/crates/executor/src/pair_summary/regexes.rs:22 | word | none: per-token | - | - | - |
| distinct-word scan (`FileSymbols::any`) | crates/ryo/crates/executor/src/pair_checks.rs:60 | word | none: per-token | - | - | - |
| per-family test counters (`Meter`, `Sample`, PAY lines) | crates/ryo/crates/executor/src/pair_summary/cost.rs:266, crates/ryo/crates/executor/src/pair_checks.rs:1241 | witness test per element | none: per-element | - (removed; measured out of process by crate) | - | - |

## Constructors after
```
pub struct ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<P, I>  [changed: PROFILING-DI 29 Nov: holds the injected cost order and the instruments (form A, two collaborators); was `PrepareScreensUseCaseImpl` (no parameter)]
pub fn ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl::new(P, I) -> Self where P: ryo_screen::domain::price::interface::Price, I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: the cost order (build 139's `cost::arrange`) is swappable and the kit is injected; it builds its crate-private services (screening, summarize, atoms, filters, selections, witness_program, optimize, projections, predicates, guards, certify) from clones of the kit; was `new() -> Self`]
impl<P: ryo_screen::domain::price::interface::Price, I: ryo_measure::Instruments> ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase for ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<P, I>  [changed: PROFILING-DI 29 Nov: over its two collaborators]
pub struct ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<C, W, I>  [changed: PROFILING-DI 29 Nov: holds the two passes and the instruments (form A, three collaborators); was `ScreenUseCaseImpl` (no parameter)]
pub fn ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl::new(C, W, I) -> Self where C: ryo_screen::domain::clauses::interface::Clauses, W: ryo_screen::domain::witness_run::interface::WitnessRun, I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: `ScreenPass::Contents` calls `C::contents`, `ScreenPass::Checks` calls `W::checks`; mechanisms unchanged (M15); was `new() -> Self`]
impl<C: ryo_screen::domain::clauses::interface::Clauses, W: ryo_screen::domain::witness_run::interface::WitnessRun, I: ryo_measure::Instruments> ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase for ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<C, W, I>  [changed: PROFILING-DI 29 Nov]
pub struct ryo_screen::domain::price::service::PriceService<I>  [new: PROFILING-DI 29 Nov: was crate-private and stateless]
pub fn ryo_screen::domain::price::service::PriceService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
pub struct ryo_screen::domain::clauses::service::ClausesService<I>  [new: PROFILING-DI 29 Nov: was crate-private and stateless]
pub fn ryo_screen::domain::clauses::service::ClausesService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
pub struct ryo_screen::domain::witness_run::service::WitnessRunService<I>  [new: PROFILING-DI 29 Nov: was crate-private and stateless]
pub fn ryo_screen::domain::witness_run::service::WitnessRunService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
```
Crate-private, not on the listing (rule `service-takes-instruments`): `ScreeningService`, `SummarizeService`, `AtomsService`,
`FiltersService`, `SelectionsService`, `WitnessProgramService`, `OptimizeService`, `ProjectionsService`, `PredicatesService`,
`GuardsService`, `CertifyService`, `EvaluateService` each gain `pub(crate) fn new(I) -> Self where I: ryo_measure::Instruments`,
built by the use case's `new` from a clone of the kit it was handed (never a kit of their own).  [superseded: RECHECK-SHARED 29 Nov: PATTERN.md section 9 rule 1: a service keeps the kit and "hands a clone to nothing it builds"; these crate-private services take no kit, and the points are entered by the holder that calls them (the crate's api.txt and sheet say so)]

## Traits added
```
pub trait ryo_screen::domain::price::interface::Price: Send + Sync  [new: PROFILING-DI 29 Nov: the screens' cost order, swappable; CROSSED: per worker per language (once per prepare_screens)]
pub fn ryo_screen::domain::price::interface::Price::arrange(&self, &mut ryo_screen::WitnessProgram)  [new: PROFILING-DI 29 Nov: build 139's `cost::arrange(p, omitted())` with the fixed omitted families (`VEC_PAIR_OMIT` goes); CROSSED: per worker per language]
pub struct ryo_screen::WitnessProgram  [new: PROFILING-DI 29 Nov: opaque (private fields), build 139's `pair_summary::Program`, named only so `Price` can be implemented and swapped]
pub trait ryo_screen::domain::clauses::interface::Clauses: Send + Sync  [new: PROFILING-DI 29 Nov: the contents pass, swappable; CROSSED: per file]
pub fn ryo_screen::domain::clauses::interface::Clauses::contents<F: ryo_screen::ScreenFile>(&self, &ryo_screen::Screens, &[ryo_operators::RuleOrdinal], &F, &mut ryo_screen::ScreenScratch, &mut [ryo_screen::Verdict])  [new: PROFILING-DI 29 Nov: build 139's `FileSummary::excludes` per rule (check_session.rs:1174-1199); reads no fact; CROSSED: per file]
pub trait ryo_screen::domain::witness_run::interface::WitnessRun: Send + Sync  [new: PROFILING-DI 29 Nov: the checks pass, swappable; CROSSED: per file]
pub fn ryo_screen::domain::witness_run::interface::WitnessRun::checks<F: ryo_screen::ScreenFile>(&self, &ryo_screen::Screens, &[ryo_operators::RuleOrdinal], &F, &mut ryo_screen::ScreenScratch, &mut [ryo_screen::Verdict])  [new: PROFILING-DI 29 Nov: build 139's `Checks::exclude` then `exact_roots`/`exact_locations` (check_session.rs:1286-1305); CROSSED: per file]
```

## Composition (the edge)
```rust
// product and every gate image
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let prepare_screens = PrepareScreensUseCaseImpl::new(PriceService::new(instruments.clone()), instruments.clone());
let screen = ScreenUseCaseImpl::new(ClausesService::new(instruments.clone()), WitnessRunService::new(instruments.clone()), instruments.clone());

// *_metered images (the real kit from tools/profile_tools)
let instruments = profile_tools::Kit::all_on();
let prepare_screens = PrepareScreensUseCaseImpl::new(PriceService::new(instruments.clone()), instruments.clone());
let screen = ScreenUseCaseImpl::new(ClausesService::new(instruments.clone()), WitnessRunService::new(instruments.clone()), instruments.clone());
```
Both are handed to execute (`ScanEnv::PrepareScreens`; `screen` goes into execute's `ScreeningPassService`, bead .10).

## Points (the crate's point type, api.txt form)
```
pub enum ryo_screen::ScreenPoint  -- SURFACE private: no use case names it; src/domain/screening/types.rs  [new: PROFILING-DI 29 Nov]
pub enum ryo_screen::ScreenPoint::PrepareScreens  -- with its ScreenPoint: "screen.prepare_screens"  [new]
pub enum ryo_screen::ScreenPoint::PrepareLive  -- "screen.prepare.live" (build 139's phase "live")  [new]
pub enum ryo_screen::ScreenPoint::PrepareProof  -- "screen.prepare.proof" (phase "proof")  [new]
pub enum ryo_screen::ScreenPoint::PrepareRowsAndSkips  -- "screen.prepare.rows_and_skips" (phase "rows-and-skips")  [new]
pub enum ryo_screen::ScreenPoint::PrepareRoots  -- "screen.prepare.roots" (phase "roots")  [new]
pub enum ryo_screen::ScreenPoint::PrepareArrange  -- "screen.prepare.arrange" (phase "arrange")  [new]
pub enum ryo_screen::ScreenPoint::PrepareBindClauses  -- "screen.prepare.bind_clauses"  [new]
pub enum ryo_screen::ScreenPoint::PrepareBindAtoms  -- "screen.prepare.bind_atoms"  [new]
pub enum ryo_screen::ScreenPoint::ScreenContents  -- "screen.screen.contents"  [new]
pub enum ryo_screen::ScreenPoint::ContentsPopulate  -- "screen.contents.populate"  [new]
pub enum ryo_screen::ScreenPoint::ScreenChecks  -- "screen.screen.checks"  [new]
pub enum ryo_screen::ScreenPoint::ChecksRowGuards  -- "screen.checks.row_guards"  [new]
pub enum ryo_screen::ScreenPoint::ChecksWitness  -- "screen.checks.witness"  [new]
pub enum ryo_screen::ScreenPoint::ChecksExact  -- "screen.checks.exact"  [new]
impl core::convert::From<ryo_screen::ScreenPoint> for ryo_measure::MeterPoint  -- SURFACE private: the one place a point becomes its stable name  [new]
```
Every point's name starts `screen.`; no name holds a language, relation or rule word (leaks.py).

## Landing-gate lines
- `screen.screen.contents`, `screen.contents.populate` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- The two injected per-file seams (`Clauses::contents`, `WitnessRun::checks`, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- The prepare points and `Price::arrange` are once per worker per language, not per step: held by the crate's own G1 row (the `PRICE_BY_CRATE` line of brief.md).

## Removed profiling code
- Feature `pair-diagnostics` (build 139: crates/ryo/crates/executor/Cargo.toml:50) and the env switches `VEC_PAIR_METER`, `VEC_PAIR_TRACE`, `VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP`: moves.tsv row 3 (the screen's Cargo.toml keeps them), sheet.md:645-647 ("Diagnostics ... move with the code as a feature of this crate"), brief.md:74 (`cargo build -p idiomatic-sh-ryo-screen --features pair-diagnostics exits 0`). Engine crates have no feature flags (B 2).
- `cost::Meter`, `Sample`, `Meter::new`, `Meter::report` (PAY lines) and the `#[cfg(feature = "pair-diagnostics")] omitted()` reading `VEC_PAIR_OMIT`/`VEC_PAIR_FULL` (crates/ryo/crates/executor/src/pair_summary/cost.rs:243-323): moves.tsv row 44 and sheet.md:472 carry `Meter` into `price/service.rs`; it goes. The PAY counts are per witness test per element, so they become out-of-process measures by crate, never points.
- `const PROFILE: bool` on `File` and `Program::evaluate` and its dispatch (crates/ryo/crates/executor/src/pair_checks.rs:349, :1205-1212, :1229-1247, :1309-1320) and `Program.meter` (crates/ryo/crates/executor/src/pair_summary.rs:111): one evaluator, measured at `screen.checks.witness`.
- The `phase` closure and its clock (crates/ryo/crates/executor/src/pair_summary.rs:1711-1720, `prepare_roots(.., phase)` at :1793) and the `VEC_PAIR_TRACE` dump (:1876-1881): replaced by the `screen.prepare.*` points through the kit.
- sheet.md:589 cites `VEC_PAIR_FULL` as the only switch: no switch remains (forcing every verdict to `Run` is the contract test of section 6).
- No `Profile`, ledger, attribute, `Timed` wrapper or Env Profile slot is on this crate's pages (api.txt:132 says screen never called `Profile`).

## Done when
- IMPORTS gains `measure` (9 crates): `cargo tree -p idiomatic-sh-ryo-screen -e normal --depth 1 --prefix none | sort -u` lists the 8 crates of brief.md 3 plus `idiomatic-sh-ryo-measure`, and regex, smallvec, rustc-hash, bumpalo; no `profile_tools`, no `cpu-time`.
- `git grep -n -E 'pair-diagnostics|VEC_PAIR|VEC_PAY|thread_cpu|cpu_time|Instant::now|const PROFILE|Meter\b' -- crates/ryo/crates/application/idiomatic-sh-ryo-screen` prints nothing.
- `cargo test -p idiomatic-sh-ryo-screen --features fixtures` passes, including `every_screen_point_is_entered_and_left`: both use cases over the three-rule fixture `Programs` with measure's recording fixture kit; every `ScreenPoint` entered once or more and every `enter` left.
- The listing check: the built crate's public API equals api.txt with the lines of "Constructors after" and "Traits added".
- Tastemaker (`tm check crates/application/idiomatic-sh-ryo-screen` with the tree-built tm) exits 0 with the rules that hold this crate: `service-takes-instruments` (the three public and twelve crate-private services), `instruments-composed-at-edge` (no real tool named here), `no-local-timing` (no clock, counter, span or profiler call outside the kit).
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo` (they compose `AllOff`).
- `PRICE_BY_CRATE=1` price-root-split for fastapi and dagster: the `ryo_screen` row within +0.2% of build 139 with AllOff, and pair counts equal build 139's (landing-gate step 4).

## Not checked
- The `Instruments` call names (`enter`, `leave(start, rows_in, rows_out)`), `Kit::all_off`, `AllOff`, `MeterPoint` are taken from BRIEF.md's AMENDMENT; domain/measure/api.txt (read 15:13) still lists the earlier `Meter` form. `profile_tools::Kit::all_on` is the BRIEF's name for the real kit; tools/profile_tools has no listing yet.
- Whether `service-takes-instruments` accepts crate-private services built inside the use case's `new` from the handed kit (read here as "never built inside the crate" applying to the kit, not to the services).
- `WitnessProgram` becomes a public opaque type only so `Price` can be swapped; the review may prefer to keep `Price` crate-private and swap the whole `PrepareScreensUseCase` instead.
- No point's cost is measured; the landing-gate lines are bars, not results.
- The screen's pages (moves.tsv 3 and 44, sheet 645-647, brief 74) still carry `pair-diagnostics` and `Meter`; this file does not edit them.
