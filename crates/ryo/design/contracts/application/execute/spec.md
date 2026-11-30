# execute: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.14 | the spec work for this crate (this page, the sheet and listing cleaned) | open |
| ryo-fmx3.1.13.23.5.13 | the crate's build (brief.md) | open |

## 1. Purpose

execute owns one file's scan: it takes one source file and the rules enabled for it, runs the rules that could match,
and hands back that file's findings in one go, with what the file carries to the cross-file phase. Build 139 did this in
one 790-line, 17-parameter function (`visit` in the executor's check_session.rs) that also prepared rules, screened
them, wrote cross-file state and read files from disk. The crate keeps only "run one file" so each of those other jobs
lives in the crate that owns it.

## 2. Scope

| In | Out |
|---|---|
| per worker: binding the worker's programs, merging its reader plan, seeding its dictionary, preparing its screens, writing the request's host tables (`open`) | preparing or compiling programs (domain/programs) |
| per file: screening, filling facts on first use, running the surviving rules, publishing answers (`scan`) | deciding which rules can answer (application/screen, which it calls) |
| packing what crosses to the cross-file phase and handing it to `CrossFileSink` | running the cross-file phase (application/project) |
| per-file counts (`ScanCounters`) | what an operator means (domain/operators, which it calls) |
| | spreading files over workers (inbound/lint, outbound/scheduler) |
| | reading bytes from disk (outbound/corpus); keeping anything between runs (outbound/cache) |

## 3. Definitions

| Term | Meaning |
|---|---|
| worker | one thread of the scan; owns one store, one set of file buffers and one dictionary layer |
| store (`Store`) | the worker's memory pool for tables, made from the injected `StoreFactory` in `open`, never handed out |
| scratch (`ScanScratch`) | the worker's state between files; made by `open`, ended by `close` on the same thread |
| enabled rules | the rules lint enables for one file, each with its syntax gate, row keeping and request place |
| fill on first use | a relation is filled for a file the first time the screen or a step reads it, at most once |
| crossing | the rows of a rule step that the plan's cut sends to the cross-file phase, keyed by `CrossingOutput` |
| partial read | a relation read only in part, carried with every answer that depends on it (`PartialRead`) |
| packed answer rows (`S::Answers`) | the store's compact form of a rule's kept rows, made once per rule per file |
| lend | passing the worker's dictionary or a store writer into one call, never kept |
| the kit | the injected measuring adapter `I: Instruments`; `InstrumentsOff` in product and gate images |
| build 139 | the reference build, commit 2a207464c |
| M1, M8, M12, M14, M15, M16, M18 | build 139 mechanisms the crate keeps unchanged (mechanisms.md; section 8) |
| G1, G2, G3, G4 | gate cells of gate-nocopy.md: instructions, peak memory, allocator calls, no counting symbols in images |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, measure | rustc-hash =2.1.3 | inbound/lint (`share`, `open`, `scan`, `close`); edges/cli and edges/sdk build it | `share`: call; `open`, `close`: worker; `scan`: file version |

`plan` is imported only for `StepCount`; `tree` only for the reused `FileTree` and `Locate`. Privately the crate
implements `ryo_operators::PlanInputs`, `ryo_operators::Resources` and `ryo_screen::ScreenFile` over one per-file
fill-on-first-use cache, and calls `ryo_relations::Terms` and `ryo_tree::Locate`.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
pub trait ScanUseCase: ScanWorkers + Send + Sync {
    /// Once per file version: screen it, run the rules that survive, return its counts.
    fn scan<X: CrossFileSink<Self::Store>>(&self, file: ScanFile<'_>, scratch: &mut ScanScratch<'_, Self::Store>,
                                           findings: &mut FileAnswers<Self::Store>, cross_file: &mut X)
                                           -> Result<ScanCounters, ScanError>;
}

pub trait ScanWorkers {
    type Store: Tables;
    type Shared<'p>: Sync;
    /// Once per call, before the jobs spread.
    fn share<'p>(&self, inputs: ScanInputs<'p>) -> Self::Shared<'p>;
    /// Once per worker, on its thread.
    fn open<'s, 'p>(&self, shared: &'s Self::Shared<'p>, share: WorkerShare) -> ScanScratch<'s, Self::Store>;
}

impl<'p, S: Tables> ScanScratch<'p, S> {
    pub fn close(self);
    pub fn symbols(&self) -> &Dictionary;      // the worker's dictionary, for decoding answer words
    pub fn open_counters(&self) -> OpenCounters;
}
impl<S: Tables> FileAnswers<S> { pub fn clear(&mut self); }
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The swappable screening pass: contents screen, fill, checks screen, publish of `Answered`.
pub trait ScreeningPass<S: Tables>: Send + Sync {
    fn pass(&self, file: &ScanFile<'_>, scratch: &mut ScanScratch<'_, S>) -> ScreenedFile;
}

/// A file's share of the cross-file data; project implements it.
pub trait ProjectTables: Sync {
    fn file_tables(&self, file: FileId, notes: &Bytes, language: FileLanguage, wanted: &[Relation],
                   words: &mut Dictionary, fills: &mut [&mut dyn TableFill])
                   -> Result<Vec<PartialRead>, FileRefusal>;
}

/// Where a file's cross-file contributions go; project implements it.
pub trait CrossFileSink<S: Tables> {
    fn rows(&mut self, file: FileId, crossing: CrossingOutput, rows: S::Packed, partial: &[PartialRead]);
    fn none(&mut self, file: FileId, crossing: CrossingOutput, partial: &[PartialRead]);
    fn notes(&mut self, file: FileId, notes: Bytes);
    fn manifest(&mut self, file: FileId, text: ManifestText);
}

/// Each request's host tables; lint implements it; `open` writes them.
pub trait HostTables: Sync {
    fn shapes(&self) -> &[Shape];
    fn fill(&self, relation: HostedNumber, words: &mut Dictionary, fill: &mut dyn TableFill);
}

pub struct PartialRead { pub relation: Relation, pub cause: PartialCause, pub lacking: Missing }
pub struct PartialCause(pub Box<str>);
```

### 5.3 Factories (how an edge builds it)

```rust
pub trait ScanEnv: Send + Sync {
    type Stores: StoreFactory + Send;
    type ScreeningPass: ScreeningPass<<Self::Stores as StoreFactory>::Store>;
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    type Bind: Bind;
    type PrepareScreens: PrepareScreensUseCase;
    type Locate: Locate;
    type Instruments: Instruments;
}
impl<E: ScanEnv> ScanUseCaseImpl<E> {
    pub fn new(pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind,
               prepare: E::PrepareScreens, locate: E::Locate, kit: E::Instruments) -> Self;
}
impl<Sc: ScreenUseCase, I: Instruments> ScreeningPassService<Sc, I> { pub fn new(screen: Sc, kit: I) -> Self; }
```

### 5.4 Key types

```rust
pub struct ScanInputs<'p> { pub programs: &'p Programs, pub rules: &'p [RuleOrdinal],
                            pub languages: &'p [ScanLanguage<'p>], pub paths: &'p [SourcePath<'p>],
                            pub hosted: &'p [&'p dyn HostTables] }
pub struct ScanLanguage<'p> { pub connection: &'p LanguageConnection, pub linked: &'p LinkedLanguage,
                              pub screen: &'p ScreenLanguage<'p> }
pub struct ScanFile<'f> { pub file: FileId, pub path: SourcePath<'f>, pub language: FileLanguage,
                          pub read: Result<&'f FileVersion, &'f CorpusError>, pub rules: EnabledRules<'f>,
                          pub naming: LanguageNaming, pub observe: &'f dyn FileProject,
                          pub project_tables: &'f dyn ProjectTables }
pub enum FileLanguage { Claimed(LanguageNumber), Unclaimed }
pub struct LanguageNumber(pub u32);
pub struct EnabledRules<'f>(pub &'f [EnabledRule]);
pub struct EnabledRule { pub rule: RuleOrdinal, pub syntax: SyntaxGate, pub rows: RowKeeping, pub request: RequestPlace }
pub enum SyntaxGate { AcceptedOnly, AnySyntax }
pub enum RowKeeping { EveryRow, OnePerKey }
pub struct RequestPlace(pub u32);

pub struct FileAnswers<S: Tables> { pub rules: Vec<RuleOutcome<S>> }
pub struct RuleOutcome<S: Tables> { pub rule: RuleOrdinal, pub answer: RuleAnswer<S> }
pub enum RuleAnswer<S: Tables> {
    Empty { partial: Vec<PartialRead> },
    Rows { rows: S::Answers, partial: Vec<PartialRead> },
    Refused(FileRefusal),
}
pub struct ScanCounters { pub skipped: RuleCount, pub certified: RuleCount, pub evaluated: RuleCount,
                          pub productive: RuleCount, pub empty: RuleCount, pub refused: RuleCount,
                          pub step_runs: StepCount, pub nodes_made: StepCount, pub distinct_pairs: Count,
                          pub literal_positions: Count, pub visit_projects: Count }
pub struct OpenCounters { pub requirement_bindings: Count, pub requirement_programs: Count }
pub struct RuleCount(pub u64);

pub enum ScanError { NotDelivered, Walk(WalkError), ProjectTables(FileRefusal) }
pub enum FileRefusal {
    InputWithheld { file: FileId }, OverBudget, IncompleteFill, Operator(OperatorFault),
    Provider { relation: Relation, fault: ProviderFault }, Relation { relation: RelationName, cause: PartialCause },
}
pub enum ProviderFault { FileNotVisited, NodeOfAnotherFile, NodeOutsideTable, SpanOutsideFile }
```

The store type is fixed when the edge builds the use case, by the factory it injects; it stays a type, never a `dyn`
object, so the hot path makes no indirect call. The exact listing is api.txt.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-EXECUTE-1 | `scan` MUST read the file once and return all its findings in one value, with no callback per found row; what the cross-file phase needs MUST go to `CrossFileSink` during the same read. | test `scan_crosses_the_language_once_per_file` |
| REQ-EXECUTE-2 | Set-up MUST happen once per worker in `open` (bind the worker's programs, merge its reader plan, seed its dictionary, make the request's host tables), never per file; `scan` binds nothing and `open` compiles nothing. | test `scan_binds_nothing_after_open` |
| REQ-EXECUTE-3 | Each fact MUST be filled at most once per file, and only if a rule or the screen reads it. | test `one_fill_serves_the_screen_and_the_steps_whichever_reads_first` |
| REQ-EXECUTE-4 | Memory MUST stay on its worker: `open` makes the store on the worker's thread from the injected factory, `close` ends it there, and no call hands a store in or out; callers write only through writers execute lends. | test `close_returns_the_pool_on_the_worker`; check-di.py |
| REQ-EXECUTE-5 | Nothing MUST be optional: every input is always handed; a part a file does not need is simply not called. | listing check "nothing is optional" |
| REQ-EXECUTE-6 | The crate MUST touch nothing outside: no disk read, no cross-file state, no kept cache, no thread. | Tastemaker `io-at-boundary` |

## 7. Behaviour

```gherkin
Feature: workers

  Scenario: share binds nothing
    Given a request's ScanInputs
    When lint calls share once for the call
    Then no program is bound and no word is interned

  Scenario: open sets up the worker once
    Given the shared inputs and a worker share
    When lint calls open on the worker's thread
    Then the worker's store is made from the injected factory
    And its programs are bound once per language and once for unclaimed files
    And its screens are prepared for each language
    And each request's host tables are written into its store through HostTables::fill

  Scenario: close ends the store on the worker
    Given an open scratch
    When lint calls close on the same thread
    Then the pool's share is given back

Feature: scan one file

  Scenario: one file in, one answer out
    Given an open scratch and a file with its enabled rules
    When lint calls scan
    Then the language is asked once for the file
    And FileAnswers holds one outcome per enabled rule
    And ScanCounters counts skipped, certified, evaluated, productive, empty and refused rules

  Scenario: scan binds nothing
    Given an open scratch
    When scan runs on any number of files
    Then no bind, merge or screen preparation call is made

  Scenario: a relation is filled once
    Given a relation both the screen and a step read
    When scan runs
    Then the relation is filled once, by whichever reads first
    And a relation no one reads is never filled

  Scenario: what crosses is packed and sent
    Given a rule step whose rows the plan's cut sends across files
    When scan runs
    Then the rows are packed by execute and handed to CrossFileSink::rows once per distinct CrossingOutput
    And a crossing proved empty is reported with CrossFileSink::none

  Scenario: a file that cannot be read
    Given a ScanFile whose read is a CorpusError
    When scan runs
    Then no rule reads the missing bytes and the error is answered, never a disk read

  Scenario: a project relation is refused
    Given ProjectTables::file_tables answers a FileRefusal
    When scan runs
    Then scan returns ScanError::ProjectTables with that refusal
```

## 8. Performance

| Gain it carries (perf-gains.tsv row) | Where it lives | What in the contract it depends on |
|---|---|---|
| 6: three drivers joined (loss; admission half) | nothing here admits or re-shapes a request | `open` takes `Programs` already admitted; `scan` takes `EnabledRules` |
| 7: file-local rules leave the cross-file phase (dagster 26.13 -> 22.12 s; 1,245 -> 477 MiB) | carrying/: only what the plan's cut says crosses is sent, once per distinct `CrossingOutput` | `CrossFileSink::{rows, none}` keyed by `CrossingOutput` |
| 8: pack lowered once per request (888 -> 586 M instructions), at risk | nothing lowers in `open` or `scan` | `scan` takes rule ordinals into one prepared set |
| 9: keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | a file's tree, words and bytes are borrowed for one `scan` | no keep flag, no cache in any signature |
| 12: fill on first use | scanning/file_inputs | operators' `PlanInputs::facts`, screen's `ScreenFile`, language's `FactSource::fill` |
| 13: one frozen prepared set (parked), at risk | not this crate's item; `open` binds once per worker (M8) | `ScanWorkers::{share, open}`, the seam for a later frozen set |
| 18: typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | scanning/service: `Tables::answers` once per rule per file (M1) | `RuleAnswer::Rows { rows: S::Answers }` |
| 20: one shared plan per reader (64.06 -> 52.95 CPU-s) | `open` merges the worker's reader plan once (M8) | `BoundPrograms::plan` |
| 22: columns and indexes once per file version (-5.6 s) | file_relations/: one frame per file serves every rule | `scan` once per file version |
| 24: one provider call per file (dagster 13.18 -> 12.33 s) | `scan` lends the file once; screen, fill and every rule read that lend | `ScanFile`, the language's numbered lend |
| 37: pools for columns and tables (-14 to -17%) | `open` makes the worker's store, `close` ends it on that worker | `ScanEnv::Stores`, `ScanScratch::close` |
| 38: empty-run propagation (Django 16.28 -> 14.34 s) | inside `Run::run`; `PlanInputs::facts` answers `Demand::Exists` without filling | `ScanEnv::Run` |
| 39: native reads as columns (16.29 -> 13.93 CPU-s) | every read static: store type fixed by the factory | `ScanEnv::Run: Run<Store>`, `ScanWorkers::Store` |
| 41: known-empty before the step (26.49 -> 18.14 s) | in `run`; `scan` adds no per-step crossing | `ScanEnv::Run` |
| 49: requirement cache per prepared program | in screen's prepared screens; `scan` only reads it | `ScanEnv::PrepareScreens` |
| 50, 51: file versions shared; absence known from the read | `ScanFile.read` is the corpus's value; no disk read here | `ScanFile.read` |
| 54: `PoolBudget::for_workers` | the store's constructor, not here | `ScanEnv::Stores` |

| Mechanism it must not change | Why |
|---|---|
| M1: answers are the store's packed answer rows | row 18 is these rows |
| M8: `open` binds the worker's programs and merges its reader plan once per worker | build 139's visit set-up; row 20 |
| M12: one seeded dictionary per worker | ids shared by screen, fill and rules |
| M14: screens prepared once per worker | build 139's per-worker screens |
| M15: the screen runs twice (`contents`, `checks`) with the fill between | build 139's order |
| M16: the screen reads a store-table copy | build 139 copies once for the screen |
| M18: build 139's per-file phase clocks, read by the run-counters adapter at execute's points | the per-phase comparison with build 139; never a clock in this crate |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_execute` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less |
| G1 program total, same five | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| G2 peak memory, nine benches | same window | no worse than each bench's noise floor |
| dagster total CPU, one worker | 18.167 CPU-s, floor 0.75% | no worse than the floor |
| fastapi total CPU, one worker | 1.990 CPU-s, floor 1.67% | no worse than the floor |
| ten-worker wall | dagster 4,385.3 ms (1.15%); Django 1,898.9 ms (1.90%); pandas 2,141.9 ms (2.58%); fastapi 807.1 ms (3.95%) | no worse than the floor |
| start-up | dagster 299.1 ms (2.21%); Django 298.0 ms (2.69%); fastapi 298.5 ms (6.51%) | no worse than the floor |
| dagster peak, one worker | 419.3 MiB, floor 0.00% | no worse |
| row 18 | peak 1,510.0 MiB; retained answer bytes 58,324,039 | no more |
| per-step points (section 9), fastapi and dagster, InstrumentsOff | measured beside the new tree | +0.2% instructions or less |
| expected improvement: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster | gone |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ScanUseCaseImpl::<E: ScanEnv>::new` | `E::ScreeningPass: ScreeningPass<Store>`, `E::Run: Run<Store>`, `E::Stores: StoreFactory`, `E::Bind: Bind`, `E::PrepareScreens: PrepareScreensUseCase`, `E::Locate: Locate`, `E::Instruments: Instruments` | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`); handed to inbound/lint |
| `ScreeningPassService::new` | `Sc: ScreenUseCase`, `I: Instruments` | the same edges |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or a store type by name | `E::Stores::worker(share)` in `open`, owned by operators' `FileBuffers` |
| a scheduler, thread, clock, cache, the disk | none: forbidden |
| another crate's service; the kit for the five unit services | through `new`; the holder enters the points |
| a global, static or singleton | none: forbidden |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `bench-hooks` feature and `cpu-time` (`thread_cpu`, `ScanClocks`) | the kit passed in; the run-counters adapter reads build 139's phases at execute's points |
| `VEC_STEP_TIME` print | dropped; the `execute.rule.evaluate` point |
| a screen pass-mode argument | screen's two methods: `contents` before the fill, `checks` after it |
| `ryo::node_counters` emitted unconditionally | lint's report adapter; execute returns `ScanCounters::{step_runs, nodes_made}` |
| `TM_CORPUS_INVENTORIES`, `TM_CORPUS_PROJECTS` | left behind with replay.rs (inbound/lint, edges/cli) |
| build 139's keep switch and parse cache | gone: no keep flag and no cache in any signature |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `execute.open`, `execute.open.host_tables`, `execute.open.seeded`, `execute.open.tree` | `ScanUseCaseImpl`, once per worker | no |
| `execute.share`, `execute.share.freeze`, `execute.share.declared_terms` | `ScanUseCaseImpl`, once per call | no |
| `execute.scan` (per file) and `execute.scan.demand`, `.read_parse`, `.named`, `.project_tables`, `.clear`, `.next_file` | `ScanUseCaseImpl` | yes |
| `execute.scan.contents`, `.fill`, `.checks`, `.publish` (per file) | `ScreeningPassService` | rules skipped or answered counted out of `.checks` |
| `execute.rule.frame`, `.coverage`, `.evaluate`, `.carry`, `.reachable_partials`, `.covered_empty`, `.locate` (per rule per file) | `ScanUseCaseImpl` | outcomes `productive`, `empty`, `refused` at `.evaluate` |
| `execute.carry.gather` (per carried step) | `ScanUseCaseImpl` | yes |
| `execute.close` | `ScanUseCaseImpl`, once per worker | no |

No engine code reads a clock. Build 139's clock keys (`ScanClocks`: `read_parse`, `screen`, `evaluate`, `bound_proofs`)
are filled only by the injected run-counters adapter at this crate's points: default and gate builds compose
`InstrumentsOff`, so they print 0 there; ryo-profile and the metered images carry real readings. `ScanClocks` is not on
the listing.

Places with deliberately no point: locating one row (per row), decoding a filled node cell (per cell), the file's line
count (per element), and the five unit services (`ScanningService`, `CarryingService`, `CrossingOriginsService`,
`CompletenessService`, `FileRelationsService`), which take no kit and are measured at the points around them. The point
type `ExecutePoint` and its `From<ExecutePoint> for PointName` are private.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Does execute ask the language for the file, or take a file already opened? | execute asks: `ScanFile` carries identity and bytes; `scan` lends the file through the language's numbered lend | Accepted | "one file" stays in one crate |
| 2 | Is there binding when a worker opens? | yes: `open` binds the worker's programs and merges its reader plan once per worker, as build 139 (M8); programs owns the binding code; a frozen set every worker reads is a later perf iteration | Accepted | move build 139's mechanism unchanged |
| 3 | Who gives a file its share of the cross-file data? | project, through `ProjectTables` | Accepted | one crate builds that data once |
| 4 | The screen and the steps both fill a file's facts | two ports, one cache behind them, with a test that a relation is filled at most once per file | Accepted | one fill per relation per file |
| 5 | What form do findings take on the worker? | the store's packed answer rows (`RuleAnswer::Rows { rows: S::Answers }`, made once per rule per file), as build 139 (M1); measured at the gate: row 18 on dagster, peak and retained answer bytes no worse than build 139 (58,324,039 bytes) | Made | row 18 rests on these rows |
| 6 | May same-layer crates import each other when acyclic? | yes: execute calls screen; project reads execute's output | Accepted | the graph stays acyclic |
| 7 | Main's per-step counting interface | dropped; per-file counts kept in `ScanCounters` | Accepted | nothing reads the per-step part |
| 8 | How many memory pools per worker? | one, lent back and forth between running a rule and filling facts; owned by operators' `FileBuffers` | Accepted | two pools would split the memory budget |
| 9 | Generic ports against `use-case-ports`' `Arc<dyn ..Port>` | generic ports, one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it | Settled | a `dyn` per cell read costs about +0.7% on dagster (table spike); row 39 rests on static reads |
| 10 | Build 133's work-allowance warning | not brought back; a later feature | Accepted | no code exists on main or build 139 |
| 11 | Three build 133 contracts with no fate | the per-file scan is `scan`, the text ids are the run dictionary's, the plan codec is dropped | Accepted | each has one home |
| 12 | Build 133's scan and load scenarios | restate the 17 whose behaviour exists; 7 stay at build 133 | Accepted | only behaviour that exists is tested |
| 13 | How host text is numbered | `open` lends lint's `HostTables::fill` the worker's dictionary mutably, beside a store writer | Accepted | as build 139 |
| 14 | May a port execute calls be lent the worker's dictionary and a store writer? | yes: `HostTables::fill` and `ProjectTables::file_tables`, within one call, never kept (PATTERN.md section 7) | Accepted | as build 139 writes into the worker's run |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| A rule ordinal is one per binding only if one load has one set of host declarations | domain/programs | assumed, not proved; how lint maps an ordinal back to (request, rule, slot) is not checked |
| One scratch per worker over every language, against build 139's per-language rounds | integrator | not measured |
| Lines naming a ryo_table type depend on the table contract | domain/table | domain/table/spike.md records its measurement |
