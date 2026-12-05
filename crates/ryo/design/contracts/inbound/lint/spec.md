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
`query run`'s failures (`RunError`), which rows returns to both edges (ledger L54).

## 2. Scope

| In | Out |
|---|---|
| admitting each request: root, language, host relations, parameters | parsing, lowering, binding or freezing rules (domain/programs, once per missing rule/schema group) |
| asking the kept run first, then one admission envelope for missing compatible rule/schema groups | deciding which programs can answer a file (application/screen; execute prepares screens once per language target) |
| routing file versions into shards and spreading them over the workers once per call | running a file (application/execute, called once per file) |
| reading each file once per pass for replay proof or inside its worker job | the cross-file phase itself (application/project) |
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
| host-declaration set | the host relations a request declares, compared by each relation's name and its columns' names and kinds; each missing compatible group enters the single admission envelope. |
| kept run | what the cache keeps between calls, behind `KeptRunPort`: `off(kit)` keeps nothing, `cached(C, kit)` over the cache's `memory` or `file` store keeps request-scoped replay records; opened after linking a nonempty runnable batch (owner D4: one path). |
| session report | the measurement lines build 139 printed after a round, behind `SessionReportPort`. |
| shard | a group of file versions one worker job reads, sized by length times distinct bindings, both at least one, saturating. |
| worker share | the job's active workers, `min(workers, shards)`, which sizes each worker's store. |
| owner-thread session | what one `LintUseCaseImpl` keeps between calls beside its loaded `Programs`, in a thread-local map reached on the pool's owner thread, keyed by the use case's session number and released by its `Drop` (mechanisms.md M19; section 7 lists the six things). |
| environment | `LintEnv`: one trait naming the scan, receive, cross-file and spread use cases and the kit (PATTERN.md rule 3, form B). |
| the kit | the injected measuring adapter `E::Instruments: Instruments`; `InstrumentsOff` in the product. |
| M14, M19, M48, M8 | mechanisms in mechanisms.md: screens per language target, the owner-thread session, one admission, the shared frozen set. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, ryoql, plan, programs, screen, execute, project, language, corpus, cache, scheduler, measure | globset, sysinfo, thiserror, tracing (the `node_counters_event(kit)` adapter's event, build 139's `=0.1.44`) | edges/sdk (`Linter::lint`, `query::run`), edges/cli (`query run`) | call |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// One run of rule requests over files, answered per request; at `ryo_lint::inbound::use_cases::lint::interface`.
/// Object safe, so an edge holds `Box<dyn LintUseCase>`.
pub trait LintUseCase: Send + Sync {
    /// Runs every request of one call as one job: one envelope for missing groups, one spread over the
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
    fn rows(&self, request: RunRequest) -> Result<RunReport, RunError>;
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
/// One nonempty epoch handed to the external report sink.
#[derive(Clone, Debug)]
pub struct RoundTally {
    /// Returned result slots.
    pub calls: ryo_table::Count,
    /// Input rules before admission including refused rules.
    pub requests: ryo_table::Count,
    /// Current programs count for the session report.
    pub programs: ryo_table::Count,
    /// Current bindings count for the session report.
    pub bindings: ryo_table::Count,
    /// Current sources count for the session report.
    pub sources: ryo_table::Count,
    /// Current reads count for the session report.
    pub reads: ryo_table::Count,
    /// Current files count for the session report.
    pub files: ryo_table::Count,
    /// Current skipped count for the session report.
    pub skipped: ryo_table::Count,
    /// Current evaluated count for the session report.
    pub evaluated: ryo_table::Count,
    /// Current productive count for the session report.
    pub productive: ryo_table::Count,
    /// Executor file refusals.
    pub refused_files: ryo_table::Count,
    /// Failed result slots.
    pub refused: ryo_table::Count,
    /// Current bound proofs count for the session report.
    pub bound_proofs: ryo_table::Count,
    /// Current literal positions count for the session report.
    pub literal_positions: ryo_table::Count,
    /// Current distinct pairs count for the session report.
    pub distinct_pairs: ryo_table::Count,
    /// Current certified count for the session report.
    pub certified: ryo_table::Count,
    /// Current empty count for the session report.
    pub empty: ryo_table::Count,
    /// Current requirement programs count for the session report.
    pub requirement_programs: ryo_table::Count,
    /// Current requirement bindings count for the session report.
    pub requirement_bindings: ryo_table::Count,
    /// Current visit projects count for the session report.
    pub visit_projects: ryo_table::Count,
    /// Current reused binding entries count for the session report.
    pub reused_binding_entries: ryo_table::Count,
    /// Current bulk screen files count for the session report.
    pub bulk_screen_files: ryo_table::Count,
    /// Step runs since epoch entry.
    pub step_runs: ryo_table::Count,
    /// Nodes made since epoch entry.
    pub nodes_made: ryo_table::Count,
    /// Failed result counts by their original reason.
    pub reasons: BTreeMap<ReadFailure, ryo_table::Count>,
}
/// What the cache keeps between calls, asked on each runnable call whichever adapter the edge composed (F4; owner D4: one
/// path, never a branch on the adapter): `off(kit)` keeps nothing, `cached(memory, kit)` keeps within the process,
/// `cached(file, kit)` on disk.
pub trait KeptRunPort: Send + Sync {
    /// Open one snapshot after linking so runnable requests share the read or refusal.
    fn lookup(&self) -> Result<Box<dyn KeptCall + '_>, ryo_cache::CacheError>;
    /// Publish changed scopes before returning the computed answers.
    fn keep(&self, call: Box<dyn KeptCall + '_>, changed: &mut dyn FnMut(&mut dyn FnMut(ListedNumber, ryo_cache::KeptScope)));
}
/// One owned call, isolated from simultaneous callers sharing this port.
pub trait KeptCall {
    /// Look up one admitted scope in this snapshot.
    fn scope(&mut self, slot: ListedNumber, inputs: &ScopeInputs) -> KeptLookup;
    /// Request a file key only for a retained scope containing file records.
    fn file(&self, slot: ListedNumber, key: &mut dyn FnMut() -> ryo_cache::KeptKey) -> KeptLookup;
    /// Merge changed scopes into the latest store under the publication lock.
    fn publish(self: Box<Self>, changed: &mut dyn FnMut(&mut dyn FnMut(ListedNumber, ryo_cache::KeptScope)));
}
/// The linked provider identity used to distinguish incompatible findings.
pub struct ScopeLanguage {
    /// The registered language name in connection order.
    pub name: LanguageName,
    /// The build that produced this language's facts.
    pub build: LanguageBuild,
    /// The exact parser configuration distinguishes language registrations.
    pub configuration: ScopeConfiguration,
}
/// Own the registration text via From<String>; AsRef<str> lends it for framing and String::from recovers it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScopeConfiguration(Box<str>);
/// What a look-up answers, owned.
pub enum KeptLookup {
    /// A clone of the answer the last call kept under the request's key.
    Found(ryo_cache::KeptRecord),
    /// Nothing kept under it.
    Missing,
}
/// What a request's scope key is made of; the `cached` adapter writes it with `KeyWriter` (K kept.rs:333-369).
pub struct ScopeInputs {
    /// Ordered registration identities form the first scope fields.
    pub languages: Arc<[ScopeLanguage]>,
    /// The request's rules, shared with the load: ids, query texts and modules, observations, applicability,
    /// parameters, include and exclude globs.
    pub rules: Arc<BTreeMap<RuleId, Rule>>,
    /// The request's file globs.
    pub globs: Arc<[Glob]>,
    /// Everything else the request says beside its rules and globs.
    pub inputs: RequestInputs,
}
/// Independent authority and inventory for closed readers, including explicitly empty inventories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectAuthorityInputs {
    /// The base for project reads may differ from the selected file root.
    pub repository: RepositorySource,
    /// The closed file set may include files outside the selected set.
    pub inventory: ClosedInventory,
}
/// The authority used for physical project lookups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepositorySource {
    /// Follow the corpus authority for ordinary callers.
    FromCorpus,
    /// Consult only supplied project evidence.
    Given,
    /// Resolve physical reads against this native base.
    Disk(PathBuf),
}
/// Which paths determine the closed contribution slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClosedInventory {
    /// Follow the selected corpus's inventory.
    FromCorpus,
    /// Preserve exactly this immutable listing, including an empty list.
    Listed(Arc<[FilePath]>),
}
/// Everything a request says beside its rules and globs, as the scope key reads it.
pub struct RequestInputs {
    /// Supplied corpus versions in input order establish the initial overlay.
    pub given_sources: Arc<[CaseSource]>,
    /// Additional versions override earlier paths and participate in the same scope proof.
    pub beside: Arc<[CaseSource]>,
    /// The closed reader may use a different repository and inventory.
    pub project_inputs: ProjectAuthorityInputs,
    /// Supplied path kinds and completeness govern observation.
    pub given_project_inventory: Arc<GivenProjectInventory>,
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
/// Query-run validation supplies ordered projection headings even for an empty table.
pub trait QueryHeadingsPort: Send + Sync {
    /// Check one query and preserve the first typed refusal's text.
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, Message>;
}
/// Admission envelope for the missing groups of a single call.
pub struct LoadGroups<'a> {
    /// Groups in first occurrence order so load results can be restored to their request positions.
    pub groups: &'a [ryo_programs::LoadRequest<'a>],
}
/// Load exactly the missing groups.
pub trait LoadPort: Send + Sync {
    /// Lower each group once and return its programs and refusals in group order.
    fn load(&self, request: LoadGroups<'_>) -> Vec<ryo_programs::LoadedRules>;
}
/// Path selection by globs; one implementation, the globset adapter.
pub trait PathGlobsPort: Send + Sync {
    /// The compiled filter retained with its selection ordinal.
    type Compiled: Send + Sync + 'static;
    /// Compiles a glob list once; fails with the glob that is not one.
    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError>;
    /// Checks one glob without compiling a set.
    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError>;
    /// Writes into `out` the numbers of the sorted `paths` the includes select and the excludes leave.
    fn select(&self, paths: &[FilePath], include: &[&Self::Compiled], exclude: &Self::Compiled, out: &mut Vec<ListedNumber>);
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
    /// Filter representation supplied by the edge.
    type Compiled: Send + Sync + 'static;
    /// The disk corpus keeps physical observation statically dispatched.
    type DiskCorpus: CorpusPort + 'static;
    /// The supplied corpus preserves the given inventory at its concrete bridge.
    type GivenCorpus: CorpusPort + 'static;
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
    /// Registration identities shared with every scope lookup.
    pub scope_languages: Arc<[ScopeLanguage]>,
    /// The linked languages.
    pub languages: Arc<dyn LanguagePort>,
    /// The one load per call.
    pub load: Arc<dyn LoadPort>,
    /// Project's population use case, crossed once per root.
    pub population: Arc<dyn ProjectPopulationUseCase<<E::Scan as ScanWorkers>::Store, E::Instruments>>,
    /// The scan, generic: crossed per file.
    pub scan: E::Scan,
    /// The receive, generic: crossed per file.
    pub receive: E::Receive,
    /// The cross-file run, generic.
    pub cross_file: E::CrossFile,
    /// Makes the corpus over a disk root, the given files beside it.
    pub disk_corpus: Box<dyn Fn(&RootPath, Vec<CorpusFile>) -> E::DiskCorpus + Send + Sync>,
    /// Makes the corpus over files held in memory (`Corpus::Given`).
    pub given_corpus: Box<dyn Fn(Vec<CorpusFile>, GivenProjectInventory) -> E::GivenCorpus + Send + Sync>,
    /// Path selection.
    pub globs: Arc<dyn PathGlobsPort<Compiled = E::Compiled>>,
    /// What the cache keeps between calls: `off(kit)` or `cached(C, kit)` over the cache's `memory` or `file` store.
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
    /// List before budget resolution to preserve walk failures.
    pub disk: Box<dyn Fn(&RootPath) -> E::DiskCorpus + Send + Sync>,
    /// Meter the full request including heading refusals.
    pub instruments: E::Instruments,
    /// Compose the closed guard with the budget resolved at the start of this run.
    pub lint: Box<dyn Fn(MemoryBytes) -> LintPorts<E> + Send + Sync>,
    /// Check each query before walking the repository.
    pub headings: Arc<dyn QueryHeadingsPort>,
    /// How much memory there is.
    pub memory: Arc<dyn MemoryPort>,
}
/// The rows use case, over the lint use case its `new` builds.
pub struct RowsUseCaseImpl<E: LintEnv> { /* private */ }
impl<E: LintEnv> RowsUseCaseImpl<E> {
    /// Retains the factory, query checker and memory reader until rows is called.
    pub fn new(ports: RowsPorts<E>) -> Self;
}
/// The memory port over the machine (`sysinfo`), held to `budget`.
pub fn memory::factory::sysinfo<I: Instruments>(budget: MemoryBudget, kit: I) -> impl MemoryPort;
/// The session report that drops every tally.
pub fn session_report::factory::off<I: Instruments>(kit: I) -> impl SessionReportPort;
/// The session report that writes build 139's `CHECK_SESSION live` lines; its `write(&self, &mut dyn Write)`
/// prints them. Its clones share one tally (an `Arc` inside), so an image keeps a clone and writes after the run
/// (ledger L49).
pub fn session_report::factory::check_session_line<I: Instruments>(kit: I) -> CheckSessionLineAdapter<I>;
/// The session report that emits the `ryo::node_counters` `run` event (`runs`, `nodes`).
pub fn session_report::factory::node_counters_event<I: Instruments>(kit: I) -> impl SessionReportPort;
/// The one kept run that keeps nothing: no key made, no read; the handle answers `Missing`, `keep` does nothing. A
/// one-call process passes it (`query run`, the cold cells' images).
pub fn kept_run::factory::off<I: Instruments>(kit: I) -> impl KeptRunPort;
/// The kept run over the cache's own port: the edge passes the cache's `memory` store for a linter called again in
/// one process and its `file` store for reuse on disk (owner D4).
pub fn kept_run::factory::cached<C: ryo_cache::outbound::cache::interface::CachePort + 'static, I: Instruments>(cache: C, kit: I) -> impl KeptRunPort;
/// Project's per-rule budget from the memory port, for `rows`' cross-file run. It takes the port by value: the edge
/// makes a second `sysinfo(budget, kit)` for it beside the one in `RowsPorts.memory` (no forwarding impl is listed).
pub fn budget::factory::resident_memory<M: MemoryPort + 'static, I: Instruments>(memory: M, budget: MemoryBytes, kit: I) -> impl RuleBudget;
/// The load port over programs' load service.
pub fn load::factory::programs<L: ryo_programs::Load + 'static, I: Instruments>(load: L, kit: I) -> impl LoadPort;
/// The globset adapter: build 139's `PathFilter` with literal and prefix search.
pub fn path_globs::factory::globset<I: Instruments>(kit: I) -> impl PathGlobsPort<Compiled = PathGlobs>;
```

### 5.4 Key types

```rust
/// One lint request: the rules and the files to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintRequest {
    /// The closed reader may use a different repository and inventory.
    pub project_inputs: ProjectAuthorityInputs,
    /// Supplied path kinds and completeness govern observation.
    pub given_project_inventory: Arc<GivenProjectInventory>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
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
/// The seven constructed query-run failures. Every Io retains its port and prints "corpus: {reason}".
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub(crate) fn from_lint(error: LintError, queries: QueryPlurality) -> RunError;
}
/// Whether a `query run` has one query or several, which decides whether a refusal names its rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum QueryPlurality {
    /// One query.
    One,
    /// Several queries.
    Several,
}
/// How much memory `rows` may use; `#[non_exhaustive]`, `Clone, Copy, Debug, PartialEq, Eq` as build 139's
/// (sdk domain/capacity/types.rs:32-34), so an edge hands one budget to both memory ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MemoryBudget {
    /// This many bytes.
    Bytes(NonZeroU64),
    /// What the machine has.
    Machine,
}
/// A path glob, made only through `TryFrom<GlobSchema>` in src/outbound/path_globs/schemas.rs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Glob { /* validated pattern */ }
/// A glob as the caller writes it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlobSchema { /* owned text, From<String> and AsRef<str> */ }
/// A compiled glob set.
pub struct PathGlobs { /* private globset filters */ }
/// A selected path's number in the sorted listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ListedNumber(u32);
```

LintPoint, QueryPlurality and RunError::from_lint are crate-private. Section 9 assigns each measuring point.

Private tests call the lint and rows implementations with local mocks. They check ordered successes and refusals,
empty input, the first heading refusal, zero-row headings and the displayed limit against the total.
The crate declares no Cargo features and exports no test code. Its checks crate (5.5) exports only the checks and
their `<trait_snake>_cases!` macros.

### 5.5 Contract checks

Lint is a contract crate: the SDK and the command line implement four of its traits. Its checks crate is
`crates/inbound/idiomatic-sh-ryo-lint-test`, library `ryo_lint_test`, `publish = false`, depending on
`idiomatic-sh-ryo-lint` only. It holds one macro per trait, `ryo_lint_test::<trait_snake>_cases!(<make>)`: `<make>`
is an expression that builds the implementation under test, evaluated in each generated test. No macro takes a
second argument.

| Implementer (crate, type) | Trait | Macro |
|---|---|---|
| edges/sdk, `SdkRefusal<V>`; edges/cli, `CliRefusal<V>` | `RefusalPort` | `ryo_lint_test::refusal_port_cases!` |
| edges/sdk, the query-validate adapter; edges/cli, `Headings<I>` | `QueryHeadingsPort` | `ryo_lint_test::query_headings_port_cases!` |
| edges/sdk, the three `cache::` stores (through `cache::KeptRun`) | `KeptRunPort` | `ryo_lint_test::kept_run_port_cases!` |
| edges/sdk, `Measured<U, K>` | `LintUseCase` | `ryo_lint_test::lint_use_case_cases!` |

| Promise | Trait line it checks | Check |
|---|---|---|
| A refused query answers the spanned refusal with its place | `RefusalPort::refusal`: "answers the spanned refusal or none" | a_refused_query_answers_spanned |
| A query the check accepts answers no place | `RefusalPort::refusal`: "or none" | an_accepted_query_answers_unspanned |
| Headings come in the query's column order | `QueryHeadingsPort::headings`: "ordered projection headings" | a_valid_query_answers_its_headings_in_order |
| An empty table still has its headings | `QueryHeadingsPort` doc: "even for an empty table" | a_query_with_no_rows_answers_its_headings |
| The first typed refusal's text is kept | `QueryHeadingsPort::headings`: "preserve the first typed refusal's text" | a_refused_query_keeps_the_first_refusal_text |
| A scope nothing kept answers missing | `KeptCall::scope`: "Look up one admitted scope" | a_scope_nothing_kept_is_missing |
| A file key is asked only for a retained scope | `KeptCall::file`: "only for a retained scope" | a_file_key_is_asked_only_for_a_retained_scope |
| A call keeps its own snapshot whatever another call publishes | `KeptRunPort::lookup`: "One owned call, isolated" | a_call_is_isolated_from_calls_sharing_the_port |
| One answer or one refusal per request, in request order | `LintUseCase::lint`: "one report or one refusal per request, in request order" | one_answer_per_request_in_order |
| A refused request does not stop the others | `LintUseCase::lint`: "a refused request does not stop the others" | a_refused_request_does_not_stop_the_others |
| An empty batch answers empty | `LintUseCase::lint`: "per request" | an_empty_batch_answers_empty |

Lint implements two traits of lower crates, privately, and runs their checks: `ryo_execute::HostTables` by
`RequestHosts`, in `src/inbound/use_cases/lint/host_tables/value_test.rs`, with
`ryo_execute_test::host_tables_cases!(<RequestHosts over a small set of host relations>)`; and
`ryo_language::FileProject` by the walk bridge and the collection bridge, in
`src/inbound/use_cases/lint/use_case_test.rs`, with `ryo_language_test::file_project_cases!(<the bridge over a memory
corpus>)` once per bridge. Both checks crates are dev-dependencies of lint only. A lint test that needs a `CachePort`,
a `CorpusPort` or a `SchedulerPort` mocks it locally: lint only uses those traits.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LINT-1 | `lint` MUST answer N results for N requests, in request order; a refused request MUST get its own error while the others still answer. | private lint implementation tests; main's 19 use-case tests restated |
| REQ-LINT-2 | Lint MUST admit once, load missing groups once, share qualified bindings before spreading homogeneous shards. | Mixed-schema local and closed rules, one worker, stable request order. |
| REQ-LINT-3 | Lint MUST open once after linking the runnable subset, preserve walk failures and refuse only runnable requests on open error, publish once on success. Full replay skips load and scan. | Empty, failed and interleaved calls; one edit. |
| REQ-LINT-4 | Lint MUST read each physical version once. Retain replay candidates through whole proof and all pending closed readers. Overlay before physical lookup. | One-edit fixture counts reads, spreads and evaluates closed results. |
| REQ-LINT-5 | What one call keeps for the next MUST be build 139's, each thing as it is (owner D4: no reuse between calls is dropped): the six things of section 7, in the session keyed by the use case's session number in a thread-local map reached on the owner thread (M19) and released by `Drop` through `on_owner`; nothing of it public; a call made from inside another scheduler job MUST NOT deadlock. | nested call with a lint-local SchedulerPort mock at 1, 2 and 10 workers; a dropped linter closes its session; `two_callers_on_one_linter_run_side_by_side` |
| REQ-LINT-6 | Rules in `rows` MUST be numbered by their query's place, from 1, as `query run` numbers them (query/run/entry.rs:33); a request's rules keep the caller's `RuleId`s. | `rules_in_rows_are_numbered_from_one`; rows words a refused rule by that number |
| REQ-LINT-7 | There MUST be one path-glob implementation, with the fast literal and prefix search, giving the same files as a plain scan. | path globs test; `globset` appears in no other crate's manifest |
| REQ-LINT-8 | Lint MUST use one ordered missing-group admission envelope, retain live admissions and skip empty epochs. | Startup and empty epoch cells in §8. |
| REQ-LINT-9 | The concrete file-project bridge MUST answer supplied evidence before observe_entry, in input order. | Identical membership rows and Python CPU1, §8. |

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

  Scenario: one envelope for mixed host schemas
    Given two requests that declare one host relation name with two shapes
    When lint is called
    Then LoadPort::load receives both missing groups in first occurrence order
    And each request answers as when linted alone

  Scenario: a full hit from the kept run
    Given a request whose files and rules are all kept
    When lint is called
    Then the answer comes from the handle returned by lookup
    And neither the load nor the scan is called

  Scenario: kept before return
    Given any kept run, off() or cached
    When lint returns
    Then lookup opened one handle and its scope was asked for each request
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
    Given lint uses a lint-local SchedulerPort mock with inline callbacks and <workers> configured workers
    When a job on that mock calls lint with distinct requests
    Then lint returns one matching answer per request in order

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
    Then the answer is RunError::MemoryBudgetExceeded with the rule ids

  Scenario: a refused query refuses the run first
    Given three queries, the second refused
    When rows is called
    Then the answer is the refusal of rule 2, the place of its query counting from 1
    And no file is listed and the memory port is not read
```

How one `lint` call runs (sheet 5b, steps 1 to 9). The runnable subset runs on the pool's owner thread
(`SchedulerPort::on_owner`), where it takes this use case's session out of the thread-local map and puts it back after,
as build 139's `execute_round` (session/entry.rs:37-61):

1. On the calling thread list each walked request in order. Keep walk failures and unreadables by original slot.
   Dispatch only runnable requests. Skip dispatch when none remain. On owner worker zero take the session by id,
   link readers and check their declarations, then open one snapshot with kept_run.lookup(), then admit.
   A scheduler, catalog or store failure reaches only requests reaching that stage. Scatter runnable results back
   into their original slots and merge walk unreadables into successful reports.
2. Make the concrete corpus once per matching environment. For given files pass the actual inventory clone,
   including completeness. Share only for equal roots, ordered effective files, permission, entry evidence and
   completeness. Carry listed order and overlay separately. Substitute in place and append overlay-only paths.
   Preserve walked versus listed, explicitly empty lists, listing order and supplied sources.
   Resolve repository and closed inventory independently from selected files; FromCorpus derives ordinary defaults.
   Ask call.scope(slot, inputs) once per runnable scope before load. Frame variable-length fields with lengths, linked
   name/build/configuration fields in
   registration order, root, search scope, authority, both inventories, supplied evidence, host shapes and payloads,
   globs and rules. Build the sorted path map from given_sources followed by beside. The last source at a path wins.
   For each effective path key the BLAKE3 digest of its text bytes with its exact executable permission. Frame the
   root, authority, reader and sorted map as in session/entry.rs:479–499,579–589 and request_answers.rs:156–175.
   For each rule frame id, root identity and root text. Index catalogs by identity() within this encoding only.
   Digest ordered module name/id/text fields once per backing. Frame its content digest on EVERY referring rule,
   then parameters, applicability and observations. Equal content gives the same digest across processes.
   Inside each scope frame file path, full native mode and content digest identically on lookup and publication.
   Count found/missing at the keyed scope lookup. Off makes no key or store call. For candidates read each physical
   version once, retain the bytes through the
   whole-scope decision. Recheck observed native path kinds separately from consulted content or absence.
   Compare ProjectDependency from the original read (bytes or Missing) at publication and on replay, separately
   from entry kinds. Join relative consulted paths to the originating root. A change suppresses publication.
   Unrepresentable paths and unreadable proofs decline replay. Replay whole only if
   every version and dependency matches. Retain all versions needed by a pending closed reader through step 7.
3. Before assigning ordinals, resolve observation declarations in consumer and producer order. NoQuery gives
   `{consumer}: unavailable observation producer`; an unknown id gives `{consumer}: missing producer {id}`.
   Unequal include/exclude, producer parameters or observations, unequal modules or incompatible applicability
   (unless producer Always) give `{consumer}: {id} requires a separately scoped observation`. An empty list gives
   `{consumer}: no producer for {name}`. Return Execution only to that request. Admit remaining work once per call.
   Partition by rule and referenced schema. Send one lint LoadGroups with missing groups in first occurrence order.
   The adapter invokes domain Load once per group. Restore hits in original positions, retaining ScreenRequirements
   beside its loaded Programs. Full replay and all-resident groups need no load. Lower only; MissingParameter and
   UnknownKind directly yield MissingParameter and Unrunnable. For every other failure, including UnplannedPack,
   ask RefusalPort once with query and hosted declarations. Spanned yields Rule; Unspanned keeps the original reason.
4. Reuse compiled glob filters and selected lists. Number each load and its rule ordinals together. Intern actual
   bindings by qualified program, selected layout and only its referenced canonical host tables. Associate each
   binding with its supplier, file selection, requested row policy and all referring request slots.
5. Group disk paths by device/inode and project environment. After reading, compare length, supplied permissions,
   executable mode bits, environment and actual bytes for equal content (given or disk). Reuse completed open answers by
   environment, source version and canonical binding in the live session across scopes. Fan each answer to all
   referring slots. Keep sparse report payloads and equal-pair aliases separately from the request/rule work map
   (session/entry.rs:715–723) and the reverse file-to-requests map. Use metadata length even for nonregular entries,
   supplied byte length for given files and zero on missing stat. Weight is max(length,1) saturating-multiplied by
   max(distinct selected bindings,1). Sort descending with source tie order and assign to least-loaded shards.
6. Build ScanLoad for each resident group and ScanTarget for each language and the unclaimed target with its bindings.
   Call share(ScanInputs { loads, bindings, targets, languages, paths, hosted }) once before the single file spread.
   Supply each RuleSource its input ordinal and bound tables. Build ordered GivenBase registries from actual host/layout
   records before share. Each nonempty homogeneous shard is a job even with one worker. Worker capacity bounds
   concurrent jobs and scratch.
   Use the shared frozen set at open; supply qualified BindingPlace values. Seed one handover per shard from the
   selected Programs::symbols(), actual absent_word and registered reader vocabularies, including closed-only work.
   Use candidate bytes already held; read cold files in their jobs. Evaluate each
   pending binding once. Overlay given entries before concrete corpus.observe_entry(path); lend sorted native evidence
   by callback. The physical collection bridge uses only the corpus. Accumulate every scan counter before inspecting
   status. Supply originating root, permission or metadata error independently of content, and each selected project
   population in ScanFile.project_tables including previsit reads_in_visit demand; receive(&mut handover) once after
   the shard's last scan.
7. For each closed group pass programs, original request, ClosedRule { binding, rule, rows }, selected files,
   independent inventory_files and hosted suppliers. Lend each held version until its final closed reader. Only
   Missing becomes Absent. Preserve source read failures and root refusal text. ProjectInputs carries root,
   authority, root_check, scope, inventory, given_inventory, observe and corpus. Run cross_file with the request list,
   effective bindings, original registered_work before pruning closed groups, shard handovers and live
   ClosedPopulations. Key populations by repository, scope, inventory and wanted relations;
   validate their dependency evidence. Restore closed answers to their original request slots.
8. Publish changed scopes once with kept_run.keep(call, changed); each adapter delegates to call.publish(changed).
The cached call
   uses its saved scope key for each slot. Only cached invokes the publication producer once to encode files
   and completed answers. Off drops the producer. For file lookup request a key only in a scope with files.
   The store merges updates under the native store-location lock (object lock for memory). On failure print
   `publish completed session: {e}` and return computed answers. Before replacement the old file survives;
   after replacement a failed directory sync leaves the new complete file visible with uncertain crash durability.
9. Decode answer rows through each answer's own words with a single guard per loop, including closed answers. Through
StoredRead take the trailing Number cells as line then column, (0,0) if unplaced.
   Restore request order and preserve unread, syntax skips, partials and refusal text. Use parallel decode chunks
   at 128 rules. Count only completed nonempty observation epochs and retain the session on owner worker zero.

Construct BindingRefusal, ProjectRefusal, PartialCause and AnswerText with From<String> at their owned text
boundaries. Borrow their exact display text through AsRef<str> when decoding the corresponding result.

At inventory propagate CorpusError Display without repeating its path. A listed size above u32::MAX is still an
input. Use native metadata length for schedule weights, never to skip content verification. Use all mode bits in
file keys; compare mode & 0o111 for equality grouping. Keep the earlier read refusal with its file and supply
the lazy missing-contribution probe for closed collection. An inventory-only or notes-only file can contribute.
Decode a one-byte tag with u8::from(reader.tag()?), encode with writer.tag(tag.into()); frame borrowed bytes via
field(bytes.into()). Record absent consulted paths separately and decline persistence on unstable evidence.
Select Common only for reusable canonical selections, Individual for irregular addressed files. Fill from the
actual supplier and local table. Carry the producing language and catalog or named relation on Provider errors,
preserve Answer text and the relation on Fill. Attribute PartialPlace::File to its supplied path and keep skipped
separately. For project work pass EveryRow or OnePerKey from the request. RequestNumber uses From/Into.
Give the cohort service the full configured scan capacity. Count each claimed job once, distinguishing admission,
delivery and file shards from scanned files. Preserve a spread-start refusal with SchedulerError Display in Execution;
callback panics unwind. On error drop temporary readers and preserve the session's ClosedPopulations for retries.

For each completed nonempty epoch add results.len to calls and append it to rounds. Add the sum of input rule counts
before admission to requests, including rules in refused requests. Count each failed result in refused and in its
reason. Set step_runs and nodes_made to the round deltas. Publish current distinct schedule program,
binding and source counts. Overwrite reads, parses (files), skipped, evaluated, productive, refused_files, empty,
certified, literal_positions, requirement_programs/bindings, visit_projects, reused_binding_entries, bulk_screen_files
and bound_proofs with current session totals; distinct_pairs is exact_inputs[0]. Count reused entries on binding reuse
and bulk files at bulk selection. Add OpenCounters once per open and ScanCounters once per file including late
refusals. Count visit_projects once per distinct successful layout. Publish RoundTally once and emit
`instruments.outcome(LintPoint::Lint.into(), EPOCH_COMPLETE)`. The lint types module includes constants.rs,
which defines its private EPOCH_COMPLETE with OutcomeName::literal(b"epoch_complete"). Post charged for decode_chunk
on owner after successful join (:755).
Post charged for decode before leaving at :818. Receipt and part failures (:739,744) discard staged deltas.
Delivery has no completed-call clone window. CheckSessionLineAdapter writes live, reason and epoch records with zero
legacy times.
Only Instruments aggregates elapsed phase and worker CPU deltas into clocks.

What the session keeps between calls (owner D4; mechanisms.md M19, fate KEEP), each as build 139's `Live` keeps it:

| # | Kept thing | Build 139 | Where it lives |
|---|---|---|---|
| 1 | completed open pairs | check_session.rs:518 | live session, keyed by environment, source version and binding |
| 2 | built project populations | replay/batch.rs:494-498, :700-707 | the live session: authority, scope, inventory, wanted relations and dependency proof |
| 3 | admissions per program and host schema | replay/batch.rs:266-273 | the live session, per rule and referenced host schema |
| 4 | interned host tables | sdk session/call_cache.rs:116-131 | the session |
| 5 | the selection memo and the compiled glob filters | call_cache.rs:168; session/entry.rs:302-311 | the session |
| 6 | the screens' requirement cache | `requirements` on `Program`, check_session.rs:63-65, :134-142 | the session, one `ScreenRequirements` beside each loaded `Programs` (ledger L85) |

The session keeps no `Screens` (build 139 clears its reader states every epoch, replay/batch.rs:554). It is keyed by
the use case's session number, taken at `new` from a process-wide counter (build 139's `NEXT_SESSION`, executor.rs:20),
and released by `Drop for LintUseCaseImpl` through `on_owner` (entry.rs:82-88). Whether releasing any of the six
between calls is better for Ryo's own cells is decided by a measurement after the move (levers.md).

Enter Rows with the injected kit before validation. Rows rejects a non-text root first. Ask QueryHeadingsPort for each
input in ordinal order before walking or reading
memory. Check the bundle with empty kind vocabularies, real named schemas, empty hosted and observation inputs;
retain JudgedQuery.headings. Return the first heading Message directly as RunError::Query, alone for one query and
``rule `{id}`: {reason}`` among several using its one-based input ordinal. Map later LintError inside rows with
RunError::from_lint and the original plurality. Both edges forward this typed result. Number rules from one. Use
disk(root) with empty overlay for Walked inventory and sizes, then resolve memory.budget() once
and build lint through the injected factory with that captured budget. Pass listed paths into lint, check size and
resident use and merge walk unreadables.
The closed guard compares resident_bytes() with that same budget. Propagate CrossFileError::MemoryRead(message) by
variant to
RunError::Io with Port::Corpus and the original memory reason. Keep over-budget and ordinary answer failures distinct.
Count every row,
retain the first limit, and union checked headings once in query order even for zero rows. Prefix rule for several
queries; append line and column and fill missing cells with Slot::Nothing.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 6: admission | One envelope of missing groups after replay and live reuse; count nonempty epochs only. | upgrades sections 2 and 3 |
| row 10: cache keys | Only cached scopes frame the complete inputs in step 2. Reuse the shared catalog framing and each physical version digest. Off produces no key or record. | `KeptCall::scope` |
| row 17: the Tastemaker check submits its calls in rounds (29.013 to 25.541 CPU-s) | `lint(Vec<LintRequest>)`, one envelope for missing groups, shared target preparation and one spread for pending shards | `LintUseCase::lint` |
| row 14: warm store, a full hit answered before preparation (Django rerun 62.0 to 32.1 ms) | step 2 reads the kept snapshot once and looks each scope up before `load`; on a full scope hit with cross-file rules, the cache replays cross-file answers (cache decision 3) | `KeptRunPort::lookup` before `LoadPort::load` |
| row 19: pair screen across the session (22.34 to 17.04 CPU-s) | share prepares screens once per target over the call's loads; across calls the session keeps each loaded `Programs` with its `ScreenRequirements` (M19, ledger L85) | execute's `open` (M14); `ScanInputs.loads`; the owner-thread session |
| rows 50, 51: file versions shared by inode and content; absence known from the read | one corpus value per (root, ordered effective files and permissions, entry evidence, completeness) per call; read each version once at first use and retain it for pending closed readers | `disk_corpus`, `given_corpus`, `CorpusPort::read` |
| row 55: literal include lists probe the sorted listing (52,833 probes replace 9,416,109 visits; 1.879 to 0.976 CPU-s) | `PathGlobsPort::select` over a sorted `&[FilePath]` in the globset adapter (build 139's `PathFilter`) | `PathGlobsPort` |
| row 52: teardown skipped; store 291 MB to 2.48 MB | `keep` before `lint` returns; nothing needs a destructor walk | REQ-LINT-3 |
| row 54: per-worker pool budget | `scan.open(&shared, WorkerShare(active), JobRules(..))` in each job, `active = min(workers, shards)` | the scan use case's injected store factory |
| rows 2, 53: the kept store's size | behind the cache; lint hands it findings per file, never plans or frontier columns | `KeptRunPort::keep` |
| row 13 | share the frozen set before spread; each job uses its qualified bindings | upgrades section 4 |

| Mechanism it must not change | Why |
|---|---|
| M19: the owner-thread session, its six kept things (section 7) | owner D4: no reuse between calls is dropped (rows 14, 19) |
| M48: one admission | no per-round reshaping or empty observation epoch |
| M14: shared prepared set | share prepares per target before workers open scratch |
| one pass, each file read once per call | rows 50, 51 and memory that follows the files worked on |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| Upgrades §§2–3 | fastapi zero files 2,934,340,297 Ir, empty epoch 19 ms | target 700,471,502 Ir and zero empty epoch; four Python start-ups improve beyond NF |
| Upgrades §§4–5 | ten-worker wall, CPU and heap on eight benches; fastapi observe_entry 693.3 M Ir | frozen set and Python one-worker CPU beyond NF, report remainder; hold TS/Rust ten-worker wall |
| Root check | 35,393,101,848 Ir | retain the 7.3% gain over control |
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
| `RowsUseCaseImpl::new` | `RowsPorts<E>`: kit, disk factory, headings port, budget-taking lint factory and `Arc<dyn MemoryPort>` (`Arc::new(sysinfo(budget, kit))`) | sdk (`query::run`), cli (`query run`), once per call |
| `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, instruments.clone())` | the scheduler, the worker count, the kit; generic, since `spread` is not object safe | the edges, into `LintPorts.spread` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or its factory (never a method argument), a scheduler, a clock, the cache, an adapter, validate | through `LintPorts` and `RowsPorts`; the thread-local session map and its session counter are build 139's mechanism (M19), reached only through the injected `SchedulerPort` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F1: `bench-hooks` feature, `print_measurement()`, `static MEASURED` | `SessionReportPort` with `RoundTally`; adapters `off(kit)` and `check_session_line(kit)` (writes `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live`, build 139's keys and order) |
| F3: the `ryo::node_counters` event emitted unconditionally | `node_counters_event(kit)` adapter (`RoundTally` carries `step_runs`, `nodes_made`) |
| F4: `CachePort::keeps()` / `CacheKeeping` branch; store selection | `KeptRunPort` with `off(kit)` and `cached(C, kit)` over the cache's `memory` or `file` store; lint opens after linking a nonempty runnable batch and publishes after successful open and never branches on the adapter, no mode value and no `keeps()` question (owner D4: "we've worked hard to avoid ... many paths and just hve a single one") |
| F6: main ordinary/service.rs:34 closed memory guard | `budget::factory::resident_memory(M, captured_budget, kit)` as project's `RuleBudget` (rows); `UnboundedBudget` (lint) |
| F7: the whole-call memo (`completed_calls`) | not built (decision 3); if it returns it is an injected port, never conditioned on `Corpus::Given` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `lint.lint` (`Lint`) | the batch; outcome `epoch_complete` once per completed nonempty epoch | in: requests; out: reports |
| `lint.rows` (`Rows`) | the `rows` call | in: queries; out: rows counted |
| `lint.rows.memory` (`Memory`) | memory checks before and after the run | no |
| `lint.lint.admit` (`Admit`) | step 1, admit one request; outcome `refused` | in: rules of the request |
| `lint.lint.admit_chunk` (`AdmitChunk`) | admission's parallel parameter typing (128 rules or more); build 139's `admission_workers_cpu` (session/entry.rs:614-623) | in: rules of the chunk |
| `lint.lint.register` (`Register`) | the closed route of request registration, exactly build 139's `register_query` closed branch (replay/batch.rs:313-365); outcome `charged` only at terminal registration; only charged time enters `clocks.project` beside `cross_file.cross_file` (ledger L86) | in: requests with closed rules |
| `lint.lint.globs` (`Globs`) | glob compile, memoised per distinct glob list | no |
| `lint.lint.kept` (`Kept`) | step 2, kept-scope read and lookup; outcomes `found`, `missing` | out: files that hit |
| `lint.lint.load` (`Load`) | step 3, one envelope for mixed host schemas; outcome `refused`; build 139's `clocks.prepare` (replay/batch.rs:221-235) | in: distinct rules; out: programs |
| `lint.lint.route` (`Route`) | step 5, number versions and shard by length times distinct bindings, both at least one, saturating | in: file versions; out: shards |
| `lint.lint.job` (`Job`) | step 6, one worker job | in: files; out: answer rows kept |
| `lint.lint.versions` (`Versions`) | grouped lookup including early continues | versions in and out |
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
| 4 | What one call keeps for the next (owner D4) | A cache is always handed in and there is ONE path: lint calls `KeptRunPort::lookup` and `keep` for the linked runnable subset (keep only after open succeeds) and never branches on the adapter (`off(kit)`, `cached(memory, kit)`, `cached(file, kit)`); no reuse between calls is dropped: the six kept things of section 7 move as build 139's `Live` holds them, open pairs in the live session, replay records scoped in the store, the other retained values in the thread-local session on the owner thread (M19), nothing of it public. Parts (1) to (4) are the PM's application: which store each caller passes; the five (six with L85) kept things; releasing any of them decided by a measurement on Ryo's cells after the move (levers.md); no gate line waives a Tastemaker cell. | Accepted | owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've worked hard to avoid ... many paths and just hve a single one"; part (2) is the code's way |
| 5 | Contracts lint no longer calls | `OpenUseCase` folds into lint, `RowSinkPort` goes to the command line, `FindingCoordinates` to domain/tree (`ryo_tree::Locate`). | Accepted | each goes to its one user |
| 6 | Warm reruns | Django warm rerun and one edit are gate lines against build 139's own figures, re-measured in the same window; if slower, the sheets change, not the bar. | Measured | the cache replays cross-file answers |
| 7 | Generic ports or `Arc<dyn>` for scan, receive and cross-file | One environment `LintUseCaseImpl<E: LintEnv>` (form B); every other collaborator is `Arc<dyn ..Port>`. | Settled | a `dyn` per cell read costs about +0.7% on dagster; perf row 39 (16.29 to 13.93 CPU-s) rests on static reads |
| 8 | Main's per-call work counts, rows per feature, cross-file hand-overs and project dependencies, filled by nothing at build 139 | Drop all four; the code behind them stays behind. | Accepted | a field nothing fills is hollow |
| 9 | The report names `rows`, `columns` and `Slot` | Kept: they are lint's report words for what users see, not a memory layout; checklist B5 is about storage. | Accepted | the SDK's surface stays as the owner fixed it |
| 10 | Admission groups | One envelope of missing groups, identified by load and referenced schema. | Accepted | programs decision 6; owner D7, upgrades sections 2–4 |
| 11 | How the owner-thread session is keyed and released | By a session number each `LintUseCaseImpl` takes at `new` from a process-wide counter; released by `Drop for LintUseCaseImpl` through `SchedulerPort::on_owner`; `LintUseCaseImpl<E: LintEnv>` and `RowsUseCaseImpl<E: LintEnv>` carry the bound so the `Drop` can be written. | Made | a reading of the code: build 139's `NEXT_SESSION` (executor.rs:19-20) and `impl Drop for Linter` (entry.rs:82-88); the bound is the compiler's (fit.rs `closes`) |
| 12 | What a store failure does to a call | `KeptRunPort::lookup` answers `Result<Box<dyn KeptCall + '_>, CacheError>`: a store that cannot be read refuses the request with `Execution` and the store's text; `keep` is infallible: the `cached` adapter writes a failed keep to standard error and the answers stand. | Made | a reading of the code: build 139 refuses each runnable request reaching open when its store cannot be opened (session/entry.rs:51-53, :297) and only prints a failed publish (:58, :113-115); ledger L79, requests/lint.md R-LINT-1 |
| 13 | Which bytes outlive a worker job | Keep candidates through whole proof, then lend retained versions until the final pending closed reader. Release other versions after their last use. | Made | a reading of the code: check_session.rs:841-847, replay/batch.rs:553-554 (ledger L44) |
| 14 | Where `query run`'s failures and their wording live | `RunError` (7 variants, `#[non_exhaustive]`) with `from_lint` and `QueryPlurality` move here from the SDK, so rows maps errors once and both edges forward its result. | Made | structure: build 139's `error`/`among` (sdk query/run/schemas.rs:39-69) moved whole (ledger L54) |
| 15 | What a lint load checks (owner D3) | A lint load only lowers each rule; the full typed checks run only for a rule lowering already refused, to word its message through `RefusalPort`; a rule with a typed fault that lowers still runs. | Made | the code's way: build 139's `rule_error` -> `validate` (session/entry.rs:173-203); owner decision D3: "3. not following" |
| 16 | Speed upgrades | Build once with one admission, shared frozen targets and overlay-first physical lookup. | Accepted | Owner D7: "because we had many forks of perf gians we want the best of all"; "i thought we were aligning on moving the speed upgrades in right off the bat". |
| 17 | Where do tests and benches obtain collaborators? | Implement imported traits locally for every test, compile probe and benchmark. Use local recording or no-op instruments and a local CachePort. Test each implementation directly in its own private tests, and run the checks crate of each contract lint implements (5.5). | Accepted | Owner D8: "crates should be self contained"; "you can just mock the fixutr". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The tracing target `"ryo::node_counters"` (`run` with `runs`, `nodes`) is a string contract with the benchmark's evidence reader that no type holds | this crate, benchmarks | named on both pages; no compile-time check |
| Frozen set | execute, lint | TS/Rust speed and closed rules under the frozen set are unmeasured; layered words and shared constants are outside section 4.3. |
| Django warm rerun: the drafted cache measured 87 ms against build 139's 85.8 ms | outbound/cache, this crate | inside the noise floor; confirmed at the gate (decision 6) |
| Start-up remainder | lint, programs | Measure remaining 103 ms typing; TS/Rust causes unsplit. Per-rule split retained; no shared plan across module catalogs. |
| Physical observations | lint, corpus | Measure remaining fastapi instructions; dotted-path provider memo across files is unsettled. |
| The cost of file digests and record writing on the keeping path (one path, owner D4) | this crate, levers.md | measured on Ryo's cells after the move (perf row 10) |
