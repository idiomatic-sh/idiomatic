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

The per-rule budget is `CrossFileEnv::Budget: RuleBudget` (`check(RuleOrdinal) -> Result<BudgetCheck, ToolMessage>`),
injected through
`CrossFileUseCaseImpl::new`: `UnboundedBudget` (always `Ok(Fits)`, the lint edge) or lint's `resident_memory(memory,
bytes, kit)`
(the rows
edge).

## 1. Owns

The cross-file phase of a lint call, once per call over every request.

What that phase is: the facts that span files are held until their last reader. They are what each file hands over and
the project's own relations. After the last file the coordinator evaluates each request with its loaded programs,
actual hosts and admitted files.

One thing, argued: holding the hand-over and running the rules over it are the two halves of one phase; neither has a
caller without the other (on main both sat in one trait pair, at build 133 in one call, at the tip in one driver
method, `Batch::finish_projects`). The project's relations are facts about all the files together (`RowScope::Project`),
read per selected layout on a miss; a file's visit borrows its slice of them through execute's `ProjectTables`, which
this crate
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
/// Main's number for one occurrence of a project rule; the per-occurrence protocol at the source revision.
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
(jobs.rs imports the Rayon prelude), not through the scheduler port:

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
/// Build 139's packing of one carried table into the worker's blocks (M3); now `PackTables::pack` at `CrossFileSink::carry`.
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

**Public items: 187**. Count production declarations matching `^\s*pub (const|static|fn|struct|enum|type|trait)`.
Exclude test modules only. In source order the counts are frontier 26, project 22, population 56, session 14,
contribution 12, demand 14, reuse 13, certificate 2, closed_workers 10 and readers 16 (including its four
declarations after the test module), plus finish_projects and execute_ids. The top level re-exports two:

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

The listing in `application/project/api.txt` has 90 public lines and includes both implementations of execute's ports.
It names the types the
execute and programs sheets drafted (`CrossFileSink`, `PartialRead`, `RuleAnswer`, `ProjectTables`,
`Programs`) and defines none of theirs.

### 5a. The claim it starts from, checked

- `project_population(programs, selected_ordinals, inputs)` builds the owned layout from the selected load.
  The key includes root, authority/base, scope and ordered roots, inventory and selected relations (batch.rs:293).
  Retain the request, aliases, packed blocks and words. Borrow corpus and observer only for the current operation.
- `receive(&mut handover)` finalizes the used transfer-world suffix after all scans in the shard (frontier.rs:449).
  The sink binds a private mapper over the current paths, dictionary, reserved IDs and absent identity to its WorkerTransfer. The transfer packs each yielded table and publishes its block before polling again. A refusal retains earlier blocks and stops the source stream. Rows, empty frontiers, syntax rejection and refusal remain distinct.
- `cross_file(run, handovers, &mut closed_populations)` executes after the last file. Each request supplies its load,
  original place, closed bindings with row policy, actual host tables, listed subjects and full inventory slots.
  Reuse a validated collection before gathering notes (batch.rs:498,702). On a miss preserve provider refusals,
  original fingerprints or absence, including unlisted dependencies and observed entry kinds. Return evidence under the
  original request place.
- Each rule uses its own admitted files and host binding. Protect carried nodes, restrict incomplete partitions
  before execution, and publish the materialized emit table with the request’s row policy and run’s answer words.
  Release request buffers on every exit. One serial store or one per shard keeps its own mutable state.
- Construct `CrossFileUseCaseImpl::new(language, stores, run, locate, spread, budget, kit)`. A failed budget read
  preserves its text; Ok(Exceeds) refuses only the rule. A scheduler refusal returns WorkersFailed; panic unwinds.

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

- `project_population(programs, selected_ordinals, inputs)` builds the owned layout from the selected load.
  The key includes root, authority/base, scope and ordered roots, inventory and selected relations (batch.rs:293).
  Retain the request, aliases, packed blocks and words. Borrow corpus and observer only for the current operation.
- `receive(&mut handover)` finalizes the used transfer-world suffix after all scans in the shard (frontier.rs:449).
  The sink binds a private mapper over the current paths, dictionary, reserved IDs and absent identity to its WorkerTransfer. The transfer packs each yielded table and publishes its block before polling again. A refusal retains earlier blocks and stops the source stream. Rows, empty frontiers, syntax rejection and refusal remain distinct.
- `cross_file(run, handovers, &mut closed_populations)` executes after the last file. Each request supplies its load,
  original place, closed bindings with row policy, actual host tables, listed subjects and full inventory slots.
  Reuse a validated collection before gathering notes (batch.rs:498,702). On a miss preserve provider refusals,
  original fingerprints or absence, including unlisted dependencies and observed entry kinds. Return evidence under the
  original request place.
- Each rule uses its own admitted files and host binding. Protect carried nodes, restrict incomplete partitions
  before execution, and publish the materialized emit table with the request’s row policy and run’s answer words.
  Release request buffers on every exit. One serial store or one per shard keeps its own mutable state.
- Construct `CrossFileUseCaseImpl::new(language, stores, run, locate, spread, budget, kit)`. A failed budget read
  preserves its text; Ok(Exceeds) refuses only the rule. A scheduler refusal returns WorkersFailed; panic unwinds.

Binary-search the sorted inventory and preserve `{path} is not in the project inventory`. For visit and closed reads,
sort and deduplicate requested paths before one observe.entries call. On Unsupported leave the requested typed
tables empty. On success compare the ordered receipt before draining staged rows. Refuse a mismatch with
`project observation receipt differs from its input`. A successful in-visit read counts once, including an
unclaimed file. A precollected-only layout counts zero.
In-visit relations require one File column. Precollected shapes also exclude Node and Span.

### 5c. What this draft needs from other sheets (requests, not definitions)

Binary-search the sorted inventory and preserve `{path} is not in the project inventory`. For visit and closed reads,
sort and deduplicate requested paths before one observe.entries call. On Unsupported leave the requested typed
tables empty. On success compare the ordered receipt before draining staged rows. Refuse a mismatch with
`project observation receipt differs from its input`. A successful in-visit read counts once, including an
unclaimed file. A precollected-only layout counts zero.
In-visit relations require one File column. Precollected shapes also exclude Node and Span.

Use each request’s loaded plan, binding, actual host values, admitted files and RowKeeping. Validate candidates
before deduplication. EveryRow keeps duplicates; OnePerKey keeps the lexicographically first typed payload. Publish
with one AnswerWords per serial run or shard, cloning the handle into each Rows.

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
- **R3 domain/table and outbound/store.** Pack each crossing on its worker. Join the packed pieces through
  `FileBuffers::population(&prepared, &pieces)`. The store owns postings and lazy materialization. Use
  `same_rows(&left, &right)` for equality. Project repeat admission reads row count and width from each reader.

```text
columns.push(Words::Constant(finish::NULL));  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:329
columns.push(Words::Constant(u64::from(origin)));  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:333
pub materialized: OnceCell<Rc<Table>>,  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:381
pub postings: RefCell<FxHashMap<usize, Posting>>,  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:164
```

- **R4 domain/symbols.** `Intern::intern` and `Lookup::text`, both drafted there, are all `receive` and
  `run` need to translate symbol cells. Join order is file order, so numbering never depends on worker timing.
- **R5 outbound/language.** Supply ProjectFileRows to the per-file provider. After a successful call use
  drain_into with the concrete fill writer. The closed LanguagePort::project consumes notes and manifests.
  Borrow SourcePath text for both transfer numbering and closed request paths through AsRef<str>.
  Select layout relations from Programs::bases for each selected ordinal. Restrict every matching base node,
  preserving repeated occurrences and their incomplete scopes. Lint builds its proof from original dependency
  fingerprints or absence
  and observed kinds at the stored boundary.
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

Select layout relations from the supplied load and selected RuleOrdinals. Both lookup keys include root, repository
base or Given, declared/undeclared search scope and ordered roots, full ordered inventory. Layout adds the selected
relations; closed collection validates its wanted union.
Align inventory_files with inputs.inventory independently of admitted files. At collection use
corpus.missing_contribution only for missing contributions, preserving the actual open error. Lint retains
ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid evidence before
gathering notes. On miss collect from every inventory slot, retain failures and evidence, and release transient
tables after their last reader.

Construct the private WorkerTransfer with the worker packing capability and the source mapper. Map referenced files and spellings by first encounter, public
unknowns by reserved identity and the checked absent ID separately. Store the packed block before returning. Finalize only the
transfer dictionary suffix once per shard. Join blocks once in file order.

each rule's own load-time plan, `Programs::plan(rule)`, from a `FileBuffers` opened per job; a `Crossing.step` or
`PlanEmit.step` `n` is node `PlanNodeId(n)` of that plan, which was lowered alone; `request_ended` after each
request (batch.rs:782-783, :857; closed_workers.rs:272-273, :304)

Group by loaded program and canonical host schema. Durable publication supplies capacity one, memory/off the
configured count. Spread only with capacity > 1, work >=
128 and multiple nonempty program groups. Use min(capacity, groups) interleaved shards. Serial uses
accepted_files(files, skipped), workers their job files.

Keep earlier unknowns. For an empty listed frontier request over nonempty inventory emit a file partial for each
inventory path with “project phase
diagnostic emit: named producer is incomplete: every source partition was explicitly skipped”; skipped stays empty.
With all syntax rejected append one diagnostic per sorted rejected path and keep those paths as skipped.

Use each request’s loaded plan, binding, actual host values, admitted files and RowKeeping. Validate candidates
before deduplication. EveryRow keeps duplicates; OnePerKey keeps the lexicographically first typed payload. Publish
with one AnswerWords per serial run or shard, cloning the handle into each Rows.

Reject reversed spans first. For a file subject with a non-null span key, fetch that file’s bytes, try keys in order
then subject, skip spans ending beyond the bytes and use the first locatable start. Default to (0, 0). Keep a Locate
clone per file, next_file once.

Require may_repeat(scope), empty unknowns, incompleteness and skipped lists. Use store-owned same_rows and saturated
cells through FileBuffers, including shared handles, file-only and zero-width inputs. Preserve schema, piece order
and owner, the 4096/16384-cell and 32-row limits.

### 5e. What it would take to remove this crate's design

None of the calls exists in the code today under these names; the shape exists twice (main's phase pair, build 133's
one call) and was deleted, not disproved. Nothing in the tip's speed depends on the absence of a seam here: the
phase's gains (section 7) are what is held and when it is released, not how it is called.

### 5f. Public items, counted, and what stops being public

| Side | Public items | Becomes |
|---|---|---|
| main | 20 + 5 trait methods (section 2) | all replaced: `CrossFileUseCase`, `Handover`, `CrossFileAnswer`, `CrossFileError` |
| tip | 187 (section 3) | 0 public; private here, or moved to execute, programs, plan, store, corpus, symbols (api.txt `# NO LONGER PUBLIC`, line by line) |
| drafted | 90 public lines: 51 USE CASES (the three use cases and the request, answer and value types they reach, `RequestFile` with 3 variants, `ProjectRoot` with 2, and the sink and its source-aware mapper impls), 9 PORTS, 30 FACTORIES (api.txt) | |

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
  project answer), called by `ProjectPopulationUseCaseImpl`. `carry/`: interface `Carry` with
  `receive` (finalize the used transfer words after the last scan in the shard)
  and `join` (the workers' `Handovers` in file order), called by `ReceiveUseCaseImpl` and `CrossFileUseCaseImpl`. Both
  services are
  stateless and called statically. Values move out of `types/`. Five tests: callers named; crossed once per project
  (`reach`,
  `populate`), per shard (`receive`) and per run (`join`); fixtures = the real services over a two-file `Programs`;
  second backends
  = a population read from the cache, a carry that streams handovers instead of joining them; no `Option` (OWNER pass).

### 5o. No Option

Owner: "every time that you find an optional tease it apart fo more specific methods" / "optional is moronic". Three
`Option`s were in the listing's public lines, and `receive` took execute's `Carried<S>`, whose own Options went with it:

| Was | Two cases at the tip | Now |
|---|---|---|
| `receive(.., FileId, Carried<S>, ..)`, `Carried` holding `rows: Option<S::Table>`, `manifest: Option<ManifestText>` | `World::carry` vs `World::insert_empty`; a file with a manifest vs not (`Contribution`, `project.rs:277`) | `FileHandover` implements execute's `CrossFileSink` (`numbers`, `rows`, `frontier`, `notes`, `manifest`); `receive(&mut handover)` finalizes after the shard |
| `CrossFileRequest.population: Option<&ProjectPopulation>` | `Work::Closed.project: Option<usize>`, `None` when no rule reads a project relation (`batch.rs:318`) | no field: the closed read reads `inputs`, and whether a request reads a project is its rules' demands (decision 13) |
| `CrossFileRequest.files: &[(FileId, Option<&FileVersion>)]` | a file lint read, one it could not, one not there (`locate_closed` skips a file with no bytes; `absent_files`) | `files: &[RequestFile { Read { file, path, version }, Unread { file, refused }, Absent { file, path } }]` |
| `ProjectInputs.observe: Option<&dyn FileProject>` | `environment: Option<Arc<Environment>>`, else the bare `Authority` (`project.rs:54-57`) | `observe: &dyn FileProject`, always given: corpus answers `FileProject` with the memo or the bare authority |

`ProjectPopulation::per_file` returns
`ProjectReach { PerFile, WholeProject }` (no-bare-bool). The tags of
`project_population` and `per_file` quote the tip's `Option<Layout>` as history only.

### 5s. System review

- **Send (V2, decision 2; store S4; lint L7).** Settled on the table sheet: `PackTables::Packed: StoredRead + Send + Sync`.
  `pack` runs at `CrossFileSink::carry` (M3); `Handover<S>` and `CrossFileAnswers<S>` hold packed tables; each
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
- WorkerTransfer binds its private mapper and the worker packing capability for that source. Execute passes path, observer and notes at file_tables.

### 5t. Tastemaker (, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-cross_file`, `nu-hex-cross_file`,
`idiomatic-rust`; tm-entries.md) :
rows V2, V16, V32, V43, V78 FIXED.

- **Three use cases, one method each** (`use-case-methods`, V32): `ProjectPopulationUseCase::project_population`,
  `ReceiveUseCase::receive`
  and `CrossFileUseCase::cross_file`. Lint calls all three.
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

- `benches/performance.rs` runs the five public operations at N and 4N.
- `src/domain/budget/constants.rs` gives each budget result its static outcome name.

- `src/inbound.rs` (mod lines only) declares use_cases.
- `src/domain.rs` (mod lines only) declares the eight domain concepts.
- `src/domain/budget.rs` (mod lines only) declares the budget interface, service, constants and tests.

- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types and errors.
- `src/inbound/use_cases.rs`: `pub mod project_population; pub mod receive; pub mod cross_file;`.
- `src/inbound/use_cases/project_population.rs` (mod lines only), `project_population/interface.rs`
  (`ProjectPopulationUseCase`),
  `project_population/use_case.rs`
  (`ProjectPopulationUseCaseImpl`), `project_population/types.rs` (`ProjectInputs`, `ProjectRoot`),
  `project_population/use_case_test.rs`.
- `src/inbound/use_cases/receive.rs` (mod lines only), `receive/interface.rs` (`ReceiveUseCase`), `receive/use_case.rs`
  (`ReceiveUseCaseImpl`), `receive/use_case_test.rs`.
- `src/inbound/use_cases/cross_file.rs` (mod lines only), `cross_file/interface.rs` (`CrossFileUseCase`),
  `cross_file/use_case.rs`
  (`CrossFileUseCaseImpl`),
  `cross_file/types.rs` (`CrossFileRun`, `CrossFileRequest`, `RequestFile`, `CrossFileAnswer`,
  `CrossFilePartial`, `PartialPlace`,
  `CrossFileAnswers`, `RequestUnread`, `RequestNumber`, `BudgetCheck`), `cross_file/errors.rs` (`CrossFileError`),
  `cross_file/use_case_test.rs`,
  `cross_file/acceptance.rs` + `cross_file/acceptance.feature` (build 133's two scenarios).
  `cross_file/use_case.rs` holds the driver only: `CrossFileUseCaseImpl<E>`, `CrossFileEnv`, `new`, and `cross_file` =
  the tip's `finish_projects` (batch.rs:664-886, 223 lines), `locate_closed` (check_session.rs:284-298) and main's
  budget guard; it calls the concepts below.
- `src/domain/population.rs` (mod lines only), `population/interface.rs` (`Population`) (nu-hex 0.4.0, concept 0.2.0,
  PATTERN.md),
  `population/service.rs` (+ `service_test.rs`:
  `PopulationService`, `impl Population for PopulationService`), `population/types.rs` (`ProjectReach`), value
  `src/domain/population/project_population.rs` (mod lines only) +
  `project_population/value.rs` + `project_population/value_test.rs` (the owned `ProjectPopulation<K, I>`, K = the
  store's `S::Packed`: its packed blocks per (relation, file), one layout per relation set; pick 4).
- `src/domain/carry.rs` (mod lines only), `carry/interface.rs` (`Carry`), `carry/service.rs` (+ `service_test.rs`:
  `CarryService`, `impl
  Carry for CarryService`,
  and `FileHandover`'s `ryo_execute::CrossFileSink` impl), `carry/types.rs` (`FileHandover`, `Handovers`), value
  `src/domain/carry/handover.rs` (mod lines only) +
  `handover/value.rs` + `handover/value_test.rs` (`Handover`). The directory names the carry operation.
  `carry/service.rs` takes frontier.rs:290-300, 304-406 and 448-555 (222 lines).
- five more crate-private concepts, each
  `src/domain/<c>.rs` (`pub mod interface; pub mod service;` `#[cfg(test)] mod service_test;`), `<c>/interface.rs` (one
  `pub(crate)` trait),
  `<c>/service.rs` (`<C>Service`, stateless, and `impl <C> for <C>Service`), `<c>/service_test.rs`. Each file's tip
  lines are within 400:
  - `src/domain/joined.rs` (mod lines only), `joined/interface.rs` (`Joined { inputs, release }`: a request's joined
    inputs over its own
    files in file order, or `RuleAnswer::Empty` with its partials and skipped files when an input was withheld; a
    carried table released after its last reader), `joined/service.rs`
    (frontier.rs:407-436, closed_workers.rs:1-140,
    main's `PhaseInputs`/`PhaseResources`: the private `impl PlanInputs` and `impl Resources` of a cross-file job; about
    270 lines), `joined/service_test.rs`.
  - `src/domain/last_reader.rs` (mod lines only), `last_reader/interface.rs` (`LastReader { count, release }`:
    last-reader counts per
    carried table over every request
    of the call; one reader done), `last_reader/service.rs` (readers.rs:1-209, main's `uses_of`; about 225 lines),
    `last_reader/service_test.rs`
    (readers.rs:210-248, main's handovers and reads cases).
  - `src/domain/repeats.rs` (mod lines only), `repeats/interface.rs` (`Repeats { prior, remember, seed }`: an equal rule
    over equal
    inputs answered once in the call;
    a node result seeded through operators' `FileBuffers::seed`, M17), `repeats/service.rs` (readers.rs:249-297,
    finish/session/reuse.rs; about 120 lines),
    `repeats/service_test.rs`.
  - `src/domain/evaluate.rs` (mod lines only), `evaluate/interface.rs` (`Evaluate { program }`: one cross-file program
    over a request's
    joined inputs and hosted tables through operators' `Run::run`, `PlanInputs::phase` answering `AfterLastFile`,
    answers published by execute's `AnswerTable::<S>::publish(&run_words, buffers, plan, emit, absent, ..)` with
    `AdmittedFiles::Listed` and each row's place from the `Locate` clone through the closure),
    `evaluate/service.rs`
    (finish/session.rs:33-284, hosted.rs:136-185; about 300 lines), `evaluate/service_test.rs`.
  - `src/domain/spread.rs` (mod lines only), `spread/interface.rs` (`CrossFileSpread`, a PORT: the call's cross-file
    work on the
    scheduler's workers only for a large cohort, batch.rs:766, as `min(capacity, groups)` shards, each opening its
    store from
    the injected factory with its `WorkerShare`; else on one store),
    `spread/service.rs`
    (closed_workers.rs:188-331; about 145 lines), `spread/service_test.rs`.
  `CrossFileUseCaseImpl` calls `LastReader`, `Joined`, `Repeats`, `Evaluate` and `Spread` statically through their unit
  services, as 5u's
  population and carry; they hold nothing.

The population environment receives the language port, store factory, catalog, description and measuring kit at new.
For each ordinal resolve its lowered bases in order, deduplicate project relations within that rule and share only
matching ordered sets. Description.needs_notes partitions the layout. The retained population owns its kit.
Pre-screen witness reads only precollected parts, including known typed empties. Unavailable discards tentative
rows. Combine reads_in_visit with the separate contribution demand before screening. A later file_tables call
uses binary search in the sorted inventory and returns `{path} is not in the project inventory` on a miss.

Sort and deduplicate requested paths for each provider phase, then call observe.entries once. A supported reader's
ordered receipt must equal its input before rows become visible. Otherwise refuse with
`project observation receipt differs from its input`. Unsupported leaves the requested typed tables empty.
Count each successful in-visit read including an unclaimed file, and zero for precollected-only.
Return the original read fingerprint or Missing for every consulted dependency, including unlisted files.
On an inventory-only miss call corpus.missing_contribution(inputs.root, path). Preserve an existing unread refusal.
Publish through execute's `AnswerTable::<S>::publish` with the job store fixed on the type. Construct BindingRefusal,
ProjectRefusal, PartialCause and AnswerText via `From<String>`. Borrow their text and InputReadFailure via `AsRef<str>`.
Move an owned InputReadFailure into String when transferring its text to a report.

The run indexes bindings[rule.binding] for coverage, GivenBase aliases and ordered supplier/local-table pairs.
Use the request's hosted array with the scan's supplier numbering. Use registered_work before closed filtering,
effective capacity above one and multiple nonempty groups to select parallel work at 128. Shard indices interleave
the groups. Serial uses accepted files; shards use job files. Hold one buffer per group plan across requests.
Locate and publish from those buffers before request_ended on every exit. Spread replacements accumulate tagged
answers with JobAnswers::append. Scatter by original request. Drop borrowed callbacks on their owner after join.

Seed the transfer world from the frozen dictionary, destination absent identity and reader vocabularies in order.
Resolve reserved identities by source language and reason position before looking up an ordinary spelling.
Memoize translated words and paths per source world. Missing destination absent returns MissingPublicNull.
Pass normalized Crossing.columns unchanged to pack. At join use Vec<Half> for both renumber maps. A stored Name
contains only its hash. Read packed values through StoredRead and use TableRead::rows_of on the worker piece.
Before nearest selection call as_of_excluding on restricted rows, then read its saved result before request release.

Each budget records cross_file.budget.check with exactly one of fits, exceeds or read_error. Constants live in
the measuring concept's constants.rs. Fits continues, Exceeds refuses that rule with OverBudget. Err returns
CrossFileError::MemoryRead with the original reason. Only lint maps it to the corpus I/O error.

### 5j. Injection (, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `..` with
its old text.

- `project_population(programs, selected_ordinals, inputs)` builds the owned layout from the selected load.
  The key includes root, authority/base, scope and ordered roots, inventory and selected relations (batch.rs:293).
  Retain the request, aliases, packed blocks and words. Borrow corpus and observer only for the current operation.
- `receive(&mut handover)` finalizes the used transfer-world suffix after all scans in the shard (frontier.rs:449).
  The sink binds a private mapper over the current paths, dictionary, reserved IDs and absent identity to its WorkerTransfer. The transfer packs each yielded table and publishes its block before polling again. A refusal retains earlier blocks and stops the source stream. Rows, empty frontiers, syntax rejection and refusal remain distinct.
- `cross_file(run, handovers, &mut closed_populations)` executes after the last file. Each request supplies its load,
  original place, closed bindings with row policy, actual host tables, listed subjects and full inventory slots.
  Reuse a validated collection before gathering notes (batch.rs:498,702). On a miss preserve provider refusals,
  original fingerprints or absence, including unlisted dependencies and observed entry kinds. Return evidence under the
  original request place.
- Each rule uses its own admitted files and host binding. Protect carried nodes, restrict incomplete partitions
  before execution, and publish the materialized emit table with the request’s row policy and run’s answer words.
  Release request buffers on every exit. One serial store or one per shard keeps its own mutable state.
- Construct `CrossFileUseCaseImpl::new(language, stores, run, locate, spread, budget, kit)`. A failed budget read
  preserves its text; Ok(Exceeds) refuses only the rule. A scheduler refusal returns WorkersFailed; panic unwinds.

### 5df. Data flow (, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is
tagged `..`. Build 139's mechanisms are moved, not redesigned.

- Population calls the injected Catalog to resolve each selected ordinal and Description.needs_notes to split
  its relations. Receive finalizes a shard without touching Tables. The measuring calls use Instruments.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 46 boundary tests through `ProjectRootExecution` | main project_phase | 36 restated here including lineage; plan owns three cutting and seven rewrites cases |
| handovers 8 rows, reads 3 rows | main `RT/project_pass/service_test/{handovers, reads}` | **restated**: "held once", "goes after its last occurrence", "past its count reads a released handover" are the release contract of perf rows 7 and 23 |
| frontiers 3 rows | main `RT/frontiers/service_test.rs:34, 42, 50` | **restated** as withheld-input refusals (R1) |
| core `cross_file` 11 tests, 16 rows | main `core/src/application/cross_file` | **restated**; `rendering` (2 rows) goes with rendering to application/execute |
| project budget 3 tests, 6 rows | main core lint budget | Exercise RuleBudget::check for Fits, Exceeds and failed reading. |
| `refusal_order/frontiers` 2, `project_input` 1, `frontier_coverage` 2 | main | **restated** |
| 8 `compile_fail` doctests | main `project_phase/interface.rs:14-47`, `types.rs:98`, `observation_stage/interface.rs:17-45` | **restated**: `Handover`'s fields cannot be reached; `CrossFileUseCaseImpl` cannot be built without its ports |
| `a_shared_frontier_lives_until_its_last_closed_reader` | tip `readers.rs:215` | **carried**, restated through `run` |
| `a_declaration_is_told_by_its_content_not_by_the_room_it_was_in` | tip `population.rs:681` | to outbound/store (carried schemas are layout) |
| the two `project_test.rs` tests | tip `project_test.rs:127, 158` | **carried here**: they compare a file's slice (`ProjectTables::file_tables`) with what `run` reads of the same project; both sides are this crate's |
| 1 test, 2 scenarios | B133 `engine/.../project/{use_case_test.rs:53, acceptance.feature:6, 12}` | **carried** as this crate's acceptance feature |
| private cross-file behavior tests | none | `cross_file/use_case_test.rs` detects these bugs: release before the last reader; a table kept after it; answers depending on worker order; a withheld input answered as empty; a project relation read twice; a file's slice differing from the population `run` reads |
| an allocation test of the phase | none | **MISSING**: peak must not grow with files times cross-file rules (the 9,488 -> 1,874 MiB gain has no gate but the images) |
| main's `Observed` fixture trait (ledger row 127, `boundary_fixture/fixtures.rs:241`: a finished file's observed readiness, which a capturing control requires) | main `execution/tests/boundary_contract` | **restated** with the 35 boundary tests above, as a private helper of this crate's restated suite; no public trait |

### 6n. Hot data stays in the store: zero allocations per cell in the cross-file run (, bead ryo-fmx3.1.13.23.4.116)

Owner: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". PATTERN.md section 8 gives the five layers. These are layer 4 for `receive` and
`cross_file`. They are new; the "allocation test of the phase" row above is the peak half of the same gap.

**The fixture.** Construct the closed use case with language, stores, run, locate, spread, budget and kit.
The test spread uses LocalScheduler. Each worker opens a project-local counting store.
ReceiveUseCaseImpl::new takes the kit. Four files each hand over one relation of N rows. Each relation is packed
once, when `CrossFileSink::carry` takes it (M3).
One cross-file rule joins the four on a key column and keeps the rows whose subject is admitted. The test binary installs
`dhat::Alloc` as its global allocator.

| Test | What it asserts | Why |
|---|---|---|
| `cross_file_allocates_nothing_per_cell` | one warm-up run at N = 100,000 per file; then the allocations of `receive` for the four files, and of `cross_file`, are equal at 1,000 and 4,000 per file. Run a separate 100,000-row stress case. The answer equals a plain expected table | a hand-over is packed by the store and lent back by the store; neither the phase nor its kernels copy a cell into anything project owns |
| `cross_file_crossings_equal_the_cells_read` | per run: `owned_cell == 0`; `fact_cell + fact_at == 4 * N` (the key column of each lent table, each cell read once); `pack == 4` at the four files' `CrossFileSink::carry`, `renumber` once per block at the join and `population` once per joined input, no `lend`; `read`, `write`, `distinct` and the cursors are equal at both N | the table spike C's counters (domain/table/spec.md section 8): a lent table is read in place, and set calls never scale with rows |
| `project_tables_allocate_nothing_per_cell` | after one warm-up file, the allocations of `ProjectTables::file_tables` for one file are equal at 1,000 and 4,000 project rows of that file; repeat the workload at 100,000 for stress; `owned_cell == 0` | the file's slice of the project is written into the worker's store once per file, never through a cell list of this crate's F3: `file_tables` touches hot data once per file and had no test |

`PlanInputs::Input<'a>` is `TableRead + Copy` (operators listing, ). Project's inputs therefore give the reader of a
lent or hosted table, never a table or a buffer of their own; the compiler holds it. Local tests own PointLog,
LocalScheduler and the counting store.
Only external dhat and divan are dev dependencies. The normal hash map dependency is `rustc-hash`.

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
| 4 | project environment only for files whose language uses the project (without it: +25% CPU, +70 MiB on a workspace with no Python file) | the decision is the language's, at link (`uses_project`, `walk/interface.rs:80`), and the environment moves to outbound/corpus (decision 4); this crate never builds an environment, and `cross_file` reads project relations once per (root, full scoped authority, ordered inventory) only for relations a loaded cross-file rule reads (`Programs::plan(rule)`), never per file |
| 7 | file-local rules leave the cross-file phase; closed inputs released after the last reader (dagster 26.13 -> 22.12 CPU-s, 1,245.4 -> 477.0 MiB) | `receive` takes only what execute sends through `CrossFileSink`, and execute carries only the cut inputs of rules `Programs` marks cross-file (R1, R2); `run` keeps a last-reader count per carried table and releases it inside the run, with no caller call (the tip's `World::release` becomes private); ADV: the last reader is counted over every request, which needs `run` once per call (V1), and the unobserved columns carried with no payload are `PackTables::pack`'s constant columns, handed the columns the cut reads (R3c answered, table decision 9) |
| 23 | shared project populations; closed capture by subject (peak 9,487.7 -> 1,874.2 MiB; project 29.3 -> 3.6) | the joined input is read by key, pieces in hand (`Tables::pieces(&joined, column, key)`, `Tables::reach`; build 139's `Population::find`, `contains_keys`, `neighbors`, `probe`, population.rs:490-567), `full()` made once for a whole read (R3b); equal producers share one held table across rules (R2's producer identity; main's "held once"); ADV: one closed population per project shared by every request that reads it, retained by lint when reusable; transient tables released after their last reader (decision 12); the joined input is a store table over pieces (R3b), the key read through the carried posting taken only in operators' cross-file frame (R7); "project 29.3 -> 3.6" is the subject restriction (`subject_scope::restrict`), which needs plan's subject column (R9) and operators' node restriction (R7): not inside this crate |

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
needs operators), the joined input read by key through the store’s table over packed pieces (R3),
and the cross-file jobs' spreading over the scheduler with its cohort threshold. Would still cross:
row 7's carry half (`bdc48ef28f`: which columns a file carries is the plan's cut, read by execute; programs, plan,
execute), row 23 (`312e6c6d46`, `17f80fc862`: the shared population and closed capture by subject need the store's
sendable table and the table's `matching`, R3, beside this crate; ADV: and the subject restriction needs plan, R9, and
operators, R7), row 4 (`4d46c2f80e`: language at link, corpus's
environment), row 13 (programs, symbols, and here only `Handover::new` with the frozen dictionary, absent ID and reader
vocabularies), rows 2 and 53 (cache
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

IMPORTS: table, tree, symbols, relations, operators, plan, programs, execute, language, scheduler, corpus, instrumentation
IMPORTS + instrumentation: the crate's services take the injected kit `I: instrumentation::Instruments`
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
  does. Decision 7 accepts the acyclic import of application/execute.
- Crossings (ADV): `project_population` once per selected layout on a miss; `receive` once per shard; `file_tables`
(execute's
  port, implemented
  here) once per file; `run` once per call; inside `run`, operators' `run` once per node per cross-file program and
  `Tables::pieces` once per key, each piece read in hand, never once per row or cell. `S` is a generic everywhere.
  The `dyn`s, none on a hot path: `Arc<dyn LanguagePort>` (once per project read), `Arc<dyn SchedulerPort>` (once
  per job batch), `&dyn HostTables` (once per request) and `ProjectInputs.observe` (one sorted distinct batch per
  provider phase, as
  execute's `ScanFile.observe`); execute's own port is `&dyn ProjectTables` by its choice (once per file). ADV:
  the joined input's state (whole form, postings) is built once per run and held, never per kernel, per key or per cell
  (the spike's lesson: a reader built per cell cost about 28 Ir each); no `Send` bound on the store or its tables; only
  `S::Packed` and `S::Answers` (Send + Sync) cross threads, and each job opens its own store
- Nu-hex: section 5t (Files). External implementations can drive shards and supply rule budgets;
  a
  sealing decision is not made (section 11).

## 10. Decisions for the owner

1. **The crate's name, since the language contract already has a `ProjectUseCase`.** Accepted. the crate is
    `cross_file` (package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`); its trait is `CrossFileUseCase`
    (one name per concept; main's own word for this phase was `cross_file`).

2. **How a carried table crosses workers.** Settled. as build 139 carries it: `PackTables::pack` at
    `CrossFileSink::carry`, one re-numbering per block at the join (`Tables::renumber`), kernels read the joined
    blocks in place; no `lend`, no spill adapter (move today's mechanisms behind the contract (mechanisms.md M3,
    M4)).

3. **Carried rows between runs.** Measured. never kept; on an unchanged rerun the last cross-file answers are
    replayed and this phase is not entered (the warm and one-edit cells of decision 6 check it).

4. **Where the project's disk lookups (`Environment`, `Authority`) live.** Accepted. in outbound/corpus's memo,
    behind the language's `FileProject`, which inbound/lint implements privately; this crate and execute see only
    that (no disk inside an application crate).

5. **Main's per-rule memory budget guard, which has no caller at build 139.** Accepted. restored: an injected
    `RuleBudget` asked once per cross-file rule; a refused rule answers `FileRefusal::OverBudget` (the guard was
    lost with the contract, not because it failed).

6. **The warm and one-edit runs.** Measured. Django warm rerun and one edit no worse than build 139's own cells
    beyond their noise floor, build 139 re-measured in the same window (gate-outcome.md), with the cache's decision
    3 (a gate check, not a choice).

7. **`project` imports `execute`, a crate in the same layer.** Accepted. same-layer imports are allowed when there
    is no loop, written into the plan (execute declares the ports this crate implements).

8. **Who works out a cross-file finding's line and column.** Accepted. `cross_file`, from the bytes each file was
    read with, through tree's shared locate code (`ryo_tree::Locate`) (one meaning of a rule's answer; no file
    opened twice).

9. **The reuse of one rule's intermediate result in another (`Reuse`).** Settled. carried: a node result seeded from
    the reuse memo through operators' `FileBuffers::seed` (mechanisms.md M17) (move today's mechanisms behind the
    contract).

10. **How files a cross-file rule could not read are reported.** Accepted. per request: `CrossFileAnswers.unread:
    Box<[RequestUnread]>` (each request's report says its own).

11. **Where the project's own facts are kept between files.** Accepted. in the store: the read opens a store from
    the injected factory, the language fills it, each relation is packed once per file, and
    `ProjectPopulation<S::Packed, I>` holds the blocks; `file_tables` reads each file's block in place (hot data stays
    in the store).

12. **The two project reads.** Made. Select layout relations from the supplied load and selected RuleOrdinals. Both
    lookup keys include root, repository base or Given, declared/undeclared search scope and ordered roots, full
    ordered inventory. Layout adds selected relations; closed collection validates its wanted union. Align
    inventory_files with inputs.inventory independently of
    admitted files. At collection use corpus.missing_contribution only for missing contributions, preserving the
    actual open error. Lint retains ClosedPopulations across calls. Match the full authority, inventory, wanted
    relations and valid evidence before gathering notes. On miss collect from every inventory slot, retain failures
    and evidence, and release transient tables after their last reader. (a reading of the code (ledger L37)).

13. **How a request names its project for the run.** Made. by `CrossFileRequest.inputs` alone; whether it reads a
    project is its rules' plans' demands, as build 139's `project: None` when `project_bases` is empty
    (batch.rs:318); the run is lent no `ProjectTables`: it reads the closed population itself (structure: the
    per-file population is not what the closed run reads (project.rs:58 against :403)).

14. **The words a hand-over carries.** Made. Construct the private WorkerTransfer with the worker packing capability and the source mapper. Map referenced files and
    spellings by first encounter, public unknowns by reserved identity and the checked absent ID separately. Store the packed block before returning. Finalize only the transfer dictionary suffix once per shard. Join blocks once in file order.
    (a reading of the code (ledger L38)).

15. **The plan the cross-file run runs.** Made. each rule's own load-time plan, `Programs::plan(rule)`, from a
    `FileBuffers` opened per job; a `Crossing.step` or `PlanEmit.step` `n` is node `PlanNodeId(n)` of that plan,
    which was lowered alone; `request_ended` after each request (batch.rs:782-783, :857; closed_workers.rs:272-273,
    :304) (a reading of the code (ledger L24, L25)).

16. **How a large cohort is spread.** Made. Group by loaded program and canonical host schema. Durable publication
supplies capacity one, memory/off the configured
    count. Spread only with capacity > 1, registered_work >= 128 and multiple nonempty program groups. Use min(capacity,
    groups) interleaved shards. Serial uses accepted_files(files, skipped), workers their job files. (a reading of
    the code (ledger L39)).

17. **A withheld input.** Made. Keep earlier unknowns. For an empty listed frontier request over nonempty inventory
emit a file partial for each inventory
    path with “project phase diagnostic emit: named producer is incomplete: every source partition was explicitly
    skipped”; skipped stays empty. With all syntax rejected append one diagnostic per sorted rejected path and keep
    those paths as skipped. (the code's way (ledger
    L40)).

18. **Where the answers' words are.** Made. Use each request’s loaded plan, binding, actual host values, admitted
    files and RowKeeping. Validate candidates before deduplication. EveryRow keeps duplicates; OnePerKey keeps the
    lexicographically first typed payload. Publish with one AnswerWords per serial run or shard, cloning the handle
    into each Rows. (the code's way (ledger L41)).

19. **How a skipped file and a partial place are named.** Made. by path (`ryo_language::FilePath`), as build 139's
    `skipped: Vec<String>` and unknowns `(path, reason)` (closed_workers.rs:84-90, :97-101): an inventory file the
    request did not list has no `FileId` (a reading of the code).

20. **Who checks the project root.** Made. inbound/lint, through the corpus, before the run; it hands the answer in
    `ProjectInputs.root_check`, and a refused root refuses every project read with build 139's text as execute's
    `FileRefusal::Project(ProjectRefusal::from(String::from(text.as_ref())))` (project.rs:413-418).
    (PM ruling R3 (choice A: the answer text stays
    build 139's)).

21. **Who keeps project populations between calls.** Accepted. Lint retains the owned per-file layout and
ClosedPopulations across calls.
    Match the full authority, inventory, wanted relations and valid evidence before gathering notes. On miss collect
    from every inventory slot, retain failures and evidence, and release transient tables after their last reader.
    (owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" /
    "why no cache" / "cache was one of our crates and concepts"; parts (1) to (4) are the PM's application).

22. **How many locates the run keeps, and an unplaced row.** Made. Reject reversed spans first. For a file subject
    with a non-null span key, fetch that file’s bytes, try keys in order then subject, skip spans ending beyond the
    bytes and use the first locatable start. Default to (0, 0). Keep a Locate clone per file, next_file once. (a
    reading of the code (ledger L14)).

23. **How the repeat check compares a remembered entry.** Made. Require may_repeat(scope), empty unknowns,
    incompleteness and skipped lists. Compare with store-owned same_rows. Project repeat admission charges stored dimensions, including
    shared handles, file-only and zero-width inputs. Preserve schema, piece order and owner, the 4096/16384-cell and
    32-row limits. (a reading of the code (population.rs:430-446; store review note 12)).
24. **Who builds the population proof.** Made. Project returns each original ProjectDependency (Present fingerprint or
Missing) and ordered observations
under the original request. Lint compares these to publication state and validates the stored proof on replay.
    Reading of the retained fork at ba657e79b, sdk/domain/project/types.rs:71.rs:1472-1493).

## 11. Not checked

Runtime conformance requires the implemented adapters, all 36 project-phase boundary tests retained here and
direct project tests of the ProjectTables and CrossFileSink implementations. The remaining ten cutting and rewrite cases
belong to plan. Measure the per-shard
transfer cost and eligible cohort scheduling on the gate cells in section 8. Upgrade 4.6 leaves shared project
tables for cross-file rules unverified beyond the vec driver.

## Reconciled with the other crates' needs

- `project_population(programs, selected_ordinals, inputs)` builds the owned layout from the selected load.
  The key includes root, authority/base, scope and ordered roots, inventory and selected relations (batch.rs:293).
  Retain the request, aliases, packed blocks and words. Borrow corpus and observer only for the current operation.
- `receive(&mut handover)` finalizes the used transfer-world suffix after all scans in the shard (frontier.rs:449).
  The sink binds a private mapper over the current paths, dictionary, reserved IDs and absent identity to its WorkerTransfer. The transfer packs each yielded table and publishes its block before polling again. A refusal retains earlier blocks and stops the source stream. Rows, empty frontiers, syntax rejection and refusal remain distinct.
- `cross_file(run, handovers, &mut closed_populations)` executes after the last file. Each request supplies its load,
  original place, closed bindings with row policy, actual host tables, listed subjects and full inventory slots.
  Reuse a validated collection before gathering notes (batch.rs:498,702). On a miss preserve provider refusals,
  original fingerprints or absence, including unlisted dependencies and observed entry kinds. Return evidence under the
  original request place.
- Each rule uses its own admitted files and host binding. Protect carried nodes, restrict incomplete partitions
  before execution, and publish the materialized emit table with the request’s row policy and run’s answer words.
  Release request buffers on every exit. One serial store or one per shard keeps its own mutable state.
- Construct `CrossFileUseCaseImpl::new(language, stores, run, locate, spread, budget, kit)`. A failed budget read
  preserves its text; Ok(Exceeds) refuses only the rule. A scheduler refusal returns WorkersFailed; panic unwinds.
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
  `crate-cross_file`, `nu-hex-cross_file` (project's item 2). Decision 11 keeps population cells in the store.

## The closed population, read by the run

- **What build 139 reads after the files.** `finish_projects` calls `project::collect` with each listed file's
  contribution (its notes and manifest), the request's authority and inventory, and the union of the project relations
  of its closed rules (`batch.rs:700-752`); the per-file `Layout` is read with empty contributions (`project.rs:68-71`)
  and is a different value. A worker of a large cohort reads a local copy of the closed population
  (`SharedPopulation::local`, `closed_workers.rs:277-283`), not the per-file one.
Lint retains ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid
evidence before gathering notes. On miss collect from every inventory slot, retain failures and evidence, and
release transient tables after their last reader.

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `CrossFileUseCaseImpl::new`, `ProjectPopulationUseCaseImpl::new`, `ReceiveUseCaseImpl::new`,
`SpreadService::new` and `UnboundedBudget::new`. Points: one `<Crate>Point` enum on the listing with `From<..> for
PointName`:

- `cross_file.budget.check` (`BudgetCheck`) counts fits, exceeds or read_error.
- `cross_file.share` (`Share`) measures shared dictionary creation.
- `cross_file.locate.next_file` (`LocateNextFile`) resets coordinates for a new file.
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

- `cross_file.receive` (per shard) and `cross_file.population.file_tables` (per layout visit): +0.2% instructions or
less against build 139
  on fastapi and dagster, with InstrumentsOff.
- `cross_file.evaluate.memo_hit` and `cross_file.evaluate.memo_miss` (per plan node, the per-step class): +0.2%
  instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
- The per-rule-per-request points (`cross_file.joined.*`, `cross_file.repeats.prior`, `cross_file.evaluate.*`,
  `cross_file.locate`, `cross_file.last_reader.release`) and `cross_file.spread.job`: +0.2% instructions or less against
  build 139 on fastapi and dagster, with InstrumentsOff.
- The injected `Spread::spread` seam (per call, generic, never `dyn`): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.

The injected metered main emits the separate CHECK_SESSION clocks record. Compare owner finish, registration
and off-owner job CPU on matched captures. The product uses InstrumentsOff.

The population constructor times layout creation. Its retained kit times file_tables on every visit.
The closed coordinator times collection on a miss. Each concrete budget measures budget.check and its outcome.
Receive times shard finalization. Spread times the batch and its jobs.

### H4. Consumers of the remaining public surface

The downstream listings and probes and the edge composition do not spell out all the items below.
The importer move inventories cover 127 build-139 source paths for lint and 103 for SDK.

| Items | Caller or signature that requires them |
|---|---|
| ProjectPopulation::per_file; ProjectReach::{PerFile, WholeProject} | Lint routes a selected ordinal to per-file work or closed work. Build 139 executor/check_session/replay/batch.rs:295–305 admits pairs only for a usable layout. The population unit test checks both routes. |
| CrossFilePartial; PartialPlace::{File, Repository}; RequestUnread | CrossFileAnswer.partial and CrossFileAnswers.unread lend these types to the lint report decoder. sdk/src/resources/linter/lint/session/entry.rs:748,876 keeps partials and their path; lint/executor.rs:39–40 carries unread files separately. |
| BudgetCheck::{Fits, Exceeds} | RuleBudget::check returns these outcomes. Lint implements the resident-memory budget, and the project budget cases distinguish Fits from Exceeds and a failed read. |
| CrossFileSpread::spread; CrossFileJobs; JobAnswers | CrossFileEnv::Spread is supplied at the edge. A private project test replaces the policy and executes the real groups passed to spread. |
| CrossFileJobs::{group_count, registered_work, run_shard}; JobAnswers::{new, append} | The spread contract and external bench policy inspect each count, run interleaved shards and append their tagged answers; executor/check_session/replay/batch.rs:766–769 and closed_workers.rs:272,312. |
| CrossFileEnv::{Stores, Locate, Run, Instruments, Spread, Budget}; ProjectPopulationEnv::{Stores, Catalog, Description, Instruments} | SDK implements each associated type in edges/sdk/tests/fit.rs:117–120,145–150. |
| Handovers.0; ProjectRoot::Refused.0; CrossFileError::MemoryRead.0; ProjectAuthority::{Given, Disk} | Composition supplies the shard vector in checks/dataflow_paths.py:907. Lint constructs the root refusal and consumes the memory message in inbound/lint/tests/fit.rs:289,877. The host branch supplies the inventory at session/entry.rs:564–567; the disk branch supplies a path. |
| ClosedPopulations::new; RequestDependencies.{request, observed}; CrossFileAnswers.{dependencies, unread} | Lint owns retained reads per call scope and validates the corresponding request's observed state before reuse, as required by the retained scope in session/entry.rs:565–575. |
| RequestFile::Unread.{file, refused}; CrossFileAnswer.{request, rule, skipped, partial}; CrossFilePartial.{at, read}; RequestUnread.{request, files} | Lint builds and decodes tagged request results, skips and path-specific unknowns at session/entry.rs:734–748,875–880. |
| RuleBudget::check | The local budget tests exercise both decisions. |
