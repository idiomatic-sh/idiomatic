# application/project: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.15 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.14 | the crate's build | open |

**Worker transfer source for the crate build**

Work order `ryo-fmx3.1.13.23.5.14` moves these reviewed sources into the cross-file package. Until that package is built,
the dossier’s test-only Cargo manifest runs the native `worker_transfer` target against the actual table package.
`tests/worker_transfer_cases.rs` imports the transfer service and its dossier-local `tests/worker_transfer_fixture.rs`.
The table fit gate invokes the same Cargo target.

| Source in this contract directory | Destination in `crates/ryo/crates/application/idiomatic-sh-ryo-cross_file/` |
| --- | --- |
| `tests/worker_transfer.rs` (private numbering interface) | `src/domain/carry/interface.rs` |
| `tests/worker_transfer.rs` (transfer service) | `src/domain/carry/service.rs` |
| `tests/worker_transfer_cases.rs`, `tests/streaming_transfer.rs` and their fixture | `src/domain/carry/service_test.rs` |

One source may contribute zero, one or several distinct blocks. Keep `CarryNumbers` private to the carry implementation. The sink binds its source mapper and packing capability with
`WorkerTransfer::new(&mut buffers, &mut mapper)`, then calls `transfer.carry(home, tables, publish)`. Each empty table still validates its source home. The worker passes its schema width as a lazy stream of descriptors and a canonical packed home of zero.

For .14, move the four named worker tests into the package and retire the staged service, fixture and test target. From the repository root run `python3 crates/ryo/design/contracts/domain/table/check_tree_fit.py --promoted`. The promoted library test build installs `dhat::Alloc` under `cfg(test)`. Keep its allocation measurement in an isolated process, including when running the full package suite. This checks the production module paths, rejects leftover staged copies and executes each required case in its own process. At cutover remove the local `mod worker_transfer;` from the fit and exercise the built project. The stub generator copies the staged module only while the fit imports it; the normal table gate uses the package tests once it exists.

## 1. Purpose

`application/project` (package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`; the contract folder keeps the
name `project`, decision 1) owns the cross-file phase of a lint call: the rules that look across files. It builds
an owned layout for the selected rules before scan. After the last file, the coordinator validates retained closed
collections or gathers notes and manifests. Each request evaluates its admitted subjects and host bindings.
Transient carried tables live until their final reader. At build 139 this phase is about
4,400 lines spread through the executor (`frontier.rs`, `project.rs`, `finish/population.rs`, `finish/session.rs`,
`replay/readers.rs`, `closed_workers.rs` and the 223-line `finish_projects`) with 187 public items and no contract. It
is its own crate because holding the hand-over and running the rules over it are two halves of one phase: neither has a
caller without the other, and inbound/lint needs one seam for the whole phase.

## 2. Scope

| In | Out |
|---|---|
| the two project reads: the per-file population (once per root, full scoped authority, ordered inventory and relation set, lent to each file's visit) and the closed population `cross_file` reads after the files | reading the disk for the project's entries (`Environment`, `Authority`) and checking the project root: outbound/corpus's memo, behind the language's `FileProject`, which inbound/lint implements privately; lint hands the root's check in `ProjectInputs.root_check` |
| the hand-over: what each file sends during `scan`, packed into the worker's store | deciding what a file carries (application/execute) and computing the cut (domain/plan) |
| joining the workers' hand-overs in file order and releasing each table after its last reader | the packed column layout of carried rows (`PackTables::pack`, `Tables::renumber`, `Population`): outbound/store |
| running closed rules once per distinct eligible request after the last file, through `Run::run` | the operators and kernels themselves (domain/operators) |
| locating cross-file rows through tree's shared locate code | the byte-to-line code (domain/tree, `ryo_tree::Locate`) |
| the per-rule budget check through an injected `RuleBudget` | reading the memory figure (inbound/lint's `ResidentMemoryBudget`) |
| spreading the call's jobs through an injected `CrossFileSpread` | running workers (outbound/scheduler) |
| its measuring points | the tools that read them (outbound/profile, chosen at the edge) |
| | keeping or restoring carried rows between runs (nothing crosses the cache, decision 3) |

## 3. Definitions

| Term | Meaning |
|---|---|
| cross-file rule | a rule whose plan reads what more than one file hands over, run after the last file. |
| hand-over | what one file sends to this crate during `scan` through execute's `CrossFileSink` (`rows`, `frontier`, `notes`, `manifest`); keyed by file, `RuleOrdinal` and `RequestPlace`, its blocks by `CarriedBlock` (execute decision 15). |
| `Handover` | one worker's held hand-overs, packed blocks only (`S::Packed`). |
| `FileHandover` | the intake for one file, given to execute's `scan` as its `CrossFileSink`. |
| project population | the project's own relations (`RowScope::Project`). The per-file population is read before the files, once per (root, full scoped authority, ordered inventory, relation set), held as packed blocks per (relation, file); the closed population is read by `cross_file` after the files, from the hand-overs' notes and manifests. |
| last reader | the last cross-file rule, in any request of the call, that reads a carried table; the table is released after it. |
| joined input | a rule's input over every file's hand-over, in file order, read in place from the store's `Population`. |
| request | one lint request inside a call; a call scans each file version once for all its requests. |
| `S: Tables` | the worker's memory pool for tables (the `store` crate, behind `ryo_table::Tables`). |
| packed | the store's thread-crossing form of a table (`S::Packed`); no pool or unpacked table leaves its thread. |
| large cohort | Group by loaded program and canonical host schema. Durable publication supplies capacity one, memory/off the configured count. Spread only with capacity > 1, registered_work >= 128 and multiple nonempty program groups. Use min(capacity, groups) interleaved shards. Serial uses accepted_files(files, skipped), workers their job files. |
| shard | one of `WorkerCount` cross-file jobs of a large cohort: rule groups `skip(shard).step_by(count)`, one store and one dictionary per shard. |
| the kit | the injected measuring adapter `I: instrumentation::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| main | release 0.2.0, commit f4ae3bd802, whose designed contract and tests are restated here. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, plan, programs, execute, language, scheduler, corpus, measure | rustc-hash =2.1.3 | inbound/lint (`project_population` per project, `receive` per shard, `cross_file` per call); the edges compose it (edges/sdk, edges/cli) | file |

inbound/lint hands `Handover::file()` to execute's `scan` as its `CrossFileSink`, finishes each shard with
`receive(&mut handover)`,
and calls `cross_file(run, handovers, &mut closed_populations)` after scanning. `execute` is in the same layer; the
import
is allowed because there is no loop (decision 7). `plan` is imported only
where `Programs` supplies plan types. Corpus supplies versions and collection-time read failures. Tree supplies Locate.

## 5. Contract

Tests use local instruments, scheduler, language, lookup and counting store implementations.
The normal imports cover all Ryo dependencies. Project declares no Cargo features.
Its tests use only project-owned test code and local mocks of external traits.
The spread benchmark receives real jobs from the coordinator through its injected policy.

### 5.1 Use cases (what the crate offers)

```rust
/// The per-file project read: the project's own facts, read before the first file and lent to each file's visit.
/// At `ryo_cross_file::inbound::use_cases::project_population::interface`; inbound/lint calls it.
pub trait ProjectPopulationUseCase<S: ryo_table::Tables, I: Instruments>: Send + Sync {
    /// Reads the selected rules’ catalogued project bases in lowered order (batch.rs:150-155).
    /// Read each distinct set through the language port into
    /// a store, packed once per (relation, file) (build 139's `layout`, keyed by root, full scoped authority, ordered inventory and
    /// relation set, batch.rs:293). Takes the loaded programs and the project's inputs; returns the population as an
    /// owned value, which lint keeps between calls (owner D4) and lends per file. Called once per project, before the
    /// first file; it never fails: a refused root, a refusal or a partial makes the relation set `WholeProject`.
    fn project_population(&self, programs: &ryo_programs::Programs, selected: &[ryo_operators::RuleOrdinal], inputs: ProjectInputs<'_>)
        -> ProjectPopulation<S::Packed, I>;
}
/// The hand-over intake: keeps what one file sent during `scan` until its last reader.
/// At `ryo_cross_file::inbound::use_cases::receive::interface`; generic at the trait, so no method names a store.
pub trait ReceiveUseCase<S: ryo_table::Tables>: Send + Sync {
    /// Finalizes transfer numbering after the last file sink borrow ends, once per shard.
    fn receive(&self, handover: &mut Handover<S>);
}
/// The cross-file run: every request's cross-file rules over all the hand-overs, once per call.
/// At `ryo_cross_file::inbound::use_cases::cross_file::interface`.
pub trait CrossFileUseCase: Send + Sync {
    /// The store of the factory injected at `new`; each job opens its own store from it, on its own thread.
    type Store: ryo_table::Tables;
    /// Joins handovers in file order and renumbers each block once.
    /// Evaluates each request against its own subjects, hosts and row policy after all shards finish.
    /// Lint lends the retained collections and receives request-associated dependencies.
    fn cross_file(&self, run: CrossFileRun<'_>, handed: Handovers<Self::Store>, retained: &mut ClosedPopulations<<Self::Store as ryo_table::Tables>::Packed>)
        -> Result<CrossFileAnswers<Self::Store>, CrossFileError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Where the call's cross-file work runs: at most min(effective capacity, nonempty groups) shards for a large cohort, else one store.
/// Injected spread policies drive interleaved shards and append their tagged answers.
pub trait CrossFileSpread<S: ryo_table::Tables>: Send + Sync {
    /// Runs the call's cross-file jobs; returns their answers in job order, or `CrossFileError::WorkersFailed` when a
    /// worker fails. Called once per call.
    fn spread(&self, jobs: CrossFileJobs<'_, S>) -> Result<JobAnswers<S>, CrossFileError>;
}
/// The call's cross-file jobs, opaque: the rule groups, their requests and the joined hand-overs they read.
pub struct CrossFileJobs<'r, S: ryo_table::Tables> { /* private */ }
/// What the jobs answered, opaque: one answer per (request, rule), in job order.
pub struct JobAnswers<S: ryo_table::Tables> { /* private */ }
impl<S: ryo_table::Tables> CrossFileJobs<'_, S> {
    /// Counts nonempty groups so a driver bounds its shard count.
    pub fn group_count(&self) -> ryo_table::Count;
    /// Returns the original count including non-closed work for the parallel threshold.
    pub fn registered_work(&self) -> ryo_table::Count;
    /// Executes groups at this interleaved ordinal and returns their tagged answers.
    pub fn run_shard(&self, ordinal: ryo_scheduler::JobNumber, width: ryo_scheduler::WorkerCount)
        -> Result<JobAnswers<S>, CrossFileError>;
}
impl<S: ryo_table::Tables> JobAnswers<S> {
    /// Starts the result accumulator before the first shard.
    pub fn new() -> Self;
    /// Joins tagged answers so the coordinator can restore request order.
    pub fn append(&mut self, shard: Self);
}
// - CrossFileSink::carry binds one private source mapper and WorkerTransfer, then consumes zero or more CarryTable items.
//   Publish each successful block before polling again. On refusal, preserve prior blocks and stop polling.
// - `ryo_execute::ProjectTables` for `ProjectPopulation` (file_tables: the file's packed blocks read in place into
//   the lent fills).
// Used as they are: ryo_language::LanguagePort (the closed read, once per project), ryo_scheduler::SchedulerPort,
// ryo_table::StoreFactory, ryo_tree::Locate, ryo_operators::Run.
```

### 5.3 Factories (how an edge builds it)

```rust
/// The cross-file use case's environment: its collaborators as one set of associated types (form B), so the
/// use-case struct has one type parameter. Sits beside its struct in `cross_file/use_case.rs`.
pub trait CrossFileEnv: Send + Sync {
    /// The store factory each cross-file job opens its store from.
    type Stores: ryo_table::StoreFactory + Send;
    /// Tree's shared locate code, which works out a cross-file row's line and column; `Clone + Send + Sync` because
    /// `cross_file` takes `&self` and keeps one clone per file id across a batch (build 139's
    /// `HashMap<usize, FindingCoordinates>`, batch.rs:849).
    type Locate: ryo_tree::Locate + Clone + Send + Sync;
    /// Operators' run, which runs each rule's own plan (`Programs::plan(rule)`) over the joined inputs (build 139's
    /// `finish::Exec::new(plan)` per program per shard, batch.rs:782-783, closed_workers.rs:272-273); generic, never `dyn`.
    type Run: ryo_operators::Run<<Self::Stores as ryo_table::StoreFactory>::Store> + Send + Sync;
    /// Where the jobs run: `SpreadService` in the product, a recording fixture in the crate's tests.
    type Spread: CrossFileSpread<<Self::Stores as ryo_table::StoreFactory>::Store>;
    /// The per-rule budget: `UnboundedBudget` at the lint edge, lint's resident-memory budget at the rows edge.
    type Budget: RuleBudget;
    /// The measuring kit; `InstrumentsOff` in the product and gate images.
    type Instruments: instrumentation::Instruments;
}
impl<E: CrossFileEnv> CrossFileUseCaseImpl<E> {
    /// Builds the cross-file use case from the language port (crossed once per project, for the closed read) and the
    /// environment's collaborators. Called once by the edge that composes lint.
    pub fn new(language: Arc<dyn ryo_language::LanguagePort>, stores: E::Stores, run: E::Run, locate: E::Locate, spread: E::Spread, budget: E::Budget, kit: E::Instruments) -> Self;
}
/// Supplies the collaborators that construct an independent relation layout for each selected rule.
pub trait ProjectPopulationEnv: Send + Sync {
    /// Opens the store used to pack the project tables.
    type Stores: ryo_table::StoreFactory + Send;
    /// Resolves lowered names and decides whether a relation belongs to project scope.
    type Catalog: ryo_relations::Catalog + Send + Sync;
    /// Separates precollected relations from those that need live notes.
    type Description: ryo_relations::Description + Send + Sync;
    /// Measures layout construction and stays with the layout for later visits.
    type Instruments: instrumentation::Instruments;
}
impl<E: ProjectPopulationEnv> ProjectPopulationUseCaseImpl<E> {
    /// Builds the per-file project read from the language port, the store factory, catalog, description and kit.
    pub fn new(language: Arc<dyn ryo_language::LanguagePort>, stores: E::Stores, catalog: E::Catalog, description: E::Description, kit: E::Instruments) -> Self;
}
impl<I: Instruments> ReceiveUseCaseImpl<I> {
    /// Builds the intake; it holds only the kit, so every worker can share one.
    pub fn new(kit: I) -> Self;
}
impl<I: Instruments> SpreadService<I> {
    /// Builds the product's spreading over the scheduler port (crossed once per job batch), the worker count the
    /// cohort rule and the shards read (the effective closed capacity supplied by the kept adapter,
    /// batch.rs:763-768) and the kit.
    pub fn new(scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount, kit: I) -> Self;
}
/// The per-rule budget the cross-file run asks before each rule, so memory pressure refuses a rule
/// instead of failing the call.
pub trait RuleBudget: Send + Sync {
    /// Answers whether `rule` fits the budget now; asked once per cross-file rule.
    fn check(&self, rule: ryo_operators::RuleOrdinal) -> Result<BudgetCheck, ryo_language::ToolMessage>;
}
impl<I: Instruments> UnboundedBudget<I> {
    /// Builds the budget that always answers `Ok(Fits)`, for the lint edge.
    pub fn new(kit: I) -> Self;
}
```

### 5.4 Key types

```rust
impl<S: ryo_table::Tables> Handover<S> {
    /// Opens one worker's hand-over, its dictionary seeded with the programs' declared words (M12).
    pub fn new(prefix: &ryo_symbols::FrozenDictionary, absent: ryo_execute::AbsentWord, vocabularies: &[TransferVocabulary<'_>]) -> Self;
    /// Opens the intake for the next file, handed to execute's `scan` as its `CrossFileSink`.
    pub fn file(&mut self) -> FileHandover<'_, S>;
}
/// The intake for one file: what execute's `scan` sends, packed blocks only, in the transfer world's numbering.
pub struct FileHandover<'h, S: ryo_table::Tables> { /* private */ }
/// Associates the declared reason order with the reader whose reserved IDs it describes.
pub struct TransferVocabulary<'a> {
    /// Selects this reader’s canonical reason map at pack time.
    pub language: ryo_language::LanguageNumber,
    /// Preserves declaration order to distinguish equal spellings and overlapping local indices.
    pub reasons: &'a [ryo_relations::UnknownName],
}
/// One worker's held hand-overs, packed blocks only (`S::Packed`), with the texts they name past the seeded prefix.
pub struct Handover<S: ryo_table::Tables> { /* private */ }
/// Every worker's hand-over, given to `cross_file` once per call.
pub struct Handovers<S: ryo_table::Tables>(pub Vec<Handover<S>>);
/// What both project reads need from the request: build 139's `Authority` and inventory, with the disk as a trait.
pub struct ProjectInputs<'a> {
    /// The project root, the language's `ProjectRequest.root` (project.rs:363).
    pub root: &'a ryo_language::RootPath,
    /// Whether the project is on disk or given by the host, the language's `ProjectRequest.repository` (project.rs:362).
    pub authority: ProjectAuthority<'a>,
    /// What lint's check of the root through the corpus answered, so a refused root refuses the project read with
    /// build 139's text (project.rs:413-418) and this crate reads no disk.
    pub root_check: ProjectRoot,
    /// The project's files, the read's file inventory and numbering.
    pub inventory: &'a [ryo_language::FilePath],
    /// The live observation bridge reads the supplied overlay and physical entries.
    pub observe: &'a dyn ryo_language::FileProject,
    /// Supplies original read errors for absent contributions.
    pub corpus: &'a dyn ryo_corpus::outbound::corpus::interface::CorpusPort,
    /// Distinguishes undeclared scope and ordered roots.
    pub scope: &'a ryo_language::ProjectSearchScope,
    /// Supplies the host overlay and its completeness.
    pub given_inventory: &'a ryo_language::GivenProjectInventory,
}
/// The repository base is independent of the request root.
pub enum ProjectAuthority<'a> {
    /// The host supplies the project.
    Given,
    /// The project reads from this native base.
    Disk(&'a std::path::Path),
}
/// The project root as lint's check found it.
pub enum ProjectRoot {
    /// The root is a directory: the project may be read.
    Usable,
    /// The root is missing or not a directory: every project read answers this text (build 139's
    /// "unavailable project root {root}: {e}" or "project root is not a directory: {root}").
    Refused(ryo_language::ToolMessage),
}
/// The per-file population: one read per relation set, owned, so lint keeps it between calls.
pub struct ProjectPopulation<K: ryo_table::StoredRead + Send + Sync + 'static, I: Instruments> { /* private */ }
impl<K: ryo_table::StoredRead + Send + Sync + 'static, I: Instruments> ProjectPopulation<K, I> {
    /// Answers whether `rule` may read the project per file (`PerFile`) or only in the cross-file run
    /// (`WholeProject`), as build 139's `layout` answers `Some` or `None` (project.rs:58-120). `WholeProject` when
    /// the root was refused or the read failed (a language error, a catalog lookup, an unbound file); the read has
    /// partials or refusals; a relation has no File column, two File columns, or a precollected relation has Node or Span cells; or a relation
    /// read in the visit has no reader that answers one file alone (`visit_of`, project.rs:384-401).
    pub fn per_file(&self, rule: ryo_operators::RuleOrdinal) -> ProjectReach;
}
/// One call's cross-file run.
pub struct CrossFileRun<'r> {
    /// Every request of the call.
    pub requests: &'r [CrossFileRequest<'r>],
    /// Shares the ordered registry used to resolve this call’s coverage and actual host tables.
    pub bindings: &'r [ryo_execute::ScanBinding],
    /// Counts all registered work before selecting closed groups for spreading.
    pub registered_work: ryo_table::Count,
}
/// One request inside the run.
pub struct CrossFileRequest<'r> {
    /// The project the request reads, for the closed read, the inventory numbering and the skipped files.
    pub inputs: ProjectInputs<'r>,
    /// The cross-file rules this request runs.
    pub rules: &'r [ClosedRule],
    /// Resolves rule ordinals in this request's loaded set.
    pub programs: &'r ryo_programs::Programs,
    /// Restores the result to its input position.
    pub request: RequestNumber,
    /// Maps every full inventory slot to its independent read outcome.
    pub inventory_files: &'r [RequestFile<'r>],
    /// The request's files in path order: read, unread or absent.
    pub files: &'r [RequestFile<'r>],
    /// The host's tables, filled into each job's own store.
    pub hosted: &'r [&'r dyn ryo_execute::HostTables],
}
/// Identifies one admitted rule and its publication policy.
pub struct ClosedRule {
    /// Matches this binding's frontier.
    pub binding: ryo_execute::BindingPlace,
    /// Selects the rule in the request load.
    pub rule: ryo_operators::RuleOrdinal,
    /// Controls duplicate typed findings.
    pub rows: ryo_execute::RowKeeping,
}
/// The collections, failures and evidence lint retains between calls.
pub struct ClosedPopulations<K: ryo_table::StoredRead + Send + Sync + 'static, I: Instruments> { /* private */ }
/// Evidence for replay of one original request.
pub struct RequestDependencies {
    /// Identifies the request whose answer used this evidence.
    pub request: RequestNumber,
    /// Names consulted files including unlisted dependencies.
    pub consulted: Vec<ryo_language::ProjectDependency>,
    /// Preserves consulted entry kinds independently of contents.
    pub observed: Vec<ryo_language::EntryObservation>,
}
/// One file of a request.
pub enum RequestFile<'r> {
    /// A file read in this call: its path for the run's path cells and the version whose bytes locate its rows.
    Read {
        /// The file's number in the run.
        file: FileId,
        /// The path the request names it by.
        path: ryo_language::SourcePath<'r>,
        /// The bytes it was read with, held by lint until the run ends.
        version: &'r ryo_corpus::FileVersion,
    },
    /// A file the request lists that could not be read: its closed-read input is refused with lint's reason.
    Unread {
        /// The file's number in the run.
        file: FileId,
        /// The path and the host's reason, as lint's corpus answered it (batch.rs:736-745).
        refused: ryo_language::Refused,
    },
    /// A listed file that is not there: a rule reading the file inventory says so for it (closed_workers.rs:130-137).
    Absent {
        /// The file's number in the run.
        file: FileId,
        /// The path the request names it by.
        path: ryo_language::SourcePath<'r>,
    },
}
/// What the run answers, once per call.
pub struct CrossFileAnswers<S: ryo_table::Tables> {
    /// One answer per (request, rule); each `RuleAnswer::Rows` carries its own `AnswerWords`.
    pub rules: Vec<CrossFileAnswer<S>>,
    /// Each request's unread files (decision 10).
    pub unread: Box<[RequestUnread]>,
    /// Evidence from each closed collection for lint to validate.
    pub dependencies: Vec<RequestDependencies>,
}
/// One cross-file rule's answer for one request.
pub struct CrossFileAnswer<S: ryo_table::Tables> {
    /// The request it answers.
    pub request: RequestNumber,
    /// The rule it answers for.
    pub rule: ryo_operators::RuleOrdinal,
    /// execute's answer type, as a per-file rule answers (one packed table per rule, empty with its partials, or a
    /// refusal).
    pub answer: ryo_execute::RuleAnswer<S>,
    /// The actual syntax-rejected files. An empty listed request leaves this empty.
    pub skipped: Box<[ryo_language::FilePath]>,
    /// The inputs it read in part.
    pub partial: Box<[CrossFilePartial]>,
}
/// One input read in part.
pub struct CrossFilePartial {
    /// Where: the repository or one file.
    pub at: PartialPlace,
    /// What was missing, in execute's words.
    pub read: ryo_execute::PartialRead,
}
/// Where a partial read happened, by path, as build 139's unknowns (closed_workers.rs:84-90).
pub enum PartialPlace {
    /// The repository as a whole.
    Repository,
    /// One file, which may be an inventory file the request did not list.
    File(ryo_language::FilePath),
}
/// One request's unread files.
pub struct RequestUnread {
    /// The request.
    pub request: RequestNumber,
    /// The files the language refused, with why.
    pub files: Box<[ryo_language::Refused]>,
}
/// A request's number in the call.
pub use ryo_execute::RequestPlace as RequestNumber;
/// May a rule read the project per file?
pub enum ProjectReach {
    /// Yes: each file's visit reads its slice.
    PerFile,
    /// No: the rule reads the project only in the cross-file run.
    WholeProject,
}
/// The budget's answer for one rule.
pub enum BudgetCheck {
    /// The rule runs.
    Fits,
    /// The rule answers `FileRefusal::OverBudget`.
    Exceeds,
}
/// Why the whole run failed (a rule's own refusal is an answer, not an error).
pub enum CrossFileError {
    /// A worker running cross-file jobs failed.
    WorkersFailed,
    /// Carries the original resident-memory read error to the caller.
    MemoryRead(ryo_language::ToolMessage),
}
```

`CrossFilePoint` (28 named points) and every main and executor item of api.txt's NO LONGER PUBLIC section stay private.
The seven crate-private concepts (`population`, `carry`, `joined`, `last_reader`, `repeats`, `evaluate`, `spread`) and
the `budget` concept are listed with their files and line budgets in sheet.md section 5t.

The cross-file memo charges both input populations and project tables using row count and width from stored metadata.
Each contributes `rows.saturating_mul(width.max(1))`, including a zero-width or file-only table. Add charges with
saturation. Reject an entry above 4,096 cells or 32 answer rows, or if adding `entry.max(1)` would take the retained
total above 16,384. Only an accepted entry spends that amount. Equality still uses the store’s schema, piece order,
owner and shared-column checks. Build 139 performed the same accounting at `check_session/replay/readers.rs:280–295`
using `population.rs:444–446` for one input form. The caller-owned fit exercises the boundaries without reading cells.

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

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROJECT-1 | The crate MUST run the cross-file rules in one coordinator call, evaluating each distinct eligible request with its own inputs, after the last file. Read Programs::plan(rule) from its compatible prepared group and keep that group’s buffers until after publication. | test `cross_file_rules_run_once_per_run` |
| REQ-PROJECT-2 | A held table from a transient handover MUST be released after its last reader in any request, inside `cross_file`; no caller releases anything. | tests `project_pass::handovers::succeeds`, `a_shared_frontier_lives_until_its_last_closed_reader`, `cross_file_contract` |
| REQ-PROJECT-3 | Answers MUST NOT depend on worker timing: hand-overs are joined in file order, so the same files give the same answers on one worker or ten. | test `cross_file_contract` |
| REQ-PROJECT-4 | Build the layout for selected ordinals under the full scoped authority. The coordinator MUST reuse a validated closed collection across calls; each file's visit MUST see exactly the slice `cross_file` reads. | tests `project_pass::reads::succeeds`, `population_reads_each_relation_once`, `cross_file_contract` |
| REQ-PROJECT-5 | A cross-file rule MUST answer with execute's `RuleAnswer`, as a per-file rule does, plus the files it skipped or read in part; the crate MUST NOT declare an answer type of its own. | check `listing: one answer type` |
| REQ-PROJECT-6 | The crate MUST use only the supplied observer and corpus for disk access, and MUST NOT keep a carried row between runs. | test `nothing_is_carried_between_runs` |

## 7. Behaviour

```gherkin
Feature: the cross-file phase of a lint call

  Scenario: The worker translates retained identifiers before packing a crossing
    Given a source table and the file’s origin, retained ordinals, source spellings, paths and absent identity
    When the sink binds one WorkerTransfer with its packing capability and mapper for this source
    Then home is resolved before handling an empty table, and omitted columns retain their ordinal as constant NULL
    And retained File, Node and Symbol cells use destination identities, preserving NULL and each Node position
    And unknown files, invalid nodes, missing words and an absent destination marker return their original TableError
    And fixed columns stay original and all-home File columns are constant
    And each successful block is visible before the next item is polled
    And a refusal retains prior blocks and does not poll the tail; an empty stream publishes nothing

  Scenario: the rules run once per call
    Given two requests of three files each and one cross-file rule
    When lint calls receive after each shard and cross_file once
    Then each distinct request runs with its own admitted subjects and host rows after the last hand-over
    And none runs during a file

  Scenario: a carried table is released after its last reader
    Given a carried table read by a rule in request 1 and a rule in request 2
    When cross_file runs
    Then the table is released after the second reader, inside cross_file

  Scenario: worker order does not change the answers
    Given the same files scanned on one worker and on ten
    When cross_file runs over each set of hand-overs
    Then the answers are equal

  Scenario: the project is read once and each file sees its slice
    Given a project with two files whose language reads the project
    When project_population runs and each file's visit calls file_tables
    Then the language is asked for each project relation once
    And each file's slice equals what cross_file reads for that file

  Scenario: a file that sent nothing adds nothing
    Given a FileHandover no sink method was called on
    When receive runs
    Then the worker's Handover holds nothing for that file

  Scenario: a withheld input answers empty with its partials
    Given a request with no file whose cut rule has an inventory of two files
    When cross_file runs
    Then that rule answers RuleAnswer::Empty with the per-file partials
    And CrossFileAnswer.skipped is empty and earlier unknowns survive
    And each inventory path has the following reason
      project phase diagnostic emit: named producer is incomplete: every source partition was explicitly skipped

  Scenario: every file syntax-rejected
    Given a cut rule whose every listed file was syntax-rejected
    When cross_file runs
    Then that rule answers RuleAnswer::Empty and CrossFileAnswer.skipped holds the sorted rejected files
    And earlier unknowns are followed by the per-rejected-file diagnostics

  Scenario: a refused project root
    Given a request whose ProjectInputs.root_check is ProjectRoot::Refused with a text
    When cross_file runs a rule that reads a project relation
    Then that rule is refused with that text
    And project_population answers ProjectReach::WholeProject for every rule

  Scenario: a listed file that is not there
    Given an uncut rule reading the file inventory, no existing unknown for the path, and a request file that is RequestFile::Absent
    When cross_file runs
    Then the rule's partial names that file with "the file is not there: it has no row in the file inventory"

  Scenario: a rule over budget is refused
    Given a RuleBudget that answers Exceeds for one rule
    When cross_file runs
    Then that rule answers RuleAnswer::Refused(FileRefusal::OverBudget)
    And the other rules answer normally

  Scenario: a project that cannot be lent per file
    Given a project read with partials or refusals, or a relation with two File columns or a precollected relation has Node or Span cells
    When lint asks per_file for a rule that reads it
    Then the answer is ProjectReach::WholeProject and lint routes the rule to cross_file

  Scenario: nothing is carried between runs
    Given a finished run
    When a second run covers other files
    Then it answers as a cold run of those files

  Scenario: unread files are reported per request
    Given two requests, one with a file the language refused
    When cross_file runs
    Then CrossFileAnswers.unread holds one RequestUnread for that request only
```

For an uncut filesystem.file reader add the missing-file reason only if no unknown names that path. Cut rules
and previously reported paths add none. Both syntax rejection and an empty listed request retain earlier unknowns.

Before binding, resolve admitted paths in order. Return `undeclared path {p}` on an unknown path, then check for
`duplicate admitted path`. A failed host fill preserves its original text. Return each failure in the affected
rule's `RuleAnswer::Refused`. A mismatched carried schema gives `frontier schema differs from its prepared step`.
Uncertain order or subtree-class gives `project scope is unverified for {op}`. Unordered multi-column extend gives
`project emit needs declaration order for multi-column extend`. Unverified capture gives
`project capture needs a verified separator contract`. Preserve `providers assigned different paths to the same
project file number` and `unbound partial project file` during collection.

Protect carried nodes. Match each incomplete relation/file partition to every Programs::bases node of that name. Call
`ryo_execute::restrict_uncertain` before run and publish. Group, difference, antijoin and as-of exclude uncertain
partitions before nearest-row selection. Release request buffers on success and refusal.

Binary-search the sorted inventory and preserve `{path} is not in the project inventory`. For visit and closed reads,
sort and deduplicate requested paths before one observe.entries call. On Unsupported leave the requested typed
tables empty. On success compare the ordered receipt before draining staged rows. Refuse a mismatch with
`project observation receipt differs from its input`. A successful in-visit read counts once, including an
unclaimed file. A precollected-only layout counts zero.
Preserve successful provider contributions beside refused paths. At collection ask `missing_contribution` only
for a missing slot. A successful late open yields “cannot read the file”, a failed open its original message.
If any provider shape (including an empty piece) disagrees with the first, propagate ProviderShapesDiffer before
checking the prepared shape for ShapesDiffer. A checked row-count overflow gives TooManyRows.
When a scan only supplies notes or manifests it creates no rule outcome. Resolve binding identity before sharing:
demanded, tree-filtered and locally restricted outputs retain distinct blocks. Preserve source and binding order.

The coordinator uses the per-request row policy and the shared answer words described in decision 18.
Validate and locate each candidate using decision 22, including candidates discarded by deduplication.
Read coverage for the request's binding slice. Keep partial multiplicity and original scope even after positive rows.
For capture, validate file membership, retaining the stable subject handle across dictionary mutation. Use the
loaded absent identity. A present empty path is valid. The closed renderer is step-scoped and reports unsupported
on each scalar request in order. Return scheduling failures as WorkersFailed; a callback panic unwinds.

Only an empty listed request with nonempty inventory and a frontier takes the empty-request withheld branch.
Place the inventory diagnostics before existing unknowns. An empty request without a frontier continues evaluation.

A closed request publishes dependencies under its original place, including consulted paths outside the inventory.
Project returns each original ProjectDependency (Present fingerprint or Missing) and ordered observations
under the original request. Lint compares these to publication state and validates the stored proof on replay.

Supply ProjectFileRows to ProjectEngine::file_rows. Validate the receipt before draining into the fill writer.
Borrow transfer and closed request path text through AsRef<str>. Build the layout from Programs::bases for each
selected ordinal in lowered order. Retain repeated occurrences for node restriction.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 4: the project environment only for files whose language uses the project | never builds an environment; project relations read once per key only for relations a loaded rule reads | the supplied FileProject for entries and CorpusPort for late missing contributions; the language's `uses_project` at link |
| perf row 7: file-local rules leave the phase; inputs released after the last reader (dagster 1,245.4 to 477.0 MiB) | `carry/` takes only what execute sends; `last_reader/` counts readers per carried table over every request and releases inside the run | `ReceiveUseCase::receive`, `FileHandover: CrossFileSink`, `CrossFileUseCase::cross_file` once per call |
| perf row 23: shared project populations, capture by subject (peak 9,487.7 to 1,874.2 MiB) | one closed population per project shared by every request that reads it, retained by lint when reusable; transient tables released after their last reader; the joined input read by key, pieces in hand (`Tables::pieces(&joined, column, key)`, `Tables::reach`; build 139's `Population::find`, `contains_keys`, `neighbors`, `probe`, population.rs:490-567), `full()` made once for a whole read; equal producers share one held table | `CrossFileRequest.inputs`, `ProjectPopulation<K, I>` |
| perf row 18: answers as packed tables per rule | each `CrossFileAnswer` holds one `RuleAnswer::Rows` table, no per-row callback | `CrossFileAnswer.answer: RuleAnswer<S>` |
| perf row 1: the cut computed once when rules load | read from `Programs`, never recomputed; each rule's own plan prepared once at load (`Programs::plan`) | `CrossFileRequest.programs` |
| perf rows 2, 14, 53: nothing carried crosses the cache | on a full scope hit lint replays the last answers and this phase is not entered | nothing in this interface |

| Mechanism it must not change | Why |
|---|---|
| M3: `pack` runs at `CrossFileSink::carry` (build 139's `World::carry`) | one sink call per source run. A single worker and mapper pack each distinct yielded table once, even when several cut rules use it |
| M4: no `lend`; the join re-numbers each block once (`Tables::renumber`, build 139's `World::receive`) | no copy of a carried cell at the join |
| M5: cross-file kernels read the store's `Population` in place | the joined input is never copied |
| M12: `Handover::new` seeds its dictionary per worker with the declared words, not a layer over a frozen base | Dictionary::seeded copies the frozen prefix for each worker; keep D7 shared plans |
| M17: `Reuse` is carried through operators' `FileBuffers::seed` | a node result seeded from the memo, as build 139 does |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| exclusive instructions at >=1% reference workload share of `ryo_cross_file::` (G1) on fastapi, dagster, hono, ripgrep, root | measured beside the new tree | +0.2% or less |
| program total instructions (G1) | the same traces | +0.2% or less |
| allocator calls (G3) | build 139's count | +0.5% or less |
| test-only symbols (G4) in the four images | 0 | 0 |
| dagster total CPU, one worker (row 7) | 18.167 CPU-s, noise floor 0.75% | no worse beyond the noise floor |
| dagster peak, one worker (row 7) | 419.3 MiB, noise floor 0.00% | no worse beyond the noise floor |
| Django peak, one worker (row 23) | 386.1 MiB, noise floor 0.00% | no worse beyond the noise floor |
| Django warm rerun and one edit (decision 6) | 85.8 ms (noise floor 6.67%), 2,313.2 ms (noise floor 6.05%) | no worse beyond the noise floor, build 139 re-measured in the same window |
| each per-step point and the `CrossFileSpread::spread` seam, with `InstrumentsOff` | measured beside the new tree on fastapi and dagster | +0.2% instructions or less |
| upgrades 2.4/2.6, fastapi lowering/admission at one worker | 1,470,823,231 Ir | target 544,088,380 Ir; attribute the retained per-rule append remainder |
| upgrades 4.4/4.6, shared preparation | fastapi at six shards: 2,472 requirement_bindings | 412; one/ten-worker requirement_programs invariant, all eight corpora; hold closed answers identical |
| findings on the twelve workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `CrossFileUseCaseImpl::new` | `Arc<dyn LanguagePort>`, `E::Stores: StoreFactory`, `E::Run: Run<Store>`, `E::Locate: Locate + Clone + Send + Sync`, `E::Spread: CrossFileSpread`, `E::Budget: RuleBudget`, `E::Instruments: Instruments` (form B, one `CrossFileEnv`) | edges/cli, edges/sdk, handed to inbound/lint |
| `ProjectPopulationUseCaseImpl::new` | `Arc<dyn LanguagePort>`, E::Stores, E::Catalog, E::Description, E::Instruments (form B) | the same edges |
| `ReceiveUseCaseImpl::new` | `I: Instruments` | the same edges |
| `SpreadService::new` | `Arc<dyn SchedulerPort>`, `ryo_scheduler::WorkerCount` (effective closed capacity from the publisher), `I: Instruments` | the same edges, as `E::Spread` |
| `UnboundedBudget::new` | the kit to record Fits | the lint edge; the rows edge passes lint's `ResidentMemoryBudget` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or a store type by name | the store factory; each job opens its store from it with its `WorkerShare` |
| a scheduler, a thread or rayon | `SpreadService` over the injected `SchedulerPort` |
| a memory reading | `RuleBudget` |
| the disk, `std::fs` or an `Environment` | the supplied FileProject for entries and CorpusPort for late missing contributions |
| a clock, a cache, a global, static or singleton, another crate's service | through new; the edges supply Catalog and Description to ProjectPopulationEnv |
| an `Instruments` adapter or a real tool | the kit through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| main's `run.budget` (`within(memory.resident_bytes()?, run.budget, ..)`, ordinary/service.rs:34; build 139 has no budget) | the injected `CrossFileEnv::Budget: RuleBudget` |
| the operators' `Profile` ledger (`enter`/`leave`, `flush`) | dropped; the kit's points replace it |
| `thread_cpu()` around the cross-file run | dropped; the edge times `cross_file`, and the jobs' CPU off the owner thread (jobs.rs:13) is the run-counters adapter's reading at `cross_file.spread.job` |
| the stored-frontier restore (`restore_frontier`, `SharedWords`) | gone: nothing carried crosses the cache |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `cross_file.project_population` | `ProjectPopulationUseCaseImpl`, around layout construction | out |
| `cross_file.population.files`, `.entries`, `.observe`, `.numbers`, `.provider` | the stages of both project reads (build 139's `collect-*`) | out |
| `cross_file.population.file_tables` | `ProjectTables::file_tables`, per file | out: rows lent |
| `cross_file.receive` | `ReceiveUseCaseImpl`, at shard end | in: rows handed over |
| `cross_file.cross_file` | `CrossFileUseCaseImpl`, around the whole run; build 139's `clocks.project` on the owner thread for `finish_projects` (replay/batch.rs:675-776, :885); the registration share (:313-365) is inbound/lint's | out: answer rows |
| `cross_file.carry.join` | the workers' hand-overs joined in file order | in: blocks joined |
| `cross_file.budget.check` | each concrete rule budget records fits, exceeds or read_error once per check | no |
| `cross_file.last_reader.count`, `cross_file.last_reader.release` | last-reader counts over the call; release after the last reader | no |
| `cross_file.joined.inputs`, `cross_file.joined.number` | joined inputs delivered; inventory numbers | in |
| `cross_file.repeats.prior` | an equal rule over equal inputs answered once (counts 1 on a hit, 0 on a miss) | no |
| `cross_file.evaluate.program`, `.bind_hosted`, `.setup`, `.frame`, `.publish` | one cross-file program evaluated | out where rows are made |
| `cross_file.evaluate.memo_hit`, `cross_file.evaluate.memo_miss` | per plan node, each answer its own point | no |
| `cross_file.locate`, `cross_file.locate.next_file` | a report's rows located; per carried file located (`Locate::next_file`, tree's locked spec domain/tree/spec.md section 9) | in: rows located |
| `cross_file.spread`, `cross_file.spread.job` | `SpreadService`, per call and per job; `cross_file.spread.job` carries build 139's `project_workers_cpu` (replay/batch.rs:775), the adapter counting a job's CPU only off the owner thread (jobs.rs:11-15) | out: answer rows |
| `cross_file.share` | `Dictionary::share` once per cross-file phase | no |

Places with deliberately no point (per cell, row, element or token; measured out of process by crate): relations split
by notes (`Description::needs_notes`, per element); provider cells decoded into the population (per cell); one row
located (per row); keyed reads of joined blocks (`Tables::pieces`, per piece in hand). The six unit services take no
kit;
they are measured at the use cases' points around them.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | The crate's name, since the language contract already has a `ProjectUseCase` | the crate is `cross_file` (package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`); its trait is `CrossFileUseCase` | Accepted | one name per concept; main's own word for this phase was `cross_file` |
| 2 | How a carried table crosses workers | as build 139 carries it: `PackTables::pack` at `CrossFileSink::carry`, one re-numbering per block at the join (`Tables::renumber`), kernels read the joined blocks in place; no `lend`, no spill adapter | Settled | move today's mechanisms behind the contract (mechanisms.md M3, M4) |
| 3 | Carried rows between runs | never kept; on an unchanged rerun the last cross-file answers are replayed and this phase is not entered | Measured | the warm and one-edit cells of decision 6 check it |
| 4 | Where the project's disk lookups (`Environment`, `Authority`) live | in outbound/corpus's memo, behind the language's `FileProject`, which inbound/lint implements privately; this crate and execute see only that | Accepted | no disk inside an application crate |
| 5 | Main's per-rule memory budget guard, which has no caller at build 139 | restored: an injected `RuleBudget` asked once per cross-file rule; a refused rule answers `FileRefusal::OverBudget` | Accepted | the guard was lost with the contract, not because it failed |
| 6 | The warm and one-edit runs | Django warm rerun and one edit no worse than build 139's own cells beyond their noise floor, build 139 re-measured in the same window (gate-outcome.md), with the cache's decision 3 | Measured | a gate check, not a choice |
| 7 | `project` imports `execute`, a crate in the same layer | same-layer imports are allowed when there is no loop, written into the plan | Accepted | execute declares the ports this crate implements |
| 8 | Who works out a cross-file finding's line and column | `cross_file`, from the bytes each file was read with, through tree's shared locate code (`ryo_tree::Locate`) | Accepted | one meaning of a rule's answer; no file opened twice |
| 9 | The reuse of one rule's intermediate result in another (`Reuse`) | carried: a node result seeded from the reuse memo through operators' `FileBuffers::seed` (mechanisms.md M17) | Settled | move today's mechanisms behind the contract |
| 10 | How files a cross-file rule could not read are reported | per request: `CrossFileAnswers.unread: Box<[RequestUnread]>` | Accepted | each request's report says its own |
| 11 | Where the project's own facts are kept between files | in the store: the read opens a store from the injected factory, the language fills it, each relation is packed once per file, and `ProjectPopulation<S::Packed, I>` holds the blocks; `file_tables` reads each file's block in place | Accepted | hot data stays in the store |
| 12 | The two project reads | Select layout relations from the supplied load and selected RuleOrdinals. Both keys include root, repository base or Given, declared/undeclared search scope and ordered roots, and full ordered inventory. Layout adds the selected relation set. Closed collection validates the union of wanted relations and its evidence. Align inventory_files with inputs.inventory independently of admitted files. At collection use corpus.missing_contribution only for missing contributions, preserving the actual open error. Lint retains ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid evidence before gathering notes. On miss collect from every inventory slot, retain failures and evidence, and release transient tables after their last reader. | Made | a reading of the code (ledger L37) |
| 13 | How a request names its project for the run | by `CrossFileRequest.inputs` alone; whether it reads a project is its rules' plans' demands, as build 139's `project: None` when `project_bases` is empty (batch.rs:318); the run is lent no `ProjectTables`: it reads the closed population itself | Made | structure: the per-file population is not what the closed run reads (project.rs:58 against :403) |
| 14 | The words a hand-over carries | Construct the private WorkerTransfer with the worker packing capability and the source mapper. Map referenced files and spellings by first encounter, public unknowns by reserved identity and the checked absent ID separately. Store the packed block before returning. Finalize only the transfer dictionary suffix once per shard. Join blocks once in file order. | Made | a reading of the code (ledger L38) |
| 15 | The plan the cross-file run runs | each rule's own load-time plan, `Programs::plan(rule)`, from a `FileBuffers` opened per job; a `Crossing.step` or `PlanEmit.step` `n` is node `PlanNodeId(n)` of that plan, which was lowered alone; `request_ended` after each request (batch.rs:782-783, :857; closed_workers.rs:272-273, :304) | Made | a reading of the code (ledger L24, L25) |
| 16 | How a large cohort is spread | Group by loaded program and canonical host schema. Durable publication supplies capacity one, memory/off the configured count. Spread only with capacity > 1, registered_work >= 128 and multiple nonempty program groups. Use min(capacity, groups) interleaved shards. Serial uses accepted_files(files, skipped), workers their job files. | Made | a reading of the code (ledger L39) |
| 17 | A withheld input | Keep earlier unknowns. For an empty listed frontier request over nonempty inventory emit a file partial for each inventory path with “project phase diagnostic emit: named producer is incomplete: every source partition was explicitly skipped”; skipped stays empty. With all syntax rejected append one diagnostic per sorted rejected path and keep those paths as skipped. | Made | the code's way (ledger L40) |
| 18 | Where the answers' words are | Use each request’s loaded plan, binding, actual host values, admitted files and RowKeeping. Validate candidates before deduplication. EveryRow keeps duplicates; OnePerKey keeps the lexicographically first typed payload. Publish with one AnswerWords per serial run or shard, cloning the handle into each Rows. | Made | the code's way (ledger L41) |
| 19 | How a skipped file and a partial place are named | by path (`ryo_language::FilePath`), as build 139's `skipped: Vec<String>` and unknowns `(path, reason)` (closed_workers.rs:84-90, :97-101): an inventory file the request did not list has no `FileId` | Made | a reading of the code |
| 20 | Who checks the project root | inbound/lint, through the corpus, before the run; it hands the answer in `ProjectInputs.root_check`, and a refused root refuses every project read with build 139's text as execute's `FileRefusal::Project(ProjectRefusal::from(String::from(text.as_ref())))` (project.rs:413-418) | Made | PM ruling R3 (choice A: the answer text stays build 139's) |
| 21 | Who keeps project populations between calls | Lint retains the owned per-file layout and ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid evidence before gathering notes. On miss collect from every inventory slot, retain failures and evidence, and release transient tables after their last reader. | Accepted | owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts"; parts (1) to (4) are the PM's application |
| 22 | How many locates the run keeps, and an unplaced row | Reject reversed spans first. For a file subject with a non-null span key, fetch that file’s bytes, try keys in order then subject, skip spans ending beyond the bytes and use the first locatable start. Default to (0, 0). Keep a Locate clone per file, next_file once. | Made | a reading of the code (ledger L14) |
| 23 | How the repeat check compares a remembered entry | Require may_repeat(scope), empty unknowns, incompleteness and skipped lists. Compare with store-owned same_rows. Project repeat admission charges stored dimensions, including shared handles, file-only and zero-width inputs. Preserve schema, piece order and owner, the 4096/16384-cell and 32-row limits. | Made | a reading of the code (population.rs:430-446; store review note 12) |
| 24 | Who builds the population proof | Project returns each original ProjectDependency (Present fingerprint or Missing) and ordered observations under the original request. Lint compares these to publication state and validates the stored proof on replay. | Made | reading of the retained fork at ba657e79b, sdk/domain/project/types.rs:71 |

## 11. Open items and not checked

Upgrade 2.6 retains the per-rule plan split. Attribute the SharedSteps::append remainder at the gate.
Sharing across module catalogs has no agreed implementation.

Upgrade 4.6 leaves cross-file rules under the frozen set unverified beyond the vec driver. Exercise the
closed rules against the answer and instruction gates with the shared project tables.

| Item | Owner | Why it is open |
|---|---|---|
| sealing the public traits against outside implementations | spec bead ryo-fmx3.1.13.23.4.171.15 | external spread and budget implementations use the public port methods |
| no figure in this spec was re-measured | build bead ryo-fmx3.1.13.23.5.14 | perf rows 4, 7 and 23 are quoted from perf-gains.tsv; the gate measures them |
| `FileRefusal::Relation` carries `PartialCause` where build 133 had `AbsenceCause` | application/execute | settled on execute's sheet |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
