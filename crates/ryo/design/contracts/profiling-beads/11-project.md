# ryo-fmx3.1.13.23.4.166.11: application/project (package idiomatic-sh-ryo-cross_file, library ryo_cross_file)

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: It owns the cross-file phase of a lint call: the rules that look across files (summary.md "What it does").
INJECTED TODAY: `CrossFileUseCaseImpl::new(std::sync::Arc<dyn ryo_language::LanguagePort>, std::sync::Arc<dyn ryo_scheduler::SchedulerPort>, E::Stores, E::Locate)` (api.txt:98), form B over `CrossFileEnv` (api.txt:102): `CrossFileEnv::Stores: ryo_table::StoreFactory + Send` (api.txt:103), `CrossFileEnv::Locate: ryo_tree::Locate` (api.txt:104); `ProjectPopulationUseCaseImpl::new(std::sync::Arc<dyn ryo_language::LanguagePort>, F) where F: ryo_table::StoreFactory + Send` (api.txt:106); `ReceiveUseCaseImpl::new()` (api.txt:109), nothing. `CrossFileEnv::Profile` and the population's `P: Profile` are already struck (api.txt:144, :106). Crate-private concepts (`population`, `carry`, `joined`, `last_reader`, `repeats`, `evaluate`, `spread`; sheet 5u and REVIEW D4) are unit services called statically; relations' `Description::needs_notes` is called statically (api.txt:130).

Build 139's ledger sites that move here are the starting list: `collect-files`, `collect-entries`, `collect-observe`,
`collect-numbers`, `collect-provider` (check_session/project.rs:423-569); `closed-prepare-populations`, `closed-deliver`,
`closed-number`, `closed-execute`, `closed-locate`, `closed-release` (replay/batch.rs:676-871); `closed-deliver`,
`closed-execute` per job (replay/closed_workers.rs:275-298); `ids-bind-tables` (hosted.rs:163-166); `cover-setup`,
`memo-hit`/`memo-miss`, `cover-frame`, `cover-publish` (finish/session.rs:44-275).

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `project_population`, whole (build 139's `closed-prepare-populations`) | crates/ryo/crates/executor/src/check_session/project.rs:403, crates/ryo/crates/executor/src/check_session/replay/batch.rs:677-755 | project x call | point | `cross_file.project_population` | out: populations built | - |
| the request's files (`collect-files`) | crates/ryo/crates/executor/src/check_session/project.rs:423-440 | project | point | `cross_file.population.files` | out: files | - |
| the language's project entries (`collect-entries`) | crates/ryo/crates/executor/src/check_session/project.rs:442-463 | project | point | `cross_file.population.entries` | out: entries | - |
| entries observed on disk (`collect-observe`) | crates/ryo/crates/executor/src/check_session/project.rs:465-479 | project | point | `cross_file.population.observe` | out: entries observed | - |
| file numbering (`collect-numbers`) | crates/ryo/crates/executor/src/check_session/project.rs:481-497 | project | point | `cross_file.population.numbers` | out: file numbers | - |
| the provider's project answer written (`collect-provider`) | crates/ryo/crates/executor/src/check_session/project.rs:499-569 | project | point | `cross_file.population.provider` | out: rows written (build 139 wrote 0) | - |
| relations split by notes (`Description::needs_notes`) | crates/ryo/crates/executor/src/check_session/project.rs:62 | relation | none: per-element | covered by `cross_file.project_population` | - | - |
| provider cells decoded into the population | crates/ryo/crates/executor/src/check_session/project.rs:533-536 | cell | none: per-cell | - | - | - |
| the population read for one file (`ProjectTables::file_tables`: `read_file`, `slice`) | crates/ryo/crates/executor/src/check_session/project.rs:196, :159 | file | point | `cross_file.population.file_tables` | out: rows lent | L39 |
| `receive`: one file's hand-over packed (`carry`) | crates/ryo/crates/executor/src/check_session/frontier.rs:304 | file | point | `cross_file.receive` | in: rows handed over | L33 (store's), L39 |
| `cross_file`, whole (`finish_projects`, build 139's scope "closed") | crates/ryo/crates/executor/src/check_session/replay/batch.rs:664, :676 | call | point | `cross_file.cross_file` | out: answer rows | L44 |
| the workers' hand-overs joined in file order | crates/ryo/crates/executor/src/check_session/frontier.rs:498 | call | point | `cross_file.carry.join` | in: blocks joined | L33 |
| last-reader counts over the call | crates/ryo/crates/executor/src/check_session/replay/readers.rs:39 | call | point | `cross_file.last_reader.count` | none | L15 (pattern), L35 |
| joined inputs delivered (`closed-deliver`) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:804-810, crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:45, :284-288 | rule x request | point | `cross_file.joined.inputs` | out: rows joined | L36 (plan's) |
| an equal rule over equal inputs answered once (`duplicate`, `Evaluated::find`) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:800, :818, crates/ryo/crates/executor/src/check_session/replay/readers.rs:262 | rule x request | point | `cross_file.repeats.prior` | out: 1 on a hit, 0 on a miss | - |
| inventory numbers (`closed-number`) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:821-824, crates/ryo/crates/executor/src/check_session/replay/readers.rs:128 | rule x request | point | `cross_file.joined.number` | none | - |
| one cross-file program evaluated (`closed-execute`, `execute_ids`) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:826-841, crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:294-298, crates/ryo/crates/executor/src/check_session/hosted.rs:136 | rule x request | point | `cross_file.evaluate.program` | out: rows emitted | L44 |
| hosted tables bound (`ids-bind-tables`) | crates/ryo/crates/executor/src/check_session/hosted.rs:163-166 | rule x request | point | `cross_file.evaluate.bind_hosted` | out: host rows | - |
| cover set-up (`cover-setup`) | crates/ryo/crates/executor/src/finish/session.rs:44-229 | rule x request | point | `cross_file.evaluate.setup` | none | - |
| node memo hit or miss (`memo-hit`/`memo-miss`, M17 seed) | crates/ryo/crates/executor/src/finish/session.rs:212-213 | plan node (step) | point | `cross_file.evaluate.memo_hit`, `cross_file.evaluate.memo_miss` | none | - |
| cover frame (`cover-frame`) | crates/ryo/crates/executor/src/finish/session.rs:231-250 | rule x request | point | `cross_file.evaluate.frame` | none | - |
| cover publish (`cover-publish`) | crates/ryo/crates/executor/src/finish/session.rs:252-275 | rule x request | point | `cross_file.evaluate.publish` | out: rows published | - |
| a report's rows located (`closed-locate`, `locate_closed`) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:848-851, crates/ryo/crates/executor/src/check_session.rs:284 | rule x request | point | `cross_file.locate` | in: rows located | - |
| one row located | inside crates/ryo/crates/executor/src/check_session.rs:284 | row | none: per-row | - | - | - |
| release after the last reader (`closed-release`) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:856-871, crates/ryo/crates/executor/src/check_session/replay/readers.rs:159 | request | point | `cross_file.last_reader.release` | none | L15 (pattern), L35 |
| spreading the call's work on workers (cohort rule, jobs) | crates/ryo/crates/executor/src/check_session/replay/batch.rs:766, crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:202, :312 | call | inject (swappable) | `cross_file.spread`; trait `Spread` (domain/spread/interface.rs) | in: jobs | L10, L11 |
| one cross-file job on a worker (build 139's per-job scope) | crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:275 | job | point | `cross_file.spread.job` | out: answer rows | L10 |
| keyed reads of joined blocks (`TableRead::matching`) | the store's (finish/population.rs:374-571 moved to outbound/store) | key set (rows inside) | none: per-row | - (the store's; measured by its own crate) | - | L13 |
| `Dictionary::share` (every word frozen for the closed workers, once per cross-file phase; symbols' locked spec) | crates/ryo/crates/executor/src/finish/population.rs:15 | cross-file phase | point | `cross_file.share` (`Share`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: words | L7 |
| `Locate::next_file` (per carried file located; tree's locked spec) | crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:11 | file | point | `cross_file.locate.next_file` (`LocateNextFile`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | - |

## Constructors after
```
pub fn ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::new(std::sync::Arc<dyn ryo_language::LanguagePort>, E::Stores, E::Locate, E::Spread, E::Instruments) -> Self where E: ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv  [changed: PROFILING-DI 29 Nov: + `E::Instruments` (the kit); the scheduler moves into the injected `E::Spread`, which owns the cohort rule (batch.rs:766) and the jobs (closed_workers.rs:202-331), so spreading can be swapped (levers L10, L11); it builds its crate-private services from clones of the kit; was `new(Arc<dyn LanguagePort>, Arc<dyn SchedulerPort>, E::Stores, E::Locate)`]
pub type ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: `AllOff` in the product and every gate image]
pub type ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv::Spread: ryo_cross_file::domain::spread::interface::Spread<<Self::Stores as ryo_table::StoreFactory>::Store>  [new: PROFILING-DI 29 Nov: the call's spreading, swappable]
pub struct ryo_cross_file::domain::spread::service::SpreadService<I>  [new: PROFILING-DI 29 Nov: was the crate-private `SpreadService` (REVIEW D4)]
pub fn ryo_cross_file::domain::spread::service::SpreadService::new(std::sync::Arc<dyn ryo_scheduler::SchedulerPort>, I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: the scheduler port, crossed per job batch, as before]
impl<S: ryo_table::Tables, I: ryo_measure::Instruments> ryo_cross_file::domain::spread::interface::Spread<S> for ryo_cross_file::domain::spread::service::SpreadService<I>  [new: PROFILING-DI 29 Nov]
pub struct ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl<F, I>  [changed: PROFILING-DI 29 Nov: + the kit; was `ProjectPopulationUseCaseImpl<F>`]
pub fn ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new(std::sync::Arc<dyn ryo_language::LanguagePort>, F, I) -> Self where F: ryo_table::StoreFactory + Send, I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: + `I` (the five `collect-*` stages and `file_tables` are its points); was `new(Arc<dyn LanguagePort>, F) -> Self where F: ryo_table::StoreFactory + Send`]
impl<S: ryo_table::Tables, F: ryo_table::StoreFactory<Store = S> + Send, I: ryo_measure::Instruments> ryo_cross_file::inbound::use_cases::project_population::interface::ProjectPopulationUseCase<S> for ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl<F, I>  [changed: PROFILING-DI 29 Nov]
pub struct ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<I>  [changed: PROFILING-DI 29 Nov: holds the kit; was `ReceiveUseCaseImpl` (nothing)]
pub fn ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new(I) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: was `new() -> Self`]
impl<S: ryo_table::Tables, I: ryo_measure::Instruments> ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase<S> for ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<I>  [changed: PROFILING-DI 29 Nov]
```
Crate-private, not on the listing (rule `service-takes-instruments`): `PopulationService`, `CarryService`, `JoinedService`,
`LastReaderService`, `RepeatsService`, `EvaluateService` each gain `pub(crate) fn new(I) -> Self where I:
ryo_measure::Instruments`, built by the owning use case's `new` from a clone of the kit it was handed.  [superseded: RECHECK-SHARED 29 Nov: PATTERN.md section 9 rule 1: a service keeps the kit and "hands a clone to nothing it builds"; these crate-private services take no kit, and the points are entered by the holder that calls them (the crate's api.txt and sheet say so)]

## Traits added
```
pub trait ryo_cross_file::domain::spread::interface::Spread<S: ryo_table::Tables>: Send + Sync  [new: PROFILING-DI 29 Nov: where the call's cross-file work runs: on the scheduler's workers for a large cohort (build 139: >= 128 works, > 1 group, batch.rs:766), else on one store; CROSSED: per call]
pub fn ryo_cross_file::domain::spread::interface::Spread::spread(&self, ryo_cross_file::CrossFileJobs<'_, S>) -> Result<ryo_cross_file::JobAnswers<S>, ryo_cross_file::CrossFileError>  [new: PROFILING-DI 29 Nov: each job opens its store from the injected factory with its `WorkerShare` and runs `Evaluate` (closed_workers.rs:202-331, moved); CROSSED: per call]
pub struct ryo_cross_file::CrossFileJobs<'r, S: ryo_table::Tables>  [new: PROFILING-DI 29 Nov: opaque (private fields): the call's grouped cross-file work, build 139's `groups` (batch.rs:680) with their joined inputs]
pub struct ryo_cross_file::JobAnswers<S: ryo_table::Tables>  [new: PROFILING-DI 29 Nov: opaque: the jobs' answers in work order, before `cross_file` locates them]
```

## Composition (the edge)
```rust
// product and every gate image
struct CrossFileWiring;
impl CrossFileEnv for CrossFileWiring {
    type Instruments = ryo_measure::AllOff; type Spread = SpreadService<ryo_measure::AllOff>;
    type Stores = ryo_store::Stores; type Locate = ryo_tree::LocateService;
}
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let cross_file = CrossFileUseCaseImpl::<CrossFileWiring>::new(
    language.clone(), stores.clone(), ryo_tree::LocateService::default(),  // [changed: RECHECK-SHARED 29 Nov: N49: `LocateService<I>::new(I)` takes the kit; the edges compose `LocateService::new(kit.clone())`]
    SpreadService::new(scheduler.clone(), instruments.clone()), instruments.clone());
let project_population = ProjectPopulationUseCaseImpl::new(language.clone(), stores.clone(), instruments.clone());
let receive = ReceiveUseCaseImpl::new(instruments.clone());

// *_metered images: the same lines with `type Instruments = profile_tools::AllOn` and
let instruments = profile_tools::Kit::all_on();
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_cross_file::CrossFilePoint  -- SURFACE private: no use case names it; src/inbound/use_cases/cross_file/types.rs  [new: PROFILING-DI 29 Nov]
pub enum ryo_cross_file::CrossFilePoint::ProjectPopulation  -- "cross_file.project_population"  [new]
pub enum ryo_cross_file::CrossFilePoint::PopulationFiles  -- "cross_file.population.files" (build 139's `collect-files`)  [new]
pub enum ryo_cross_file::CrossFilePoint::PopulationEntries  -- "cross_file.population.entries" (`collect-entries`)  [new]
pub enum ryo_cross_file::CrossFilePoint::PopulationObserve  -- "cross_file.population.observe" (`collect-observe`)  [new]
pub enum ryo_cross_file::CrossFilePoint::PopulationNumbers  -- "cross_file.population.numbers" (`collect-numbers`)  [new]
pub enum ryo_cross_file::CrossFilePoint::PopulationProvider  -- "cross_file.population.provider" (`collect-provider`)  [new]
pub enum ryo_cross_file::CrossFilePoint::PopulationFileTables  -- "cross_file.population.file_tables"  [new]
pub enum ryo_cross_file::CrossFilePoint::Receive  -- "cross_file.receive"  [new]
pub enum ryo_cross_file::CrossFilePoint::CrossFile  -- "cross_file.cross_file" (scope "closed")  [new]
pub enum ryo_cross_file::CrossFilePoint::CarryJoin  -- "cross_file.carry.join"  [new]
pub enum ryo_cross_file::CrossFilePoint::LastReaderCount  -- "cross_file.last_reader.count"  [new]
pub enum ryo_cross_file::CrossFilePoint::JoinedInputs  -- "cross_file.joined.inputs" (`closed-deliver`)  [new]
pub enum ryo_cross_file::CrossFilePoint::RepeatsPrior  -- "cross_file.repeats.prior"  [new]
pub enum ryo_cross_file::CrossFilePoint::JoinedNumber  -- "cross_file.joined.number" (`closed-number`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluateProgram  -- "cross_file.evaluate.program" (`closed-execute`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluateBindHosted  -- "cross_file.evaluate.bind_hosted" (`ids-bind-tables`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluateSetup  -- "cross_file.evaluate.setup" (`cover-setup`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluateMemoHit  -- "cross_file.evaluate.memo_hit" (`memo-hit`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluateMemoMiss  -- "cross_file.evaluate.memo_miss" (`memo-miss`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluateFrame  -- "cross_file.evaluate.frame" (`cover-frame`)  [new]
pub enum ryo_cross_file::CrossFilePoint::EvaluatePublish  -- "cross_file.evaluate.publish" (`cover-publish`)  [new]
pub enum ryo_cross_file::CrossFilePoint::Locate  -- "cross_file.locate" (`closed-locate`)  [new]
pub enum ryo_cross_file::CrossFilePoint::LastReaderRelease  -- "cross_file.last_reader.release" (`closed-release`)  [new]
pub enum ryo_cross_file::CrossFilePoint::Spread  -- "cross_file.spread"  [new]
pub enum ryo_cross_file::CrossFilePoint::SpreadJob  -- "cross_file.spread.job"  [new]
impl core::convert::From<ryo_cross_file::CrossFilePoint> for ryo_measure::MeterPoint  -- SURFACE private  [new]
```

## Landing-gate lines
- `cross_file.receive` and `cross_file.population.file_tables` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `cross_file.evaluate.memo_hit` and `cross_file.evaluate.memo_miss` (per plan node, the per-step class): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- The per-rule-per-request points (`cross_file.joined.*`, `cross_file.repeats.prior`, `cross_file.evaluate.*`, `cross_file.locate`, `cross_file.last_reader.release`) and `cross_file.spread.job`: +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- The injected `Spread::spread` seam (per call, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.

## Removed profiling code
- `CrossFileEnv::Profile` (api.txt:144): already struck, but its reason says the stages come from "the edge's `Timed<T>` around the injected collaborators"; under B they are this crate's own points through the kit. The tags of api.txt:98, :105-107 ("the injected step ledger", "PROFILING 29 Nov: O2") become the kit's lines above.
- `CrossFileAnswers.ledger` (PICKS 29 Nov pick 7, still in api.txt:89's tag and brief.md:2: "each cross-file worker's `Profile::flush` lines go back in `CrossFileAnswers.ledger`"): no ledger lines are returned; the METER rows are the kit's (`lines`), read by the edge.
- The DATAFLOW lines naming operators' `Profile` and `ProfileService`: api.txt:130-138, summary.md:3, brief.md:3, :5, :6, sheet.md:628-630 (5df "`CALLS` `Description` and `Profile`") and sheet.md:899 (`CrossFileEnv` with `Profile`, `ProjectPopulationUseCaseImpl<P: Profile>`).
- Build 139 sites not moved: every `finish::operators::{scope, enter, leave}` listed above (check_session/project.rs:423-569, replay/batch.rs:676-871, replay/closed_workers.rs:275-298, hosted.rs:163-166, finish/session.rs:44-275) and the per-worker `flush` (crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:308); `thread_cpu()` around `finish_projects` (crates/ryo/crates/executor/src/check_session/replay/batch.rs:675).

## Done when
- IMPORTS gains `measure` (12 crates): `cargo tree -p idiomatic-sh-ryo-cross_file -e normal --depth 1 --prefix none | sort -u` lists the 11 crates of brief.md and `idiomatic-sh-ryo-measure`; no `profile_tools`, no `cpu-time`.
- `git grep -n -E 'thread_cpu|cpu_time|Instant::now|Profile\b|ledger|flush\(' -- crates/ryo/crates/application/idiomatic-sh-ryo-cross_file/src` prints nothing.
- `cargo test -p idiomatic-sh-ryo-cross_file --features fixtures` passes, including `every_cross_file_point_is_entered_and_left` (a two-file call with one cross-file rule repeated over two requests, one project population, measure's recording fixture kit: every `CrossFilePoint` entered and left; `SpreadJob` through a fixture `Spread` that forces workers) and a fixture `Spread` swapped in through `CrossFileEnv`.
- The listing check: the built crate's public API equals api.txt with "Constructors after" and "Traits added" applied.
- Tastemaker (`tm check crates/application/idiomatic-sh-ryo-cross_file`, tree-built tm) exits 0 with the rules that hold this crate: `service-takes-instruments` (the three use cases, `SpreadService`, the six crate-private services), `instruments-composed-at-edge`, `no-local-timing`.
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo`.
- `PRICE_BY_CRATE=1` price-root-split for fastapi and dagster: the `ryo_cross_file` row within +0.2% of build 139 with AllOff.

## Not checked
- Moving the scheduler port from `CrossFileUseCaseImpl::new` into `SpreadService::new` changes lint's and the edges' composition (their beads); the scheduler stays `Arc<dyn SchedulerPort>`, crossed per job batch.
- `CrossFileJobs` and `JobAnswers` are new opaque public types only so `Spread` can be swapped; their inner shape is build 139's `groups` and per-job answers, not designed here.
- `cross_file.repeats.prior` counts a hit as one row out; whether the kit's `Counts` tool should carry hit/miss as outcomes instead depends on domain/measure's draft.
- Names of the kit (`Instruments`, `Kit::all_off`, `AllOff`, `MeterPoint`, `profile_tools::Kit::all_on`, `AllOn`) follow BRIEF.md's AMENDMENT; domain/measure/api.txt (15:13) still lists the `Meter` form, and tools/profile_tools has no listing.
- No point's cost is measured.
