# engine: Technical Requirements

Pure in-memory `domain-adapter@0.2.0` query execution VM (`crates/ryo/crates/engine`, package `idiomatic-sh-ryo-engine`, library `ryo_engine`) unifying file screening (`screen`), per-file scanning (`scan`), and cross-file evaluation (`cross_file`) with zero `ryo_corpus` and zero `ryo_scheduler` dependencies.

## Engine crate directory structure

```text
crates/ryo/crates/engine/
├── Cargo.toml                                # idiomatic-sh-ryo-engine (lib ryo_engine); zero features
├── LICENSE                                   # workspace license
├── README.md                                 # crate-level overview for docs
├── benches/
│   ├── performance.rs                        # 4-corpus replay matrix + Divan growth runner
│   ├── performance/                          # corpus, programs, screening, walk replay helpers
│   ├── suites.rs                             # screen, scan, cross_file replay & growth suites
│   └── suites/{screen,scan,cross_file}.rs    # per-domain ReplayCase + Divan benchmarks
├── src/
│   ├── lib.rs                                # pub mod {cross_file,scan,screen} + flat public facade re-exports
│   ├── screen.rs                             # file screening domain root
│   ├── screen/
│   │   ├── constants.rs                      # screen.* PointName, CountName, OutcomeName literals
│   │   ├── interface.rs                      # Screen, ScreenFile
│   │   ├── service.rs                        # ScreenEnv, ScreenParts, ScreenService, Screens inherent methods
│   │   ├── types.rs                          # Screens, ScreenScratch, Verdict, NodeSet, ScreenLanguage, ...
│   │   └── concepts/                         # clauses, compact*, compile, cost, evaluate, exact, patterns*, probe*, roots*
│   ├── scan.rs                               # per-file scanning domain root
│   ├── scan/
│   │   ├── constants.rs                      # execute.* PointName, CountName, OutcomeName, diagnostic literals
│   │   ├── errors.rs                         # ScanError, FileRefusal, ProviderFault, BindingRefusal, PartialCause, ProjectRefusal
│   │   ├── interface.rs                      # Scan, ScanWorkers, WorkerState, CrossFileSink
│   │   ├── service.rs                        # ScanEnv, ScanParts, ScanService, WorkerFile::visit_with
│   │   ├── types.rs                          # ScanInputs, ScanFile, ScanBinding, FileRead, FileBytes, ...
│   │   └── concepts/                         # answers, completeness, crossing_origins, evaluation*, fact_access,
│   │                                         # file_inputs, file_lend, file_relations, file_visit, outcomes,
│   │                                         # rule_dispatch*, rule_eval*, screening_pass, upfront_fill*
│   ├── cross_file.rs                         # cross-file evaluation domain root
│   └── cross_file/
│       ├── constants.rs                      # cross_file.* PointName, CountName, outcome wire names, limits
│       ├── errors.rs                         # CrossFileError
│       ├── interface.rs                      # CrossFile
│       ├── service.rs                        # CrossFileEnv, CrossFileParts, CrossFileService
│       ├── types.rs                          # CrossFileRun, CrossFileRequest, CrossFileAnswers, ProjectInputs, ...
│       └── concepts/                         # budget, carry, evaluate, framing, joined, last_reader, missing,
│                                             # population, project_collect, readiness, repeats, spread
└── tests/
    ├── contracts.rs                          # public contract integration suite (screen, scan, cross_file)
    ├── allocations.rs                        # DHAT steady-state allocation suite (screen, scan, cross_file)
    ├── fixtures/engine/{dagster,django,ruff,vscode}/{case.toml,capture.bin}
    ├── suites/{screen,scan,cross_file}/{contract,allocations}.rs
    └── support/                              # crate-private doubles (tables/, recorder, fakes, builders)
```

`*` marks `pub(crate)` internal concept modules (`screen::concepts::{compact,patterns,probe,roots}`, `scan::concepts::{evaluation,rule_dispatch,rule_eval,upfront_fill}`). All private unit tests live beside their owning modules (`*_test.rs`).

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| `claude/ryo-tree-engine` | Unified `idiomatic-sh-ryo-engine` (`domain-adapter@0.2.0`) build, B1–B7 soundness review fixes, and unified contract | open |

## 1. Purpose

`crates/ryo/crates/engine` (`idiomatic-sh-ryo-engine`, library `ryo_engine`) is Ryo's pure in-memory query execution VM. It merges the three tightly coupled execution domains — owner-side screen preparation and two-pass file screening (`screen`), per-file relation filling, evaluation, answer publication, and cross-file carry (`scan`), and handover joining, project population management, repeat memoization, and sharded cross-file evaluation (`cross_file`) — into one `domain-adapter@0.2.0` package on the `edges -> workflows -> engine -> languages -> kernel` ring hierarchy. Keeping all three pure in-memory VM phases in one crate removes artificial inter-phase serialization, eliminates runtime dependencies on filesystem corpus adapters (`ryo_corpus`) and thread-pool schedulers (`ryo_scheduler`), and gives `workflows` and `edges` one clean execution boundary.

## 2. Scope

| In | Out |
|---|---|
| `screen`: owner-side `prepare_screens` (shared `Screens` per compatible load and target), two-pass per-file `contents` and `checks`, witness compilation/pricing (`Price`), exact-certificate proofs (`ExactCandidate`), and 4096-slot per-worker tagged pattern cache | Operator semantics and execution kernels (`crates/ryo/crates/kernel/operators`) |
| `scan`: `share` / `open` / `close` worker lifecycle, per-file demand resolution, two-pass `ScreeningPass`, lazy/up-front whole-relation filling, host/project table binding, `restrict_uncertain`, typed `AnswerTable::publish` with per-group `AnswerWords`, and streaming carry through `CrossFileSink` | Table storage layout, column pooling, packed block encoding (`crates/ryo/crates/kernel/table/adapters/store`, behind `ryo_table::Tables`) |
| `cross_file`: pre-scan `project_population` (`ProjectPopulation: ProjectTables`), shard handover suffix finalization (`receive`), deterministic `join_handovers`, bounded `ClosedPopulations` cache, last-reader carried-table release, repeat memoization, `RuleBudget` checks, and `CrossFileSpread` sharding | Disk/corpus reads, root checks, and physical path observation (`workflows` / corpus adapter behind `FileProject`, `FileRead`, `MissingContribution`, and `ProjectRoot`) |
| Pure in-memory measurement through injected `instrumentation::Instruments` across all `screen.*`, `execute.*`, and `cross_file.*` points | Thread pools and OS thread spawning (injected via `CrossFileSpread` from `workflows`/`edges`; `SerialSpread` is the in-crate single-thread policy) |
| Local `contracts`, DHAT `allocations`, and 4-corpus `benches/performance` verification suites | Concrete language parsers (`crates/ryo/crates/languages/*`, behind `ryo_language`) and profiling backends (`tools/perf`, behind `instrumentation::Instruments`) |

## 3. Definitions

| Term | Meaning |
|---|---|
| `Screens` | Immutable, `Send + Sync` prepared witness program, flat content clauses, `asked_first` relations, and extra tree needs shared across all workers for one `(load, target)` group. |
| `Verdict` | Per-binding screening outcome on a file: `Skip`, `Run`, `Absent`, `ExactCandidate`, or `DeferredEmpty`. |
| `FrozenScan` | Immutable `Sync` call preparation built once by `ScanWorkers::share` and borrowed by every worker's `ScanScratch`. |
| `ScanScratch` | Per-worker mutable state created by `ScanWorkers::open` and released on the opening thread by `WorkerState::close`. |
| `AnswerWords` | Per-group / per-shard shared symbol and path table (`Arc<RwLock<...>>`) attached to each `RuleAnswer::Rows` for lock-amortized decoding via `AnswerWords::read`. |
| `IncompleteRead` | Plan-node input and scope (`Repository` or `File(FileId)`) fed to `restrict_uncertain` so partial inputs never produce unsound group/antijoin/difference/as-of results. |
| `Handover` / `FileHandover` | Worker-local packed cross-file intake (`FileHandover: CrossFileSink<S>`) finalized by `CrossFile::receive` and merged deterministically by `join_handovers`. |
| `ProjectPopulation` | Pre-scan packed per-file project layout (`ProjectTables`) returned by `CrossFile::project_population`; `per_file(rule)` decides `PerFile` vs `WholeProject`. |
| `ClosedPopulations` | Coordinator-retained LRU cache of closed project populations, bounded to `CLOSED_POPULATION_LIMIT` (64 entries), promoting hits to MRU while active `cross_file` calls retain their own in-flight populations directly so evictions never drop an entry needed by the current run. |
| `Instruments` | Injected `instrumentation::Instruments` trait; product/gate compositions pass `instrumentation::Off` (zero overhead). |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| `idiomatic-instrumentation`, `idiomatic-sh-ryo-symbols`, `idiomatic-sh-ryo-table`, `idiomatic-sh-ryo-tree`, `idiomatic-sh-ryo-relations`, `idiomatic-sh-ryo-operators`, `idiomatic-sh-ryo-plan`, `idiomatic-sh-ryo-programs`, `idiomatic-sh-ryo-language` | Runtime: `hashbrown`, `regex`, `rustc-hash`, `thiserror`. Dev-only: `bumpalo`, `dhat`, `divan`, `idiomatic-sh-ryo-replay` (with an in-crate test-only `Tables` / `PackTables` store in `tests/support/tables/` — zero `ryo_store` dependency anywhere). | `workflows` (lint, query) and `edges` (SDK, CLI composition roots) | `prepare_screens`/`share`: call × compatible `(load, target)`; `open`/`close`/`receive`: worker/shard; `contents`/`checks`/`scan`: file; `project_population`/`cross_file`: call |

Zero `ryo_corpus`, zero `ryo_scheduler`, zero `ryo_store` (runtime or dev), zero concrete language crate, and zero profiling backend dependencies. The crate declares zero Cargo features and exports zero test helpers.

## 5. Contract

The complete, machine-checked public API lives in [api.txt](api.txt) and is verified with zero diff against `ryo_engine.json` by `checks/listing-diff.py`.

### 5.1 Use cases (what the crate offers)

```rust
/// Owner-side screen preparation and two-pass per-file screening (`src/screen/interface.rs`).
pub trait Screen: Send + Sync {
    /// Expands each distinct admitted rule through `bound` and prepares shared immutable `Screens`.
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut impl Intern,
    ) -> Screens;
    /// First per-file pass before fact filling: reads only tree kinds, fields, and words.
    fn contents<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
    /// Second per-file pass after fact filling: preserves early skips and evaluates witnesses and exact certificates.
    fn checks<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}

/// Per-file scanning and worker lifecycle (`src/scan/interface.rs`).
pub trait Scan: ScanWorkers + Send + Sync {
    /// Scans one file, appending outcomes in enabled-binding order and streaming cut frontiers to `cross_file`.
    fn scan<'s, O: FileProject, X: CrossFileSink<Self::Store>>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult;
}

/// Call-wide shared preparation and per-worker scratch creation (`src/scan/interface.rs`).
pub trait ScanWorkers {
    /// Cloned per worker to resolve finding line/column coordinates.
    type Locate: Locate + Clone + Send + Sync;
    /// Concrete worker table store fixed by the injected `StoreFactory`.
    type Store: Tables;
    /// Static host table provider supplied by the composing edge.
    type Host: HostTables;
    /// Static per-file project table provider supplied by the composing edge.
    type Project: ProjectTables;
    /// Immutable call preparation shared across workers.
    type Shared<'p>: Sync where Self::Host: 'p;
    /// Per-worker mutable scratch retained across files.
    type Scratch<'s>: WorkerState where Self: 's;
    /// Binds admitted rules and prepares shared screens once per compatible `(load, target)`.
    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p> where Self::Host: 'p;
    /// Opens one worker's scratch, taking its pool share and filling only referenced host tables.
    fn open<'s, 'p>(&'s self, shared: &'s Self::Shared<'p>, share: WorkerShare, rules: JobRules<'s>) -> Self::Scratch<'s> where Self::Host: 'p;
}

/// Worker scratch lifecycle handle (`src/scan/interface.rs`).
pub trait WorkerState {
    /// Returns setup counters observed once after `open`.
    fn open_counters(&self) -> OpenCounters;
    /// Releases worker state and returns its pool share on the opening thread.
    fn close(self);
}

/// Cross-file evaluation phase (`src/cross_file/interface.rs`).
pub trait CrossFile: Send + Sync {
    /// Concrete worker table store fixed by the injected `StoreFactory`.
    type Store: Tables;
    /// Static host table provider fixed by the composing edge.
    type Host: HostTables;
    /// Measuring adapter retained by owned `ProjectPopulation` values.
    type Instruments: Instruments;
    /// Language symbol table retained by owned `ProjectPopulation` values.
    type Symbols: SymbolTable + Send + Sync;
    /// Builds an owned per-file project population before scanning begins.
    fn project_population<O: FileProject>(&self, programs: &Programs, selected: &[RuleOrdinal], inputs: ProjectInputs<'_, O>) -> ProjectPopulation<<Self::Store as PackTables>::Packed, Self::Instruments, Self::Symbols>;
    /// Finalizes one shard's handover transfer dictionary suffix after all file borrows end.
    fn receive(&self, handover: &mut Handover<Self::Store>);
    /// Joins worker handovers deterministically, collects/reuses closed populations, spreads shards, and releases carried tables.
    fn cross_file<O: FileProject>(&self, run: CrossFileRun<'_, Self::Host, O>, handed: Handovers<Self::Store>, retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>;
}
```

### 5.2 Ports (what the crate needs or implements)

- **Screen ports**: `ScreenFile` (in-place file read handle with static `type Tree: TreeRead` and `type Reader<'r>: TableColumns + Copy`), `Clauses` (contents pass strategy), `Price` (witness test family cost ordering via `WitnessProgram::arrange_by`), `WitnessRun` (checks pass strategy).
- **Scan ports**: `CrossFileSink<S>` (`carry`, `frontier`, `notes`, `manifest`; implemented in-crate by `FileHandover<'h, S>`), `HostTables` (static generic host table supplier), `ProjectTables` (`reads_in_visit`, `witness`, `file_tables(FileTablesRequest<'_, O, W>)`; implemented in-crate by `ProjectPopulation<K, I, Sym>`), `FactAccess` (blanket-implemented for every `FactSource` plus zero-sized `NoFactSource` for unclaimed files), `WholeFileOpeners` / `WholeFileWorker` (static typed per-language reader dispatch via `WorkerFile::visit_with`), `ScreeningPass<S, L, H, P>` (two-pass file screening orchestrator).
- **Cross-file ports**: `RuleBudget` (`check(RuleOrdinal) -> Result<BudgetCheck, ToolMessage>`), `MissingContribution` (`missing_contribution(&RootPath, &FilePath) -> ToolMessage`, replacing direct corpus access), `CrossFileSpread<S>` (`spread(CrossFileJobs<'_, S>) -> Result<JobAnswers<S>, CrossFileError>`, replacing direct scheduler access).
- **Completeness service**: `CompletenessService<R, Op>::restrict_uncertain` restricts uncertain partitions of any incomplete `Programs::bases` node before running/publishing in both `scan` and `cross_file`.

### 5.3 Factories (how an edge builds it)

```rust
/// Concrete screening service (`src/screen/service.rs`).
impl<E: ScreenEnv> ScreenService<E> {
    /// Injects `ScreenParts<E>` (price, clauses, witness_run, compare, catalog, description, operators, instruments).
    pub fn new(parts: ScreenParts<E>) -> Self;
}
/// Default screening strategies (`ClausesService`, `PriceService`, `WitnessRunService`).
impl<I: Instruments> ClausesService<I> { pub fn new(instruments: I) -> Self; }
impl<I: Instruments> PriceService<I> { pub fn new(instruments: I) -> Self; }
impl<I: Instruments> WitnessRunService<I> { pub fn new(instruments: I) -> Self; }

/// Concrete per-file scanning service (`src/scan/service.rs`) and default screening pass (`src/scan/concepts/screening_pass/service.rs`).
impl<E: ScanEnv> ScanService<E> {
    /// Injects `ScanParts<E>` (pass, run, stores, bind, prepare_screens, locate, catalog, operators, symbols, terms, openers, instruments).
    pub fn new(parts: ScanParts<E>) -> Self;
}
impl<E: ScreeningPassEnv> ScreeningPassService<E> {
    /// Injects `E::Screen`, `E::Symbols`, and `E::Instruments`.
    pub fn new(screen: E::Screen, symbols: E::Symbols, instruments: E::Instruments) -> Self;
}
impl<R, Op> CompletenessService<R, Op> {
    /// Injects operator runner and operator catalog.
    pub const fn new(runner: R, operators: Op) -> Self;
}

/// Concrete cross-file service (`src/cross_file/service.rs`) and default policies.
impl<E: CrossFileEnv> CrossFileService<E> {
    /// Injects `CrossFileParts<E>` (language, stores, catalog, description, operators, symbols, run, locate, spread, budget, missing, instruments).
    pub fn new(parts: CrossFileParts<E>) -> Self;
}
impl<I: Instruments> UnboundedBudget<I> { pub const fn new(instruments: I) -> Self; }
impl<I: Instruments> SerialSpread<I> { pub const fn new(instruments: I) -> Self; }
```

### 5.4 Key types

- **Screen**: `ScreenParts<E>`, `Screens`, `ScreenScratch`, `ScreenRequirements`, `ScreenTarget<'a>`, `ScreenLanguage<'a>`, `RelationOffer`, `Offered`, `Verdict` (`Skip | Run | Absent | ExactCandidate | DeferredEmpty`), `LocatedNodes<'a>`, `NodeSet<'a>`, `LocationColumn`, `WitnessProgram`, `WitnessFamily`, `Completeness`, `ParseRecovery`, `DomainDemand`, `Facts<R>`, `PositionWords<'a>`, `RowsKnown`, `WordScan`, `WordMatch`, `ScreenWord<'a>`, re-exported `Presence`.
- **Scan**: `ScanParts<E>`, `ScanInputs<'p, H>`, `ScanFile<'f, P, O>`, `ScanBinding`, `ScanLoad<'p>`, `ScanLanguage<'p>`, `ScanTarget<'p>`, `FileRead<'f>` (`Available { bytes, executable } | Missing(&InputReadFailure) | Unreadable(&InputReadFailure)` — replacing `ryo_corpus::FileVersion`/`CorpusError`), `FileBytes<'f>`, `ExecutablePermission`, `InputReadFailure`, `EnabledRules<'f>`, `EnabledRule`, `Selection`, `SyntaxGate`, `RowKeeping`, `ProjectNotes`, `ManifestRole`, `FrozenScan<'p, H>`, `ScanScratch<'s, S, L, H, W = (), I = ()>`, `WorkerFile<'a, 's, S, L, H, P, O>`, `FileAnswers<S>`, `RuleOutcome<S>`, `RuleAnswer<S>` (`Empty | Rows | Refused | SyntaxRejected`), `AnswerTable<S>`, `PublishAnswers<'a, S, L>`, `AnswerWords`, `AnswerWordsRead<'w>`, `AnswerWord`, `AnswerText`, `AnswerEmit<'e>`, `AnswerPlace`, `AdmittedFiles<'e>`, `NodeOrigin`, `AbsentWord`, `CompletenessService<R, Op>`, `IncompleteRead`, `IncompleteScope`, `PartialRead`, `PartialRelation`, `ScanResult`, `ScanCounters`, `OpenCounters`, `CutFrontier<'a>`, `CarrySource<'a>`, `CarryTable<'t, T>`, `CarriedBlock`, `CarriedInput`, `FileTablesRequest<'a, O, W>`, `ProjectFileRead`, `WitnessAvailability`, `FactAccess`, `NoFactSource`, `ScreenedFile`, `ScreenedRule`, `FileLend<'l, 'a, F>`, `LentWalk<'l, 'a, F>`, `ScanError`, `FileRefusal`, `ProviderFault`, `BindingRefusal`, `PartialCause`, `ProjectRefusal`.
- **Cross-file**: `CrossFileParts<E>`, `CrossFileRun<'r, H, O>`, `CrossFileRequest<'r, H, O>`, `ClosedRule`, `ProjectInputs<'a, O>`, `ProjectAuthority<'a>`, `ProjectRoot`, `ProjectReach`, `RequestFile<'r>` (`Read { file, path, bytes } | Unread { file, refused } | Absent { file, path }`), `Handover<S>`, `FileHandover<'h, S>`, `Handovers<S>`, `TransferVocabulary<'a>`, `ProjectPopulation<K, I, Sym>`, `ClosedPopulations<K>`, `CrossFileJobs<'r, S>`, `JobAnswers<S>`, `ShardOrdinal`, `ShardCount` (replacing `ryo_scheduler::JobNumber`/`WorkerCount`), `CrossFileAnswers<S>`, `CrossFileAnswer<S>`, `CrossFileOutcome` (`Fits | Exceeds | ReadError`, `Into<OutcomeName>`), `CrossFilePartial`, `PartialPlace`, `RequestDependencies`, `RequestUnread`, `BudgetCheck`, `CrossFileError`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-ENGINE-01 | **B1 (`Gate::AllOf` narrowing)**: Only `Gate::AllOf` required upstream inputs MAY emit prerequisite content clauses or witness roots. `Gate::AnyOf`, `Gate::Always`, subtracted `Antijoin`/`Difference` right-hand inputs, and `Worklist` edge/lattice inputs MUST NOT eliminate a rule. | `screen::concepts::clauses::schema_test`, `screen::service_test::parity` |
| REQ-ENGINE-02 | **B2 (whole-word `GlobAny` only)**: Only wildcard-free `Function::GlobAny` on unmodified `SyntaxTree.text` MAY emit a whole-word prerequisite clause. `StartsWith`, `Contains`, wildcarded globs, `Matches`, and derived columns MUST NOT emit whole-word clauses. | `screen::concepts::clauses::schema_test`, `screen::service_test::parity` |
| REQ-ENGINE-03 | **B3 (input-shape typing & unmodified provenance)**: Step-test witness compilation MUST type tested columns against the step's input shape (never output shape) and MUST NOT attach `ScreenDomain::Text` / `TextMatching` or exact provenance to derived/transformed columns (e.g. `lower(text)`). | `screen::concepts::compile::service_test`, `screen::service_test::parity` |
| REQ-ENGINE-04 | **B4 (Option A identity-preserving exact certificates)**: Only identity-preserving steps (`Project`, `Order`, `Distinct`, and arity-1 `Gate::AllOf` `Select` with zero uncaptured conditions) MAY propagate `ExactCandidate`. `Antijoin`, `Difference`, `Join`, `Union`, `Worklist`, and any filtering `Select` with uncaptured conditions MUST NEVER certify. Recovered parses and partial reads MUST suppress false `Skip` and `ExactCandidate`. | `screen::concepts::exact::service_test`, `screen::service_test::parity`, `contracts::screen` |
| REQ-ENGINE-05 | **B5 (per-group `AnswerWords`)**: Each scan worker group and each cross-file shard/run MUST publish rows into its own `AnswerWords` dictionary shared across all `RuleAnswer::Rows` of that group/shard, preventing cross-group symbol ID collisions and amortizing decode locks via `AnswerWords::read`. | `scan::concepts::answers`, `contracts::scan`, `contracts::cross_file` |
| REQ-ENGINE-06 | **B6 (`IncompleteRead` / `restrict_uncertain`)**: Both `scan` and `cross_file` MUST map every incomplete relation/file partition (`IncompleteRead` over `IncompleteScope::{Repository, File}`) to all matching `Programs::bases` nodes and invoke `restrict_uncertain` before evaluating and publishing, protecting carried nodes and preventing unsound `Group`/`Difference`/`Antijoin`/`AsOf` outputs. | `scan::concepts::completeness`, `scan::concepts::rule_eval::service_test`, `cross_file::concepts::readiness` |
| REQ-ENGINE-07 | **B7 (deterministic `join_handovers` + bounded LRU `ClosedPopulations`)**: `join_handovers` MUST canonicalize and merge shard handovers deterministically in file order independent of worker count/arrival order (seeding from the program base dictionary even on empty handovers); `ClosedPopulations` MUST bound retained entries to `CLOSED_POPULATION_LIMIT` (64) with LRU promotion on hit while retaining active in-flight populations directly so evictions never drop an entry needed by the current call. | `contracts::cross_file::cross_file_scan_handover_worker_transfer_deterministic_order_and_points`, `contracts::cross_file::cross_file_seventy_distinct_populations_in_one_call_succeed_and_promote_lru`, `contracts::cross_file::cross_file_empty_handovers_decodes_project_symbol_text_without_null_collision`, `cross_file::concepts::population::types_test` |
| REQ-ENGINE-08 | **Pure DI & zero forbidden couplings**: `ScreenEnv`, `ScanEnv`, `ScreeningPassEnv`, and `CrossFileEnv` MUST inject all collaborators statically (zero `dyn` on hot paths/services, zero `ryo_corpus`, zero `ryo_scheduler`, zero concrete store/language/profile runtime deps, zero process-global caches/pools/env vars). | `Cargo.toml`, `checks/check-di.py`, `tm --root crates/ryo check crates/engine` |
| REQ-ENGINE-09 | **Crossing & allocation discipline**: Each file's language walk and each relation fill MUST occur at most once per file (including across multiple loads sharing a language); screening MUST read lent tables in place without copying columns; steady-state per-file screening and scanning allocations (including `filesystem.line` text retention) MUST remain constant/bounded across `N` and `4N` files; repeat memo and `ClosedPopulations` hits MUST allocate strictly fewer blocks than cold runs. | `tests/allocations.rs`, `benches/performance.rs`, crossing tests (`scan_crossings_equal_the_cells_read`, `screen_crossings_equal_the_cells_read`), `scan::concepts::evaluation::service_test::two_loads_on_one_language_fill_each_catalog_and_named_relation_only_once` |
| REQ-ENGINE-10 | **On-demand `Relation::FilesystemLine`**: `filesystem.line` (`(file, line, span, text)`) MUST be populated only when a rule demands `Relation::FilesystemLine` (zero work when undemanded), handling LF, CRLF, lone `\r`, `\r\r\n`, missing trailing newline, non-UTF-8 bytes (lossily normalized), UTF-8 BOM, and empty files with 1-based line numbers, stripped line endings, and per-file dictionary clearing so line text never accumulates across files. | `scan::concepts::file_relations::service_test`, `contracts::scan::scan_filesystem_line_on_demand_end_to_end`, `allocations::scan::filesystem_line_does_not_accumulate_retained_memory_across_n_and_4n_files` |

## 7. Behaviour

```gherkin
Feature: two-pass sound screening
  Scenario: contents pass reads no facts and checks preserves skips
    Given shared Screens prepared once by Screen::prepare_screens on the owner
    When contents then checks run over a file with exact, local, and split rules
    Then contents reads only tree kinds, fields, and words without calling facts or rows_known
    And checks preserves every Skip, emits ExactCandidate only for Option A identity-preserving rules, and records Absent/DeferredEmpty for split rules
    And recovered parses or read_in_part relations never falsely Skip or certify

Feature: per-file scanning with lazy fill and streaming carry
  Scenario: one file visit produces ordered outcomes and cut frontiers
    Given a worker opened by ScanWorkers::open from FrozenScan
    When Scan::scan runs over a claimed or unclaimed file
    Then outcomes are appended in enabled-binding order with per-group AnswerWords
    And SyntaxGate::AcceptedOnly yields SyntaxRejected on rejected syntax while AnySyntax runs
    And provider extent violations refuse with ProviderFault without leaking bad cells
    And cut rules stream packed blocks and CutFrontier records to CrossFileSink during the visit

Feature: deterministic cross-file evaluation
  Scenario: worker handover order does not change findings
    Given two shards scanning files in opposite orders and finalized by CrossFile::receive
    When CrossFile::cross_file joins handovers, evaluates requests, and releases carried tables
    Then both handover orders produce identical renumbered rows, partials, skipped paths, and dependencies
    And ClosedPopulations reuses cached project populations up to 64 entries and repeat memo hits skip redundant evaluation
    And RuleBudget::check returning Exceeds refuses only that rule with FileRefusal::OverBudget while Err returns CrossFileError::MemoryRead
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| Shared owner preparation (upgrades §4.4) | `Screen::prepare_screens`, `ScanWorkers::share` | Immutable `Screens` and `FrozenScan` prepared once per compatible `(load, target)` before worker spread |
| Flat content clause filter + 4096-slot worker pattern cache (upgrades §1.4, perf row 21) | `screen/concepts/clauses`, `ScreenScratch` | Deduplicated clause masks in `Screens` and per-worker tagged `(scope, predicate, TextId)` cache |
| Fixed-cost witness test ordering (perf row 29) | `PriceService`, `WitnessProgram::arrange_by` | Ordered once at prepare time; zero per-file cost lookup |
| Single fill per relation + lent in-place reads (perf rows 12, 24, 25) | `ScreeningPassService`, `ScreenFile::facts` | `Screens::asked_first`, `TableColumns + Copy` lent readers, zero column copies |
| Packed answers with per-group `AnswerWords` (perf row 18) | `AnswerTable::publish`, `AnswerWords` | Typed boxed cell slices written once via `Tables::write_answers` |
| Streaming packed carry, single renumber, last-reader release, repeat memo (perf rows 7, 23) | `FileHandover`, `join_handovers`, `last_reader`, `repeats`, `ClosedPopulations` | `CrossFileSink::carry`, `Tables::renumber`, in-place `Population` reads, cell-bounded memo (`4096` / `16384` cells, `32` rows, `512` reuse entries / `128` node cells, `64` closed populations) |

| Mechanism it must not change | Why |
|---|---|
| M1 / M2: Packed `S::Answers` paired with `AnswerWords` in `RuleAnswer::Rows` | Retains perf row 18 answer memory reduction |
| M3 / M4 / M5: Pack at `CrossFileSink::carry`, renumber once at `join_handovers`, read `Population` in place | Zero carried-cell copies across workers or kernels |
| M12 / M14 / M15 / M16 / M17: Seeded transfer dictionary, owner preparation, two-pass screening, lent store readers, `FileBuffers::seed` reuse | Preserves measured multi-worker scaling and screening speedups |

| Verification gate | Target / pass rule |
|---|---|
| Public API parity (`checks/listing-diff.py ryo_engine ryo_engine.json`) | Exit 0 with 0 diff |
| Crossing tests (`scan_crossings_equal_the_cells_read`, `screen_crossings_equal_the_cells_read`) | Exact 1:1 crossing count vs cells read; zero redundant fills or copies |
| Cell-count-scaling N/4N DHAT tests (`tests/allocations.rs`, 6 tests) | `screen`: 0 blocks across `N=8` and `4N=32`; `scan`: constant per-file blocks across `N`/`4N` and bounded retained `filesystem.line` memory across `N=16`/`4N=64` files; `cross_file`: warm `ClosedPopulations` and repeat memo strictly fewer blocks than cold, and O(1) block growth across `N=64`/`4N=256` carried and project relation rows |
| 4-corpus replays (`benches/performance.rs` on `dagster`, `django`, `ruff`, `vscode`) | 100% oracle parity (`failed=0`) + Divan growth within 2% scaling bar |
| Static architecture & lint gates | `cargo clippy --all-targets --all-features -- -D warnings` (0 warnings) and `tm --root crates/ryo check crates/engine` (0 findings, `domain-adapter@0.2.0`) |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ScreenService::new` | `ScreenParts<E>` (`ScreenEnv`: `Price`, `Clauses`, `WitnessRun`, `Compare`, `Catalog`, `Description`, `Operators`, `Instruments`) | `workflows` / `edges` |
| `ClausesService::new`, `PriceService::new`, `WitnessRunService::new` | `I: Instruments` | `workflows` / `edges` |
| `ScanService::new` | `ScanParts<E>` (`ScanEnv`: `ScreeningPass`, `Run`, `Stores: StoreFactory`, `Bind`, `PrepareScreens: Screen`, `Locate`, `Catalog`, `Operators`, `Symbols`, `Terms`, `Openers: WholeFileOpeners`, `Instruments`) | `workflows` / `edges` |
| `ScreeningPassService::new` | `ScreeningPassEnv`: `Screen`, `Symbols`, `Instruments` | `workflows` / `edges` |
| `CompletenessService::new` | `R` (`Run<S>`), `Op` (`OperatorCatalog`) | `workflows` / `edges` / internal |
| `CrossFileService::new` | `CrossFileParts<E>` (`CrossFileEnv`: `Language: LanguagePort`, `Stores: StoreFactory`, `Catalog`, `Description`, `Operators`, `Symbols`, `Run`, `Locate`, `Spread: CrossFileSpread`, `Budget: RuleBudget`, `Missing: MissingContribution`, `Instruments`) | `workflows` / `edges` |
| `UnboundedBudget::new`, `SerialSpread::new` | `I: Instruments` | `workflows` / `edges` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| Concrete table store or pool | `Stores: StoreFactory` (`open` / `cross_file` create thread-local stores) |
| Disk, `std::fs`, or `ryo_corpus` | `FileRead<'f>`, `RequestFile<'r>`, `ProjectRoot`, `FileProject`, `MissingContribution` |
| Thread pool, OS threads, or `ryo_scheduler` | `CrossFileSpread<S>` (`ShardOrdinal` / `ShardCount`) |
| Resident memory reader | `RuleBudget` |
| Clock, profiler, or `VEC_*` env switches | `Instruments` (`instrumentation::Off` in default/gate images) |
| Mutable process-global caches, registries, or pools | None (zero process-global statics; each `ScreenService` instance owns a private `AtomicU64` scope counter salted with a 32-bit random high prefix from `std::collections::hash_map::RandomState` so distinct `ScreenService` instances and consecutive `prepare_screens` calls never collide on `ScreenScratch` cache tags) |

### Measuring points

Points are defined as `pub(crate)` `instrumentation::PointName` literals in `src/{screen,scan,cross_file}/constants.rs` (no public point enum crosses the API boundary). Every `enter` is strictly paired with `leave` on all exit paths.

| Domain | `PointName` literal | Entry / leave site | Counts (`rows_in` / `rows_out`) | Outcomes (`OutcomeName`) |
|---|---|---|---|---|
| `screen` | `screen.prepare_screens` | `ScreenService::prepare_screens` | `rows_in`: admitted rules, `rows_out`: prepared bindings | — |
| `screen` | `screen.prepare.live` | Live-root discovery during `prepare_screens` | — | — |
| `screen` | `screen.prepare.proof` | Exact certificate finalization during `prepare_screens` | — | — |
| `screen` | `screen.prepare.rows_and_skips` | Demand collection (`asked_first` and `tree_needs`) during `prepare_screens` | — | — |
| `screen` | `screen.prepare.roots` | Witness root compilation during `prepare_screens` | — | — |
| `screen` | `screen.prepare.arrange` | Witness test-pricing arrangement (`Price::arrange`) during `prepare_screens` | — | — |
| `screen` | `screen.prepare.bind_clauses` | Content-clause requirement derivation during `prepare_screens` | — | — |
| `screen` | `screen.prepare.bind_atoms` | Content-clause atom interning during `prepare_screens` | — | — |
| `screen` | `screen.screen.contents` | Per-file contents pass (`ClausesService::contents`) | `rows_in`: bindings, `rows_out`: non-`Skip` survivors | — |
| `screen` | `screen.contents.populate` | File kind/field/word projection during contents pass | — | — |
| `screen` | `screen.screen.checks` | Per-file witness checks pass (`WitnessRunService::checks`) | `rows_in`: bindings, `rows_out`: survivors | `run`, `absent`, `skip`, `exact_candidate`, `deferred_empty` |
| `screen` | `screen.checks.row_guards` | Row-guard evaluation during checks | — | — |
| `screen` | `screen.checks.witness` | Witness expression evaluation during checks | — | — |
| `screen` | `screen.checks.exact` | Exact-certificate node evaluation during checks | — | — |
| `scan` | `execute.share` | `ScanWorkers::share` (`prepare_frozen_scan`) | `rows_in` / `rows_out` | — |
| `scan` | `execute.open` | `ScanWorkers::open` | — | — |
| `scan` | `execute.open.seeded` | Worker dictionary seeding in `open` | — | — |
| `scan` | `execute.open.host_tables` | Referenced host table filling in `open` | — | — |
| `scan` | `execute.open.tree` | Worker `FileTree` scratch initialization in `open` | — | — |
| `scan` | `execute.close` | `WorkerState::close` worker scratch teardown | — | — |
| `scan` | `execute.scan` | `ScanService::scan` | `rows_in`: enabled rules, `rows_out`: appended outcomes | — |
| `scan` | `execute.scan.bind` | Compatible `(load, target)` binding in `share` | — | — |
| `scan` | `execute.scan.demand` | Per-file selection demand resolution | — | — |
| `scan` | `execute.scan.read_parse` | Language `TypedReader::visit` file lend | — | — |
| `scan` | `execute.scan.contents` | Pre-fill contents pass in `ScreeningPassService` | — | — |
| `scan` | `execute.scan.fill` | Up-front fact fill between screening passes | — | — |
| `scan` | `execute.scan.checks` | Post-fill checks pass in `ScreeningPassService` | — | — |
| `scan` | `execute.scan.publish` | Certified exact-candidate answer publication | — | — |
| `scan` | `execute.scan.named` | Language-declared named relation reads | — | — |
| `scan` | `execute.scan.evaluation` | Outer per-file rule evaluation window | — | — |
| `scan` | `execute.scan.project_tables` | Per-file `ProjectTables::file_tables` population | — | — |
| `scan` | `execute.scan.clear` | Per-file symbol buffer reset at file boundary | — | — |
| `scan` | `execute.scan.next_file` | Line locator reset (`Locate::next_file`) | — | — |
| `scan` | `execute.rule.frame` | Per-rule evaluation frame preparation | — | — |
| `scan` | `execute.rule.coverage` | Per-rule partial coverage collection | — | — |
| `scan` | `execute.rule.evaluate` | Per-rule evaluation dispatch | — | `skipped`, `certified`, `productive`, `empty`, `refused` |
| `scan` | `execute.rule.carry` | Cut rule crossing block carry | — | — |
| `scan` | `execute.carry.gather` | Gathering rows for one crossing step | — | — |
| `scan` | `execute.rule.reachable_partials` | Filtering reachable partial reads on a cut rule | — | — |
| `scan` | `execute.rule.covered_empty` | Checking complete-empty coverage on an empty rule | — | — |
| `scan` | `execute.rule.locate` | Locating published finding rows | — | — |
| `cross_file` | `cross_file.project_population` | `CrossFileService::project_population` | `rows_out` | — |
| `cross_file` | `cross_file.population.files` | Closed population file & manifest preparation | `rows_out` | — |
| `cross_file` | `cross_file.population.entries` | Gathering project candidate entries | `rows_out` | — |
| `cross_file` | `cross_file.population.observe` | Observing project entries via `FileProject` | `rows_out` | — |
| `cross_file` | `cross_file.population.numbers` | Project file numbering | `rows_out` | — |
| `cross_file` | `cross_file.population.provider` | `LanguagePort::project` provider read | `rows_out` | — |
| `cross_file` | `cross_file.population.file_tables` | `ProjectPopulation::file_tables` per file | `rows_out` | — |
| `cross_file` | `cross_file.receive` | `CrossFileService::receive` | `rows_in` | — |
| `cross_file` | `cross_file.cross_file` | `CrossFileService::cross_file` | `rows_out`: total answer rows | — |
| `cross_file` | `cross_file.carry.join` | `join_handovers` deterministic merge | `rows_in`: joined blocks | — |
| `cross_file` | `cross_file.budget.check` | `RuleBudget::check` (`UnboundedBudget`, external guards) | — | `fits`, `exceeds`, `read_error` (`CrossFileOutcome::{Fits, Exceeds, ReadError}`) |
| `cross_file` | `cross_file.last_reader.count` | Last-reader reference counting over requests | — | — |
| `cross_file` | `cross_file.last_reader.release` | Releasing carried tables after last reader | — | — |
| `cross_file` | `cross_file.joined.inputs` | Delivering joined inputs to a cross-file rule | `rows_in` | — |
| `cross_file` | `cross_file.joined.number` | Numbering request inventory in joined world | `rows_in` | — |
| `cross_file` | `cross_file.repeats.prior` | Repeat evaluation memo check | — | — |
| `cross_file` | `cross_file.evaluate.program` | Evaluating one cross-file program | `rows_out` | — |
| `cross_file` | `cross_file.evaluate.bind_hosted` | Binding request host tables | — | — |
| `cross_file` | `cross_file.evaluate.setup` | Cross-file evaluation frame setup | — | — |
| `cross_file` | `cross_file.evaluate.memo_hit` | Per-node reuse memo hit | — | — |
| `cross_file` | `cross_file.evaluate.memo_miss` | Per-node reuse memo miss | — | — |
| `cross_file` | `cross_file.evaluate.frame` | Framing inputs and calling `restrict_uncertain` | — | — |
| `cross_file` | `cross_file.evaluate.publish` | Publishing cross-file answer rows | `rows_out` | — |
| `cross_file` | `cross_file.locate` | Locating cross-file answer rows | `rows_in` | — |
| `cross_file` | `cross_file.locate.next_file` | Advancing per-file `Locate` to a new file | — | — |
| `cross_file` | `cross_file.spread` | `SerialSpread::spread` (and scheduler adapters) | `rows_out` | — |
| `cross_file` | `cross_file.spread.job` | Executing one cross-file shard job | `rows_out` | — |
| `cross_file` | `cross_file.share` | Sharing joined dictionary across shards | — | — |

Deliberately uninstrumented hot inner loops (measured out-of-process): per-cell/per-row table reads, per-token word scans, per-row coordinate formatting, and per-piece population probes.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Unify `screen`, `scan`, and `cross_file` into one `crates/ryo/crates/engine` crate | Single `domain-adapter@0.2.0` crate (`idiomatic-sh-ryo-engine`, lib `ryo_engine`) with three top-level domains | Accepted | Removes inter-phase boundary friction while preserving clean domain separation and the 5-ring layer order |
| 2 | Decouple `engine` from `ryo_corpus` and `ryo_scheduler` | Replace corpus types with `FileRead`/`FileBytes`/`InputReadFailure`/`MissingContribution` and scheduler types with `ShardOrdinal`/`ShardCount`/`CrossFileSpread` | Accepted | Keeps the execution VM pure in-memory with zero I/O or thread-pool dependencies |
| 3 | Zero `idiomatic-sh-ryo-store` dependency (runtime or dev) | Local test-only `Store` (`Tables` / `PackTables`) in `tests/support/tables/` registered in `tastemaker.toml` | Accepted | Removes all `ryo_store` coupling while keeping tests and 4-corpus replays compliant with `no-cell-copies` |
| 4 | Enforce B1–B7 soundness invariants in `screen`, `scan`, and `cross_file` | `Gate::AllOf` narrowing, whole-word `GlobAny` only, input-shape typing, Option A identity-preserving exact certificates, per-group `AnswerWords`, `IncompleteRead`/`restrict_uncertain`, deterministic `join_handovers`, and 64-entry bounded `ClosedPopulations` | Made | Prevents false skips, unsound certifications, symbol collisions, non-deterministic shard merges, and unbounded cache growth |
| 5 | Keep measuring points as `pub(crate)` `PointName` constants | Emit stable wire names (14 `screen.*`, `execute.*` including `execute.close`, and `cross_file.*`) through injected `Instruments`; export `CrossFileOutcome` (`Into<OutcomeName>`) for external `RuleBudget` adapters | Made | Keeps the public API surface minimal while preserving full telemetry compatibility |
| 6 | Clean Form B `*Parts<E>` constructors, request structs, injected `SymbolTable`/`OperatorCatalog`, and on-demand `Relation::FilesystemLine` | `ScreenParts`/`ScanParts`/`CrossFileParts`, `PublishAnswers`, `FileTablesRequest`, `FactAccess`/`NoFactSource`, `CompletenessService`, generic `O: FileProject`, and on-demand `filesystem.line` | Made | Eliminates all `too_many_arguments`, concrete collaborator, and avoidable `dyn` workarounds while populating `filesystem.line` with zero overhead when undemanded |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `CrossingOutput(pub u32)` newtype encapsulation (`check-plain.py`) | `engine` follow-up | `CrossingOutput` exposes a public `u32` tuple field; convert to opaque `From<u32>` wrapper if `check-plain.py` is enforced on `engine/api.txt`. |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../REVIEW-CHECKLIST.md#accepted-feedback-review).
