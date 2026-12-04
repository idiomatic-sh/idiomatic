# inbound/lint: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.23 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.21 | the crate's build | open |

## 1. Purpose

`inbound/lint` (package `idiomatic-sh-ryo-lint`, library `ryo_lint`) owns one run of rule requests over files. It takes
a list of lint requests (rules plus the files to check), runs them all as one job, and answers one report or one refusal
per request, in request order (`LintUseCase::lint`). The same run answers `query run` as one finished table, held to a
memory budget (`RowsUseCase::rows`). It is its own crate because at build 139 this code is the SDK's lint folder (a
911-line session file kept in a thread-local map) plus pieces of the executor, and core's designed `LintUseCase` trait
has no implementor; the crate puts that code behind the trait with its mechanism unchanged. The path globs (`Glob`,
`GlobSchema`, `PathGlobsPort` and its globset adapter, build 139's `PathFilter`) live here because lint is their one
user: they are how a request picks its files, part of the one run, not a second thing the crate owns (sheet 5df). So do
`query run`'s failures (`RunError`), which both edges print from lint's errors (ledger L54).

## 2. Scope

| In | Out |
|---|---|
| admitting each request: root, language, host relations, parameters | parsing, lowering, binding or freezing rules (domain/programs, called once per call) |
| asking the kept run first, then one load of the remaining rules per distinct host-declaration set of the call | deciding which programs can answer a file (application/screen; execute prepares the screens per worker) |
| routing file versions into shards and spreading them over the workers once per call | running a file (application/execute, called once per file) |
| reading each file once per pass inside its worker job | the cross-file phase itself (application/project) |
| the cross-file hand-over, keeping, and decoding answer rows into findings | listing and reading files (outbound/corpus) and what the cache stores (outbound/cache) |
| `rows`: the finished `query run` table under a memory budget | starting workers (outbound/scheduler) |
| the path globs (`Glob`, `PathGlobs`, the globset adapter) | building any collaborator: the edges compose (edges/sdk, edges/cli) |
| the session report and the kept-run ports and their adapters | validating a refused rule's query (the edge, through `RefusalPort`) |

## 3. Definitions

| Term | Meaning |
|---|---|
| request | one `LintRequest`: a root, a language, rules by `RuleId`, file globs, host relations and a corpus. |
| call | one `lint(Vec<LintRequest>)` or one `rows(RunRequest)`. |
| load | programs' `Load::load`: the rules of one host-declaration set of the call parsed and lowered into one `LoadedRules` (owner D3: a lint load only lowers). |
| host-declaration set | the host relations a request declares, compared by each relation's name and its columns' names and kinds; one load each (one in the usual case). |
| kept run | what the cache keeps between calls, behind `KeptRunPort`: `off()` keeps nothing, `cached(C)` over the cache's `memory` or `file` store keeps answered pairs; asked on every call (owner D4: one path). |
| session report | the measurement lines build 139 printed after a round, behind `SessionReportPort`. |
| shard | a group of file versions one worker job reads, sized by file size times requests. |
| worker share | the job's active workers, `min(workers, shards)`, which sizes each worker's store. |
| owner-thread session | what one `LintUseCaseImpl` keeps between calls beside its loaded `Programs`, in a thread-local map reached on the pool's owner thread, keyed by the use case's session number and released by its `Drop` (mechanisms.md M19; section 7 lists the six things). |
| environment | `LintEnv`: one trait naming the scan, receive, cross-file and spread use cases and the kit (PATTERN.md rule 3, form B). |
| the kit | the injected measuring adapter `E::Instruments: Instruments`; `InstrumentsOff` in the product. |
| M14, M19, M48, M8 | mechanisms in mechanisms.md: screens per worker, the owner-thread session, two admissions, the frozen prepared set (later). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, ryoql, plan, programs, screen, execute, project, language, corpus, cache, scheduler, measure | globset, sysinfo, thiserror, tracing (the `node_counters_event()` adapter's event, build 139's `=0.1.44`) | edges/sdk (`Linter::lint`, `query::run`), edges/cli (`query run`) | call |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// One run of rule requests over files, answered per request; at `ryo_lint::inbound::use_cases::lint::interface`.
/// Object safe, so an edge holds `Box<dyn LintUseCase>`.
pub trait LintUseCase: Send + Sync {
    /// Runs every request of one call as one job: one load per distinct host-declaration set, one spread over the
    /// workers, each file read once.
    /// Answers one report or one refusal per request, in request order; a refused request does not stop the others.
    /// Called once per round by the SDK's `Linter::lint`.
    fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
}
/// `query run`'s table from the same run; at `ryo_lint::inbound::use_cases::rows::interface`.
pub trait RowsUseCase: Send + Sync {
    /// Runs the queries over a folder and answers the finished table: every row counted, the first `limit` kept.
    /// Fails with `MemoryBudgetExceeded` when the run outgrows the budget, checked before and after. Called once
    /// per `query run`.
    fn rows(&self, request: RunRequest) -> Result<RunReport, LintError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// How much memory there is, for `rows`; the real one is `memory::factory::sysinfo`.
pub trait MemoryPort: Send + Sync {
    /// The budget the run may use, or why it cannot be read.
    fn budget(&self) -> Result<MemoryBytes, MemoryError>;
    /// The bytes the process holds now, or why they cannot be read.
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError>;
}
/// Where a round's measurement lines go (build 139's `print_measurement`, now an adapter: F1).
pub trait SessionReportPort: Send + Sync {
    /// Takes one round's tally; the adapter writes it or drops it. Called once per round.
    fn round(&self, tally: &RoundTally);
}
/// What the cache keeps between calls, asked on every call whichever adapter the edge composed (F4; owner D4: one
/// path, never a branch on the adapter): `off()` keeps nothing, `cached(memory)` keeps within the process,
/// `cached(file)` on disk.
pub trait KeptRunPort: Send + Sync {
    /// Looks a request's scope up before any load. The `cached` adapter reads its store once per call into a snapshot
    /// behind a lock, makes the scope key from `inputs` with the cache's `KeyWriter` and answers an owned clone of the
    /// kept scope, so nothing borrows past the call; `off()` makes no key, reads nothing and answers `Missing`. Fails
    /// with the store's error when the store cannot be read: lint refuses that request with `LintError::Execution` and
    /// the store's text, as build 139 refuses every request of a call whose store cannot be opened (SDK
    /// session/entry.rs:51-53, :297).
    fn lookup(&self, inputs: &ScopeInputs) -> Result<KeptLookup, ryo_cache::CacheError>;
    /// Keeps this call's scopes; called once, before `lint` returns. The `cached` adapter puts each scope, calls
    /// `CachePort::keep` once and drops its snapshot, so the next call reads again; a store that cannot be written is
    /// written to standard error with build 139's text and the answers stand (`Live::publish`, session/entry.rs:58,
    /// :113-115). `off()` does nothing.
    fn keep(&self, round: KeptRound);
}
/// What a look-up answers, owned.
pub enum KeptLookup {
    /// A clone of the scope the last call kept under the request's key.
    Found(ryo_cache::KeptScope),
    /// Nothing kept under it.
    Missing,
}
/// What a request's scope key is made of; the `cached` adapter writes it with `KeyWriter` (K kept.rs:333-369).
pub struct ScopeInputs {
    /// The request's rules, shared with the load: ids, query texts and modules, observations, applicability,
    /// parameters, include and exclude globs.
    pub rules: Arc<BTreeMap<RuleId, Rule>>,
    /// The request's file globs.
    pub globs: Arc<[Glob]>,
    /// Everything else the request says beside its rules and globs.
    pub inputs: RequestInputs,
}
/// Everything a request says beside its rules and globs, as the scope key reads it.
pub struct RequestInputs {
    /// Which language reads the files.
    pub source_language: SourceLanguage,
    /// The folder the request's paths are relative to.
    pub root: RootPath,
    /// How far up the project search looks.
    pub project_search_scope: ProjectSearchScope,
    /// The host's relations and their rows.
    pub hosted: Arc<[HostRelation]>,
    /// The request's listed paths, sorted.
    pub listed: Arc<[FilePath]>,
}
/// One call's scopes to keep, handed to `keep` once.
pub struct KeptRound {
    /// Each request's scope that ran, with the inputs it was looked up by.
    pub scopes: Vec<RoundScope>,
}
/// One request's scope to keep.
pub struct RoundScope {
    /// What its key is made of.
    pub inputs: ScopeInputs,
    /// Its records: the whole-request record and one record per file version.
    pub scope: ryo_cache::KeptScope,
}
/// Why a refused rule is refused; the edges implement it over their validate use case, since lint may not
/// import inbound/validate.
pub trait RefusalPort: Send + Sync {
    /// Takes the refused rule's query and the request's host relations; answers the spanned refusal or none.
    /// Called only for a rule lowering refused, past `MissingParameter` and the kind check (owner D3: the full typed
    /// check runs only to word a refusal, build 139's `rule_error`, session/entry.rs:173-203).
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> Refusal;
}
/// What the refusal port answered.
pub enum Refusal {
    /// Validate refused the query with a place: lint answers `LintError::Rule`.
    Spanned(ryo_ryoql::RefusedQuery),
    /// Validate gave no place: lint answers `LintError::Unrunnable`.
    Unspanned,
}
/// The load of a call's rules, one per distinct host-declaration set; the adapter passes programs' `Load::load`
/// through.
pub trait LoadPort: Send + Sync {
    /// Parses and lowers every rule of one host-declaration set, running no typed check (owner D3); answers the loaded
    /// rules and each rule's refusal.
    fn load(&self, request: ryo_programs::LoadRequest<'_>) -> ryo_programs::LoadedRules;
}
/// Path selection by globs; one implementation, the globset adapter.
pub trait PathGlobsPort: Send + Sync {
    /// Compiles a glob list once; fails with the glob that is not one.
    fn compile(&self, globs: &[Glob]) -> Result<PathGlobs, PathGlobsError>;
    /// Checks one glob without compiling a set.
    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError>;
    /// Writes into `out` the numbers of the sorted `paths` the includes select and the excludes leave.
    fn select(&self, paths: &[FilePath], include: &[&PathGlobs], exclude: &PathGlobs, out: &mut Vec<ListedNumber>);
}
```

Implemented privately: `ryo_language::FileProject` twice over the corpus value (ledger L80): the walk's bridge
(`ScanFile.observe`: a path given beside the disk answers `File` and a prefix of one `Directory` first, then
`CorpusPort::observe_entry`, build 139's `Environment::entry`, project.rs:637-646) and the collection's bridge
(`ProjectInputs.observe`: `CorpusPort::observe_entry` alone, build 139's `physical`, project.rs:470-473); and
`ryo_execute::HostTables` (`RequestHosts`, one per request over its `HostRelation`s).

### 5.3 Factories (how an edge builds it)

```rust
/// The three use cases lint holds and the kit, named once by the edge (PATTERN.md rule 3, form B).
pub trait LintEnv: Send + Sync {
    /// Execute's scan, which opens each worker's store from its injected factory.
    type Scan: ScanUseCase;
    /// Project's receive, packing each file's hand-over in the scan's store.
    type Receive: ReceiveUseCase<<Self::Scan as ScanWorkers>::Store>;
    /// Project's cross-file run over the same store.
    type CrossFile: CrossFileUseCase<Store = <Self::Scan as ScanWorkers>::Store>;
    /// The scheduler's spread of jobs over the workers.
    type Spread: SpreadUseCase;
    /// The measuring kit; `InstrumentsOff` in the product.
    type Instruments: Instruments;
}
/// Everything lint is built with, handed in once by the edge.
pub struct LintPorts<E: LintEnv> {
    /// The linked languages.
    pub languages: Arc<dyn LanguagePort>,
    /// The one load per call.
    pub load: Arc<dyn LoadPort>,
    /// Project's population use case, crossed once per root.
    pub population: Arc<dyn ProjectPopulationUseCase<<E::Scan as ScanWorkers>::Store>>,
    /// The scan, generic: crossed per file.
    pub scan: E::Scan,
    /// The receive, generic: crossed per file.
    pub receive: E::Receive,
    /// The cross-file run, generic.
    pub cross_file: E::CrossFile,
    /// Makes the corpus over a disk root, the given files beside it.
    pub disk_corpus: Box<dyn Fn(&RootPath, Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>,
    /// Makes the corpus over files held in memory (`Corpus::Given`).
    pub given_corpus: Box<dyn Fn(Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>,
    /// Path selection.
    pub globs: Arc<dyn PathGlobsPort>,
    /// What the cache keeps between calls: `off()` or `cached(C)` over the cache's `memory` or `file` store.
    pub kept_run: Arc<dyn KeptRunPort>,
    /// Where a round's measurement lines go.
    pub session_report: Arc<dyn SessionReportPort>,
    /// Why a refused rule is refused.
    pub refusal: Arc<dyn RefusalPort>,
    /// The worker pool, and its owner thread for the session (M19).
    pub scheduler: Arc<dyn SchedulerPort>,
    /// The spread of jobs.
    pub spread: E::Spread,
    /// How many workers the pool has.
    pub workers: WorkerCount,
    /// The measuring kit.
    pub instruments: E::Instruments,
}
/// The lint use case; `E: LintEnv` on the struct, so its `Drop` can be written (the compiler: a `Drop` impl carries
/// exactly the struct's bounds).
pub struct LintUseCaseImpl<E: LintEnv> { /* private */ }
impl<E: LintEnv> LintUseCaseImpl<E> {
    /// Builds the lint use case from its ports and takes its session number from the process-wide counter, as build
    /// 139's `Linter::new` takes `NEXT_SESSION` (executor.rs:19-20); called once by the edge.
    pub fn new(ports: LintPorts<E>) -> Self;
}
impl<E: LintEnv> Drop for LintUseCaseImpl<E> {
    /// Releases this use case's session on the pool's owner thread through `SchedulerPort::on_owner`, as build 139's
    /// `impl Drop for Linter` calls `release_session` (entry.rs:82-88, session/entry.rs:7-9).
    fn drop(&mut self);
}
/// What `rows` is built with: lint's ports and the memory port.
pub struct RowsPorts<E: LintEnv> {
    /// The same parts as `lint`.
    pub lint: LintPorts<E>,
    /// How much memory there is.
    pub memory: Arc<dyn MemoryPort>,
}
/// The rows use case, over the lint use case its `new` builds.
pub struct RowsUseCaseImpl<E: LintEnv> { /* private */ }
impl<E: LintEnv> RowsUseCaseImpl<E> {
    /// Builds the rows use case, and inside it `LintUseCaseImpl::new(ports.lint)`, whose session is released when the
    /// rows use case drops; called once per `query run`.
    pub fn new(ports: RowsPorts<E>) -> Self;
}
/// The memory port over the machine (`sysinfo`), held to `budget`.
pub fn memory::factory::sysinfo(budget: MemoryBudget) -> impl MemoryPort;
/// The session report that drops every tally.
pub fn session_report::factory::off() -> impl SessionReportPort;
/// The session report that writes build 139's `CHECK_SESSION live` lines; its `write(&self, &mut dyn Write)`
/// prints them. Its clones share one tally (an `Arc` inside), so an image keeps a clone and writes after the run
/// (ledger L49).
pub fn session_report::factory::check_session_line() -> CheckSessionLineAdapter;
/// The session report that emits the `ryo::node_counters` `run` event (`runs`, `nodes`).
pub fn session_report::factory::node_counters_event() -> impl SessionReportPort;
/// The one kept run that keeps nothing: no key made, no read; `lookup` answers `Missing`, `keep` does nothing. A
/// one-call process passes it (`query run`, the cold cells' images).
pub fn kept_run::factory::off() -> impl KeptRunPort;
/// The kept run over the cache's own port: the edge passes the cache's `memory` store for a linter called again in
/// one process and its `file` store for reuse on disk (owner D4).
pub fn kept_run::factory::cached<C: ryo_cache::outbound::cache::interface::CachePort + 'static>(cache: C) -> impl KeptRunPort;
/// Project's per-rule budget from the memory port, for `rows`' cross-file run. It takes the port by value: the edge
/// makes a second `sysinfo(budget)` for it beside the one in `RowsPorts.memory` (no forwarding impl is listed).
pub fn budget::factory::resident_memory<M: MemoryPort + 'static>(memory: M) -> impl RuleBudget;
/// The load port over programs' load service.
pub fn load::factory::programs<L: ryo_programs::Load + 'static>(load: L) -> impl LoadPort;
/// The globset adapter: build 139's `PathFilter` with literal and prefix search.
pub fn path_globs::factory::globset() -> impl PathGlobsPort;
```

### 5.4 Key types

```rust
/// One lint request: the rules and the files to check.
pub struct LintRequest {
    /// Which language reads the files: named, or recognised per file.
    pub source_language: SourceLanguage,
    /// The folder the request's paths are relative to.
    pub root: PathBuf,
    /// How far up the project search looks.
    pub project_search_scope: ProjectSearchScope,
    /// The rules, by their ids.
    pub rules: BTreeMap<RuleId, Rule>,
    /// The globs that pick the files.
    pub files: Vec<Glob>,
    /// The host's relations and their rows.
    pub hosted: Vec<HostRelation>,
    /// Where the files come from: a disk listing or given sources.
    pub corpus: Corpus,
    /// Sources given beside a disk corpus.
    pub beside: Vec<CaseSource>,
}
/// One rule of a request.
pub struct Rule {
    /// The observations it binds.
    pub observations: Vec<ObservationBinding>,
    /// Its query.
    pub query: RyoQlQuery,
    /// When it applies: always, or only to accepted syntax.
    pub applicability: RuleApplicability,
    /// Its parameters, typed at admission.
    pub parameters: BTreeMap<ParameterName, ParameterValue>,
    /// The globs it is limited to.
    pub include: Vec<Glob>,
    /// The globs it leaves out.
    pub exclude: Vec<Glob>,
}
/// Where a request's files come from.
pub enum Corpus {
    /// Sources held in memory.
    Given(Vec<CaseSource>),
    /// A listing over the disk root.
    Disk(ryo_corpus::CorpusListing),
}
/// One `query run`.
pub struct RunRequest {
    /// The folder to run over.
    pub root: PathBuf,
    /// The queries, each numbered by its place from 1.
    pub queries: Vec<RyoQlQuery>,
    /// How many rows to keep; `RowLimit::DEFAULT` is 20.
    pub limit: RowLimit,
}
/// One request's answer.
pub struct LintReport {
    /// What the rules found.
    pub findings: Vec<Finding>,
    /// The files that could not be read, and why.
    pub unread: Vec<Unread>,
    /// The files a rule could not judge, and why.
    pub unknowns: Vec<Unknown>,
    /// The rules skipped on a file, and why.
    pub skipped: Vec<Skipped>,
}
/// One finding.
pub struct Finding {
    /// The rule that found it.
    pub rule: RuleId,
    /// What it is about: a value or nothing.
    pub subject: Slot,
    /// Its identity among the rule's findings.
    pub key: FindingKey,
    /// Where it is (domain/tree's `Place`).
    pub place: Place,
    /// The rule's named columns.
    pub columns: Vec<FindingColumn>,
}
/// `query run`'s finished table; `#[non_exhaustive]`.
pub struct RunReport {
    /// The headings, from the plan.
    pub columns: Vec<Heading>,
    /// The rows kept.
    pub rows: Vec<Row>,
    /// The files that could not be read.
    pub unread: Vec<Unread>,
    /// Every row counted.
    pub total: RowCount,
    /// The rows kept, at most the limit.
    pub shown: RowCount,
}
/// Why a request is refused; one per request, the others still answer.
pub enum LintError {
    /// Two host relations share a name.
    DuplicateHostRelation { /** the name */ name: HostRelationName },
    /// The run failed.
    Execution { /** what went wrong */ reason: Message },
    /// A host cell has the wrong kind.
    HostCellKind { /** where and what was expected */ relation: HostRelationName, row: HostRowNumber, column: HostColumnName, expected: HostKind },
    /// A host row has the wrong width.
    HostRowWidth { /** where and the widths */ relation: HostRelationName, row: HostRowNumber, expected: Count, given: Count },
    /// A port failed; the port is named.
    Io { /** which port and its failure */ what: Port, reason: ReadFailure },
    /// `rows` outgrew the memory budget.
    MemoryBudgetExceeded { /** bytes used, the budget, the rules running */ used: MemoryBytes, budget: MemoryBytes, plans: Vec<RuleId> },
    /// A rule lacks a parameter it needs.
    MissingParameter { /** the rule */ id: RuleId },
    /// The observation bindings are wrong.
    ObservationBindings { /** why */ reason: Message },
    /// An observation failed to run.
    ObservationExecution { /** why */ reason: Message },
    /// The path is not a text file.
    PathNotText { /** the path */ path: PathBuf },
    /// The project path is not usable.
    ProjectPath { /** the path */ path: FilePath },
    /// A language provider failed.
    Provider { /** the language and its fault */ provider: LanguageName, code: ProviderFault },
    /// Validate refused the rule's query with a place (through `RefusalPort`); prints "rule `{id}`: {error}" over
    /// the refusal's own text (ledger L28).
    Rule { /** the rule and the refusal */ id: RuleId, error: RefusedQuery },
    /// The named source language is not linked.
    SourceLanguage { /** the name */ name: LanguageName },
    /// A file is larger than the budget allows.
    TooLarge { /** the size and the budget */ size: FileSize, budget: FileSize },
    /// The rule cannot run and validate gave no place.
    Unrunnable { /** the rule and why */ id: RuleId, reason: Message },
}
/// The port an `Io` error names.
pub enum Port {
    /// The corpus.
    Corpus,
    /// A language.
    Language,
    /// The memory port.
    Memory,
    /// The scheduler.
    Scheduler,
    /// The store.
    Store,
}
/// Why a `query run` failed, as both edges print it: build 139's `RunError` (sdk query/run/errors.rs), moved here
/// whole (ledger L54); `#[non_exhaustive]`.
pub enum RunError {
    /// The run failed while evaluating.
    Evaluate { /** why */ reason: Message },
    /// A port failed; the port is named.
    Io { /** which port and its failure */ what: Port, reason: ReadFailure },
    /// Any other refusal, with its text.
    Language { /** why */ reason: Message },
    /// The run outgrew the memory budget.
    MemoryBudgetExceeded { /** bytes used, the budget, the rules running */ used: MemoryBytes, budget: MemoryBytes, plans: Vec<RuleId> },
    /// The root is not text.
    PathNotText { /** the root */ path: PathBuf },
    /// A query is wrong.
    Query { /** where and how */ reason: Message },
    /// The repository does not fit the budget.
    TooLarge { /** the size and the budget */ size: FileSize, budget: FileSize },
}
impl RunError {
    /// Build 139's `error`/`among` (sdk query/run/schemas.rs:39-69): `Rule` and `MissingParameter` become `Query`,
    /// named "rule `{id}`: " only when the run has several queries; `Execution` and `ObservationExecution` become
    /// `Evaluate`; `Io`, `PathNotText`, `TooLarge`, `MemoryBudgetExceeded` stay; every other becomes `Language`.
    pub fn from_lint(error: LintError, queries: QueryPlurality) -> RunError;
}
/// Whether a `query run` has one query or several, which decides whether a refusal names its rule.
pub enum QueryPlurality {
    /// One query.
    One,
    /// Several queries.
    Several,
}
/// How much memory `rows` may use; `#[non_exhaustive]`, `Clone, Copy, Debug, PartialEq, Eq` as build 139's
/// (sdk domain/capacity/types.rs:32-34), so an edge hands one budget to both memory ports.
pub enum MemoryBudget {
    /// This many bytes.
    Bytes(NonZeroU64),
    /// What the machine has.
    Machine,
}
/// A path glob, made only through `TryFrom<GlobSchema>` in src/outbound/path_globs/schemas.rs.
pub struct Glob;
/// A glob as the caller writes it.
pub struct GlobSchema(pub Box<str>);
/// A compiled glob set.
pub struct PathGlobs;
/// A selected path's number in the sorted listing.
pub struct ListedNumber(pub u32);
```

The crate's measuring points, `LintPoint`, are listed in section 9.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LINT-1 | `lint` MUST answer N results for N requests, in request order; a refused request MUST get its own error while the others still answer. | contract test (3 cases); main's 19 use-case tests restated |
| REQ-LINT-2 | A call MUST make one load per distinct host-declaration set of its requests (one when they declare alike; build 139 admits per program and host schema, replay/batch.rs:265-273) and spread the files over the workers once, however many requests there are; a job's files MUST be one language's (build 139's per-reader dispatch, replay/batch.rs:599-606), so `open` binds only the rules they select (`JobRules`); each worker prepares the screens once per language. | seam tests: one load per call for N requests declaring alike; `hosted_union_by_name`; `a_job_holds_the_files_of_one_language`; one screen per language |
| REQ-LINT-3 | The kept run MUST be asked on every call before any load, whichever adapter is held (owner D4: one path, no branch on the adapter): a request whose files and rules are all kept is answered without loading or running; `keep` MUST be called once before `lint` returns; a store that cannot be read refuses each request of the call with its text. | seam tests: a full hit calls neither load nor scan; `a_lint_call_reads_once_and_keeps_once`; `a_store_that_cannot_be_read_refuses_the_call_with_its_text` |
| REQ-LINT-4 | Each file MUST be read once per pass, inside its worker job, and a call makes one pass; a job returns the `FileVersion` of each file listed by a request with cross-file rules, lint holds those until step 7 and drops them after; every other file's bytes are dropped inside the job (check_session.rs:841-847, replay/batch.rs:553-554); each worker's store is opened by the scan use case from its injected factory (`scan.open(&shared, share, JobRules(..))`), and lint never holds or passes a store. | whole-path allocation test; files shared by requests with different host rows; a cold call over a keeping cache reads each file once |
| REQ-LINT-5 | What one call keeps for the next MUST be build 139's, each thing as it is (owner D4: no reuse between calls is dropped): the six things of section 7, in the session keyed by the use case's session number in a thread-local map reached on the owner thread (M19) and released by `Drop` through `on_owner`; nothing of it public; a call made from inside another scheduler job MUST NOT deadlock. | nested call at 1, 2 and 10 workers; a dropped linter closes its session; `two_callers_on_one_linter_run_side_by_side` |
| REQ-LINT-6 | Rules in `rows` MUST be numbered by their query's place, from 1, as `query run` numbers them (query/run/entry.rs:33); a request's rules keep the caller's `RuleId`s. | `rules_in_rows_are_numbered_from_one`; an edge words a refused rule by that number |
| REQ-LINT-7 | There MUST be one path-glob implementation, with the fast literal and prefix search, giving the same files as a plain scan. | path globs test; `globset` appears in no other crate's manifest |

## 7. Behaviour

```gherkin
Feature: lint a round of requests

  Scenario: N requests in, N results out
    Given three requests, the second with an unknown source language
    When lint is called with the three
    Then it answers three results, in request order
    And the second is LintError::SourceLanguage while the first and third are reports

  Scenario: one load per call
    Given two requests that declare their host relations alike and share a rule text
    When lint is called
    Then LoadPort::load is called once with every rule of the call
    And the files are spread over the workers once

  Scenario: one load per host-declaration set
    Given two requests that declare one host relation name with two shapes
    When lint is called
    Then LoadPort::load is called once for each declaration set
    And each request answers as when linted alone

  Scenario: a full hit from the kept run
    Given a request whose files and rules are all kept
    When lint is called
    Then the answer comes from KeptRunPort::lookup
    And neither the load nor the scan is called

  Scenario: kept before return
    Given any kept run, off() or cached
    When lint returns
    Then KeptRunPort::lookup has been asked for each request
    And KeptRunPort::keep has been called once with the round

  Scenario: a store that cannot be read
    Given a cached kept run over a store whose read fails
    When lint is called with two requests
    Then each answers LintError::Execution with the store's text

  Scenario: a refused rule
    Given a rule whose query lowering refuses past MissingParameter and the kind check
    When lint is called
    Then lint asks RefusalPort::refusal for that rule only
    And Refusal::Spanned answers LintError::Rule
    And Refusal::Unspanned answers LintError::Unrunnable

  Scenario Outline: a nested call does not deadlock
    Given a scheduler with <workers> workers
    When lint is called from inside a scheduler job
    Then it answers

    Examples:
      | workers |
      | 1       |
      | 2       |
      | 10      |

Feature: the query run table

  Scenario: within the budget
    Given a memory port whose budget is not exceeded
    When rows is called with a RunRequest and limit 20
    Then the answer is a RunReport with total and shown counts
    And memory is checked before and after the run

  Scenario: over the budget
    Given a memory port whose resident bytes exceed the budget
    When rows is called
    Then the answer is LintError::MemoryBudgetExceeded with the rule ids

  Scenario: a refused query refuses the run first
    Given three queries, the second refused
    When rows is called
    Then the answer is the refusal of rule 2, the place of its query counting from 1
    And no file is listed and the memory port is not read
```

How one `lint` call runs (sheet 5b, steps 1 to 9). The whole call runs on the pool's owner thread
(`SchedulerPort::on_owner`), where it takes this use case's session out of the thread-local map and puts it back after,
as build 139's `execute_round` (session/entry.rs:37-61):

1. Admit each request: root, language, host relations, parameters (typed in parallel at 128 rules or more). Linking the
   call's languages checks the file-relation declarations once (build 139's `Catalog::from_readers`, named.rs:10-29:
   "empty file relation declaration {name}", "conflicting file relation {name}", each refusing the whole call).
2. Ask `KeptRunPort::lookup` for each request's scope before any load, on every call: the `cached` adapter reads its
   snapshot once per call; `off()` answers `Missing`. A store error refuses that request (`Execution` with the store's
   text). A full hit with replayable rules calls neither `load` nor `scan`.
3. Group the remaining requests by host-declaration set (each relation's name and its columns' names and kinds) and make
   one `LoadRequest` per set, the set's rules deduplicated by text, parameters and observations; call `LoadPort::load`
   once per set (one in the usual case). The session keeps each set's `LoadedRules` with one
   `ScreenRequirements::default()` made beside it, and reuses both for an equal rule set on a later call. A lint load only
   lowers (owner D3): a rule lowering refuses is answered `MissingParameter`, `Unrunnable` for an unknown kind, else
   worded through `RefusalPort` (`Rule` for `Spanned`, `Unrunnable` for `Unspanned`); `PlanError::UnplannedPack` is an
   unrunnable rule with plan's text (lower.rs:216); an operator fault prints its own text, a render refusal with its
   reason (ledger L81).
4. Compile each distinct glob list once (memoised in the session) and select each request's files.
5. Number the file versions, find each file's enabled rules over the requests that list it, numbering each distinct
   selection of the call (`EnabledRules.selection`); a rule's host relations come from `Programs::hosted(rule)`: a
   rule that names none runs once for every request listing the file, one that names some once per distinct host-row
   set. The closed route (build 139's `register_query`, replay/batch.rs:274-365) reads `Programs::admission(rule)`
   (`file_cells`, `sliced_host`, `file_inventory`, `layout`) and is measured at `lint.lint.register`. Shard by file
   size times requests, each job's files one language's (replay/batch.rs:599-606); a shard's weight is a
   `PathStat::Found` size, zero otherwise, and only `PathStat::Missing` makes a listed file absent.
6. Call `scan.share(inputs)` once, `ScanInputs.requirements` the loaded set's `ScreenRequirements`, then spread
   the shards: per job `scan.open(&shared, share, JobRules(&job_rules))` with the job's active workers and the rules its
   files select, per file `CorpusPort::read`, `scan.scan(..)` and `receive.receive(handover.file(), &scratch)`; the job
   closes its store inside the job. A job returns the `FileVersion` of each file listed by a request with cross-file
   rules; lint holds those until step 7 and drops them after; every other file's bytes are dropped inside the job.
7. Before the run, ask each request's corpus value for its `root()` and hand the answer to project as
   `ProjectInputs.root_check` (`Usable`, or `Refused` with build 139's text, project.rs:413-418); build each
   `CrossFileRequest { inputs, rules, files, hosted }` with `ProjectInputs { root, repository, root_check, inventory,
   observe }` (the collection's bridge as `observe`) and each file `RequestFile::Read` over a held version, `Unread`
   with the corpus's `Refused`, or `Absent` for a `Missing` path; run `cross_file` once. The per-file population is an
   owned value the session keeps between calls, lent to the scan only through `ScanFile.project_tables`.
8. Write the scopes that ran into one `KeptRound` and call `KeptRunPort::keep` once before returning.
9. Decode each request's answer rows into findings (in parallel chunks at 128 rules or more), in request order; a
   cross-file answer through its own `RuleAnswer::Rows.words`; a `FileRefusal::Project` is printed with its text.

What the session keeps between calls (owner D4; mechanisms.md M19, fate KEEP), each as build 139's `Live` keeps it:

| # | Kept thing | Build 139 | Where it lives |
|---|---|---|---|
| 1 | answered (file version, binding) pairs | `known`, check_session.rs:265-275, :518; replay/batch.rs:486 | the cache's record behind `cached(memory)` or `cached(file)`, asked by `lookup`, written by `keep`; under `off()` nothing is kept |
| 2 | built project populations | replay/batch.rs:494-498, :700-707 | the session, keyed by root, repository, inventory and relation set, owned |
| 3 | admissions per program and host schema | replay/batch.rs:266-273 | the session, as the `LoadedRules` of each host-declaration set |
| 4 | interned host tables | sdk session/call_cache.rs:116-131 | the session |
| 5 | the selection memo and the compiled glob filters | call_cache.rs:168; session/entry.rs:302-311 | the session |
| 6 | the screens' requirement cache | `requirements` on `Program`, check_session.rs:63-65, :134-142 | the session, one `ScreenRequirements` beside each loaded `Programs` (ledger L85) |

The session keeps no `Screens` (build 139 clears its reader states every epoch, replay/batch.rs:554). It is keyed by
the use case's session number, taken at `new` from a process-wide counter (build 139's `NEXT_SESSION`, executor.rs:20),
and released by `Drop for LintUseCaseImpl` through `on_owner` (entry.rs:82-88). Whether releasing any of the six
between calls is better for Ryo's own cells is decided by a measurement after the move (levers.md).

How one `rows` call runs: `RowsUseCaseImpl::new` builds the inner `LintUseCaseImpl::new(ports.lint)`; the root must be
text (`PathNotText`); each query text becomes a rule numbered "1", "2", .. and the load runs first, so a refused query
refuses the run before any file is listed or memory read, as build 139 checks every query before its walk
(query/run/entry.rs:26-44); then the walk, the budget read (`TooLarge`), the memory port crossed before the first file is
read and after (`MemoryBudgetExceeded`); a memory port failure is `Io { what: Port::Corpus, reason: "memory: <error>" }`
as build 139 words it (rows.rs:36, :44). The kept run is the one the edge composed (`off()` for a one-call `query run`).
Every row is counted (`total`) and the first `limit` are kept and decoded (`shown`); `RunReport` is `#[non_exhaustive]`.
A refused rule is worded by the edges, which implement `RefusalPort` privately over their validate use case
(`SdkRefusal`, `CliRefusal`), in build 139's `rule_error` order (SDK `session/entry.rs:200`). `Place` is domain/tree's
`ryo_tree::Place` (`At { line, column }`, `Missing`), re-exported.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 6: three drivers joined (a loss today: fastapi 0.941 to 1.702 CPU-s, start-up 73.6 to 295.5 ms) | one `LoadRequest` per distinct host-declaration set of the call (one when the requests declare alike), each set's `LoadedRules` kept in the session for an equal rule set on a later call; both admissions moved as build 139 (M48) | `LoadPort::load` once per set |
| row 10: keys only when the cache keeps (+600 M instructions today; 205 whole calls reused cold) | the scope key is made only inside the `cached` adapter (`off()` makes none and reads nothing), one field per distinct rule text per call; a file's content key once per file version per call, on the one path whatever adapter is held (owner D4), its cost under `off()` a lever measured after the move (levers.md); the whole-call memo is not carried (decision 3, M27) | `KeptRunPort` |
| row 17: the Tastemaker check submits its calls in rounds (29.013 to 25.541 CPU-s) | `lint(Vec<LintRequest>)`, one load, one screen preparation and one spread per call | `LintUseCase::lint` |
| row 14: warm store, a full hit answered before preparation (Django rerun 62.0 to 32.1 ms) | step 2 reads the kept snapshot once and looks each scope up before `load`; on a full scope hit with cross-file rules, the cache replays cross-file answers (cache decision 3) | `KeptRunPort::lookup` before `LoadPort::load` |
| row 19: pair screen across the session (22.34 to 17.04 CPU-s) | each worker prepares the screens once per language over the call's `Programs`; across calls the session keeps each loaded `Programs` with its `ScreenRequirements` (M19, ledger L85) | execute's `open` (M14); `ScanInputs.requirements`; the owner-thread session |
| rows 50, 51: file versions shared by inode and content; absence known from the read | one corpus value per (root, given files) per call; each distinct file version read once per call inside the worker job | `disk_corpus`, `given_corpus`, `CorpusPort::read` |
| row 55: literal include lists probe the sorted listing (52,833 probes replace 9,416,109 visits; 1.879 to 0.976 CPU-s) | `PathGlobsPort::select` over a sorted `&[FilePath]` in the globset adapter (build 139's `PathFilter`) | `PathGlobsPort` |
| row 52: teardown skipped; store 291 MB to 2.48 MB | `keep` before `lint` returns; nothing needs a destructor walk | REQ-LINT-3 |
| row 54: per-worker pool budget | `scan.open(&shared, WorkerShare(active), JobRules(..))` in each job, `active = min(workers, shards)` | the scan use case's injected store factory |
| rows 2, 53: the kept store's size | behind the cache; lint hands it findings per file, never plans or frontier columns | `KeptRunPort::keep` |
| row 13 (later, M8): one frozen prepared set for every worker | not built; every job gets the same `&Programs` through `ScanWorkers::open` | the ten-worker cells are reported OWED |

| Mechanism it must not change | Why |
|---|---|
| M19: the owner-thread session, its six kept things (section 7) | owner D4: no reuse between calls is dropped (rows 14, 19) |
| M48: the two admissions | removing one is a later perf iteration |
| M14: screens per worker at `open` | `prepare_screens` reads the worker's bound programs |
| one pass, each file read once per call | rows 50, 51 and memory that follows the files worked on |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_lint` (the SDK session and executor ranges it takes) | the mapped functions | +0.2% or less on fastapi, dagster, hono, ripgrep, root |
| per-step point `lint.lint.read` | build 139 | +0.2% instructions or less on fastapi and dagster, with `InstrumentsOff` |
| Django warm rerun | 85.8 ms wall (85.6 ms CPU) | within NF 6.67% wall / 7.20% CPU |
| Django one edit | 2,313.2 ms wall (2,280.3 ms CPU) | within NF 6.05% wall / 5.01% CPU |
| heap high water at one and ten workers | build 139 | one-worker NF is 0.00% |
| retained findings, dagster | 58,324,039 bytes | no larger |
| allocator calls | build 139 | +0.5% or less |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LintUseCaseImpl::new` (its `Drop` releases the session through `SchedulerPort::on_owner`) | `LintPorts<E>`: `LanguagePort`, `LoadPort`, `ProjectPopulationUseCase`, `E::Scan`, `E::Receive`, `E::CrossFile`, the two corpus factories (`CorpusPort`), `PathGlobsPort`, `KeptRunPort`, `SessionReportPort`, `RefusalPort`, `SchedulerPort`, `E::Spread`, `WorkerCount`, `E::Instruments` | sdk, cli |
| `RowsUseCaseImpl::new` | `RowsPorts<E>`: `LintPorts<E>` and `Arc<dyn MemoryPort>` (`Arc::new(sysinfo(budget))`) | sdk (`query::run`), cli (`query run`), once per call |
| `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, instruments.clone())` | the scheduler, the worker count, the kit; generic, since `spread` is not object safe | the edges, into `LintPorts.spread` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or its factory (never a method argument), a scheduler, a clock, the cache, an adapter, validate | through `LintPorts` and `RowsPorts`; the thread-local session map and its session counter are build 139's mechanism (M19), reached only through the injected `SchedulerPort` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F1: `bench-hooks` feature, `print_measurement()`, `static MEASURED` | `SessionReportPort` with `RoundTally`; adapters `off()` and `check_session_line()` (writes `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live`, build 139's keys and order) |
| F3: the `ryo::node_counters` event emitted unconditionally | `node_counters_event()` adapter (`RoundTally` carries `step_runs`, `nodes_made`) |
| F4: `CachePort::keeps()` / `CacheKeeping` branch; build 139's `Cache::None` / `Cache::At` | `KeptRunPort` with `off()` and `cached(C)` over the cache's `memory` or `file` store; lint calls `lookup` and `keep` on every call and never branches on the adapter, no mode value and no `keeps()` question (owner D4: "we've worked hard to avoid ... many paths and just hve a single one") |
| F6: the cross-file budget closure in `CrossFileRun` | `budget::factory::resident_memory(M)` as project's `RuleBudget` (rows); `UnboundedBudget` (lint) |
| F7: the whole-call memo (`completed_calls`) | not built (decision 3); if it returns it is an injected port, never conditioned on `Corpus::Given` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `lint.lint` (`Lint`) | the `lint` call, steps 1 to 9 | in: requests; out: reports |
| `lint.rows` (`Rows`) | the `rows` call | in: queries; out: rows counted |
| `lint.rows.memory` (`Memory`) | memory checks before and after the run | no |
| `lint.lint.admit` (`Admit`) | step 1, admit one request; outcome `refused` | in: rules of the request |
| `lint.lint.admit_chunk` (`AdmitChunk`) | admission's parallel parameter typing (128 rules or more); build 139's `admission_workers_cpu` (session/entry.rs:614-623) | in: rules of the chunk |
| `lint.lint.register` (`Register`) | the closed route of request registration, exactly build 139's `register_query` closed branch (replay/batch.rs:313-365); its share of `clocks.project` beside `cross_file.cross_file` (ledger L86) | in: requests with closed rules |
| `lint.lint.globs` (`Globs`) | glob compile, memoised per distinct glob list | no |
| `lint.lint.kept` (`Kept`) | step 2, kept-scope read and lookup; outcomes `found`, `missing` | out: files that hit |
| `lint.lint.load` (`Load`) | step 3, one load per host-declaration set; outcome `refused`; build 139's `clocks.prepare` (replay/batch.rs:221-235) | in: distinct rules; out: programs |
| `lint.lint.route` (`Route`) | step 5, number versions and shard by size times requests | in: file versions; out: shards |
| `lint.lint.job` (`Job`) | step 6, one worker job | in: files; out: answer rows kept |
| `lint.lint.read` (`Read`) | one file's read inside the job (per step) | no |
| `lint.lint.host_tables` (`HostTables`) | a request's host tables, once per job | out: host rows |
| `lint.lint.cross_file` (`CrossFile`) | step 7, the cross-file run | in: requests with cross-file rules |
| `lint.lint.keep` (`Keep`) | step 8, write kept records and keep | out: records written |
| `lint.lint.decode` (`Decode`) | step 9, one request's answer rows into findings; build 139's `clocks.assemble` (session/entry.rs:728-818); no call is answered from completed calls in this build (decision 3), so build 139's report copy into `assemble` (entry.rs:552-554) has no successor | in: answer rows; out: findings |
| `lint.lint.decode_chunk` (`DecodeChunk`) | one parallel decode chunk (128 rules or more); build 139's `delivery_workers_cpu` (session/entry.rs:742-755) | in: answer rows; out: findings |

Places with deliberately no point: one path tested against a compiled glob set (per element); one record's lookup inside
step 2 (per element); one host row and one host cell written (per row); one answer row decoded (per row).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Request words (rule id, path, parameter name, language name) are defined twice, in the SDK and in their owner | One definition each, in its owner; lint keeps only lint's own words (`RuleId` in plan gains the SDK's non-blank check). | Accepted | one definition per concept |
| 2 | `query run` needs the same run as lint but prints a table | `rows` is its own use case, `RowsUseCase`, returning the finished table; the memory port is given at `new`. | Accepted | the SDK's `Linter` still shows only `new` and `lint` |
| 3 | The whole-call memo (a second cache whose hashing cost about 600 million instructions to reuse 205 of 46,831 calls) | Dropped; the Tastemaker check at one and ten workers is held to its floor. | Made | its cost exceeds its reuse |
| 4 | What one call keeps for the next (owner D4) | A cache is always handed in and there is ONE path: lint calls `KeptRunPort::lookup` and `keep` on every call and never branches on the adapter (`off()`, `cached(memory)`, `cached(file)`); no reuse between calls is dropped: the six kept things of section 7 move as build 139's `Live` holds them, answered pairs behind the cache's record, the rest in the thread-local session on the owner thread (M19), nothing of it public. Parts (1) to (4) are the PM's application: which store each caller passes; the five (six with L85) kept things; releasing any of them decided by a measurement on Ryo's cells after the move (levers.md); no gate line waives a Tastemaker cell. | Accepted | owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've worked hard to avoid ... many paths and just hve a single one"; part (2) is the code's way |
| 5 | Contracts lint no longer calls | `OpenUseCase` folds into lint, `RowSinkPort` goes to the command line, `FindingCoordinates` to domain/tree (`ryo_tree::Locate`). | Accepted | each goes to its one user |
| 6 | Warm reruns | Django warm rerun and one edit are gate lines against build 139's own figures, re-measured in the same window; if slower, the sheets change, not the bar. | Measured | the cache replays cross-file answers |
| 7 | Generic ports or `Arc<dyn>` for scan, receive and cross-file | One environment `LintUseCaseImpl<E: LintEnv>` (form B); every other collaborator is `Arc<dyn ..Port>`. | Settled | a `dyn` per cell read costs about +0.7% on dagster; perf row 39 (16.29 to 13.93 CPU-s) rests on static reads |
| 8 | Main's per-call work counts, rows per feature, cross-file hand-overs and project dependencies, filled by nothing at build 139 | Drop all four; the code behind them stays behind. | Accepted | a field nothing fills is hollow |
| 9 | The report names `rows`, `columns` and `Slot` | Kept: they are lint's report words for what users see, not a memory layout; checklist B5 is about storage. | Accepted | the SDK's surface stays as the owner fixed it |
| 10 | How many loads a call makes when its requests declare host relations differently | One load per distinct host-declaration set (each relation's name and its columns' names and kinds), one in the usual case; each set's `LoadedRules` kept in the session. | Made | a reading of the code: build 139 admits per program and host schema (replay/batch.rs:265-273); programs decision 6 |
| 11 | How the owner-thread session is keyed and released | By a session number each `LintUseCaseImpl` takes at `new` from a process-wide counter; released by `Drop for LintUseCaseImpl` through `SchedulerPort::on_owner`; `LintUseCaseImpl<E: LintEnv>` and `RowsUseCaseImpl<E: LintEnv>` carry the bound so the `Drop` can be written. | Made | a reading of the code: build 139's `NEXT_SESSION` (executor.rs:19-20) and `impl Drop for Linter` (entry.rs:82-88); the bound is the compiler's (fit.rs `closes`) |
| 12 | What a store failure does to a call | `KeptRunPort::lookup` answers `Result<KeptLookup, CacheError>`: a store that cannot be read refuses the request with `Execution` and the store's text; `keep` is infallible: the `cached` adapter writes a failed keep to standard error and the answers stand. | Made | a reading of the code: build 139 refuses every request when its store cannot be opened (session/entry.rs:51-53, :297) and only prints a failed publish (:58, :113-115); ledger L79, requests/lint.md R-LINT-1 |
| 13 | Which bytes outlive a worker job | A job returns the `FileVersion` of each file listed by a request with cross-file rules; lint holds those until the cross-file run and drops them after; every other file's bytes are dropped inside the job. | Made | a reading of the code: check_session.rs:841-847, replay/batch.rs:553-554 (ledger L44) |
| 14 | Where `query run`'s failures and their wording live | `RunError` (7 variants, `#[non_exhaustive]`) with `from_lint` and `QueryPlurality` move here from the SDK, so both edges print one mapping. | Made | structure: build 139's `error`/`among` (sdk query/run/schemas.rs:39-69) moved whole (ledger L54) |
| 15 | What a lint load checks (owner D3) | A lint load only lowers each rule; the full typed checks run only for a rule lowering already refused, to word its message through `RefusalPort`; a rule with a typed fault that lowers still runs. | Made | the code's way: build 139's `rule_error` -> `validate` (session/entry.rs:173-203); owner decision D3: "3. not following" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The tracing target `"ryo::node_counters"` (`run` with `runs`, `nodes`) is a string contract with the benchmark's evidence reader that no type holds | this crate, benchmarks | named on both pages; no compile-time check |
| The frozen prepared set (row 13, M8) | a later perf iteration | the ten-worker cells are reported OWED at the gate |
| Django warm rerun: the drafted cache measured 87 ms against build 139's 85.8 ms | outbound/cache, this crate | inside the noise floor; confirmed at the gate (decision 6) |
| Build 139's `CHECK_SESSION live` keys `programs`, `bindings`, `sources`, `reused_binding_entries` and `bulk_screen_files` are `Batch` counters (sdk session/measure.rs:54-61) with no named successor field in `RoundTally` | this crate | the adapter's key test checks names only (tests.tsv `check_session_line_writes_every_check_session_key`); the counters that feed them are named when the builder writes `RoundTally` |
| The cost of the per-file content key and record writing under `off()` (one path, owner D4) | this crate, levers.md | measured on Ryo's cells after the move (perf row 10) |
