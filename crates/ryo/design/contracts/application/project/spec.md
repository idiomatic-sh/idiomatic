# application/project: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.15 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.14 | the crate's build | open |

## 1. Purpose

`application/project` (package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`; the contract folder keeps the
name `project`, decision 1) owns the cross-file phase of a lint call: the rules that look across files. It reads each
project's own facts as build 139 does, twice: before the files, once per (root, repository, inventory, relation set),
lent to each file's visit; after the files, the closed population, from the files' notes and manifests. It holds what
each file hands over until its last reader, and runs the cross-file rules once, after the last file, over every
request of the call. At build 139 this phase is about
4,400 lines spread through the executor (`frontier.rs`, `project.rs`, `finish/population.rs`, `finish/session.rs`,
`replay/readers.rs`, `closed_workers.rs` and the 223-line `finish_projects`) with 183 public items and no contract. It
is its own crate because holding the hand-over and running the rules over it are two halves of one phase: neither has a
caller without the other, and inbound/lint needs one seam for the whole phase.

## 2. Scope

| In | Out |
|---|---|
| the two project reads: the per-file population (once per root, repository, inventory and relation set, lent to each file's visit) and the closed population `cross_file` reads after the files | reading the disk for the project's entries (`Environment`, `Authority`) and checking the project root: outbound/corpus's memo, behind the language's `FileProject`, which inbound/lint implements privately; lint hands the root's check in `ProjectInputs.root_check` |
| the hand-over: what each file sends during `scan`, packed into the worker's store | deciding what a file carries (application/execute) and computing the cut (domain/plan) |
| joining the workers' hand-overs in file order and releasing each table after its last reader | the packed column layout of carried rows (`Tables::pack`, `Tables::renumber`, `Population`): outbound/store |
| running every cross-file rule once per call over every request, through `Run::run` | the operators and kernels themselves (domain/operators) |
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
| project population | the project's own relations (`RowScope::Project`). The per-file population is read before the files, once per (root, repository, inventory, relation set), held as packed blocks per (relation, file); the closed population is read by `cross_file` after the files, from the hand-overs' notes and manifests. |
| last reader | the last cross-file rule, in any request of the call, that reads a carried table; the table is released after it. |
| joined input | a rule's input over every file's hand-over, in file order, read in place from the store's `Population`. |
| request | one lint request inside a call; a call scans each file version once for all its requests. |
| `S: Tables` | the worker's memory pool for tables (the `store` crate, behind `ryo_table::Tables`). |
| packed | the store's thread-crossing form of a table (`S::Packed`); no pool or unpacked table leaves its thread. |
| large cohort | the condition under which jobs go to the scheduler: more than one worker, at least 128 works, more than one rule group (build 139's fourth condition, no kept store, always holds: decision 3). |
| shard | one of `WorkerCount` cross-file jobs of a large cohort: rule groups `skip(shard).step_by(count)`, one store and one dictionary per shard. |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| main | release 0.2.0, commit f4ae3bd802, whose designed contract and tests are restated here. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, plan, programs, execute, language, scheduler, corpus, measure | rustc-hash =2.1.3 | inbound/lint (`project_population` per project, `receive` per file, `cross_file` per call); the edges compose it (edges/sdk, edges/cli) | file |

inbound/lint hands `Handover::file()` to execute's `scan` as its `CrossFileSink`, calls `receive` after each `scan`, and
calls `cross_file(run, handovers)` once per call with no store and no opener. `execute` is in the same layer; the import
is allowed because there is no loop (decision 7). `plan` is imported only
where `Programs` hands plan types; `corpus` only for `FileVersion`; `tree` only for `Locate`.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The per-file project read: the project's own facts, read before the first file and lent to each file's visit.
/// At `ryo_cross_file::inbound::use_cases::project_population::interface`; inbound/lint calls it.
pub trait ProjectPopulationUseCase<S: ryo_table::Tables>: Send + Sync {
    /// Reads the project relations the loaded rules read (`RowScope::Project` relations among each rule's
    /// `Programs::plan(rule).rule_demands(rule)`), one read per distinct relation set, through the language port into
    /// a store, packed once per (relation, file) (build 139's `layout`, keyed by root, repository, inventory and
    /// relation set, batch.rs:293). Takes the loaded programs and the project's inputs; returns the population as an
    /// owned value, which lint keeps between calls (owner D4) and lends per file. Called once per project, before the
    /// first file; it never fails: a refused root, a refusal or a partial makes the relation set `WholeProject`.
    fn project_population(&self, programs: &ryo_programs::Programs, inputs: ProjectInputs<'_>)
        -> ProjectPopulation<S::Packed>;
}
/// The hand-over intake: keeps what one file sent during `scan` until its last reader.
/// At `ryo_cross_file::inbound::use_cases::receive::interface`; generic at the trait, so no method names a store.
pub trait ReceiveUseCase<S: ryo_table::Tables>: Send + Sync {
    /// Moves the file's packed hand-over into the worker's `Handover` and copies the texts its blocks name past the
    /// seeded prefix from `ScanScratch::symbols()` (build 139's `World::transfer`, frontier.rs:377-390).
    /// Called once per file, after `scan`; returns nothing and cannot fail.
    fn receive(&self, file: FileHandover<'_, S>, scratch: &ryo_execute::ScanScratch<'_, S>);
}
/// The cross-file run: every request's cross-file rules over all the hand-overs, once per call.
/// At `ryo_cross_file::inbound::use_cases::cross_file::interface`.
pub trait CrossFileUseCase: Send + Sync {
    /// The store of the factory injected at `new`; each job opens its own store from it, on its own thread.
    type Store: ryo_table::Tables;
    /// Joins the workers' hand-overs in file order and renumbers each block once; reads each request's closed project
    /// population from the hand-overs' notes and manifests; runs each cross-file rule's own load-time plan
    /// (`Programs::plan(rule)`) once over every request; releases each carried table and population after its last
    /// reader and locates the rows. Takes the run (programs and requests) and the hand-overs; returns one answer per
    /// (request, rule) and each request's unread files, or `CrossFileError::WorkersFailed` when a job's worker fails.
    /// Called once per call, after the last file.
    fn cross_file(&self, run: CrossFileRun<'_>, handed: Handovers<Self::Store>)
        -> Result<CrossFileAnswers<Self::Store>, CrossFileError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Where the call's cross-file work runs: `WorkerCount` shards on the scheduler for a large cohort, else one store.
/// Declared here, its one user; handed in through `CrossFileEnv::Spread` so the spreading can be swapped inside this
/// crate: `CrossFileJobs` and `JobAnswers` have no public method, so its implementers are `SpreadService` and the
/// crate's test fixture.
pub trait CrossFileSpread<S: ryo_table::Tables>: Send + Sync {
    /// Runs the call's cross-file jobs; returns their answers in job order, or `CrossFileError::WorkersFailed` when a
    /// worker fails. Called once per call.
    fn spread(&self, jobs: CrossFileJobs<'_, S>) -> Result<JobAnswers<S>, CrossFileError>;
}
/// The call's cross-file jobs, opaque: the rule groups, their requests and the joined hand-overs they read.
pub struct CrossFileJobs<'r, S: ryo_table::Tables> { /* private */ }
/// What the jobs answered, opaque: one answer per (request, rule), in job order.
pub struct JobAnswers<S: ryo_table::Tables> { /* private */ }
// Implemented here, declared by application/execute and domain/table:
// - `ryo_execute::CrossFileSink<S>` for `FileHandover` (rows, frontier, notes, manifest), which execute's `scan` calls;
// - `ryo_table::CarryNumbers` for `FileHandover` (its supertrait): `word` and `file` answer the worker's own number
//   unchanged, so a hand-over keeps the worker's numbering and the join renumbers (frontier.rs:352-356);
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
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: CrossFileEnv> CrossFileUseCaseImpl<E> {
    /// Builds the cross-file use case from the language port (crossed once per project, for the closed read) and the
    /// environment's collaborators. Called once by the edge that composes lint.
    pub fn new(language: Arc<dyn ryo_language::LanguagePort>, stores: E::Stores, run: E::Run, locate: E::Locate, spread: E::Spread, budget: E::Budget, kit: E::Instruments) -> Self;
}
impl<F: ryo_table::StoreFactory + Send, I: Instruments> ProjectPopulationUseCaseImpl<F, I> {
    /// Builds the per-file project read from the language port, the store factory it reads into and the kit (form A).
    pub fn new(language: Arc<dyn ryo_language::LanguagePort>, stores: F, kit: I) -> Self;
}
impl<I: Instruments> ReceiveUseCaseImpl<I> {
    /// Builds the intake; it holds only the kit, so every worker can share one.
    pub fn new(kit: I) -> Self;
}
impl<I: Instruments> SpreadService<I> {
    /// Builds the product's spreading over the scheduler port (crossed once per job batch), the worker count the
    /// cohort rule and the shards read (the same `WorkerCount` the edge hands the scheduler's `SpreadUseCaseImpl::new`,
    /// batch.rs:763-768) and the kit.
    pub fn new(scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount, kit: I) -> Self;
}
/// The per-rule budget the cross-file run asks before each rule, so memory pressure refuses a rule
/// instead of failing the call.
pub trait RuleBudget: Send + Sync {
    /// Answers whether `rule` fits the budget now; asked once per cross-file rule.
    fn check(&self, rule: ryo_operators::RuleOrdinal) -> BudgetCheck;
}
impl UnboundedBudget {
    /// Builds the budget that always answers `Fits`, for the lint edge.
    pub fn new() -> Self;
}
```

### 5.4 Key types

```rust
impl<S: ryo_table::Tables> Handover<S> {
    /// Opens one worker's hand-over, its dictionary seeded with the programs' declared words (M12).
    pub fn new(programs: &ryo_programs::Programs) -> Self;
    /// Opens the intake for the next file, handed to execute's `scan` as its `CrossFileSink`.
    pub fn file(&mut self) -> FileHandover<'_, S>;
}
/// The intake for one file: what execute's `scan` sends, packed blocks only, in the worker's numbering.
pub struct FileHandover<'h, S: ryo_table::Tables> { /* private */ }
/// One worker's held hand-overs, packed blocks only (`S::Packed`), with the texts they name past the seeded prefix.
pub struct Handover<S: ryo_table::Tables> { /* private */ }
/// Every worker's hand-over, given to `cross_file` once per call.
pub struct Handovers<S: ryo_table::Tables>(pub Vec<Handover<S>>);
/// What both project reads need from the request: build 139's `Authority` and inventory, with the disk as a trait.
pub struct ProjectInputs<'a> {
    /// The project root, the language's `ProjectRequest.root` (project.rs:363).
    pub root: &'a ryo_language::RootPath,
    /// Whether the project is on disk or given by the host, the language's `ProjectRequest.repository` (project.rs:362).
    pub repository: ryo_language::Repository,
    /// What lint's check of the root through the corpus answered, so a refused root refuses the project read with
    /// build 139's text (project.rs:413-418) and this crate reads no disk.
    pub root_check: ProjectRoot,
    /// The project's files, the read's file inventory and numbering.
    pub inventory: &'a [ryo_language::FilePath],
    /// The disk as the language's `FileProject` (inbound/lint implements it privately, over corpus's memo); the only disk this crate sees.
    pub observe: &'a (dyn ryo_language::FileProject + Sync),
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
pub struct ProjectPopulation<K: ryo_table::TableRead + Send + Sync + 'static> { /* private */ }
impl<K: ryo_table::TableRead + Send + Sync + 'static> ProjectPopulation<K> {
    /// Answers whether `rule` may read the project per file (`PerFile`) or only in the cross-file run
    /// (`WholeProject`), as build 139's `layout` answers `Some` or `None` (project.rs:58-120). `WholeProject` when
    /// the root was refused or the read failed (a language error, a catalog lookup, an unbound file); the read has
    /// partials or refusals; a relation has no File column, two File columns, or Node or Span cells; or a relation
    /// read in the visit has no reader that answers one file alone (`visit_of`, project.rs:384-401).
    pub fn per_file(&self, rule: ryo_operators::RuleOrdinal) -> ProjectReach;
}
/// One call's cross-file run.
pub struct CrossFileRun<'r> {
    /// The loaded programs: which rules are cross-file, each rule's own plan, cut and emit.
    pub programs: &'r ryo_programs::Programs,
    /// Every request of the call.
    pub requests: &'r [CrossFileRequest<'r>],
}
/// One request inside the run.
pub struct CrossFileRequest<'r> {
    /// The project the request reads, for the closed read, the inventory numbering and the skipped files.
    pub inputs: ProjectInputs<'r>,
    /// The cross-file rules this request runs.
    pub rules: &'r [ryo_operators::RuleOrdinal],
    /// The request's files in path order: read, unread or absent.
    pub files: &'r [RequestFile<'r>],
    /// The host's tables, filled into each job's own store.
    pub hosted: &'r [&'r dyn ryo_execute::HostTables],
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
    /// The files the rule skipped, by path: syntax-rejected files, or every inventory file when each input was
    /// withheld (build 139's `skipped: Vec<String>`, `Reported::skipped(inventory)`).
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
pub struct RequestNumber(pub u32);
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
}
```

`CrossFilePoint` (27 named points) and every main and executor item of api.txt's NO LONGER PUBLIC section stay private.
The seven crate-private concepts (`population`, `carry`, `joined`, `last_reader`, `repeats`, `evaluate`, `spread`) and
the `budget` concept are listed with their files and line budgets in sheet.md section 5t.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROJECT-1 | The crate MUST run the cross-file rules once per call, over every request at once, after the last file, and MUST NOT run them per file. | test `cross_file_rules_run_once_per_run` |
| REQ-PROJECT-2 | A held table MUST be released after its last reader in any request, inside `cross_file`; no caller releases anything. | tests `project_pass::handovers::succeeds`, `a_shared_frontier_lives_until_its_last_closed_reader`, `cross_file_contract` |
| REQ-PROJECT-3 | Answers MUST NOT depend on worker timing: hand-overs are joined in file order, so the same files give the same answers on one worker or ten. | test `cross_file_contract` |
| REQ-PROJECT-4 | The per-file population MUST be read once per (root, repository, inventory, relation set) and the closed population once per (root, repository, inventory) per call; each file's visit MUST see exactly the slice `cross_file` reads. | tests `project_pass::reads::succeeds`, `population_reads_each_relation_once`, `cross_file_contract` |
| REQ-PROJECT-5 | A cross-file rule MUST answer with execute's `RuleAnswer`, as a per-file rule does, plus the files it skipped or read in part; the crate MUST NOT declare an answer type of its own. | check `listing: one answer type` |
| REQ-PROJECT-6 | The crate MUST see the disk only through the `FileProject` handed in, and MUST NOT keep a carried row between runs. | test `nothing_is_carried_between_runs` |

## 7. Behaviour

```gherkin
Feature: the cross-file phase of a lint call

  Scenario: the rules run once per call
    Given two requests of three files each and one cross-file rule
    When lint calls receive after each file and cross_file once
    Then every cross-file rule's kernels run once, after the last hand-over, over both requests together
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
    And CrossFileAnswer.skipped holds both inventory files

  Scenario: every file syntax-rejected
    Given a cut rule whose every listed file was syntax-rejected
    When cross_file runs
    Then that rule answers RuleAnswer::Empty and CrossFileAnswer.skipped holds those files

  Scenario: a refused project root
    Given a request whose ProjectInputs.root_check is ProjectRoot::Refused with a text
    When cross_file runs a rule that reads a project relation
    Then that rule is refused with that text
    And project_population answers ProjectReach::WholeProject for every rule

  Scenario: a listed file that is not there
    Given a rule reading the file inventory and a request file that is RequestFile::Absent
    When cross_file runs
    Then the rule's partial names that file with "the file is not there: it has no row in the file inventory"

  Scenario: a rule over budget is refused
    Given a RuleBudget that answers Exceeds for one rule
    When cross_file runs
    Then that rule answers RuleAnswer::Refused(FileRefusal::OverBudget)
    And the other rules answer normally

  Scenario: a project that cannot be lent per file
    Given a project read with partials or refusals, or a relation with two File columns or Node or Span cells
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

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 4: the project environment only for files whose language uses the project | never builds an environment; project relations read once per key only for relations a loaded rule reads | `ProjectInputs.observe: &(dyn FileProject + Sync)`; the language's `uses_project` at link |
| perf row 7: file-local rules leave the phase; inputs released after the last reader (dagster 1,245.4 to 477.0 MiB) | `carry/` takes only what execute sends; `last_reader/` counts readers per carried table over every request and releases inside the run | `ReceiveUseCase::receive`, `FileHandover: CrossFileSink`, `CrossFileUseCase::cross_file` once per call |
| perf row 23: shared project populations, capture by subject (peak 9,487.7 to 1,874.2 MiB) | one closed population per project shared by every request that reads it, dropped after its last reader; the joined input read by key, pieces in hand (`Tables::pieces(&joined, column, key)`, `Tables::reach`; build 139's `Population::find`, `contains_keys`, `neighbors`, `probe`, population.rs:490-567), `full()` made once for a whole read; equal producers share one held table | `CrossFileRequest.inputs`, `ProjectPopulation<K>` |
| perf row 18: answers as packed tables per rule | each `CrossFileAnswer` holds one `RuleAnswer::Rows` table, no per-row callback | `CrossFileAnswer.answer: RuleAnswer<S>` |
| perf row 1: the cut computed once when rules load | read from `Programs`, never recomputed; each rule's own plan prepared once at load (`Programs::plan`) | `CrossFileRun.programs` |
| perf rows 2, 14, 53: nothing carried crosses the cache | on a full scope hit lint replays the last answers and this phase is not entered | nothing in this interface |

| Mechanism it must not change | Why |
|---|---|
| M3: `pack` runs at `CrossFileSink::rows` (build 139's `World::carry`) | each carried table is packed once per file per crossing |
| M4: no `lend`; the join re-numbers each block once (`Tables::renumber`, build 139's `World::receive`) | no copy of a carried cell at the join |
| M5: cross-file kernels read the store's `Population` in place | the joined input is never copied |
| M12: `Handover::new` seeds its dictionary per worker with the declared words, not a layer over a frozen base | the code's way; perf row 13 (frozen and shared) is not carried |
| M17: `Reuse` is carried through operators' `FileBuffers::seed` | a node result seeded from the memo, as build 139 does |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| exclusive instructions of `ryo_cross_file::` (G1) on fastapi, dagster, hono, ripgrep, root | measured beside the new tree | +0.2% or less |
| program total instructions (G1) | the same traces | +0.2% or less |
| allocator calls (G3) | build 139's count | +0.5% or less |
| test-only symbols (G4) in the four images | 0 | 0 |
| dagster total CPU, one worker (row 7) | 18.167 CPU-s, noise floor 0.75% | no worse beyond the noise floor |
| dagster peak, one worker (row 7) | 419.3 MiB, noise floor 0.00% | no worse beyond the noise floor |
| Django peak, one worker (row 23) | 386.1 MiB, noise floor 0.00% | no worse beyond the noise floor |
| Django warm rerun and one edit (decision 6) | 85.8 ms (noise floor 6.67%), 2,313.2 ms (noise floor 6.05%) | no worse beyond the noise floor, build 139 re-measured in the same window |
| each per-step point and the `CrossFileSpread::spread` seam, with `InstrumentsOff` | measured beside the new tree on fastapi and dagster | +0.2% instructions or less |
| findings on the twelve workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `CrossFileUseCaseImpl::new` | `Arc<dyn LanguagePort>`, `E::Stores: StoreFactory`, `E::Run: Run<Store>`, `E::Locate: Locate + Clone + Send + Sync`, `E::Spread: CrossFileSpread`, `E::Budget: RuleBudget`, `E::Instruments: Instruments` (form B, one `CrossFileEnv`) | edges/cli, edges/sdk, handed to inbound/lint |
| `ProjectPopulationUseCaseImpl::new` | `Arc<dyn LanguagePort>`, `F: StoreFactory`, `I: Instruments` (form A) | the same edges |
| `ReceiveUseCaseImpl::new` | `I: Instruments` | the same edges |
| `SpreadService::new` | `Arc<dyn SchedulerPort>`, `ryo_scheduler::WorkerCount` (the same count the edge hands the scheduler), `I: Instruments` | the same edges, as `E::Spread` |
| `UnboundedBudget::new` | nothing; always `Fits` | the lint edge; the rows edge passes lint's `ResidentMemoryBudget` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or a store type by name | the store factory; each job opens its store from it with its `WorkerShare` |
| a scheduler, a thread or rayon | `SpreadService` over the injected `SchedulerPort` |
| a memory reading | `RuleBudget` |
| the disk, `std::fs` or an `Environment` | `ProjectInputs.observe: &(dyn FileProject + Sync)` |
| a clock, a cache, a global, static or singleton, another crate's service | through `new`; relations' stateless unit service `DescriptionService` (`needs_notes`) is named where called, as relations' spec section 9 allows for its unit services (relations api.txt, `CatalogService`, `DescriptionService`, `TermsService`) |
| an `Instruments` adapter or a real tool | the kit through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| main's `run.budget` (`within(memory.resident_bytes()?, run.budget, ..)`, ordinary/service.rs:34; build 139 has no budget) | the injected `CrossFileEnv::Budget: RuleBudget` |
| the operators' `Profile` ledger (`enter`/`leave`, `flush`) | dropped; the kit's points replace it |
| `thread_cpu()` around the cross-file run | dropped; the edge times `cross_file`, and the jobs' CPU off the owner thread (jobs.rs:13) is the run-counters adapter's reading at `cross_file.spread.job` |
| the stored-frontier restore (`restore_frontier`, `SharedWords`) | gone: nothing carried crosses the cache |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `cross_file.project_population` | `ProjectPopulationUseCaseImpl`, around the whole per-file read | out |
| `cross_file.population.files`, `.entries`, `.observe`, `.numbers`, `.provider` | the stages of both project reads (build 139's `collect-*`) | out |
| `cross_file.population.file_tables` | `ProjectTables::file_tables`, per file | out: rows lent |
| `cross_file.receive` | `ReceiveUseCaseImpl`, per file | in: rows handed over |
| `cross_file.cross_file` | `CrossFileUseCaseImpl`, around the whole run; build 139's `clocks.project` on the owner thread for `finish_projects` (replay/batch.rs:675-776, :885); the registration share (:313-365) is inbound/lint's | out: answer rows |
| `cross_file.carry.join` | the workers' hand-overs joined in file order | in: blocks joined |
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
located (per row); keyed reads of joined blocks (`Tables::pieces`, per piece in hand). The six unit services take no kit;
they are measured at the use cases' points around them.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | The crate's name, since the language contract already has a `ProjectUseCase` | the crate is `cross_file` (package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`); its trait is `CrossFileUseCase` | Accepted | one name per concept; main's own word for this phase was `cross_file` |
| 2 | How a carried table crosses workers | as build 139 carries it: `Tables::pack` at `CrossFileSink::rows`, one re-numbering per block at the join (`Tables::renumber`), kernels read the joined blocks in place; no `lend`, no spill adapter | Settled | move today's mechanisms behind the contract (mechanisms.md M3, M4) |
| 3 | Carried rows between runs | never kept; on an unchanged rerun the last cross-file answers are replayed and this phase is not entered | Measured | the warm and one-edit cells of decision 6 check it |
| 4 | Where the project's disk lookups (`Environment`, `Authority`) live | in outbound/corpus's memo, behind the language's `FileProject`, which inbound/lint implements privately; this crate and execute see only that | Accepted | no disk inside an application crate |
| 5 | Main's per-rule memory budget guard, which has no caller at build 139 | restored: an injected `RuleBudget` asked once per cross-file rule; a refused rule answers `FileRefusal::OverBudget` | Accepted | the guard was lost with the contract, not because it failed |
| 6 | The warm and one-edit runs | Django warm rerun and one edit no worse than build 139's own cells beyond their noise floor, build 139 re-measured in the same window (gate-outcome.md), with the cache's decision 3 | Measured | a gate check, not a choice |
| 7 | `project` imports `execute`, a crate in the same layer | same-layer imports are allowed when there is no loop, written into the plan | Accepted | execute declares the ports this crate implements |
| 8 | Who works out a cross-file finding's line and column | `cross_file`, from the bytes each file was read with, through tree's shared locate code (`ryo_tree::Locate`) | Accepted | one meaning of a rule's answer; no file opened twice |
| 9 | The reuse of one rule's intermediate result in another (`Reuse`) | carried: a node result seeded from the reuse memo through operators' `FileBuffers::seed` (mechanisms.md M17) | Settled | move today's mechanisms behind the contract |
| 10 | How files a cross-file rule could not read are reported | per request: `CrossFileAnswers.unread: Box<[RequestUnread]>` | Accepted | each request's report says its own |
| 11 | Where the project's own facts are kept between files | in the store: the read opens a store from the injected factory, the language fills it, each relation is packed once per file, and `ProjectPopulation<S::Packed>` holds the blocks; `file_tables` reads each file's block in place | Accepted | hot data stays in the store |
| 12 | The two project reads | as build 139: the per-file population is `layout`, one read per (root, repository, inventory, relation set), its relation sets those of the loaded rules (`Programs::plan(rule).rule_demands(rule)` at `RowScope::Project`); the closed population is `collect`, read by `cross_file` after the join from the hand-overs' notes and manifests through the held `LanguagePort`, once per (root, repository, inventory) over the union of its requests' project relations, unread inputs refused with lint's `Refused`, dropped after its last reader (project.rs:58-120, :403-580; batch.rs:293, :700-752) | Made | a reading of the code (ledger L37) |
| 13 | How a request names its project for the run | by `CrossFileRequest.inputs` alone; whether it reads a project is its rules' plans' demands, as build 139's `project: None` when `project_bases` is empty (batch.rs:318); the run is lent no `ProjectTables`: it reads the closed population itself | Made | structure: the per-file population is not what the closed run reads (project.rs:58 against :403) |
| 14 | The words a hand-over carries | `CarryNumbers::word` and `file` answer the worker's own number unchanged; the hand-over keeps the worker's numbering; `receive(.., &ScanScratch)` copies the texts past the seeded prefix from `ScanScratch::symbols()`; the join renumbers (frontier.rs:352-356, :377-390) | Made | a reading of the code (ledger L38) |
| 15 | The plan the cross-file run runs | each rule's own load-time plan, `Programs::plan(rule)`, from a `FileBuffers` opened per job; a `Crossing.step` or `PlanEmit.step` `n` is node `PlanNodeId(n)` of that plan, which was lowered alone; `request_ended` after each request (batch.rs:782-783, :857; closed_workers.rs:272-273, :304) | Made | a reading of the code (ledger L24, L25) |
| 16 | How a large cohort is spread | `WorkerCount` shards, rule groups `skip(shard).step_by(count)`, one store and one dictionary per shard; the cohort rule has three conditions (more than one worker, at least 128 works, more than one rule group), build 139's fourth (no kept store) always holding under decision 3 (batch.rs:763-768) | Made | a reading of the code (ledger L39) |
| 17 | A withheld input | answers `RuleAnswer::Empty { partial }` with the per-file partials and `CrossFileAnswer.skipped`, as build 139 (closed_workers.rs:97-101, :118-121; report.rs:52-56); no refusal of its own | Made | the code's way (ledger L40) |
| 18 | Where the answers' words are | each `RuleAnswer::Rows` carries its own `AnswerWords`; `CrossFileAnswers` carries no dictionary (mechanisms.md M2, REVERT) | Made | the code's way (ledger L41) |
| 19 | How a skipped file and a partial place are named | by path (`ryo_language::FilePath`), as build 139's `skipped: Vec<String>` and unknowns `(path, reason)` (closed_workers.rs:84-90, :97-101): an inventory file the request did not list has no `FileId` | Made | a reading of the code |
| 20 | Who checks the project root | inbound/lint, through the corpus, before the run; it hands the answer in `ProjectInputs.root_check`, and a refused root refuses every project read with build 139's text as execute's `FileRefusal::Project(ProjectRefusal(text))` (project.rs:413-418) | Made | PM ruling R3 (choice A: the answer text stays build 139's) |
| 21 | Who keeps the per-file population between calls | the lint session: `ProjectPopulation<K>` is an owned value, as build 139's `Live` session keeps its populations (D4 part 2) | Accepted | owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts"; parts (1) to (4) are the PM's application |
| 22 | How many locates the run keeps, and an unplaced row | one clone of the injected `Locate` per file id across a batch, `next_file` per file (build 139's `HashMap<usize, FindingCoordinates>`, batch.rs:849). A row the locate cannot place (no bytes, or an offset past them) is kept at line 0, column 0, never dropped or refused: build 139 types each row with `place: (0, 0)` (finish/answer.rs:338) and `Row::locate` sets it only when `coordinates.at` answers a point (answer.rs:223-227). | Made | a reading of the code (ledger L14) |
| 23 | How the repeat check compares a remembered entry | an entry's inputs are compared as build 139's `same_rows` does, through the table contract: the row counts (`TableRead::rows`), then each piece in order (`Tables::pieces` with a column whose `Tables::reach` is `KeyReach::EveryPiece`) by rows and cells (`TableRead::cell`); an entry's cells are `rows x` the step's `Shape` width, which project holds; the 4096-cell, 16384-cell and 32-row limits stay (readers.rs:273-296); build 139's pointer fast path (`std::ptr::eq`) has no contract form, and a table with no `EveryPiece` column is not remembered (a miss, never a different answer) | Made | a reading of the code (population.rs:430-446; store review note 12) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| sealing the public traits against outside implementations | spec bead ryo-fmx3.1.13.23.4.171.15 | no sealing decision is made; no public trait is meant to be implemented outside the crate except by tests |
| no figure in this spec was re-measured | build bead ryo-fmx3.1.13.23.5.14 | perf rows 4, 7 and 23 are quoted from perf-gains.tsv; the gate measures them |
| `FileRefusal::Relation` carries `PartialCause` where build 133 had `AbsenceCause` | application/execute | settled on execute's sheet |
