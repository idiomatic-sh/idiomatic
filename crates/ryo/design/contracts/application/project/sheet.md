# application/project

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). B133 = f0219b3b3, cited
only for the designed `engine` contract that existed on neither side. All reads through `git -C
/workspaces/idiomatic-public-benchmark show|grep|ls-tree|log`. "X" below is `crates/ryo/crates/executor/src` at the tip;
"RT" is `crates/ryo/crates/execution_runtime/src/application/file_dag` on main. Every line naming a table type is
UNPROVEN until the table spike (gate-outcome.md section 8.9, S1) records a pass.

`Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock
keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are
`ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this
crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that
carried them are removed from api.txt.

The per-rule budget is `CrossFileEnv::Budget: RuleBudget` (`check(RuleOrdinal) -> BudgetCheck`), injected through
`CrossFileUseCaseImpl::new`: `UnboundedBudget` (always `Fits`, the lint edge) or lint's `resident_memory(M)` (the rows
edge).

## 1. Owns

The cross-file phase of a lint call, once per call over every request.

What that phase is: the facts that span files are held until their last reader. They are what each file hands over and
the project's own relations. The cross-file rules run over them once, after the last file, for every request of the
call.

One thing, argued: holding the hand-over and running the rules over it are the two halves of one phase; neither has a
caller without the other (on main both sat in one trait pair, at build 133 in one call, at the tip in one driver
method, `Batch::finish_projects`). The project's relations are facts about all the files together (`RowScope::Project`),
read once per request; a file's visit borrows its slice of them through execute's `ProjectTables`, which this crate
implements (execute's sheet, its decision 3). Two things the tip keeps beside it are NOT this concept and leave
(section 5f): reading the disk for the project's entries (`Environment`, `Authority::observe`: outbound/corpus) and the
packed column layout of carried rows (`population::Words`, `ColumnBlock`: outbound/store).

## 2. On main (f4ae3bd802)

**Where.** Two crates, behind one designed contract.

- `execution_runtime` (RT): `program/project_phase` (342 lines without tests), `program/observation_stage` (530),
  `project_pass` (1,313), `frontiers` (625), `project_source` (131).
- `core`: `application/cross_file` (1,515), `domain/crossing` (287), `domain/project` (140),
  `application/project_context` (165); `execution_domain::domain::{frontier_coverage, frontier_capture}` (144).
- 5,192 lines without tests in those directories (fixtures and `*_test*` excluded).

**The contract, verbatim.** The project phase is two traits, a per-request handle and the stage that runs batches of
occurrences:

```text
/// Main's seam for running a project root's cross-file rules; the contract this crate restates as its use cases.
pub trait ProjectRootExecution {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/interface.rs:48
/// Main's call that evaluates a project root's cross-file rules over held hand-overs; `cross_file` takes its place.
fn evaluate_rules<H, T, E>(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/interface.rs:53
/// Main's port the program drove the project phase through; shows the phase had a designed contract on main.
pub trait ProgramProjectPhasePort: ProjectRootExecution {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/interface.rs:77
/// Main's end of the project phase, releasing what it held; `cross_file` now releases inside the run.
fn finish(self) -> Result<(), OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/interface.rs:84
/// Main's entry into the project phase from a request; this crate's `cross_file` replaces it once per call.
fn project_phase(&self) -> Result<ProjectPhase<'_>, OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:49
/// Main's port for the observation stage that ran cross-file jobs in batches; the scheduler now runs them.
pub trait ProgramObservationStagePort {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/observation_stage/interface.rs:55
/// Main's batched run of observation jobs; the shape `CrossFileSpread` keeps behind the scheduler.
fn run_batches<H, T, E: From<OperatingError>>(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/observation_stage/interface.rs:67
```

`evaluate_rules(phase: PhaseRules, symbols, before, partials, guard, complete)` takes four caller callbacks per
occurrence and answers `ProjectBatch<Result<T, PhaseStop<E>>, E>`. Its types:

```text
/// Main's number for one occurrence of a project rule; the per-occurrence protocol this crate no longer needs.
pub struct OccurrenceNumber(pub usize);  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/types.rs:17
/// Main's rules of one project phase with their corpus and coverage lists; now carried through execute's `CrossFileSink`.
pub struct PhaseRules<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/types.rs:31
/// Main's partial reads of a project phase; `CrossFileAnswer.partial` carries them now.
pub struct PhasePartials {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/types.rs:63
/// Main's reasons a project phase stopped (a withheld frontier among them); restated as execute's `FileRefusal`.
pub enum PhaseStop<E> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/types.rs:71
/// Main's handle on a running project phase; replaced by `CrossFileRun`.
pub struct ProjectPhase<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/project_phase/types.rs:105
/// Main's outcome of one project rule's output; `CrossFileAnswer` takes its place.
pub struct ProjectOutputOutcome {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/rule_outcome/types.rs:43
/// Main's statement of how much of the project was observed; restated as `RuleAnswer` with partials and the population's reach.
pub enum ProjectObservation {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/rule_outcome/types.rs:60
/// Main's batch of project answers or errors; `CrossFileAnswers` and `CrossFileError` replace it.
pub enum ProjectBatch<T, E> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/rule_outcome/types.rs:80
/// Main's refusals of a withheld frontier; restated as build 139's answer, `RuleAnswer::Empty` with partials and skipped files.
pub enum FrontiersError {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/frontiers/errors.rs:16
```

`execution` re-exports them as its contract:

```text
pub use ryo_execution_runtime::application::file_dag::program::project_phase::interface::ProgramProjectPhasePort;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:35
pub use ryo_execution_runtime::application::file_dag::program::project_phase::interface::ProjectRootExecution;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:36
```

**Public items: 20 plus 5 trait methods**, counted as the items `execution/.../interface.rs:20-49` re-exports from
`program::{project_phase, observation_stage}` (14), `rule_outcome::{ProjectBatch, ProjectObservation,
ProjectOutputOutcome}` (3), `FrontiersError` (1), and core's `CrossFile` with `CrossFile::new` (2); the methods are
`evaluate_rules`, `finish`, `run_batches`, and `ProgramRequestExecutionPort::{project_phase, observations}`.

**How a file hands over, and how it is released.** A file's frontier is kept through the facts port (an outbound port
with a memory and a spill adapter) and read back after the files:

```text
/// Main's facts port call that kept frontier words in a spill bucket; no spill adapter is built here.
fn keep(&self, bucket: Bucket, words: WordsToKeep<'_>) -> Result<(), FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:56
/// Main's facts port call that ended keeping; gone with the spill adapter.
fn finished(self: Box<Self>) -> Result<Box<dyn FactsFinish>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:70
/// Main's facts port call that read a kept bucket back; gone: carried tables live in the worker's store.
fn kept(&self, bucket: Bucket) -> Result<super::types::KeptBucket, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:80
```

The phase decodes each rule's hand-over once, lends it to operators through `PlanInputs::frontier`, and drops it after
the rule's last occurrence:

```text
/// Main's rows each file handed over; the hand-over this crate holds as `Handover`.
pub(crate) struct HandedOver(pub(crate) Vec<FrontierRows>);  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/frontiers/types.rs:42
impl PlanInputs for PhaseInputs<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service/inputs/service.rs:31
/// Main's read of a held frontier for one cross-file input; the joined input reads the store's blocks instead.
fn frontier(&self, place: FrontierPlace) -> HeldRows<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service/inputs/service.rs:41
impl Resources for PhaseResources<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service/inputs/service.rs:67
/// Main's lookup of a held frontier by place; the same job `Joined::inputs` does over packed blocks.
pub(crate) fn held_frontier(handed: &HandedOver, place: FrontierPlace) -> HeldRows<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/frontiers/service.rs:239
/// Main's count of readers per frontier, used to release after the last one; `LastReader::count` restates it.
pub(crate) fn uses_of(rules: impl IntoIterator<Item = RuleIndex>) -> RuleUses {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service.rs:61
```

So main already released a hand-over after its last reader, and a project relation read by many rules was held once.

**Who implements it.** `ProjectPhase` (`RT/program/project_phase/service.rs:25, 112`), built by
`RequestExecution::project_phase` (`RT/program/request_execution/service.rs:115`); a test double `Witness`
(`execution/tests/boundary_contract/submission/witness/fixtures.rs:114, 134`).

**Who calls it.** core's cross-file application, a per-rule memory budget guard included:

```text
/// Main's cross-file application service; its budget guard comes back as the injected `RuleBudget`.
pub struct CrossFile {  @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/service.rs:47
/// Main's constructor of the cross-file service from the corpus and publication ports; replaced by `CrossFileUseCaseImpl::new`.
pub fn new(corpus: Arc<dyn CorpusPort>, publication: Arc<dyn PublicationUseCase>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/service.rs:62
within(memory.resident_bytes()?, run.budget, || {  @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/ordinary/service.rs:34
Budget(#[from] crate::domain::budget::errors::BudgetError),  @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/errors.rs:5
cross_file: CrossFile,  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:113
ryo_core::application::cross_file::service::CrossFile::new(Arc::clone(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:161
```

Files naming the project-phase traits, by crate: core 6 (1 service, 1 fixture, 4 tests), execution 18 (1 interface,
17 tests and fixtures), execution_runtime 4. Composed at the edges: SDK `lint/composition.rs:161`, SDK
`query/run/composition.rs:89`, CLI `query/run/composition.rs:75`.

**Proof on main: 69 `#[test]`** in the concept's files (by `git grep -c '#\[test\]'`): the execution crate's boundary
suite `tests/boundary_contract/project_phase` 46 tests in 21 files (seam tests through `ProjectRootExecution`, e.g. the
pass test imports it, below), `refusal_order/frontiers` 2, `use_case_test/project_input` 1; execution_runtime
`project_pass` 2 (handovers 8 case rows, reads 3), `frontiers` 1 (3 rows), `project_source` 1; core `cross_file` 11 (16
case rows), `lint/use_case_test/project_budget` 3 (6 rows); execution_domain `frontier_coverage` 2. One acceptance
scenario names the cross-file worker (`execution/.../publication/acceptance.feature:12`). Eight `compile_fail`
doctests hold the seam: 4 on `ProjectRootExecution` (`interface.rs:14-47`), 1 on `ProjectPhase` (`types.rs:98`), 3 on
`ProgramObservationStagePort` (`observation_stage/interface.rs:17-45`).

```text
use ryo_execution::inbound::use_cases::execution::interface::ProjectRootExecution;  @f4ae3bd802:crates/ryo/crates/execution/tests/boundary_contract/project_phase/pass/test.rs:12
name: CaseName("a_project_relation_handed_to_many_rules_is_held_once"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service_test/handovers/test.rs:41
name: CaseName("a_rule_handover_goes_after_its_last_occurrence"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service_test/handovers/test.rs:55
name: CaseName("an_occurrence_past_its_rules_count_reads_a_released_handover"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service_test/handovers/test.rs:95
name: CaseName("ordinary_budget_after_actual_first_cohort"),  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case_test/project_budget/test.rs:15
```

**Tastemaker on main:** `crate-core` (`crates/ryo/tastemaker.toml:128`) and `nu-hex-core` (`:188`) cover the core half;
`execution_runtime` has no crate entry, only its allowlists (`:18`, `:19`), `derived-view-acquisition` (`:65`),
`runtime-authority` (`:68`), `operator-meaning-once` (`:72`).

**The name already taken.** The language contract's own `ProjectUseCase` (a language reading its manifests), the same
on both sides and at build 133:

```text
/// The language contract's own `ProjectUseCase`, the manifest read; why this crate's trait is named `CrossFileUseCase`.
pub trait ProjectUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/project/interface.rs:27
/// The same trait at build 139; the name clash decision 1 settles.
pub trait ProjectUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/project/interface.rs:27
```

## 3. On the perf branch (2a207464c)

**Where.** All inside the proof-of-concept `executor`, no contract. My ranges, without tests:
`X/check_session/frontier.rs`
555, `X/check_session/project.rs` 648, `X/finish/population.rs` 673, `X/finish/session.rs` 626,
`X/finish/session/{contribution 414, demand 598, reuse 69, certificate 46}`, `X/check_session/replay/{closed_workers
331,
readers 209}`, `Batch::finish_projects` (`replay/batch.rs:664-886`, 223) and `hosted::execute_ids` (50): **4,442
lines**.
The plan's cut (`X/finish/partition.rs`, 525) is domain/plan's and not counted.

**The interface actually called.** One driver method runs the whole phase:

```text
self.finish_projects(languages, reader_states, contributions, world, answers, populations, project_unread, store.as_deref_mut());  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:552
/// Build 139's 223-line driver of the cross-file phase; becomes the body of `cross_file`.
pub fn finish_projects<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:664
```

It reads the project population (`project::collect`), groups the closed requests by rule, joins each request's carried
inputs, evaluates, places the rows, offers the answer to the kept store, then releases:

```text
/// Build 139's project read once per project; moves into `project_population`.
pub fn collect<L: super::FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:403
|readable, steps| readers.inputs(i, || world.joined(readable, steps)));  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:808
/// Build 139's run of one cross-file program over hosted tables; moves into `evaluate/`.
pub fn execute_ids(  @2a207464c:crates/ryo/crates/executor/src/check_session/hosted.rs:136
/// Build 139's evaluation of a covered cross-file program; moves into `evaluate/`.
pub fn evaluate_covered(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:33
s.closed(i,&answer,pop,project.map(|id| (id, &self.projects[id].authority)));  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:860
if let Some(finished)=readers.release(i,pairs,*project,|slot| {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:864
```

With more than one worker and no store, the same work goes through `closed_workers::run`, which spreads jobs with rayon
(`jobs.rs` imports `rayon::prelude`), not through the scheduler port:

```text
/// Build 139's cross-file jobs on workers; moves behind `CrossFileSpread` as `SpreadService`.
pub fn run(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:202
let (parts, cpu) = session::jobs::run(0..count.min(programs.len()), run_shard);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:312
/// Build 139's rayon job runner beside the scheduler; replaced by `SchedulerPort::run` through `SpreadService`.
pub fn run<I, T, F>(jobs: I, work: F) -> (Vec<T>, f64)  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5
/// The scheduler port this crate's `SpreadService` runs the cross-file jobs on.
pub trait SchedulerPort: Send + Sync + std::fmt::Debug {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:8
```

**The hand-over.** Per file, the file's visit carries its cut inputs into the worker's `World`; a file that hands
nothing
gets a certified empty frontier; workers move their `World` to the coordinator as a `Transfer`:

```text
/// Build 139's per-file contribution to the project phase; becomes `FileHandover`'s `CrossFileSink` calls.
pub fn contribute(  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:61
let value = shared.as_mut().expect("project output was bound").contribute(b, &mut exec, current, &mut run, id.0, &mut facts_view, cut,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1563
world.insert_empty(slot, &source.path, b, &mut run, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1166
/// Build 139's per-worker hand-over store; made opaque as `Handover`.
pub struct World {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:204
/// Build 139's packing of one carried table into the worker's blocks (M3); now `Tables::pack` at `CrossFileSink::rows`.
pub fn carry(  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:304
/// Build 139's record that a file handed nothing for an input; the `CutFrontier::Empty` arm of `CrossFileSink::frontier`.
pub fn insert_empty(  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:290
/// Build 139's blocks moved from a worker to the coordinator; the joined hand-overs of `Carry::join`.
pub struct Transfer {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:437
/// Build 139's handing of a worker's blocks over for the join; part of `Carry::join`.
pub fn transfer(mut self, prefix: usize) -> Transfer {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:449
/// Build 139's join of the workers' hand-overs in file order, so answers never depend on worker timing (M4).
pub fn receive(&mut self, parts: Vec<Transfer>, sources: &[super::Source]) {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:498
/// Build 139's renumbering of one worker's blocks at the join; now `Tables::renumber`.
pub fn receive_blocks(&mut self, part: Transfer, files: &[u32], symbols: &[u32]) {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:531
(a, links, slots, owned, part.transfer(prefix), time, local.bytes, wall.elapsed().as_secs_f64())  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:190
world.receive(transfers, sources);  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:236
/// Build 139's joined input of one rule over every file's hand-over; `Joined::inputs` keeps it.
pub fn joined(&self, slots: &[usize], cut: &[usize]) -> Result<finish::population::Inputs> {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:407
/// Build 139's release of a carried table; now private, after the last reader.
pub fn release(&mut self, slot: usize) {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:429
/// Build 139's restore of a carried table from the cache; gone, since nothing carried crosses the cache.
pub fn restore_frontier(&mut self, slot: usize, parts: Vec<Part>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:270
world.restore_frontier(slot, parts);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1160
```

The joined input of a cut input is a list of per-file pieces, read by key without making a whole table, and made whole
once only when an operator needs it:

```text
/// Build 139's joined input over packed pieces, read in place (M5); moves to outbound/store.
pub struct Population {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:374
/// Build 139's keyed read of a joined input; `Tables::pieces` hands the pieces and each is read in hand, no whole table per key.
pub fn matching_rows(&self, col: usize, key: u64, hits: &mut Vec<u32>) {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:449
/// Build 139's whole form of a joined input, made once on demand; kept inside the store.
pub fn full(&self, names: &Names, tys: &Tys) -> Rc<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:415
/// Build 139's packed column words of carried rows; the store's layout, never named here.
pub enum Words {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:40
/// Build 139's packed column block; the store's layout, never named here.
pub struct ColumnBlock<C> {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:158
/// Build 139's shared read-only block; the store's packed form crossing threads.
pub struct SharedBlock<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:172
/// Build 139's carried block received on the coordinator; the store's renumbered block.
pub struct CarriedBlock {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:572
```

Last-reader release and repeat answers live in `readers`:

```text
/// Build 139's last-reader bookkeeping for closed readers; restated as `LastReader`.
pub struct Closed {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/readers.rs:25
/// Build 139's release after the last closed reader; the release `cross_file` does inside the run.
pub fn release(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/readers.rs:159
/// Build 139's memo of whole answers across requests; `Repeats` keeps it so an equal rule answers once.
pub struct Evaluated {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/readers.rs:249
/// Build 139's node result seeded from the reuse memo; carried through `FileBuffers::seed` (M17).
pub struct Reuse {  @2a207464c:crates/ryo/crates/executor/src/finish/session/reuse.rs:13
```

The project's relations and the disk:

```text
/// Build 139's project population; becomes `ProjectPopulation`, held in the store (decision 11).
pub struct Population {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:342
/// Build 139's per-file layout of the project relations; made opaque inside `ProjectPopulation`.
pub struct Layout {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:21
/// Build 139's read of one file's slice of the project; the body of `ProjectTables::file_tables`.
pub fn read_file<L: super::FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:196
/// Build 139's notes and manifest a file contributes to the project; carried by `CrossFileSink::notes` and `manifest`.
pub struct Contribution {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:277
/// Build 139's disk authority for the project's entries; moves to outbound/corpus (decision 4).
pub enum Authority {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:284
/// Build 139's disk lookup of one project entry; reached only through `FileProject` now.
pub fn observe(&self, files: &[l::FilePath], path: l::FilePath) -> EntryObservation {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:313
/// Build 139's project environment built from the disk; moves to outbound/corpus as the language's `FileProject`.
pub struct Environment {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:583
/// Build 139's physical state of one path on disk; outbound/corpus answers it now.
pub fn physical(&self, path: &Path) -> l::ObservedEntryState {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:615
```

`Authority::observe` calls `std::fs::metadata` (`project.rs:327`): disk I/O in what the tree calls an application crate.

**Public items: 183**, every one reachable from outside the crate (`lib.rs:9` `pub mod check_session`, `:10` `pub mod
finish`), counted by the pattern `^\s*pub (const|static|fn|struct|enum|type|trait)` and a space before any
`#[cfg(test)]`: frontier.rs 26,
project.rs 22, population.rs 56, session.rs 14, contribution.rs 12, demand.rs 14, reuse.rs 13, certificate.rs 2,
closed_workers.rs 10, readers.rs 12, plus `finish_projects` and `execute_ids`. Two are re-exported at the top:

```text
pub use frontier::World;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:34
pub use frontier::SharedFrontier;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:35
```

**Callers.** Inside the executor only (`check_session.rs`, `worker.rs`, `replay/{batch, stored, closed_workers}.rs`),
plus the SDK, which builds the project's disk memo and names its authority:

```text
use ryo_executor::check_session::project::Authority;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session.rs:22
environments: HashMap<Arc<str>, Arc<ryo_executor::check_session::project::Environment>>,  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:107
let mut environment = ryo_executor::check_session::project::Environment::new(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:432
/// Build 139's check whether a file's language uses the project (perf row 4); the language's `uses_project` at link.
pub fn takes_environment<L: Source>(languages: &[L], reader: Option<&str>, path: &str) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/source.rs:66
```

The language contract's project view exists at the tip but nothing calls it; the project is read through the
executor's own 19-method `FileSource` and core's `LanguagePort::project`:

```text
/// The language contract's project facts a language hands back; what the population reads through `LanguagePort::project`.
pub struct ProjectFacts<'p> {  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:69
/// Core's port call that reads a project through the languages; the call `project_population` makes.
fn project(  @2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:59
```

**Proof at the tip: 4 `#[test]`** that are about this concept; no acceptance scenario, no `compile_fail`:

```text
/// Build 139's test that a file's slice equals what the project phase gives it; carried here (promise 4).
fn a_relation_read_in_the_visit_gives_each_file_the_rows_the_project_phase_gives_it() {  @2a207464c:crates/ryo/crates/executor/src/check_session/project_test.rs:127
/// Build 139's test that a relation a language cannot answer per file stays on the closed path; carried as `per_file`.
fn a_language_that_does_not_answer_one_file_alone_keeps_its_relation_on_the_closed_path() {  @2a207464c:crates/ryo/crates/executor/src/check_session/project_test.rs:158
/// Build 139's test that a carried schema is told by content; goes to outbound/store with the layout.
fn a_declaration_is_told_by_its_content_not_by_the_room_it_was_in() {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:681
/// Build 139's test that a shared frontier lives until its last reader; carried here (promise 2).
fn a_shared_frontier_lives_until_its_last_closed_reader() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/readers.rs:215
```

(`session.rs:662, 668` test `keep_finding` and `batch.rs:934` tests report slots: application/execute's.) Beyond them,
the whole-run images and the Ruff, Oxlint, Clippy and Tastemaker parity suites cover the phase end to end (section 8).

**Tastemaker at the tip:** `crate-executor` (`crates/ryo/tastemaker.toml:105`), its allowlists (`:31`, `:32`);
`crate-core` (`:118`), `nu-hex-core` (`:178`). No entry names the cross-file phase.

**Build 133 (on neither side): the designed one-call contract.**

```text
/// Build 133's one-call cross-file contract; restored and renamed `CrossFileUseCase::cross_file`.
pub trait ProjectUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/project/interface.rs:23
/// Build 133's single call over every hand-over; the shape `cross_file` takes.
fn project(  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/project/interface.rs:29
/// Build 133's refusals of the project pass; restated as `CrossFileError` and execute's `FileRefusal`.
pub enum ProjectPassError {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/project/errors.rs:21
/// Build 133's source of frontier rows; replaced by execute's `CrossFileSink`.
pub trait FrontierSource {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:121
/// Build 133's per-row callback for found rows; replaced by one packed `RuleAnswer` table per rule (perf row 18).
pub trait FoundRows {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:30
/// Build 133's scan counters; `visit_projects` stays counted by execute's scan.
pub struct ScanCounters {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:172
/// The language contract's project facts at build 133; the same type the population reads.
pub struct ProjectFacts<'p> {  @f0219b3b3:crates/ryo/crates/language/src/domain/facts/types.rs:69
```

`project(programs, frontier: &dyn FrontierSource, project: ProjectFacts, scratch, found: &mut dyn FoundRows)`:
`FrontierSource::rows` calls back once per row, `FoundRows::found` once per found row. Proof: 1 test, 2 scenarios:

```text
/// Build 133's cross-file use case test; restated as this crate's acceptance test.
fn succeeds() {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/project/use_case_test.rs:53
Scenario: an empty rule set's project pass finds nothing  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/project/acceptance.feature:6
Scenario: a frontier row emitted by a file reaches the project pass  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/project/acceptance.feature:12
```

## 4. What changed between them

**Removed** (`git log --diff-filter=D f4a32acb56..2a207464c`):

- core's `application/cross_file` (the caller, with its budget guard): `ff4533b99a` "core: the old engine arms are
  deleted".
- execution_runtime's project phase, observation stage, `project_pass`, `frontiers`, the facts port and **the 46-test
  boundary suite**: `861c7de10e` "the old executor goes" (546 files, 55,184 lines deleted).
- build 133's `engine` `ProjectUseCase` (added `3097109506`): `fc94354b0c`.

**Added** at the tip: `World`, `Transfer`, `Population`, `readers::Closed`, `closed_workers`, in 28 commits on
`frontier.rs` (`git log --follow`), first `c581e59e48` ("Share projected file populations across closed
session readers"), last `786a8a6ca2`. The measured ones: `312e6c6d46` and `17f80fc862` (perf row 23:
peak 9,487.7 -> 1,874.2 MiB), `bdc48ef28f`, `1088432864`, `a7916c7e8e` (carry only what closed readers
need; release closed captures at completion; perf row 7: dagster 1,245 -> 477 MiB), `4d46c2f80e` (perf row 4:
the project environment only for files whose language uses the project).

**Changed in shape.** Main: three traits, four callbacks per occurrence, a frontier kept as packed words in a port with
a spill adapter. Tip: no contract; one 223-line method with 8 parameters besides `self`; carried rows are packed column
pieces held in
`World` and joined by key. Both release after the last reader (main `uses_of`, tip `readers::Closed::release`).

**Lost that should not have been.**

- The seam itself and its proof: 69 tests on main against 4 at the tip; the 46 boundary tests and 8 `compile_fail`
  doctests went with the contract, not because they failed.
- The per-rule memory budget guard (`within(memory.resident_bytes()?, run.budget, ..)`, 6 case rows): nothing at the
  tip bounds the phase (`git grep -i budget` over the tip's frontier, replay, population and session files: no hit).
- The spill adapter for kept frontier words (main's facts port): at the tip carried rows live in memory only.
- Cross-file jobs through the scheduler: the tip spreads them with rayon directly (`jobs.rs`), beside `SchedulerPort`.

## 5. The drafted public interface

The listing is `application/project/api.txt` (22 public items after the owner's no-Option pass; 5 variants; 2 impls of
execute's ports). This part explains
every line that is changed or new. All of it is UNPROVEN while it names `ryo_table::Tables`. It names the types the
execute and programs sheets drafted (`CrossFileSink`, `PartialRead`, `RuleAnswer`, `ProjectTables`,
`Programs`) and defines none of theirs.

### 5a. The claim it starts from, checked

The plan's first draft drafts `ProjectUseCase { receive(state, file, carried), project(programs, state, project, out) }`.
Checked against the code, five corrections (eight after the adversarial review, ADV):

1. **The name clashes** (the language contract's `ProjectUseCase`, quoted above). Drafted as `CrossFileUseCase`
   (decision 1); main's own word for this concept was `cross_file` (`CrossFile`, `CrossFileError`).
2. **The hand-over crosses workers.** Each worker fills its own `World` and the coordinator joins them in path order
   (`World::receive`, "Worker completion order has no effect", `frontier.rs:495-497`). The plan's first draft's single `state`
   cannot say that. Drafted: one `Handover` per worker, all of them given to `run` as `Handovers`.
3. **Symbols cross too.** `World::carry` translates the file's symbol cells into the worker's own dictionary
   (`frontier.rs:315-320`), and `receive_blocks(part, files, symbols)` renumbers them on the coordinator. Drafted:
   `receive` takes the worker's `ScanScratch` and `Handover::new` seeds its dictionary with the declared words, as
   `World::declare_words` does; no layer over a frozen one.
4. **The phase is run on workers.** The tip runs cross-file jobs in parallel (`closed_workers::run`). Drafted: the
   scheduler and the store factory are bound at `CrossFileUseCaseImpl::new`; each job opens its store from the factory
   (`spread/`, section 5t); no store is lent.
5. **The project's relations are needed before the first file**, not only after the last: the tip builds
   `project::Layout` at registration (`batch.rs:295`) and every file's visit reads its slice
   (`check_session.rs:1392-1428`).
   Drafted: `project_population`, once per project (ADV: root, authority and inventory, shared by the requests over
   it, as the tip's `project_keys` and `layout_ids`), whose value implements execute's `ProjectTables` and is read
   again by `run`.

Three more corrections (the adversarial review):

6. **`run` sees every request of the call.** Lint scans a file version once for all requests and calls `run` once per
   call (lint sheet.md:259, :269); the tip groups closed work across requests and releases after the last reader in any
   of them. Drafted: `CrossFileRun.requests`, one `CrossFileRequest` each, answers keyed by `RequestNumber`.
7. **A project may not be lendable per file.** `project::layout` answers `None` (below), and the rule then takes the
   closed path. Drafted: `ProjectPopulation::per_file`.
8. **Cross-file rows are located after the run** from the bytes of each file's visit (`locate_closed`). Drafted:
   `CrossFileRequest.files` carries each file's `FileVersion` (decision 8).

```text
) -> Option<Layout> {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:58
if !population.partials.is_empty() || !population.refused.is_empty() {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:76
let key = (req.root.clone(), authority.clone(), inventory.clone());  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:332
for ((rule, _), requests) in groups {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:781
let answer = if let Some(prior)=readers.duplicate[i] {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:800
let located = self.schedule.locate_closed(root, reader_states, &mut report, &mut coordinates);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:849
```

### 5b. Each line against what exists

This section explains where each line came from, as first drafted. Its signatures are the first draft's:
`CrossFileUseCase::project_population` and `::receive` are now the use cases `ProjectPopulationUseCase` and
`ReceiveUseCase`; `per_file` answers `ProjectReach`; `receive` takes `(FileHandover, &mut ScanScratch)`; `run` is
`cross_file(CrossFileRun, Handovers)` with the store factory held from `new`; `CrossFileUseCaseImpl<F>::new(language,
scheduler, stores)`; `hosted: &[S::Packed]` (DATAFLOW D1); `Handover::new` seeds its dictionary (M12);
`CrossFileAnswer.partial`. api.txt is the signature; this section is the reason.

- `ProjectPopulationUseCase::project_population(&Programs, ProjectInputs) -> ProjectPopulation<S::Packed>`: the
  tip's `project::layout(readers, authority, inventory, environment, relations)`, keyed by (root, authority, inventory,
  relations) (`layout_ids`, batch.rs:293). One layout per distinct project relation set of the loaded rules (each
  rule's `RowScope::Project` relations among `Programs::plan(rule).rule_demands(rule)`, the tip's `held`,
  batch.rs:150-155), the language from the constructor, root, repository, inventory and the disk observation from
  `ProjectInputs`. Owned (no borrow of `self` or `Programs`), so the lint session keeps it between calls (owner D4,
  decision 21). The tip drops its layouts at the end of each epoch (batch.rs:555-557); under D4 lint keeps them.
- `ProjectPopulation::per_file(RuleOrdinal) -> ProjectReach`: the tip's `Option<Layout>` for the rule's relation set.
  `WholeProject` when the root was refused (`ProjectRoot::Refused`) or `collect` failed (`.ok()?`, project.rs:72-73: a
  language error, an undeclared relation, an unbound file, providers that disagree), the read has partials or refusals
  (:76), a relation has no File column or two (:84-86, :95-97), Node or Span cells (:98-99), or a relation read in the
  visit has no reader answering one file alone (`visit_of`, :384-401); lint then routes the rule to `cross_file` (the
  tip's `Work::Closed`). It carries `project_test.rs:158`.
- `ProjectPopulation` and its `impl ProjectTables<S>`: the tip's `Layout { relations, parts, words, visit }` made
  opaque; `file_tables(file, notes, relations, store, out)` is `Layout::read_file` then `Layout::slice`, once per file
  (`notes` is the `Bytes` execute also sends to the file's `FileHandover::notes`, empty when the language writes none;
  no Option),
  writing into the worker's store. The closed population the run reads after the files is not this value: `cross_file`
  reads it itself (the tip's `project::collect` with the files' contributions, batch.rs:700-752; decision 12).
- `ProjectInputs { root, repository, root_check, inventory, observe }`: the tip request's `root`, `inventory` and
  `repository: Option<Authority>` (`request_of` makes the language's `ProjectRequest { root, repository, .. }` from it,
  project.rs:351-372), `root_check` the answer of lint's root check (the tip's `std::fs::metadata(root)` in `collect`,
  :413-418; PM ruling R3, decision 20), with the SDK-built `Environment`, which implements the language's
  `FileProject` (`project.rs:629`). Only the trait object
  reaches this crate; the disk read stays outside (decision 4). no Option: `observe` is always given (was
  `Option<&dyn FileProject>`). The tip's `layout` and `collect` take `environment: Option<Arc<Environment>>` and fall
  back to the request's `Authority` without it, and never read a project without an authority (`batch.rs:330`); under
  decision 4 both are outbound/corpus values that answer `FileProject`, so the caller hands the memo or the bare
  authority, and this crate has one path. Execute's `ScanFile.observe` is the same object. ADV:
  `&(dyn FileProject + Sync)`, because the population that holds it implements `ProjectTables: Sync` and is lent to
  every worker (the tip's `Environment` is `Sync`: a `Mutex` memo).
- `Handover::file(&mut self) -> FileHandover`, `impl CrossFileSink<S> for FileHandover`, and
  `CrossFileUseCase::receive(FileHandover, &mut S, &impl Lookup)` (no Option; was
  `receive(&mut Handover, FileId, Carried, &mut S, &impl Lookup)`): per file, lint takes a `FileHandover`
  from the worker's `Handover`, hands it to execute's `scan` as its `CrossFileSink`, and after `scan` returns gives it
  to `receive` with `&ScanScratch`. During `scan` execute calls `rows` (the tip's `World::carry`) once per
  distinct carried
  block, numbered by `CarriedBlock` within the file, then `frontier` once per enabled cut rule, keyed by `RuleOrdinal`
  and `RequestPlace` (the tip's `world.frontiers[slot]`): `CutFrontier::Rows` names one `CarriedInput` per crossing of
  the rule's cut, `Empty` is `World::insert_empty`, `SyntaxRejected` is a file the rule skipped (`CrossFileAnswer.skipped`,
  the tip's `rejected_syntax`, closed_workers.rs:112-114) and `Refused` refuses the rule (the tip's `?` on the slot's
  answer), each with its `PartialRead`s (the `world.unavailable` writes); and `notes(file, language, notes)` and
  `manifest` (`contributions.set`; a wanted file no language claims sends no notes: `FileNote::Unwritten`); a file
  with nothing crossing calls none of them. Execute packs each block at `rows` (M3) with the `FileHandover` as its
  `CarryNumbers`, whose `word` and `file` answer the worker's own numbers unchanged; `receive` then copies the texts
  past the seeded prefix from `ScanScratch::symbols()` into the `Handover`, as `World::transfer` does
  (frontier.rs:352-356, :377-390, :437-493), and the join renumbers (decision 14). It is a second call, not work
  inside `rows`, because the worker's dictionary is borrowed by `ScanScratch` for the whole of `scan`. The file is
  named by the port's calls, so `receive` has no `FileId`. The file's visit decided what to carry
  (application/execute, from `Programs::cut`), so this crate only holds and translates. `FileHandover` is
  `#[must_use]` and not `Send`: it holds the file's packed blocks for one file only.
- `CrossFileUseCase::run(CrossFileRun, Handovers, &mut [S]) -> Result<CrossFileAnswers, CrossFileError>` (ADV: once
  per lint call, answers returned; `S: Send`, `S::Table: Send + Sync`): build 133's `project(..)` with
  three changes: the hand-over comes in whole, not as a `dyn FrontierSource` pulled row by row; answers leave as one
  table per rule, not one `found` call per row (perf row 18); one store per worker is lent. Its body is the tip's
  `finish_projects`: read each project population once (only what loaded cross-file rules read), join each rule's inputs
  in file order over each request's own files, run each cross-file program through operators' `Run::run` (ADV:
  in a cross-file frame operators must offer, R7), release each carried table after its last reader in any request,
  answer an equal rule over equal inputs once, across requests, and locate the rows (decision 8). ADV: on the
  scheduler's workers only for a large cohort, as the tip (`batch.rs:766`); otherwise on one store, which saves
  each worker's word table and posting caches.
- `CrossFileRun { programs, requests, budget }` (ADV; was `{ programs, tables, hosted, budget }`): `budget` is
  main's per-rule guard restored, may this rule start (decision 5). A struct, because five positional arguments is a
  long list (review criterion 12). `budget` is a `dyn` because it is crossed once per rule, not on a hot path.
- `CrossFileRequest { inputs, rules, files, hosted }`: the tip's `Work::Closed { root, project, binding, files,
  inventory, .. }`. `inputs` is the project the closed read reads (root, repository, root check, inventory, disk);
  whether the request reads a project is its rules' plans' demands, as the tip's `project: None` when
  `project_bases` is empty (`batch.rs:318`; decision 13). `files: &[RequestFile]` are the request's files in path
  order: `Read { file, path, version }` with the `FileVersion` lint holds until the run ends (lint REQ-LINT-4),
  `Unread { file, refused }` with the `Refused` lint's corpus answered (the tip asks `std::fs::File::open` for the
  reason, batch.rs:736-745), and `Absent { file, path }` for a listed file that is not there (the tip's
  `absent_files`, closed_workers.rs:18-38, :130-137; lint makes it from the corpus' `PathStat::Missing`); so a
  request joins only its own files, its path cells name its paths and its rows are located from the bytes its visit
  saw. `hosted` the request's host tables (`&dyn HostTables`). `RequestNumber` is a request's place in `requests`.
- `Handover`, `Handover::new(&Programs)`: the tip's `World` (7 public fields) made opaque; `new` replaces
  `World::default()` + `declare_words`: the dictionary seeded per worker with the declared words (M12, REVERT of a
  layer over a frozen base; perf row 13 is not carried).
- `Handovers<S>(pub Vec<Handover<S>>)`: the tip's `Vec<Transfer>`. A newtype because interface modules carry no bare
  `Vec` (scoper §2).
- `CrossFileUseCaseImpl::<E>::new(language, stores, run, locate, spread, budget, kit)`: main's
  `CrossFile::new(corpus, publication)`; the language port for the closed read (once per project), the rest one
  `CrossFileEnv`.
- `CrossFileAnswer { request, rule, answer: ryo_execute::RuleAnswer<S>, skipped, partial_files, unknown }` (ADV:
  `request`): the answer is
  execute's type, so a rule's answer has one definition whether it ran per file or across files; `skipped` and
  `partial_files` are the files the tip passes as `skipped: Vec<String>` and `incomplete: BTreeMap<String,
  Vec<Option<u32>>>`; `unknown` is the tip's `unknowns: Vec<(String, String)>`. Main's `ProjectObservation { Complete,
  Partial }` maps to `RuleAnswer::Rows` with and without `partial_files`. `partial_files` and `unknown` are one field,
  `partial: Box<[CrossFilePartial]>`: the tip makes both from each partial read that matters, `unknowns` as (its file or
  the repository, `unknown_message`) and `incomplete` as (relation name, file or none)
  (`@2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:70` to :95); `UnknownName` is a
  reason only (relations `terms/types.rs:42-47`)
- `CrossFileAnswers { rules, unread }`: each `RuleAnswer::Rows` carries its own `AnswerWords` (mechanisms.md M2,
  REVERT; decision 18); `unread` is the tip's `project_unread`, the project inputs the tools refused. `skipped` and
  `PartialPlace::File` name files by `FilePath`, as the tip's `skipped: Vec<String>` and unknowns `(path, reason)`:
  an inventory file the request did not list has no `FileId` (decision 19).
- `CrossFileError::WorkersFailed`: the one phase-wide failure (the scheduler can refuse; rayon cannot). Every per-rule
  refusal is a `RuleAnswer::Refused(FileRefusal)`: build 133's `ProjectPassError::Refused { rule, relation, cause }` is
  execute's `FileRefusal::Relation { relation, cause }`; main's `PhaseStop::Operating` is `FileRefusal::Operator`;
  over budget is execute's `FileRefusal::OverBudget`. A withheld input is no refusal: it answers `RuleAnswer::Empty`
  with its partials and `skipped`, as build 139 (closed_workers.rs:97-101; decision 17). A refused project read
  (root, `collect`'s errors) answers `FileRefusal::Project(ProjectRefusal(text))` with build 139's text (execute's listing).

### 5c. What this draft needs from other sheets (requests, not definitions)

- **R1 application/execute.** `CrossFileSink<S> { rows, frontier, notes, manifest }` (, replacing `Carried<S>`
  and `CarriedInput<S>`) is implemented here by `FileHandover`; `ProjectTables<S>` as drafted is implemented here.
  Asked: over budget (main `CrossFileError::Budget`, decision 5) in `FileRefusal`, on execute's api.txt as
  `FileRefusal::OverBudget`; a withheld input answers `RuleAnswer::Empty` (decision 17), so it asks no refusal.
  A refused project read is execute's `FileRefusal::Project(ProjectRefusal)`; a cross-file answer is published with
  its own words: `AnswerWords::new()` and `AnswerTable { table, prepared }.publish(&words, buffers, emit, ..)`,
  the admitted file subjects `AdmittedFiles::Listed(..)`, each row's place from this crate's `Locate` clone
  through the closure. `FileRefusal::Relation`
  carries `PartialCause` where build 133 had `AbsenceCause`: to be settled there. ADV, also asked:
  `ProjectTables::file_tables` takes the file's language (execute's `FileLanguage`: `Claimed(n)` or `Unclaimed`) and the
  worker's `&mut
  Dictionary`, without which it cannot be implemented: `Layout::read_file` asks the file's own reader and interns into
  the file's dictionary, and `slice` interns each project Symbol cell (below); a split borrow of `ScanScratch` (its
  store
  and its dictionary at once) so lint can call `receive`; `ScanFile.observe` `+ Sync`; `RuleAnswer::Rows` "already
  located" holds for cross-file answers only under decision 8 (A).

```text
match layout.read_file(parser, unknown, &mut run, &bound.layout, &source.path, id, notes.unwrap_or(&none)) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1403
let answered = reader.file_rows(&visit.request, at, notes, &observed, &mut symbols, &mut rows)?;  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:233
finish::Ty::Sym if cell != finish::NULL => u64::from(run.sym(&self.words[cell as usize])),  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:172
```

- **R2 domain/programs.** `Programs::cut(rule)` (plan's cut) tells which rules cross and what each cut input carries;
  asked beside it: the project relations each cross-file rule reads, and a producer identity equal across rules for an
  equal carried step, so equal hand-overs are held once (today found at run time by `contribution::Registry::identify`;
  main held a project relation read by many rules once). Programs names `ryo_plan::RuleCut`, the plan sheet `Cut`: one
  of the two is renamed.
- **R3 domain/table and outbound/store: two capabilities the table sheet does not carry.** (a) A carried table outlives
  its file and is read on another worker: the tip copies it into a `CarriedBlock` and back (`population.rs:618, 629`)
  or shares it read-only as an `Arc<[Words]>` (`SharedBlock`); main kept it through `FactsWorker::keep` / `finished` /
  `FactsFinish::kept` with a spill adapter. The plan says "one per worker; a table is released on the worker that made
  it" (the plan's first draft) and execute's `close` hands a worker's store back for exactly that reason, which carried
  tables break (decision 2). (b) A reader over many tables as one, without a copy, keyed through `TableRead::matching`:
  the tip's `Population { pieces }` with `matching_rows` and `full()` made once on demand. `Population::matching_rows`
  is a live equivalent of the table sheet's `matching`, which that sheet records as having none. ADV: (b) cannot be
  built in this crate: the tip's joined input keeps a lazy whole table, offsets and per-block postings across kernels
  and requests, and a reader over pieces made here would search pieces per `ColumnRead::at` (a per-cell cost) or hold a
  column layout of its own, and cannot write the whole form from `TableRead::column(&self)` (no store). Asked: a table
  the store makes from pieces, postings and whole form lazy inside it; `matching` was crossed 0 times in the spike, so
  this path is unproven. (c) A column with no payload: the tip carries an unobserved column as one constant and an
  all-home File column as its file (perf row 7); answered: `Tables::pack` is handed the columns the cut reads and packs
  every other column, and an all-home File column, as one constant with no payload (table decision 9). (a) is now a
  precondition: `receive` and `run` need `S::Table: Send + Sync` (decision 2). the joined input is now build 139's own
  `Population` over the pieces, `find`/`each_match` probing each piece and `full()` made whole on demand
  (mechanisms.md M5, RELOCATE), so the path is build 139's, not a new one the spike had to cross.

```text
columns.push(Words::Constant(finish::NULL));  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:329
columns.push(Words::Constant(u64::from(origin)));  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:333
pub materialized: OnceCell<Rc<Table>>,  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:381
pub postings: RefCell<FxHashMap<usize, Posting>>,  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:164
```

- **R4 domain/symbols.** `Intern::intern` and `Lookup::text`, both drafted there, are all `receive` and
  `run` need to translate symbol cells. Join order is file order, so numbering never depends on worker timing.
- **R5 outbound/language.** Its draft keeps `LanguagePort::project(.., &mut dyn RowWriter)` (moved from core,
  `core/.../language/interface.rs:59` today) and the language's own `ProjectUseCase` [main]. Asked: a project read that
  fills through the table contract (a row at a time through `dyn RowWriter` is the layout and per-row crossing the rules
  forbid), given the files' notes and manifests; `uses_project` stays declared once at link (perf row 4).
- **R6 outbound/corpus.** `Environment` and `Authority` (decision 4), offered as the language's `FileProject`.
- **R7 domain/operators.** A cross-file run has no open file: `roots` answers no candidates (as main's
  `PhaseInputs::roots` did) and `PlanInputs::Tree` needs an empty tree; the operators draft makes `tree()`
  mandatory. ADV, also asked: a cross-file frame. The tip evaluates with `after_last_file = true`, which turns off
  file-local
  views,
  file constants, known-empty and the axis walk, changes closure and capture, and takes the key read through the carried
  posting (`select_kernel.rs:918`, row 23's path); `Run::run` has no mode. And, for two tip gains: a node result
  seeded into the run (`Reuse`) and a node's rows restricted to admitted files (row 23's subject restriction), or the
  owner drops them.

```text
frame.after_last_file = true;  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:235
let posting = if f.after_last_file && !fresh && tab_cols.len() == 1  @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:918
exec.run_memo[i] = Some(table);  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:217
super::subject_scope::restrict(exec,run,carried,&admit_file_subject)?;  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:227
```

- **R8 inbound/lint (ADV).** One `CrossFileRequest` per request with cross-file rules; `project_population` once per
  (root, authority, inventory); a rule sent to its in-visit form only when `per_file` holds, else to `run`; the
  `Handover`s kept across requests until the one `run`.
- **R9 domain/plan or programs (ADV).** The file-subject column of each cut input, at load (the tip compiles it per run,
  `subject_scope::Scope::compile`); and both forms of a rule whose project relations may be read in the visit (the tip's
  `Admission { layout, cut }`), since the route is chosen per project.

### 5d. Inside the crate (not public, listed so two builders build the same thing)

The files are section 5t's **Files** list, the one list a builder follows. `src/outbound/` is absent (the ports are
handed
in). The implementations of operators' `PlanInputs` and `Resources` for a cross-file run are private (main's
`PhaseInputs`,
`PhaseResources`), in `src/domain/joined/service.rs`. Each concept's interface is a crate-private trait (`pub(crate)`),
as the generator writes every unlisted item.

How the moved code runs inside the crate (so two builders build the same thing):

1. **The per-file read** (`project_population`, build 139's `layout`, project.rs:52-121). For each distinct relation
   set among the loaded rules (`RowScope::Project` relations of `Programs::plan(rule).rule_demands(rule)`), split the
   set by `Description::needs_notes` (relations' unit service, named where called), probe `visit_of` for the in-visit
   part, run `collect` with empty contributions for the rest, refuse the set (`WholeProject`) on any `collect` error,
   partial or refusal, or a relation shape that is not one File column with no Node or Span cell; pack each kept
   relation once per file. A `ProjectRoot::Refused` root makes every set `WholeProject`.
2. **The hand-over** (frontier.rs:290-555). `FileHandover` is the `CarryNumbers` execute's `pack` is handed: `word` and
   `file` answer the worker's own numbers unchanged (ledger L38); `receive(.., &ScanScratch)` copies the texts past the
   seeded prefix from `ScanScratch::symbols()` into the `Handover`, as `World::transfer` does; `Carry::join` joins the
   workers' `Handovers` in file order, re-interns their words and calls `Tables::renumber` once per block.
3. **The closed read** (`cross_file`, batch.rs:700-752 and project.rs:403-580). Requests are grouped by (root,
   repository, inventory); each group's population is read once, over the union of its rules' project relations,
   with each listed file's notes and manifest from the joined hand-overs (empty for a file that sent none) through the
   held `LanguagePort`; each `RequestFile::Unread` adds its `Refused` to the population's refused list (and to the
   request's `RequestUnread`); a `ProjectRoot::Refused` root or a `collect` error refuses every rule of the group that
   reads the project with that text as `FileRefusal::Project(ProjectRefusal(text))`. The population is dropped after
   its last reader (`readers.release`, :864-869).
4. **The plan each rule runs** (batch.rs:782-783; closed_workers.rs:272-273). Each rule group runs the rule's own
   load-time plan, `Programs::plan(rule)` (ledger L24), through the injected `Run` from a `FileBuffers` opened per job
   (one per rule group on one store, one per shard on the scheduler); the emit node and each
   `Crossing.step` `n` are `PlanNodeId(n)` of that plan, lowered alone; `PlanInputs::phase` answers
   `RunPhase::AfterLastFile`, `kind_words` and `field_words` answer `&[]` (ledger L23); `FileBuffers::request_ended`
   after each request (ledger L25).
5. **The spread** (batch.rs:763-768; closed_workers.rs:188-331). With more than one worker, at least 128 works and more
   than one rule group, `WorkerCount` shards run on the scheduler, rule groups `skip(shard).step_by(count)`, each
   shard with one store and one dictionary seeded from the joined one (`Dictionary::share`, `Dictionary::seeded`);
   else every group runs on one store.
6. **The answer** (closed_workers.rs:1-140). A withheld input answers `RuleAnswer::Empty { partial }` and
   `skipped` (the inventory, or every syntax-rejected file); a `RequestFile::Absent` file read by a rule over the file
   inventory adds the partial "the file is not there: it has no row in the file inventory"; rows are located per file
   id with one clone of the injected `Locate`, `next_file` per file (batch.rs:849). A row the locate cannot place (no
   bytes, or an offset past them) is kept at line 0, column 0, never dropped or refused: build 139 types each row with
   `place: (0, 0)` (finish/answer.rs:338) and `Row::locate` sets it only when `coordinates.at` answers a point
   (answer.rs:223-227).
7. **The repeat check** (readers.rs:249-297, `Evaluated::{find, remember}`). An entry's inputs are compared as
   `same_rows` does (population.rs:430-446), through the table contract: the row counts (`TableRead::rows`), then
   each piece in order (`Tables::pieces` with a column whose `Tables::reach` is `KeyReach::EveryPiece`) by rows and
   cells (`TableRead::cell`); an entry's cells are `rows x` the step's `Shape` width, held here; the 4096-cell,
   16384-cell and 32-row limits stay. The pointer fast path has no contract form; a table with no `EveryPiece` column
   is not remembered (a miss, never a different answer). Decision 23.

### 5e. What it would take to remove this crate's design

None of the calls exists in the code today under these names; the shape exists twice (main's phase pair, build 133's
one call) and was deleted, not disproved. Nothing in the tip's speed depends on the absence of a seam here: the
phase's gains (section 7) are what is held and when it is released, not how it is called.

### 5f. Public items, counted, and what stops being public

| Side | Public items | Becomes |
|---|---|---|
| main | 20 + 5 trait methods (section 2) | all replaced: `CrossFileUseCase`, `Handover`, `CrossFileAnswer`, `CrossFileError` |
| tip | 183 (section 3) | 0 public; private here, or moved to execute, programs, plan, store, corpus, symbols (api.txt `# NO LONGER PUBLIC`, line by line) |
| drafted | 72 public lines: 43 USE CASES (the three use cases and the request, answer and value types they reach, `RequestFile` with 3 variants, `ProjectRoot` with 2, and `FileHandover`'s `CrossFileSink` and `CarryNumbers` impls), 4 PORTS, 25 FACTORIES (api.txt) | |

### 5u. Domain pattern (, bead ryo-fmx3.1.13.23.4.107 phase C)

- **Renames followed** (the domain pattern): `S: TablePort` -> `S: Tables` on every generic line,
  `TablePort::{pack, lend}`
  -> `Tables::..`, `&impl DictionaryUseCase` -> `&impl Lookup`, `InternUseCase::intern` -> `Intern::intern`,
  `RunUseCase::run` ->
  `Run::run`. No signature changes shape.
- **nu-hex 0.4.0** (, tm-entries.md 5b): two concepts. `population/`: interface `Population` (crate-internal) with
  `reach`
  (which project relations a request's rules read, `ProjectReach`) and `populate` (a `ProjectPopulation` from the
  language's
  project answer), called by `ProjectPopulationUseCaseImpl`. `carry/` (was `handover/`): interface `Carry` with
  `receive` (one
  file's `FileHandover` into the worker's `Handover`: pack each kept table, translate its symbol cells into the
  handover's layer)
  and `join` (the workers' `Handovers` in file order), called by `ReceiveUseCaseImpl` and `CrossFileUseCaseImpl`. Both
  services are
  stateless and called statically. Values move out of `types/`. Five tests: callers named; crossed once per project
  (`reach`,
  `populate`), per file (`receive`) and per run (`join`); fixtures = the real services over a two-file `Programs`;
  second backends
  = a population read from the cache, a carry that streams handovers instead of joining them; no `Option` (OWNER pass).

### 5o. No Option

Owner: "every time that you find an optional tease it apart fo more specific methods" / "optional is moronic". Three
`Option`s were in the listing's public lines, and `receive` took execute's `Carried<S>`, whose own Options went with it:

| Was | Two cases at the tip | Now |
|---|---|---|
| `receive(.., FileId, Carried<S>, ..)`, `Carried` holding `rows: Option<S::Table>`, `manifest: Option<ManifestText>` | `World::carry` vs `World::insert_empty`; a file with a manifest vs not (`Contribution`, `project.rs:277`) | `FileHandover` implements execute's `CrossFileSink` (`rows`, `none`, `notes`, `manifest`); `receive(FileHandover, &mut S, &dict)` packs after `scan` |
| `CrossFileRequest.population: Option<&ProjectPopulation>` | `Work::Closed.project: Option<usize>`, `None` when no rule reads a project relation (`batch.rs:318`) | no field: the closed read reads `inputs`, and whether a request reads a project is its rules' demands (decision 13) |
| `CrossFileRequest.files: &[(FileId, Option<&FileVersion>)]` | a file lint read, one it could not, one not there (`locate_closed` skips a file with no bytes; `absent_files`) | `files: &[RequestFile { Read { file, path, version }, Unread { file, refused }, Absent { file, path } }]` |
| `ProjectInputs.observe: Option<&dyn FileProject>` | `environment: Option<Arc<Environment>>`, else the bare `Authority` (`project.rs:54-57`) | `observe: &dyn FileProject`, always given: corpus answers `FileProject` with the memo or the bare authority |

Left as is: `ProjectPopulation::per_file -> bool` is a yes/no about a rule, not a missing value; it answers
`ProjectReach { PerFile, WholeProject }` (no-bare-bool). The tags of
`project_population` and `per_file` quote the tip's `Option<Layout>` as history only.

### 5s. System review

- **Send (V2, decision 2; store S4; lint L7).** Settled on the table sheet: `Tables::Packed: TableRead + Send + Sync`.
  `pack` runs at `CrossFileSink::rows` (M3); `Handover<S>` and `CrossFileAnswers<S>` hold packed tables; each
  cross-file job opens its own store from the injected factory; the join re-numbers each block once with
  `Tables::renumber` (M4) and the joined blocks are read in place through `Tables::population` (M5); no `lend`.
  Decision 2 is answered in the packed form.
- **Row 23's subject restriction (P3).** Plan's `Crossing.subject` (at load, operators' `SubjectScope`) -> operators'
  `PreparedProgram::subject_scope -> SubjectScope::{AdmittedBy(column), AllRows}`; the phase inputs answer
  `PlanInputs::phase()` with `RunPhase::AfterLastFile(AdmittedSubjects(..))`, the admitted file subjects; `run`
  restricts
  an `AdmittedBy` node (no Option, reconcile: were `PreparedProgram::subject -> Option<ColumnNumber>`,
  `PlanInputs::subjects() -> Option<&[CellWord]>` and plan's `Crossing.subject: Option<ColumnNumber>`). The tip's
  run-time plan walk (`subject_scope.rs`) is not carried.
- **Cross-file frame (V6).** Operators' `PlanInputs::phase()`; `PhaseInputs` answers
  `RunPhase::AfterLastFile(AdmittedSubjects)`.
- **V3, V4 (execute).** The split borrow: `ScanScratch` lends `(&mut S, &Dictionary)` through `FileBuffers::store` and
  operators 5.10, owner: "that should be DI'd in": no store lend: the cross-file run's own `FileBuffers` (opened from
  the factory this crate injects) does the store's work: `prepare`, `write`, `population`, `answers`, `release`
  `Resources::symbols` (operators); `file_tables` gets the language through the `ScanFile` it is called from.
- **Open:** P4 (`Reuse`, a seeded node result) has no line (no measured row of its own); decision 6 (`roots`) is the
  operators sheet's.

### 5t. Tastemaker (, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-cross_file`, `nu-hex-cross_file`,
`idiomatic-rust`; tm-entries.md) :
rows V2, V16, V32, V43, V78 FIXED.

- **Three use cases, one method each** (`use-case-methods`, V32): `ProjectPopulationUseCase::project_population`,
  `ReceiveUseCase::receive`
  and `CrossFileUseCase::cross_file` (was `run`, a method not named like its use case). Signatures otherwise unchanged;
  lint calls the
  three as it called the three methods.
- **Full paths** (`import-directions`, V16): `ryo_cross_file::inbound::use_cases::<dir>::interface::*` and
  `ryo_cross_file::inbound::use_cases::<dir>::use_case::*`; the root re-exports types only.
- **Use-case struct parameters** (`use-case-ports`, V43): `CrossFileUseCaseImpl<E: CrossFileEnv>` holds its environment
  (store factory, run, locate, spread, budget, kit) as its one type parameter and the language port as `Arc<dyn
  LanguagePort>`,
  crossed once per project; the scheduler is held by `SpreadService` as `Arc<dyn SchedulerPort>`, crossed once per job
  batch. `ReceiveUseCase<S>` is generic at the trait, and no method is generic over the store.
- **No bare bool** (V2): `ProjectPopulation::per_file -> ProjectReach { PerFile, WholeProject }`; `RuleBudget::check`
  answers `BudgetCheck { Fits, Exceeds }`.
- **Behaviour values** (V78): `ProjectPopulation` (`per_file`, the `ryo_execute::ProjectTables` impl) and `Handover`
  (`new`, `file`).

**Files.**

- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types and errors.
- `src/inbound/use_cases.rs`: `pub mod project_population; pub mod receive; pub mod cross_file;`.
- `src/inbound/use_cases/project_population.rs`, `project_population/interface.rs` (`ProjectPopulationUseCase`),
  `project_population/use_case.rs`
  (`ProjectPopulationUseCaseImpl`), `project_population/types.rs` (`ProjectInputs`, `ProjectRoot`),
  `project_population/use_case_test.rs`.
- `src/inbound/use_cases/receive.rs`, `receive/interface.rs` (`ReceiveUseCase`), `receive/use_case.rs`
  (`ReceiveUseCaseImpl`), `receive/use_case_test.rs`.
- `src/inbound/use_cases/cross_file.rs`, `cross_file/interface.rs` (`CrossFileUseCase`), `cross_file/use_case.rs`
  (`CrossFileUseCaseImpl`),
  `cross_file/types.rs` (`CrossFileRun`, `CrossFileRequest`, `RequestFile`, `CrossFileAnswer`,
  `CrossFilePartial`, `PartialPlace`,
  `CrossFileAnswers`, `RequestUnread`, `RequestNumber`, `BudgetCheck`), `cross_file/errors.rs` (`CrossFileError`),
  `cross_file/use_case_test.rs`,
  `cross_file/acceptance.rs` + `cross_file/acceptance.feature` (build 133's two scenarios), `cross_file/fixtures.rs` +
  `cross_file/fixtures/contract.rs`.
  `cross_file/use_case.rs` holds the driver only: `CrossFileUseCaseImpl<E>`, `CrossFileEnv`, `new`, and `cross_file` =
  the tip's `finish_projects` (batch.rs:664-886, 223 lines), `locate_closed` (check_session.rs:284-298) and main's
  budget guard; it calls the concepts below.
- `src/domain/population.rs`, `population/interface.rs` (`Population`) (nu-hex 0.4.0, concept 0.2.0, PATTERN.md),
  `population/service.rs` (+ `service_test.rs`:
  `PopulationService`, `impl Population for PopulationService`), `population/types.rs` (`ProjectReach`), value
  `population/project_population.rs` +
  `project_population/value.rs` + `project_population/value_test.rs` (the owned `ProjectPopulation<K>`, K = the
  store's `S::Packed`: its packed blocks per (relation, file), one layout per relation set; pick 4).
- `src/domain/carry.rs`, `carry/interface.rs` (`Carry`), `carry/service.rs` (+ `service_test.rs`: `CarryService`, `impl
  Carry for CarryService`,
  and `FileHandover`'s `ryo_execute::CrossFileSink` impl), `carry/types.rs` (`FileHandover`, `Handovers`), value
  `carry/handover.rs` +
  `handover/value.rs` + `handover/value_test.rs` (`Handover`). The directory was `handover/`; renamed `carry/` so the
  interface does not
  take the name of the value `Handover`. `carry/service.rs` takes frontier.rs:290-300, 304-406 and 448-555 (222 lines).
- five more crate-private concepts, each
  `src/domain/<c>.rs` (`pub mod interface; pub mod service;` `#[cfg(test)] mod service_test;`), `<c>/interface.rs` (one
  `pub(crate)` trait),
  `<c>/service.rs` (`<C>Service`, stateless, and `impl <C> for <C>Service`), `<c>/service_test.rs`. Each file's tip
  lines are within 400:
  - `src/domain/joined.rs`, `joined/interface.rs` (`Joined { inputs, release }`: a request's joined inputs over its own
    files in file order, or `RuleAnswer::Empty` with its partials and skipped files when an input was withheld; a
    carried table released after its last reader), `joined/service.rs`
    (frontier.rs:407-436, closed_workers.rs:1-140,
    main's `PhaseInputs`/`PhaseResources`: the private `impl PlanInputs` and `impl Resources` of a cross-file job; about
    270 lines), `joined/service_test.rs`.
  - `src/domain/last_reader.rs`, `last_reader/interface.rs` (`LastReader { count, release }`: last-reader counts per
    carried table over every request
    of the call; one reader done), `last_reader/service.rs` (readers.rs:1-209, main's `uses_of`; about 225 lines),
    `last_reader/service_test.rs`
    (readers.rs:210-248, main's handovers and reads cases).
  - `src/domain/repeats.rs`, `repeats/interface.rs` (`Repeats { prior, remember, seed }`: an equal rule over equal
    inputs answered once in the call;
    a node result seeded through operators' `FileBuffers::seed`, M17), `repeats/service.rs` (readers.rs:249-297,
    finish/session/reuse.rs; about 120 lines),
    `repeats/service_test.rs`.
  - `src/domain/evaluate.rs`, `evaluate/interface.rs` (`Evaluate { program }`: one cross-file program over a request's
    joined inputs and hosted tables through operators' `Run::run`, `PlanInputs::phase` answering `AfterLastFile`,
    answers published by execute's `AnswerTable { table, prepared }.publish(&AnswerWords::new(), ..)` with
    `AdmittedFiles::Listed` and each row's place from the `Locate` clone through the closure),
    `evaluate/service.rs`
    (finish/session.rs:33-284, hosted.rs:136-185; about 300 lines), `evaluate/service_test.rs`.
  - `src/domain/spread.rs`, `spread/interface.rs` (`CrossFileSpread`, a PORT: the call's cross-file work on the
    scheduler's workers only for a large cohort, batch.rs:766, as `WorkerCount` shards, each opening its store from
    the injected factory with its `WorkerShare`; else on one store),
    `spread/service.rs`
    (closed_workers.rs:188-331; about 145 lines), `spread/service_test.rs`.
  `CrossFileUseCaseImpl` calls `LastReader`, `Joined`, `Repeats`, `Evaluate` and `Spread` statically through their unit
  services, as 5u's
  population and carry; they hold nothing. `src/domain.rs`: `pub mod population; pub mod carry; pub mod joined; pub mod
  last_reader; pub mod repeats;
  pub mod evaluate; pub mod spread;`.

### 5j. Injection (, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `..` with
its old text.

- `cross_file(&self, CrossFileRun<'_, Self::Store>, Handovers<Self::Store>)`: the opener argument (`&St`,
  `St: Fn(WorkerCount)
  -> S + Sync`) and the method's `<S, St>` go; `CrossFileUseCase` gains `type Store: Tables`, and
  `CrossFileUseCaseImpl<F>::new(language, scheduler, stores: F)` holds the factory (form A: one generic parameter; the
  two
  ports stay `Arc<dyn ..Port>`, crossed per project or job batch). Each cross-file job opens its stores from it on its
  own
  thread with the job's active workers as the `WorkerShare` (`FileBuffers::open(&self.stores, share)`).
- `ReceiveUseCase<S: Tables>` is generic at the trait (its impl holds nothing and serves any store), and `receive(&self,
  FileHandover<'_, S>, &ryo_execute::ScanScratch<'_, S>)` takes the worker's scratch in place of `&mut S` and
  `&impl Lookup`: it packs nothing (execute packs at `rows`) and reads the texts past the seeded prefix through
  `ScanScratch::symbols()`.
- The population's `ProjectTables::file_tables` receives the worker's scratch from execute (no store argument).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public
lines: 46 before, 46 after (36 USE CASES, 0 PORTS, 10 FACTORIES). 0 lines are listed private, each with its reason.
USE CASES: the three use cases, the hand-over calls lint makes (`Handover::new`, `Handover::file`,
`ProjectPopulation::per_file`), and project's impls of execute's two ports. FACTORIES: the three services. Nothing goes
private. J3: now 51 public lines (41 USE CASES, 0 PORTS, 10 FACTORIES) after the and lines

### 5df. Data flow (, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is
tagged `..`. Build 139's mechanisms are moved, not redesigned.

- **`CALLS` `Description` and `Profile`** (dataflow.md D17, D18; dataflow.py: both unreached): build 139's population
  splits the relations read
  in the visit by `needs_notes` (executor check_session/project.rs:62, moved to `project_population`), and writes the
  operator ledger around its stages and the cross-file run (`enter`/`leave`, project.rs:423-569;
  replay/batch.rs:676-810;
  `flush`, replay/closed_workers.rs:308); the listing's `# DATAFLOW` comment names both.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 46 boundary tests through `ProjectRootExecution` | main `execution/tests/boundary_contract/project_phase` (21 files) | **restated** against `CrossFileUseCase::cross_file`; 36 here, in section 11. Of them, `cutting` (3), `rewrites` (7) and `lineage` (1) test the plan's cut and rewrites: they go to domain/plan's sheet; the other 35 (applicability, axis, consumers, declared_empty, grouping, members, merged, named_selection, negative/deferral, pass, population_reads, restoration (7), row_by_row, settle, skipped_frontier, text_identity, union) stay here |
| handovers 8 rows, reads 3 rows | main `RT/project_pass/service_test/{handovers, reads}` | **restated**: "held once", "goes after its last occurrence", "past its count reads a released handover" are the release contract of perf rows 7 and 23 |
| frontiers 3 rows | main `RT/frontiers/service_test.rs:34, 42, 50` | **restated** as withheld-input refusals (R1) |
| core `cross_file` 11 tests, 16 rows | main `core/src/application/cross_file` | **restated**; `rendering` (2 rows) goes with rendering to application/execute |
| project budget 3 tests, 6 rows | main `core/.../lint/use_case_test/project_budget` | **restated** against the budget `Fn` (decision 5) |
| `refusal_order/frontiers` 2, `project_input` 1, `frontier_coverage` 2 | main | **restated** |
| 8 `compile_fail` doctests | main `project_phase/interface.rs:14-47`, `types.rs:98`, `observation_stage/interface.rs:17-45` | **restated**: `Handover`'s fields cannot be reached; `CrossFileUseCaseImpl` cannot be built without its ports |
| `a_shared_frontier_lives_until_its_last_closed_reader` | tip `readers.rs:215` | **carried**, restated through `run` |
| `a_declaration_is_told_by_its_content_not_by_the_room_it_was_in` | tip `population.rs:681` | to outbound/store (carried schemas are layout) |
| the two `project_test.rs` tests | tip `project_test.rs:127, 158` | **carried here**: they compare a file's slice (`ProjectTables::file_tables`) with what `run` reads of the same project; both sides are this crate's |
| 1 test, 2 scenarios | B133 `engine/.../project/{use_case_test.rs:53, acceptance.feature:6, 12}` | **carried** as this crate's acceptance feature |
| a contract test every implementation runs | none | **MISSING**: `fixtures/contract.rs` with the planted bugs: release before the last reader; a table kept after it; answers depending on worker order; a withheld input answered as empty; a project relation read twice; a file's slice differing from the population `run` reads |
| an allocation test of the phase | none | **MISSING**: peak must not grow with files times cross-file rules (the 9,488 -> 1,874 MiB gain has no gate but the images) |
| main's `Observed` fixture trait (ledger row 127, `boundary_fixture/fixtures.rs:241`: a finished file's observed readiness, which a capturing control requires) | main `execution/tests/boundary_contract` | **restated** with the 35 boundary tests above, as a private helper of this crate's restated suite; no public trait |

### 6n. Hot data stays in the store: zero allocations per cell in the cross-file run (, bead ryo-fmx3.1.13.23.4.116)

Owner: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". PATTERN.md section 8 gives the five layers. These are layer 4 for `receive` and
`cross_file`. They are new; the "allocation test of the phase" row above is the peak half of the same gap.

**The fixture** (`tests/allocations.rs` and `tests/crossings.rs`, two test binaries, one `#[test]` each). It is built as
PATTERN.md section 7's testing line says. `CrossFileUseCaseImpl::new(language, scheduler, stores)` takes these
collaborators:

- a fixture `LanguagePort`;
- `ryo_scheduler`'s fixture scheduler, which runs one worker on the test's thread;
- the table fixtures' `CountingStore` as the `StoreFactory`.

`ReceiveUseCaseImpl` gets the same store. Four files each hand over one relation of N rows. Each relation is packed
once, when `CrossFileSink::rows` takes it (M3).
One cross-file rule joins the four on a key column and keeps the rows whose subject is admitted. The table fixtures'
`CountingAllocator` is the binary's `#[global_allocator]`.

| Test | What it asserts | Why |
|---|---|---|
| `cross_file_allocates_nothing_per_cell` | one warm-up run at N = 100,000 per file; then the allocations of `receive` for the four files, and of `cross_file`, are equal at N = 1,000 and at N = 100,000 per file. The answer equals a plain expected table | a hand-over is packed by the store and lent back by the store; neither the phase nor its kernels copy a cell into anything project owns |
| `cross_file_crossings_equal_the_cells_read` | per run: `owned_cell == 0`; `fact_cell + fact_at == 4 * N` (the key column of each lent table, each cell read once); `pack == 4` at the four files' `CrossFileSink::rows`, `renumber` once per block at the join and `population` once per joined input, no `lend`; `read`, `write`, `distinct` and the cursors are equal at both N | the table spike C's counters (domain/table/spec.md section 8): a lent table is read in place, and set calls never scale with rows |
| `project_tables_allocate_nothing_per_cell` | after one warm-up file, the allocations of `ProjectTables::file_tables` for one file are equal at 1,000 and 100,000 project rows of that file; `owned_cell == 0` | the file's slice of the project is written into the worker's store once per file, never through a cell list of this crate's F3: `file_tables` touches hot data once per file and had no test |

`PlanInputs::Input<'a>` is `TableRead + Copy` (operators listing, ). Project's inputs therefore give the reader of a
lent or hosted table, never a table or a buffer of their own; the compiler holds it. Never in a release build: the
fixtures sit
under `ryo_table`'s `fixtures` feature, a `[dev-dependencies]` entry (tm-entries.md 6c).

Tests a work order copies into `tests.tsv`:

| source_rev | source_path | test_name | destination_path | kind |
|---|---|---|---|---|
| - | - | cross_file_allocates_nothing_per_cell | crates/application/idiomatic-sh-ryo-cross_file/tests/allocations.rs | new |
| - | - | cross_file_crossings_equal_the_cells_read | crates/application/idiomatic-sh-ryo-cross_file/tests/crossings.rs | new |
| - | - | project_tables_allocate_nothing_per_cell | crates/application/idiomatic-sh-ryo-cross_file/tests/allocations.rs | new |

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names project, and what in the draft keeps each:

| Row | Gain (measured) | What in the draft keeps it |
|---|---|---|
| 4 | project environment only for files whose language uses the project (without it: +25% CPU, +70 MiB on a workspace with no Python file) | the decision is the language's, at link (`uses_project`, `walk/interface.rs:80`), and the environment moves to outbound/corpus (decision 4); this crate never builds an environment, and `cross_file` reads project relations once per (root, repository, inventory) only for relations a loaded cross-file rule reads (`Programs::plan(rule)`), never per file |
| 7 | file-local rules leave the cross-file phase; closed inputs released after the last reader (dagster 26.13 -> 22.12 CPU-s, 1,245.4 -> 477.0 MiB) | `receive` takes only what execute sends through `CrossFileSink`, and execute carries only the cut inputs of rules `Programs` marks cross-file (R1, R2); `run` keeps a last-reader count per carried table and releases it inside the run, with no caller call (the tip's `World::release` becomes private); ADV: the last reader is counted over every request, which needs `run` once per call (V1), and the unobserved columns carried with no payload are `Tables::pack`'s constant columns, handed the columns the cut reads (R3c answered, table decision 9) |
| 23 | shared project populations; closed capture by subject (peak 9,487.7 -> 1,874.2 MiB; project 29.3 -> 3.6) | the joined input is read by key, pieces in hand (`Tables::pieces(&joined, column, key)`, `Tables::reach`; build 139's `Population::find`, `contains_keys`, `neighbors`, `probe`, population.rs:490-567), `full()` made once for a whole read (R3b); equal producers share one held table across rules (R2's producer identity; main's "held once"); ADV: one closed population per project shared by every request that reads it, dropped after its last reader (decision 12); the joined input is a store table over pieces (R3b), the key read through the carried posting taken only in operators' cross-file frame (R7); "project 29.3 -> 3.6" is the subject restriction (`subject_scope::restrict`), which needs plan's subject column (R9) and operators' node restriction (R7): not inside this crate |

Row 14 (warm store, a full hit answered before preparation) and parked row 53 (findings-only cache) touch this crate
through decision 3: on a full scope hit (every file key hits, observed project files current) lint replays the
cross-file rules' last answers from the cache's `KeptScope.whole` and this crate's phase is not entered, so no
`run`, no `receive` and no carried row is made; on any miss the phase runs over every file. Nothing in this interface
changes for it (the cache sheet's decision 3, part of its draft per review B6).

Other rows that touch this crate's files: 18 (answers as packed tables per rule, no per-row callback: each
`CrossFileAnswer` holds one execute `RuleAnswer::Rows` table per rule, not build 133's `FoundRows::found`); 1 (the cut
computed once when rules load: read from
`Programs`, never recomputed here); 2 and 53 (frontier columns never cross the cache port: no call in this interface
writes or restores carried rows, decision 3). Row 13 (frozen and shared, not copied per worker) is not carried:
`Handover::new` seeds its dictionary per worker (M12, REVERT). Made room for: the small kept store (row 53) by
decision 3.

**History against the draft (aim 3).** Would have landed inside this crate alone: the release half of row 7
(`1088432864`, `a7916c7e8e`: release closed captures after the last reader is private here, `World::release` is no
caller's call), the whole-answer repeats (`readers::Evaluated`; ADV: `Reuse`, a node result seeded into the executor,
needs operators), the joined input read by key once the store offers a table over pieces and a frozen shared table (R3),
and the cross-file jobs' spreading over the scheduler with its cohort threshold. Would still cross:
row 7's carry half (`bdc48ef28f`: which columns a file carries is the plan's cut, read by execute; programs, plan,
execute), row 23 (`312e6c6d46`, `17f80fc862`: the shared population and closed capture by subject need the store's
sendable table and the table's `matching`, R3, beside this crate; ADV: and the subject restriction needs plan, R9, and
operators, R7), row 4 (`4d46c2f80e`: language at link, corpus's
environment), row 13 (programs, symbols, and here only `Handover::new` over the frozen dictionary), rows 2 and 53 (cache
and lint; under decision 3 nothing here changes), and the budget guard (lint asks the memory port, this crate takes the
`Fn`).

## 8. Benchmarks that cover it

| Benchmark | What it reaches for today | After the draft |
|---|---|---|
| the four whole-run images (`executor/benches/lint_image`: `vec`, `vec_ts`, `vec_rust`; `tm`) | the SDK only | unchanged: the measure of "not lost" for rows 4, 7, 23 (peak and CPU) |
| the phase clock in the SDK's measurement and the Tastemaker check's report | `c.project + c.project_workers_cpu` (`entry.rs:363`), printed as `project=` in `CHECK_SESSION` (`session/measure.rs:61`), read by the benchmark crate (`profile_evidence.rs:253`) and by the Tastemaker check (below) | the edge times `CrossFileUseCase::cross_file` and adds the run-counters adapter's reading at `cross_file.spread.job` (build 139's `project_workers_cpu`, the cross-file jobs' CPU off the owner thread, jobs.rs:13, replay/batch.rs:775; the edge's timing alone misses it); the column keeps its name and meaning |
| Tastemaker check `measure.py` | the "project" column | unchanged |
| Tastemaker `benchmarks/project/live/capture.rs` | `replay::batch_mode*`, the executor's driver | calls the SDK, as the images do |
| Tastemaker `benchmarks/project/store_matrix.py` | a "closed-contribution" row of the kept store | changes meaning with decision 3: no carried rows are kept |
| Ruff, Oxlint, Clippy and Tastemaker parity suites | the SDK | unchanged; the 7 of 413 Ruff programs that are cross-file (`rows-trace.md`, "Only 7 of 413") are the parity proof here |

```text
replay::batch_mode_with_workers(&readers(linked), manifest, output, None, workers, completed);  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:23
"project": "Project phase",  @2a207464c:crates/tastemaker/benchmarks/check/measure.py:52
.find_map(|line| line.strip_prefix("CHECK_SESSION live "))  @2a207464c:crates/ryo/crates/benchmark/src/application/profile_evidence.rs:253
[c.prepare, c.read_parse, c.screen, c.evaluate, c.project + c.project_workers_cpu, c.assemble + c.delivery_workers_cpu]  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:363
```

No divan bench measures the phase on either side.

## 9. Checks

IMPORTS: table, tree, symbols, relations, operators, plan, programs, execute, language, scheduler, corpus, measure
IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments`
(each crate's spec.md section 9; PATTERN.md section 9)
CROSSED: per file

- Directions: domain (`table`, `tree` for `ryo_tree::Locate`, the one locate code, decision 8, `symbols`, `relations`,
  `operators`, `programs`), outbound (`language`, `scheduler`),
  application `execute`, which comes before `project`. Not `store` (generic over `Tables`), not `cache` (nothing
  crosses it), `corpus` for `FileVersion` only (ADV: a request's file versions, to locate rows, decision 8; the disk
  observation still comes in as the language's `FileProject`), `plan` only where `Programs` hands plan types (the cut is
  read through `Programs::cut`, never computed here).
- Ports this crate needs, declared by shared crates (, A3): `ryo_language::LanguagePort` (outbound/language; used by
  cross_file,
  inbound/lint and inbound/validate), `ryo_scheduler::SchedulerPort` (outbound/scheduler; used by cross_file,
  inbound/lint and edges/sdk),
  `ryo_table::StoreFactory` (domain/table; used by cross_file, application/execute and domain/operators, implemented by
  outbound/store).
  Ports this crate implements, declared by their user: execute's `CrossFileSink` and `ProjectTables`.
- Layout words: none. `Handover` is opaque; carried rows cross as `S::Packed` and answers as `S::Answers`; `Words`,
  `Block`, `Population`, `Vec<u64>`,
  `Rc<Table>` are private or the store's. Checked on the listing, not only stated (review section C): no signature
  in api.txt (a `pub` or `impl` line before its tag) names `usize` or `u64` (grep); the bare `Vec`s are `Handovers(pub
  Vec<Handover<S>>)`
  (a newtype for that reason) and `CrossFileAnswers.rules: Vec<CrossFileAnswer<S>>`, a public field of answers, not a
  layout.
- Same-layer import (review B10): this crate imports application/execute (`CrossFileSink`, `RuleAnswer`,
  `ProjectTables`), an edge the plan's direction table does not allow and `check-graph.py`'s MAY
  does. The draft assumes the owner ratifies "same-layer imports allowed when acyclic" (decision 7).
- Crossings (ADV): `project_population` once per project per call; `receive` once per file; `file_tables` (execute's
  port, implemented
  here) once per file; `run` once per call; inside `run`, operators' `run` once per node per cross-file program and
  `Tables::pieces` once per key set, each piece read in hand, never once per row or cell. `S` is a generic everywhere.
  The `dyn`s, none on a hot path: `Arc<dyn LanguagePort>` (once per project read), `Arc<dyn SchedulerPort>` (once
  per job batch), `&dyn HostTables` (once per request) and `ProjectInputs.observe` (once per entry looked up, as
  execute's `ScanFile.observe`); execute's own port is `&dyn ProjectTables` by its choice (once per file). ADV:
  the joined input's state (whole form, postings) is built once per run and held, never per kernel, per key or per cell
  (the spike's lesson: a reader built per cell cost about 28 Ir each); no `Send` bound on the store or its tables; only
  `S::Packed` and `S::Answers` (Send + Sync) cross threads, and each job opens its own store
- Nu-hex: section 5t (Files). Sealed: no public trait here is meant to be implemented outside the crate except by tests;
  a
  sealing decision is not made (section 11).

## 10. Decisions for the owner

1. **The name.** Example: `pub trait ProjectUseCase` already exists at
   `language/src/inbound/use_cases/project/interface.rs:27`
   on both sides; inbound/lint imports both crates, so two traits of one name meet there.
   (A) crate `project`, trait `ryo_project::ProjectUseCase`: two definitions of one word. (B) crate renamed
   `idiomatic-sh-ryo-cross_file`, trait `CrossFileUseCase`; the language's untouched. (C) keep `project`, rename the
   language's trait `ManifestUseCase` in all nine languages and the SDK's author surface. Why it matters: "one
   definition per concept"; in Ryo "project" already means the repository's manifests (`RowScope::Project`,
   `ProjectFacts`, project relations), which this crate also reads. **My pick: B**; main's own word was `cross_file`.
   The draft's trait is already `CrossFileUseCase`; B renames only the package.
   Accepted (owner: accept all picks for now): the crate is renamed `cross_file`: package `idiomatic-sh-ryo-cross_file`,
   library `ryo_cross_file`; its trait is already `CrossFileUseCase`.
2. **How a carried table crosses workers** (R3a). Example: the tip copies each carried table into a `CarriedBlock` on
   the
   worker and back into a `Block` on the coordinator (`population.rs:618, 629`), and separately shares read-only
   `Arc<[Words]>` blocks with the closed workers (`SharedBlock`, `population.rs:172`); main kept them in a port with a
   spill adapter. Why: the store pools columns per thread and the plan releases a table on the worker that made it;
   carried
   tables break that. What we get: one way, owned by the store. **My pick:** a finished table can be frozen into a
   read-only, `Send + Sync` table any worker reads (the tip's sharing path, no copy), added to the table contract
   before its spike. Made: no spill adapter is built (store decision 3). ADV: no longer optional: `receive` and `run`
   are
   drafted with `S::Table: Send + Sync`, and without a store that meets it the multi-worker path does not compile.
   Accepted (owner: accept all picks for now): a carried table crosses workers as a finished table frozen read-only,
   read by any worker with no copy; no spill adapter is built.
   a carried table leaves the worker as build 139 carries it: `Tables::pack` is `World::carry` (`frontier.rs:304-405`),
   once per file per crossing at `CrossFileSink::rows`, into `S::Packed`, the tip's `population::Block`; the coordinator
   re-numbers each worker's blocks once (`Tables::renumber`, the tip's `CarriedBlock::receive`; `World::receive`,
   `frontier.rs:498-555`), and cross-file kernels read the joined blocks in place (`Population`); no `lend`. A frozen
   read-only table any worker reads is a later perf iteration. The pick above is withdrawn.
3. **No carried row crosses the cache; on a full scope hit the cross-file phase is not entered** (reworded by review
   B6). Example: `world.restore_frontier(slot, parts)` (`stored.rs:1160`) refills `World` from the kept store; those
   blocks are 48.9 of fastapi's 53 MB store. Why: perf row 53 (findings only: fastapi 840 KB store, 23 ms warm) keeps
   no frontier block; the first draft said "cross-file rules run again every time", which loses the warm cell (Django
   32 ms at build 139 against K's 87 ms). The cache sheet's decision 3, now part of its draft, keeps the cross-file
   rules' last answers per scope and replays them when every file key hits and the observed project files are current;
   then lint never enters this phase. What we get: the store keeps findings, never carried rows; an unchanged rerun
   costs this crate nothing; a run with any miss runs the phase over every file (one edit: the cross-file cost stays,
   stage 3 work as the cache sheet's decision 5 says). **My pick: as reworded**, measured under decision 6.
4. **The disk leaves this crate.** Example: `Authority::observe` calls `std::fs::metadata` (`project.rs:327`) and the
   SDK builds `Environment` (`entry.rs:432`), a memo of disk lookups shared by every file's visit and the project read.
   Why: an application crate does no I/O; both execute and this crate need the memo, and execute cannot import this
   crate. **My pick:** `Environment` and `Authority` to outbound/corpus, offered as the language's `FileProject` (the
   tip already has `impl l::FileProject for Environment`, `project.rs:629`); this crate and execute see only the trait
   object (`ProjectInputs.observe`, `ScanFile.observe`). The SDK then names no type of this crate's. (The per-file read
   of project relations stays here, behind execute's `ProjectTables`, as execute's sheet decided.)
   Accepted (owner: accept all picks for now): the project's disk lookups (`Environment`, `Authority`) move to the
   corpus crate, offered as the language's `FileProject`.
5. **The budget guard.** Example: main checked `within(memory.resident_bytes()?, run.budget, ..)` before each project
   rule (`ordinary/service.rs:34`, 6 case rows); the tip has no bound. It is a designed contract with no caller today.
   (A) restore it as `CrossFileRun.budget: &dyn Fn(RuleOrdinal) -> bool` (drafted), the edge asking the memory port, a
   refused rule answered `RuleAnswer::Refused(FileRefusal::OverBudget)` (R1, on execute's api.txt since ); (B) drop it,
   in your
   words. **My pick: A.**
   Accepted (owner: accept all picks for now): main's per-rule memory budget guard is restored; a refused rule
   answers "over budget". The guard is the injected `CrossFileEnv::Budget: RuleBudget` (no behaviour as request data).

6. **Measure before agreeing (review B6).** Example: the warm and one-edit cells of the bar table on ba657e79b (K) plus
   the cache sheet's decision 3, against build 139 (Django warm 68.8 ms, one edit 2,469 ms CPU; stage-3
   bars 32 ms and 177 ms; K 475 ms). Why: aim 1, every
   cell at build 139 or better; decision 3 above and the cache's decision 3 are unmeasured. What we get: the owner
   agrees this sheet and the cache sheet on figures, not on a claim. **Recommend (the review's): measure both cells.**
   Measured at the gate: Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU,
   one worker, measured with window-warm.py, checks/stub-workspace.py) beyond their noise floor (gate-outcome.md), with
   the cache's decision 3; a check, not a choice (not the stage-3 bars 32 ms and 177 ms).
7. **Same-layer imports (review B10).** Example: `impl ryo_execute::CrossFileSink<S> for FileHandover` and
   `impl ryo_execute::ProjectTables<S> for ProjectPopulation` import application/execute; the plan's direction
   table lets application import domain and outbound only, `check-graph.py` lets application import
   application. Why: one type for the hand-over on both sides, one population builder (execute's decision 3).
   **Recommend (the review's first option): ratify "same-layer imports allowed when acyclic" and write it into the
   directions of `checks/check-graph.py`.** Accepted (owner: accept all picks for now): same-layer imports are allowed
   when there is no loop (`project` imports `execute`), written into the plan.
8. **Who locates a cross-file row (ADV, adversarial review V7).** Example: the tip locates closed rows after the run,
   from the bytes each file's visit verified (`locate_closed`, `check_session.rs:284`, called at `batch.rs:849`);
   execute
   locates per-file rows while the tree is lent, and its `RuleAnswer::Rows` says "rows already located". (A) `run`
   locates, from `CrossFileRequest.files`' `FileVersion`s (drafted), with the byte-to-line code in one place both crates
   call (today private to execute); (B) cross-file rows leave unlocated and lint locates them, so `RuleAnswer::Rows`
   means
   two things. Why it matters: one meaning of a rule's answer; no file opened twice. **My pick: A**, the shared locate
   code in domain/tree, concept `locate/` (`ryo_tree::Locate`, `LocateService`), which reads only bytes and an offset
   and
   which execute also calls (core's
   `FindingCoordinates` and `finish::{fill_line_starts, place_in}` move there, domain/tree moves.tsv).
   Accepted (owner: accept all picks for now): `run` works out a cross-file finding's line and column from the bytes
   each file was read with, using the locate code shared with execute.

9. **(SYS) `Reuse`: a node result seeded across requests (P4).**  Example: the tip's `exec.run_memo[i] = Some(table)`
   (session.rs:217); operators' `FileBuffers` has no entry for it. Why: no perf-gains row measures it alone, and
   carrying it adds a seeding call to operators that only this would use. What we get: a smaller operators surface;
   row 23's measured subject restriction is carried (plan `Crossing.subject`, operators `subject_scope` and
   `RunPhase::AfterLastFile(AdmittedSubjects)`). Pick:
   **not carried**. Made (owner: make it now): `Reuse` is not on any listing; nothing of
   it is built.
   `Reuse` is carried: a node result seeded from the reuse memo (`session.rs:205-221`) through operators'
   `FileBuffers::seed`; dropping it is a later perf iteration. The pick above is withdrawn.
10. **Unread files of a cross-file rule: per call or per request.** Example:
    `CrossFileAnswers.unread`
   was one list for the whole call; the tip keys it by project (`project_unread`). Why: each lint request gets its own
   report; one list per call loses which request asked. **Recommend: per request.**
   Accepted (owner: sure.): per request: `CrossFileAnswers.unread: Box<[RequestUnread]>`, `RequestUnread` (its
   `request: RequestNumber` and its refused `files: Box<[ryo_language::Refused]>`, api.txt); lint puts each into that
   request's report.
11. **Where the project population's cells live (, F2).** Example: build 139 keeps each project relation's rows
   per file as `Part { rows: HashMap<String, Vec<u64>> }` inside `Layout` (`check_session/project.rs:29-34`), filled
   once per
   project and copied into each file's tables by `Layout::slice`; moves.tsv moves that as "a store-independent
   population
   (plain data)". PATTERN.md section 8 says no owned cell list sits in a type outside table and store, and
   `no-cell-copies`
   (a) refuses `Vec<CellWord>` in a struct field (tm-entries.md 6b), so the builder cannot build it as written. Why
   it matters: hot data stays in the store (owner), and the owner struck build 139's `column_into` copy for the same
   reason (mechanisms.md M6, REMOVED: "unless we can capture this as a tm violation we need to stub it out right now").
   (A) The store holds them: `ProjectPopulationUseCaseImpl<F>::new(language, stores: F)` opens a store for the read, the
   language fills it through `RowWriter`, each relation is packed once per file (`Tables::pack`, one block per
   (relation,
   file), as `Part.rows` keys rows by file), and `ProjectPopulation<'a, S>` holds the `S::Packed` blocks (Send + Sync);
   `file_tables` makes the file's table with `Tables::population(&[&block])` in the worker's store. This changes four
   listing lines here (`ProjectPopulation<'a, S>`, `RequestProject<'r, S>`, the factory, the `ProjectTables` impl) and
   the
   callers in inbound/lint, edges/sdk and edges/cli. (B) Keep build 139's plain rows and exclude
   `src/domain/population/**` of this crate from `no-cell-copies`, recorded as the owner's exception: no listing
   changes.
   **My pick: A**: it is build 139's own keying (rows by file), held where the rule puts cells, and the store already
   has the two calls it needs (`pack`, `population`).
   Accepted (owner: "sure whatever those look fine"): A: the store holds them: `ProjectPopulationUseCaseImpl<P,
   F>::new(language, profile, stores)` opens a store for the read, the language fills it through `RowWriter`, each
   relation is packed once per file (`Tables::pack`), and `ProjectPopulation<'a, S::Packed>` holds the blocks;
   `file_tables` writes each file's share into the lent writers by reading the block in place (build 139's `slice`), so
   execute's `ProjectTables` signature is unchanged; lint holds `Arc<dyn ProjectPopulationUseCase<S>>` directly. The
   population is the owned `ProjectPopulation<S::Packed>` (decision 21) and is lent to each file's visit only; the
   cross-file run reads the closed population itself (decisions 12, 13).

12. **The two project reads (ledger L37).** Example: build 139 reads `layout` before the files with empty
    contributions, keyed by (root, authority, inventory, relations) (batch.rs:293-298), and `collect` in
    `finish_projects` with each file's notes and manifest (batch.rs:700-752). Outcome: `project_population` is
    `layout`, one read per distinct project relation set of the loaded rules; `cross_file` reads the closed population
    from the hand-overs through the held `LanguagePort`, once per (root, repository, inventory), unread inputs refused
    with lint's `Refused`, dropped after its last reader. Made: a reading of the code.
13. **The run is lent no population.** Example: the per-file `Layout` is not what the closed run reads
    (project.rs:58 against :403). Outcome: `CrossFileRequest { inputs, rules, files, hosted }`, no population field
    and no type parameter; whether a request reads a project is its rules' demands (batch.rs:318). Made: structure.
14. **The carried words (ledger L38).** Example: `World::transfer` hands the coordinator the worker's words past the
    prefix (frontier.rs:437-493). Outcome: `CarryNumbers::word` and `file` answer the worker's own numbers;
    `receive` copies the texts past the seeded prefix from `ScanScratch::symbols()`; the join renumbers. Made: a
    reading of the code.
15. **The plan the run runs (ledgers L24, L25).** Example: `finish::Exec::new(plan)` per program (batch.rs:782-783),
    per program per shard (closed_workers.rs:272-273), `release_request` per request (batch.rs:857). Outcome:
    `Programs::plan(rule)` from a `FileBuffers` per job; a step `n` is `PlanNodeId(n)` of that plan; `request_ended`
    per request. Made: a reading of the code.
16. **The spread (ledger L39).** Example: `count = workers` shards, `skip(shard).step_by(count)` (batch.rs:763-768).
    Outcome: `SpreadService::new(scheduler, WorkerCount, kit)`; three cohort conditions (no kept store always holds
    under decision 3). Made: a reading of the code.
17. **A withheld input (ledger L40).** Example: `Inputs::Withheld(Reported::skipped(inventory))`
    (closed_workers.rs:97-101) and every file syntax-rejected (:118-121). Outcome: `RuleAnswer::Empty { partial }` and
    `CrossFileAnswer.skipped`. Made: the code's way.
18. **The answers' words (ledger L41).** Outcome: no dictionary in `CrossFileAnswers`; each `RuleAnswer::Rows` carries
    its `AnswerWords` (mechanisms.md M2, REVERT). Made: the code's way.
19. **Skipped files and partial places by path.** Example: `skipped: Vec<String>`, unknowns `(path, reason)`
    (closed_workers.rs:84-90); an inventory file the request did not list has no `FileId`. Outcome:
    `skipped: Box<[FilePath]>`, `PartialPlace::File(FilePath)`. Made: a reading of the code.
20. **The project root check (PM ruling R3).** Example: `collect` refuses "unavailable project root {root}: {e}" and
    "project root is not a directory: {root}" (project.rs:413-418). Outcome: lint checks the root through the corpus
    and hands `ProjectInputs.root_check: ProjectRoot { Usable, Refused(ToolMessage) }`; a refused root refuses every
    project read with that text. Made: PM ruling R3, the answer text stays build 139's.
21. **The per-file population is owned (ledger L45, owner D4).** Owner: "4. you should do what is best for ryo's
    perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts".
    Outcome: `ProjectPopulation<K>` has no lifetime; the lint session keeps it between calls. Accepted, owner decision D4;
    parts (1) to (4) of D4 are the PM's application.
22. **One locate per file id (ledger L14).** Example: `coordinates: HashMap<usize, FindingCoordinates>`
    (batch.rs:779, :849). Outcome: `CrossFileEnv::Locate: Locate + Clone + Send + Sync`, one clone per file id across
    a batch, `next_file` per file. Made: a reading of the code.

23. **The repeat check reads through the table contract (requests/store.md item 1).** Example: `same_rows` and
    `cells` (population.rs:430-446), which the store does not carry. Outcome: row counts, pieces in order and cells
    through `TableRead::rows`, `Tables::pieces` (an `EveryPiece` column) and `TableRead::cell`; width from the step's
    `Shape`. Made: a reading of the code.

## 11. Not checked

- Nothing was run. The listing type-checks in the stub compile with the probes of `application/project/fit.rs`
  (the owned population, the `Locate` clone per file id, the `Send + Sync` use case holding its environment, the
  hand-over's `CarryNumbers`, the closed read's request facts, the shards' `WorkerCount`); bodies are not built.
- Run over the whole folder: `check-quotes.py` 0 failures; `check-types.py` no type of this sheet defined twice;
  `check-graph.py` fails for this sheet only on `scheduler` (no sheet yet). Every quote was also re-checked by hand
  (count in the final report).
- The execute and programs sheets were changing while this was written (execute's hand-over gained `inputs`/`notes`,
  then became the `CrossFileSink` this crate's `FileHandover` implements; its port lost a layout number, its refusal
  became `FileRefusal`). Their names here, and the language sheet's
  `LanguagePort`, `FileProject`, `FilePath`, `Refused`, are as read. `ryo_scheduler::SchedulerPort` is on the
  scheduler listing now; `on_owner` stays (M19: lint calls it), and this crate uses only `run`. The store's listing
  names the
  sendable form of a carried table as "reached through decision 4 (d)" of its sheet: R3a must be reconciled with it.
- R1 (`FileRefusal::OverBudget`) and the refused project read (`FileRefusal::Project(ProjectRefusal)`) are on
  execute's listing, with `AnswerWords::new` and `AnswerTable::publish` for a cross-file answer and `Clone` on
  `PartialRead` and `PartialRelation` (requests/project.md, answered).
- needs the ledger (not a sheet): row 127 (`Observed`) names domain/plan; its fate is now on this sheet (section 6).
- Cross-request repeats: the tip answers an equal closed rule over equal inputs once across the requests of a batch
  (`readers.duplicate`, `Evaluated`, `batch.rs:800`). ADV: resolved, `run` is once per call over every request. Not
  measured how much it is worth.
- ADV: `CrossFileAnswers.unread` is one list for the call; the tip keys it by project (`project_unread`). Whether it
  should be per request is not settled. The ADV signatures are not type-checked either. J3: settled by decision 10 (per
  request, `RequestUnread`) and type-checked by the stub compile
- Whether `ryo_relations::UnknownName` holds what the tip's `unknowns: Vec<(String, String)>` holds; whether
  `partial_files` should be per relation (the tip's `incomplete` is keyed by relation) rather than a file list, given
  that execute's `PartialRead` already names the relation but not the file. no, and per relation it is: the tip makes
  both from each partial read that matters, `unknowns` as (the file's path or the repository's name, `unknown_message`)
  and `incomplete` as (relation name, file or none)
  (`@2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:70` to :95); `UnknownName` holds a
  reason only (`reason`, `text`, relations `terms/types.rs:42-47`). The listing now has one field, `partial:
  Box<[CrossFilePartial]>` (execute's `PartialRead` plus `PartialPlace::{Repository, File}`), from which lint words the
  reason.
- The bodies of `finish/session/demand.rs`, `contribution.rs` and `evaluate_covered`: read only by signature and call
  site. `project::collect` (project.rs:403-580), `layout` (:52-121), `visit_of` (:384-401), `closed_workers::inputs`
  and `absent_files` (closed_workers.rs:1-140) and `finish_projects` (batch.rs:664-886) were read whole for decisions
  12 to 20.
- Hosted rows are drafted as the request's `&[S::Table]`, as execute's `ScanFile.hosted`; bound observations (main's
  `PlanInputs::observation`) are not placed. there is nothing to place at build 139: an observation is expanded at
  lowering, each producer's text pushed as a rule of the same pack
  (`@2a207464c:crates/ryo/crates/executor/src/lower.rs:95` to :110, kept by mechanisms.md M11), so its rows are steps of
  the observing rule's own plan and the finish plan has no observation input (`git grep -i observ` over `finish.rs` and
  `finish/`: none); operators' `PlanInputs::observation` is main's designed contract with no caller in this build
  (contracts are not dead code, owner).
- The 46 main boundary tests were classified by directory name, not read; the split 35 here / 11 to plan is a first
  cut. main's `boundary_contract/project_phase` has 46 `#[test]` (`git grep -c` at f4ae3bd802): 36 restated here (35
  plus `lineage::succeeds`, a handed step keeps the file it was made in, added), 10 restated in domain/plan/tests.tsv
  against the cut (`cutting` 3, `rewrites` 7, added: they had no row); 2 more, of `refusal_order`, are here.
- Main's line count (5,192) includes `core::application::project_context` and `core::domain::project`, which may be
  the language's project context rather than this phase; not read. read at f4ae3bd802:
  `core::application::project_context` (165 lines) is project-context identity and warm observation reuse (`resolution`,
  `identity`, `as_it_was`, service.rs:19-116), the memo mechanisms.md M35 puts in corpus; `core::domain::project` (140)
  is what the rules read of the project (`reads_project`, `project_rules`, `with_consulted`,
  `unread_manifest_partials`), this phase's. So this phase's main count is 5,027, and 165 are corpus'.
- Whether `CrossFileUseCase` should be sealed. (ADV: `Handover` is `Send` when `S::Table: Send`, stated.)
- No measurement: no figure here was re-measured; rows 4, 7 and 23 are quoted from `perf-gains.tsv`.
- The Tastemaker `store_matrix.py` and retention benches were not read beyond the one row quoted.

## Reconciled with the other crates' needs

Applied to this crate from the other crates' "Needs other crates" lists; api.txt carries each change.

- `impl ProjectTables for ProjectPopulation<'_>` has no `<S>`: `file_tables(.., &mut Dictionary, &mut [&mut dyn
  TableFill])` writes each wanted relation into `fills[n]` (execute's item 2; the lend DECIDED (, owner: "sure whatever
  those look fine"; was WAITING) execute 10.14). Its contract run is `project_tables_contract` in the fill form.
- `ReceiveUseCase::receive(&self, FileHandover<'_, S>, &ScanScratch<'_, S>)`: it packs nothing (execute packs, M3) and
  reads words through `ScanScratch::symbols`. `CrossFileRequest<'r>.hosted: &'r [&'r dyn ryo_execute::HostTables]`
  (lint's, filled into each cross-file job's own store as `open` fills them), so `CrossFileRequest` and `CrossFileRun`
  lose `<S>`.
- `CrossFileUseCaseImpl<E: CrossFileEnv>` (form B: `Stores`, `Run`, `Locate`, `Spread`, `Budget`, `Instruments`): the
  operators' run (build 139's `finish::Exec` per cross-file program, batch.rs:783, closed_workers.rs:273) and the
  locate code are injected; this crate names no `RunService` or `LocateService`.
- Closed workers are seeded with `Dictionary::share` on the coordinator's dictionary (once per phase) and
  `Dictionary::seeded(&shared)` on each closed worker (the tip's `closed_workers.rs:249`, `:267`; symbols' item 3). A
  rule's `Crossing.step` `n` is node `PlanNodeId(n)` of the rule's own plan, `Programs::plan(rule)`, which the
  cross-file run runs (ledger L24; decision 15). `on_owner` stays on the scheduler (M19); this crate calls only `run`
  (scheduler's item 7).
- tests.tsv: `compact_slots_preserve_report_order_and_duplicates` moved to inbound/lint (project's own item 1); 57
  test-group destinations follow `<x>_test/<group>/test.rs`. moves.tsv: rows 80-81 (population.rs 374-673) cite
  outbound/store, which claims them; row 92 (`bind_tables`) cites inbound/lint, which claims it. Tastemaker aliases are
  `crate-cross_file`, `nu-hex-cross_file` (project's item 2). DECIDED (, owner: "sure whatever those look fine"; was
  WAITING) project 11.11 (population cells in the store) for the four public lines of its item 3.

## The closed population, read by the run

- **What build 139 reads after the files.** `finish_projects` calls `project::collect` with each listed file's
  contribution (its notes and manifest), the request's authority and inventory, and the union of the project relations
  of its closed rules (`batch.rs:700-752`); the per-file `Layout` is read with empty contributions (`project.rs:68-71`)
  and is a different value. A worker of a large cohort reads a local copy of the closed population
  (`SharedPopulation::local`, `closed_workers.rs:277-283`), not the per-file one.
- **So the run is lent no population.** `cross_file` reads the closed population itself from `CrossFileRequest.inputs`
  and the joined hand-overs' notes and manifests through the held `LanguagePort` (decision 12); `CrossFileRequest`
  and `CrossFileRun` have no store or population type parameter, and `cross_file` is not generic (decision 13).
- **What lint keeps.** The per-file population, owned, between calls (owner D4, decision 21); the closed one lives
  only inside one `cross_file` call and is dropped after its last reader.

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `CrossFileUseCaseImpl::new`, `ProjectPopulationUseCaseImpl::new`, `ReceiveUseCaseImpl::new`,
`SpreadService::new` (api.txt, each line tagged `..`). Points: one `<Crate>Point` enum on the listing with `From<..> for
PointName`:

- `cross_file.project_population` (`ProjectPopulation`)
- `cross_file.population.files` (`PopulationFiles`)
- `cross_file.population.entries` (`PopulationEntries`)
- `cross_file.population.observe` (`PopulationObserve`)
- `cross_file.population.numbers` (`PopulationNumbers`)
- `cross_file.population.provider` (`PopulationProvider`)
- `cross_file.population.file_tables` (`PopulationFileTables`)
- `cross_file.receive` (`Receive`)
- `cross_file.cross_file` (`CrossFile`): build 139's `clocks.project` on the owner thread for `finish_projects`
  (replay/batch.rs:675-776, :885); the registration share (:313-365) is inbound/lint's route, not this point
- `cross_file.carry.join` (`CarryJoin`)
- `cross_file.last_reader.count` (`LastReaderCount`)
- `cross_file.joined.inputs` (`JoinedInputs`)
- `cross_file.repeats.prior` (`RepeatsPrior`)
- `cross_file.joined.number` (`JoinedNumber`)
- `cross_file.evaluate.program` (`EvaluateProgram`)
- `cross_file.evaluate.bind_hosted` (`EvaluateBindHosted`)
- `cross_file.evaluate.setup` (`EvaluateSetup`)
- `cross_file.evaluate.memo_hit` (`EvaluateMemoHit`)
- `cross_file.evaluate.memo_miss` (`EvaluateMemoMiss`)
- `cross_file.evaluate.frame` (`EvaluateFrame`)
- `cross_file.evaluate.publish` (`EvaluatePublish`)
- `cross_file.locate` (`Locate`)
- `cross_file.last_reader.release` (`LastReaderRelease`)
- `cross_file.spread` (`Spread`)
- `cross_file.spread.job` (`SpreadJob`): build 139's `project_workers_cpu` (replay/batch.rs:775), counted only off the
  owner thread (jobs.rs:11-15)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- relations split by notes (`Description::needs_notes`): none: per-element
- provider cells decoded into the population: none: per-cell
- one row located: none: per-row
- keyed reads of joined blocks (`Tables::pieces`, each piece read in hand): none: per-row

Swappable parts injected through `new`: spreading the call's work on workers (cohort rule, jobs).

Landing-gate lines (per-step points):

- `cross_file.receive` and `cross_file.population.file_tables` (per file): +0.2% instructions or less against build 139
  on fastapi and dagster, with InstrumentsOff.
- `cross_file.evaluate.memo_hit` and `cross_file.evaluate.memo_miss` (per plan node, the per-step class): +0.2%
  instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
- The per-rule-per-request points (`cross_file.joined.*`, `cross_file.repeats.prior`, `cross_file.evaluate.*`,
  `cross_file.locate`, `cross_file.last_reader.release`) and `cross_file.spread.job`: +0.2% instructions or less against
  build 139 on fastapi and dagster, with InstrumentsOff.
- The injected `Spread::spread` seam (per call, generic, never `dyn`): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.

O8 (decided by the coordinator): build 139's printed run counters this crate keeps (see the work order's OWNS) read
their clock through the kit's RunCounters slot (`run_counters().thread_cpu()`); the product and gate images compose
`InstrumentsOff`, so these clock keys print 0 there and carry readings only in the measuring images (profiling.md 1.7);
this crate names no clock crate (`no-local-timing`). The product and every gate image compose `AllOff`, so these
RunCounters reads answer `ThreadCpu(0.0)` and the clock keys print 0 there; their readings come from the measuring
images (`*_metered` with `RYO_INSTRUMENTS=run_counters`), where the per-phase comparison with build 139 runs
(profiling.md 1.7)

Kit and private services (N49; PATTERN.md section 9 rule 1, "hands a clone to nothing it builds"): the six crate-private
unit services (`PopulationService`, `CarryService`, `JoinedService`, `LastReaderService`, `RepeatsService`,
`EvaluateService`) take no kit; `ProjectPopulationUseCaseImpl` enters `cross_file.project_population` and
`cross_file.population.*`, `ReceiveUseCaseImpl` enters `cross_file.receive`, `SpreadService` enters `cross_file.spread`
and `cross_file.spread.job` (the run-counters adapter reads each job's CPU there, off the owner thread, O8), and
`CrossFileUseCaseImpl` the rest, around its calls into the private services.
spec.md section 9 (each gains `pub(crate) fn new(I)` from a clone of the kit) is not followed here;
reported as a shared-file change. `CrossFileSpread` sits under PORTS (A2).
