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
has no implementor; the crate puts that code behind the trait with its mechanism unchanged.

## 2. Scope

| In | Out |
|---|---|
| admitting each request: root, language, host relations, parameters | parsing, lowering, binding or freezing rules (domain/programs, called once per call) |
| asking the kept run first, then one load of every remaining rule per call | deciding which programs can answer a file (application/screen; execute prepares the screens per worker) |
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
| load | programs' `Load::load`: every rule of the call parsed, lowered and bound into one `LoadedRules`. |
| kept run | what the cache keeps between runs, behind `KeptRunPort` (`off()` or `cached(C)`). |
| session report | the measurement lines build 139 printed after a round, behind `SessionReportPort`. |
| shard | a group of file versions one worker job reads, sized by file size times requests. |
| worker share | the job's active workers, `min(workers, shards)`, which sizes each worker's store. |
| owner-thread session | the last prepared `Programs` and glob matchers, kept in a thread-local session reached on the pool's owner thread (mechanisms.md M19). |
| environment | `LintEnv`: one trait naming the scan, receive, cross-file and spread use cases and the kit (PATTERN.md rule 3, form B). |
| the kit | the injected measuring adapter `E::Instruments: Instruments`; `InstrumentsOff` in the product. |
| M14, M19, M48, M8 | mechanisms in mechanisms.md: screens per worker, the owner-thread session, two admissions, the frozen prepared set (later). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, ryoql, plan, programs, screen, execute, project, language, corpus, cache, scheduler, measure | globset, sysinfo, thiserror | edges/sdk (`Linter::lint`, `query::run`), edges/cli (`query run`) | call |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_lint::inbound::use_cases::lint::interface
pub trait LintUseCase: Send + Sync {
    fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
}
// ryo_lint::inbound::use_cases::rows::interface
pub trait RowsUseCase: Send + Sync {
    fn rows(&self, request: RunRequest) -> Result<RunReport, LintError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
pub trait MemoryPort: Send + Sync {
    fn budget(&self) -> Result<MemoryBytes, MemoryError>;
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError>;
}
pub trait SessionReportPort: Send + Sync { fn round(&self, tally: &RoundTally); }
pub trait KeptRunPort: Send + Sync {
    fn lookup(&self, inputs: &ScopeInputs) -> ryo_cache::ScopeLookup<'_>;
    fn keep(&self, round: KeptRound);
}
pub trait RefusalPort: Send + Sync {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> Refusal;
}
pub enum Refusal { Spanned(ryo_ryoql::RefusedQuery), Unspanned }
pub trait LoadPort: Send + Sync {
    fn load(&self, request: ryo_programs::LoadRequest<'_>) -> ryo_programs::LoadedRules;
}
pub trait PathGlobsPort: Send + Sync {
    fn compile(&self, globs: &[Glob]) -> Result<PathGlobs, PathGlobsError>;
    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError>;
    fn select(&self, paths: &[FilePath], include: &[&PathGlobs], exclude: &PathGlobs, out: &mut Vec<ListedNumber>);
}
// Implemented privately: ryo_language::FileProject (the repository view over the corpus value) and
// ryo_execute::HostTables (RequestHosts, one per request over its HostRelations).
```

### 5.3 Factories (how an edge builds it)

```rust
pub trait LintEnv: Send + Sync {
    type Scan: ScanUseCase;
    type Receive: ReceiveUseCase<<Self::Scan as ScanWorkers>::Store>;
    type CrossFile: CrossFileUseCase<Store = <Self::Scan as ScanWorkers>::Store>;
    type Spread: SpreadUseCase;
    type Instruments: Instruments;
}
pub struct LintPorts<E: LintEnv> {
    pub languages: Arc<dyn LanguagePort>,
    pub load: Arc<dyn LoadPort>,
    pub population: Arc<dyn ProjectPopulationUseCase<<E::Scan as ScanWorkers>::Store>>,
    pub scan: E::Scan, pub receive: E::Receive, pub cross_file: E::CrossFile,
    pub disk_corpus: Box<dyn Fn(&RootPath, Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>,
    pub given_corpus: Box<dyn Fn(Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>,
    pub globs: Arc<dyn PathGlobsPort>,
    pub kept_run: Arc<dyn KeptRunPort>,
    pub session_report: Arc<dyn SessionReportPort>,
    pub refusal: Arc<dyn RefusalPort>,
    pub scheduler: Arc<dyn SchedulerPort>,
    pub spread: E::Spread, pub workers: WorkerCount, pub instruments: E::Instruments,
}
impl<E: LintEnv> LintUseCaseImpl<E> { pub fn new(ports: LintPorts<E>) -> Self; }
pub struct RowsPorts<E: LintEnv> { pub lint: LintPorts<E>, pub memory: Arc<dyn MemoryPort> }
impl<E: LintEnv> RowsUseCaseImpl<E> { pub fn new(ports: RowsPorts<E>) -> Self; }

// ryo_lint::outbound::*::factory
pub fn memory::factory::sysinfo(budget: MemoryBudget) -> impl MemoryPort;
pub fn session_report::factory::off() -> impl SessionReportPort;
pub fn session_report::factory::check_session_line() -> CheckSessionLineAdapter;   // write(&self, &mut dyn Write)
pub fn session_report::factory::node_counters_event() -> impl SessionReportPort;
pub fn kept_run::factory::off() -> impl KeptRunPort;
pub fn kept_run::factory::cached<C: ryo_cache::outbound::cache::interface::CachePort + 'static>(cache: C) -> impl KeptRunPort;
pub fn budget::factory::resident_memory<M: MemoryPort + 'static>(memory: M) -> impl RuleBudget;
pub fn load::factory::programs<L: ryo_programs::Load + 'static>(load: L) -> impl LoadPort;
pub fn path_globs::factory::globset() -> impl PathGlobsPort;
```

### 5.4 Key types

```rust
pub struct LintRequest {
    pub source_language: SourceLanguage, pub root: PathBuf, pub project_search_scope: ProjectSearchScope,
    pub rules: BTreeMap<RuleId, Rule>, pub files: Vec<Glob>, pub hosted: Vec<HostRelation>,
    pub corpus: Corpus, pub beside: Vec<CaseSource>,
}
pub struct Rule {
    pub observations: Vec<ObservationBinding>, pub query: RyoQlQuery, pub applicability: RuleApplicability,
    pub parameters: BTreeMap<ParameterName, ParameterValue>, pub include: Vec<Glob>, pub exclude: Vec<Glob>,
}
pub enum Corpus { Given(Vec<CaseSource>), Disk(ryo_corpus::CorpusListing) }
pub struct RunRequest { pub root: PathBuf, pub queries: Vec<RyoQlQuery>, pub limit: RowLimit }  // RowLimit::DEFAULT is 20
pub struct LintReport { pub findings: Vec<Finding>, pub unread: Vec<Unread>, pub unknowns: Vec<Unknown>, pub skipped: Vec<Skipped> }
pub struct Finding { pub rule: RuleId, pub subject: Slot, pub key: FindingKey, pub place: Place, pub columns: Vec<FindingColumn> }
pub struct RunReport { pub columns: Vec<Heading>, pub rows: Vec<Row>, pub unread: Vec<Unread>, pub total: RowCount, pub shown: RowCount }
pub enum LintError {
    DuplicateHostRelation { .. }, Execution { .. }, HostCellKind { .. }, HostRowWidth { .. },
    Io { what: Port, reason: ReadFailure }, MemoryBudgetExceeded { used: MemoryBytes, budget: MemoryBytes, plans: Vec<RuleId> },
    MissingParameter { id: RuleId }, ObservationBindings { .. }, ObservationExecution { .. }, PathNotText { .. },
    ProjectPath { .. }, Provider { provider: LanguageName, code: ProviderFault }, Rule { id: RuleId, error: RefusedQuery },
    SourceLanguage { .. }, TooLarge { size: FileSize, budget: FileSize }, Unrunnable { id: RuleId, reason: Message },
}
pub enum Port { Corpus, Language, Memory, Scheduler, Store }
pub enum MemoryBudget { Bytes(NonZeroU64), Machine }
pub enum LintPoint { Lint, Rows, Memory, Admit, AdmitChunk, Globs, Kept, Load, Route, Job, Read, HostTables,
                     CrossFile, Keep, Decode, DecodeChunk }   // From<LintPoint> for PointName
// A glob is made only through `TryFrom<GlobSchema> for Glob`, in src/outbound/path_globs/schemas.rs.
pub struct Glob;  pub struct GlobSchema(pub Box<str>);  pub struct PathGlobs;  pub struct ListedNumber(pub u32);
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LINT-1 | `lint` MUST answer N results for N requests, in request order; a refused request MUST get its own error while the others still answer. | contract test (3 cases); main's 19 use-case tests restated |
| REQ-LINT-2 | A call MUST make one load of every request's rules and spread the files over the workers once, however many requests there are; each worker prepares the screens once per language. | seam tests: one load per call for N requests; one screen per language |
| REQ-LINT-3 | The kept run MUST be asked first: a request whose files and rules are all kept is answered without loading or running; whatever the cache keeps MUST be on disk before `lint` returns. | seam test: a full hit calls neither load nor scan |
| REQ-LINT-4 | Each file MUST be read once per pass, inside its worker job, and a call makes one pass; no bytes are held between steps; each worker's store is opened by the scan use case from its injected factory (`scan.open(&shared, share)`), and lint never holds or passes a store. | whole-path allocation test; files shared by requests with different host rows |
| REQ-LINT-5 | What one call keeps for the next MUST be lint's own: the last prepared rules and glob matchers in the thread-local session reached on the owner thread (M19), nothing of it public; a call made from inside another scheduler job MUST NOT deadlock. | nested call at 1, 2 and 10 workers |
| REQ-LINT-6 | Rules in `rows` and in every request MUST be numbered by their query's place, from 1. | test; an edge words a refused rule by that number |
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
    Given two requests that share a rule text
    When lint is called
    Then LoadPort::load is called once with every rule of the call
    And the files are spread over the workers once

  Scenario: a full hit from the kept run
    Given a request whose files and rules are all kept
    When lint is called
    Then the answer comes from KeptRunPort::lookup
    And neither the load nor the scan is called

  Scenario: kept before return
    Given a kept run that keeps
    When lint returns
    Then KeptRunPort::keep has been called with the round

  Scenario: a refused rule
    Given a rule whose query the load refuses past MissingParameter and the kind check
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
```

How one `lint` call runs (sheet 5b, steps 1 to 9):

1. Admit each request: root, language, host relations, parameters (typed in parallel at 128 rules or more).
2. Read the kept snapshot once and look each request's scope up before any load; a full hit with replayable rules
   calls neither `load` nor `scan`.
3. Make one `LoadRequest` from every remaining rule of the call and call `LoadPort::load` once.
4. Compile each distinct glob list once (memoised) and select each request's files.
5. Number the file versions, find the enabled rules, and shard by file size times requests.
6. Call `scan.share(inputs)` once, then spread the shards: per job `scan.open(&shared, share)` with the job's active
   workers, per file `CorpusPort::read`, `scan.scan(..)` and `receive.receive(handover, &mut scratch)`; the job closes
   its store inside the job.
7. Hand each request's population as `RequestProject::Read(&population)` and run `cross_file` once.
8. Write the kept records and call `KeptRunPort::keep` before returning.
9. Decode each request's answer rows into findings (in parallel chunks at 128 rules or more), in request order.

How one `rows` call runs: `RowsUseCaseImpl::new` builds the inner `LintUseCaseImpl::new(ports.lint)`; each query text
becomes a rule numbered "1", "2", ..; the run is a walked lint with no kept run; the memory port is crossed twice,
before the first file is read and after; every row is counted (`total`) and the first `limit` are kept and decoded
(`shown`); `RunReport` is `#[non_exhaustive]`. A refused rule is worded by the edges, which implement `RefusalPort`
privately over their validate use case (`SdkRefusal`, `CliRefusal`), in build 139's `rule_error` order (SDK
`session/entry.rs:200`). `Place` is domain/tree's `ryo_tree::Place` (`At { line, column }`, `Missing`), re-exported.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 6: three drivers joined (a loss today: fastapi 0.941 to 1.702 CPU-s, start-up 73.6 to 295.5 ms) | one `LoadRequest` from every request of the call, `load` called once; execute admits nothing | `LoadPort::load` once per call |
| row 10: keys only when the cache keeps (+600 M instructions today; 205 whole calls reused cold) | keys made only when the kept run keeps, one field per distinct rule text per call, a file's key once per file version per call; the whole-call memo is not carried (decision 3) | `KeptRunPort` (`off()` makes no key and no read) |
| row 17: the Tastemaker check submits its calls in rounds (29.013 to 25.541 CPU-s) | `lint(Vec<LintRequest>)`, one load, one screen preparation and one spread per call | `LintUseCase::lint` |
| row 14: warm store, a full hit answered before preparation (Django rerun 62.0 to 32.1 ms) | step 2 reads the kept snapshot once and looks each scope up before `load`; on a full scope hit with cross-file rules, the cache replays cross-file answers (cache decision 3) | `KeptRunPort::lookup` before `LoadPort::load` |
| row 19: pair screen across the session (22.34 to 17.04 CPU-s) | each worker prepares the screens once per language over the call's one `Programs`; across calls the session keeps the last `Programs` (M19) | execute's `open` (M14); the owner-thread session |
| rows 50, 51: file versions shared by inode and content; absence known from the read | one corpus value per (root, given files) per call; each distinct file version read once per call inside the worker job | `disk_corpus`, `given_corpus`, `CorpusPort::read` |
| row 55: literal include lists probe the sorted listing (52,833 probes replace 9,416,109 visits; 1.879 to 0.976 CPU-s) | `PathGlobsPort::select` over a sorted `&[FilePath]` in the globset adapter (build 139's `PathFilter`) | `PathGlobsPort` |
| row 52: teardown skipped; store 291 MB to 2.48 MB | `keep` before `lint` returns; nothing needs a destructor walk | REQ-LINT-3 |
| row 54: per-worker pool budget | `scan.open(&shared, WorkerShare(active))` in each job, `active = min(workers, shards)` | the scan use case's injected store factory |
| rows 2, 53: the kept store's size | behind the cache; lint hands it findings per file, never plans or frontier columns | `KeptRunPort::keep` |
| row 13 (later, M8): one frozen prepared set for every worker | not built; every job gets the same `&Programs` through `ScanWorkers::open` | the ten-worker cells are reported OWED |

| Mechanism it must not change | Why |
|---|---|
| M19: the owner-thread session | keeps the last prepared rules across calls (row 19) |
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
| `LintUseCaseImpl::new` | `LintPorts<E>`: `LanguagePort`, `LoadPort`, `ProjectPopulationUseCase`, `E::Scan`, `E::Receive`, `E::CrossFile`, the two corpus factories (`CorpusPort`), `PathGlobsPort`, `KeptRunPort`, `SessionReportPort`, `RefusalPort`, `SchedulerPort`, `E::Spread`, `WorkerCount`, `E::Instruments` | sdk, cli |
| `RowsUseCaseImpl::new` | `RowsPorts<E>`: `LintPorts<E>` and `Arc<dyn MemoryPort>` (`Arc::new(sysinfo(budget))`) | sdk (`query::run`), cli (`query run`), once per call |
| `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, instruments.clone())` | the scheduler, the worker count, the kit; generic, since `spread` is not object safe | the edges, into `LintPorts.spread` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or its factory (never a method argument), a scheduler, a clock, the cache, an adapter, validate | through `LintPorts` and `RowsPorts` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F1: `bench-hooks` feature, `print_measurement()`, `static MEASURED` | `SessionReportPort` with `RoundTally`; adapters `off()` and `check_session_line()` (writes `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live`, build 139's keys and order) |
| F3: the `ryo::node_counters` event emitted unconditionally | `node_counters_event()` adapter (`RoundTally` carries `step_runs`, `nodes_made`) |
| F4: `CachePort::keeps()` / `CacheKeeping` branch | `KeptRunPort` with `off()` and `cached(C)`; lint calls both methods on every call |
| F6: the cross-file budget closure in `CrossFileRun` | `budget::factory::resident_memory(M)` as project's `RuleBudget` (rows); `UnboundedBudget` (lint) |
| F7: the whole-call memo (`completed_calls`) | not built (decision 3); if it returns it is an injected port, never conditioned on `Corpus::Given` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `lint.lint` (`Lint`) | the `lint` call, steps 1 to 9 | in: requests; out: reports |
| `lint.rows` (`Rows`) | the `rows` call | in: queries; out: rows counted |
| `lint.rows.memory` (`Memory`) | memory checks before and after the run | no |
| `lint.lint.admit` (`Admit`) | step 1, admit one request; outcome `refused` | in: rules of the request |
| `lint.lint.admit_chunk` (`AdmitChunk`) | admission's parallel parameter typing (128 rules or more) | in: rules of the chunk |
| `lint.lint.globs` (`Globs`) | glob compile, memoised per distinct glob list | no |
| `lint.lint.kept` (`Kept`) | step 2, kept-scope read and lookup; outcomes `found`, `missing` | out: files that hit |
| `lint.lint.load` (`Load`) | step 3, one load of every remaining rule; outcome `refused` | in: distinct rules; out: programs |
| `lint.lint.route` (`Route`) | step 5, number versions and shard by size times requests | in: file versions; out: shards |
| `lint.lint.job` (`Job`) | step 6, one worker job | in: files; out: answer rows kept |
| `lint.lint.read` (`Read`) | one file's read inside the job (per step) | no |
| `lint.lint.host_tables` (`HostTables`) | a request's host tables, once per job | out: host rows |
| `lint.lint.cross_file` (`CrossFile`) | step 7, the cross-file run | in: requests with cross-file rules |
| `lint.lint.keep` (`Keep`) | step 8, write kept records and keep | out: records written |
| `lint.lint.decode` (`Decode`) | step 9, one request's answer rows into findings | in: answer rows; out: findings |
| `lint.lint.decode_chunk` (`DecodeChunk`) | one parallel decode chunk (128 rules or more) | in: answer rows; out: findings |

Places with deliberately no point: one path tested against a compiled glob set (per element); one record's lookup inside
step 2 (per element); one host row and one host cell written (per row); one answer row decoded (per row).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Request words (rule id, path, parameter name, language name) are defined twice, in the SDK and in their owner | One definition each, in its owner; lint keeps only lint's own words (`RuleId` in plan gains the SDK's non-blank check). | Accepted | one definition per concept |
| 2 | `query run` needs the same run as lint but prints a table | `rows` is its own use case, `RowsUseCase`, returning the finished table; the memory port is given at `new`. | Accepted | the SDK's `Linter` still shows only `new` and `lint` |
| 3 | The whole-call memo (a second cache whose hashing cost about 600 million instructions to reuse 205 of 46,831 calls) | Dropped; the Tastemaker check at one and ten workers is held to its floor. | Made | its cost exceeds its reuse |
| 4 | What one call keeps for the next | Kept answers live in the cache; the last `Programs` and glob matchers sit in a thread-local session on the owner thread (M19), nothing of it public. | Accepted | build 139's mechanism, moved; a lock without the owner thread is a later perf iteration |
| 5 | Contracts lint no longer calls | `OpenUseCase` folds into lint, `RowSinkPort` goes to the command line, `FindingCoordinates` to domain/tree (`ryo_tree::Locate`). | Accepted | each goes to its one user |
| 6 | Warm reruns | Django warm rerun and one edit are gate lines against build 139's own figures, re-measured in the same window; if slower, the sheets change, not the bar. | Measured | the cache replays cross-file answers |
| 7 | Generic ports or `Arc<dyn>` for scan, receive and cross-file | One environment `LintUseCaseImpl<E: LintEnv>` (form B); every other collaborator is `Arc<dyn ..Port>`. | Settled | a `dyn` per cell read costs about +0.7% on dagster; perf row 39 (16.29 to 13.93 CPU-s) rests on static reads |
| 8 | Main's per-call work counts, rows per feature, cross-file hand-overs and project dependencies, filled by nothing at build 139 | Drop all four; the code behind them stays behind. | Accepted | a field nothing fills is hollow |
| 9 | The report names `rows`, `columns` and `Slot` | Kept: they are lint's report words for what users see, not a memory layout; checklist B5 is about storage. | Accepted | the SDK's surface stays as the owner fixed it |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The tracing target `"ryo::node_counters"` (`run` with `runs`, `nodes`) is a string contract with the benchmark's evidence reader that no type holds | this crate, benchmarks | named on both pages; no compile-time check |
| The frozen prepared set (row 13, M8) | a later perf iteration | the ten-worker cells are reported OWED at the gate |
| Django warm rerun: the drafted cache measured 87 ms against build 139's 85.8 ms | outbound/cache, this crate | inside the noise floor; confirmed at the gate (decision 6) |
