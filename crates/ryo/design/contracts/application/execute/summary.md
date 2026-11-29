# execute: one page
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.150; review.md): no call hands out the worker's store any more (checklist C2). The request's host tables are made when a worker opens, from a new port `HostTables` lint implements; a file's project tables are written through store writers execute lends to `ProjectTables`; execute packs what crosses before `CrossFileSink::rows`. The promises, the code block and the enforcement table now match the listing (J3). Decision 14 is decided (PICKS 29 Nov) [changed: RECHECK 29 Nov: J3: was "new and open"].
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): the scan opens an operators' `Profile` ledger scope per rule step (`scope`), as build 139 did; named on the listing's CALLS line. The per-file inputs answer `PlanInputs<S>` handles (D2); the probe's scan body type-checks. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

**What it does.** Takes one source file and the rules already prepared for it, runs the rules that could match, and
hands back that file's findings in one go.

**Where that code is today.** Mostly one function, `visit` in the executor (`check_session.rs`): 790 lines, 17
parameters. It also prepares rules, screens them, writes cross-file state and reads files from disk. The new crate
keeps only "run one file"; the rest goes to the crates that own it.



**How it is measured.** Its services take the measuring kit through `new` (`ScanUseCaseImpl::new`, `ScreeningPassService::new`) and call it at 21 named points (`execute.open`, `execute.open.host_tables`, `execute.share`, `execute.scan`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What the crate offers: one use case, one method (TM 28 Nov), at ryo_execute::inbound::use_cases::scan::interface.
// DI 28 Nov (PATTERN.md rule 3): no method takes the store or is generic over it; `Store` is the injected factory's.
pub trait ScanUseCase: ScanWorkers + Send + Sync {
    /// Once per file: screen it, run the rules that survive, return its findings and what it carries cross-file.
    fn scan<X: CrossFileSink<Self::Store>>(&self, file: ScanFile<'_>, scratch: &mut ScanScratch<'_, Self::Store>,
                                           findings: &mut FileAnswers<Self::Store>, cross_file: &mut X) -> Result<ScanCounters, ScanError>;
}
// Its handle: once per worker, on that worker's thread, the worker's store (from the injected factory), buffers and
// dictionary layer are made into the scratch; `close` ends them there, giving the pool's share back.
pub trait ScanWorkers { type Store: Tables; type Shared<'p>: Sync;                 // [changed: RECHECK 29 Nov: J3: FIXES 29 Nov's `share`]
                        fn share<'p>(&self, inputs: ScanInputs<'p>) -> Self::Shared<'p>;   // once per call, before the jobs spread
                        fn open<'s, 'p>(&self, shared: &'s Self::Shared<'p>, share: WorkerShare) -> ScanScratch<'s, Self::Store>; }
impl<'p, S: Tables> ScanScratch<'p, S> { pub fn close(self); pub fn symbols(&self) -> &Dictionary; /* the worker's dictionary; no call lends the store */ }
pub struct EnabledRule { rule: RuleOrdinal, syntax: SyntaxGate, rows: RowKeeping, request: RequestPlace }   // enums, no bool
// What goes in.
pub struct ScanInputs<'p> { programs: &'p Programs, rules: &'p [RuleOrdinal], languages: &'p [ScanLanguage<'p>],   // ScanLanguage { connection, linked, screen: &ScreenLanguage }
                            // [changed: RECHECK 29 Nov: J3: no `unclaimed: &Screens`: `open` prepares the screens per worker (M14, RECONCILE 29 Nov)]
                            paths: &'p [SourcePath<'p>],
                            hosted: &'p [&'p dyn HostTables] }   // each request's host rows; `open` writes them into the worker's store
pub struct ScanFile<'f> { file: FileId, path: SourcePath<'f>, language: FileLanguage,
                          read: Result<&'f FileVersion, &'f CorpusError>, rules: EnabledRules<'f>,
                          observe: &'f dyn FileProject,                  // called only by a language that reads the repository
                          project_tables: &'f dyn ProjectTables, .. }  // called only for project relations
pub enum FileLanguage { Claimed(LanguageNumber), Unclaimed }   // LanguageNumber: this crate's, the place in `languages`; Unclaimed: only path and host rules run
// What comes out, once per file.
pub struct FileAnswers<S> { rules: Vec<RuleOutcome<S>> }   // the file's own findings only: RuleOutcome { rule, answer }
pub enum RuleAnswer<S> { Empty { .. }, Rows { rows: S::Answers, .. }, Refused(FileRefusal) }   // the store's packed answer rows
pub struct ScanCounters { skipped, certified, evaluated, productive, empty, .., distinct_pairs, literal_positions, visit_projects, clocks: ScanClocks }
impl ScanScratch { fn open_counters(&self) -> OpenCounters; }   // requirement_bindings, requirement_programs, per worker (RECHECK 29 Nov: build 139's CHECK_SESSION keys)
pub enum ScanError { NotDelivered, Walk(WalkError), ProjectTables(FileRefusal) }
// `clocks` are build 139's `read_parse`, `first`, `second`, read through the kit's RunCounters slot (O8) [changed: RECHECK 29 Nov: J3] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and every gate image compose `AllOff`, so these RunCounters reads answer `ThreadCpu(0.0)` and the clock keys print 0 there; their readings come from the measuring images (`*_metered` with `RYO_INSTRUMENTS=run_counters`), where the per-phase comparison with build 139 runs (profiling.md 1.7)]
```

### PORTS

```rust
// The part the use case is handed through `ScanEnv` (PROFILING 29 Nov), swappable: one file's screening, the screen's two
// passes with the fill between and the `Answered` rows published (M15); `ScreeningPassService` is the crate's own. [changed: RECHECK 29 Nov: J3, A2]
pub trait ScreeningPass<S: Tables>: Send + Sync { fn pass(&self, file: &ScanFile<'_>, scratch: &mut ScanScratch<'_, S>) -> ScreenedFile; }
// What it must be handed: a file's share of the cross-file data (implemented by `project`; a value trait, not a port).
pub trait ProjectTables: Sync {
    /// Once per file, only when one of its rules reads a project relation.
    /// `notes`: the bytes also sent to `CrossFileSink::notes`, empty when the language writes none.
    /// `fills[n]` is a writer of the worker's store for `wanted[n]`; Symbol cells are numbered in `words`.
    fn file_tables(&self, file: FileId, notes: &Bytes, language: FileLanguage, wanted: &[Relation],
                   words: &mut Dictionary, fills: &mut [&mut dyn TableFill]) -> Result<Vec<PartialRead>, FileRefusal>;
}
// What it must be handed: each request's host tables as cells (implemented by `lint`), written by `open`.
pub trait HostTables: Sync {
    fn shapes(&self) -> &[Shape];                                                        // the declared host relations, in order
    fn fill(&self, relation: HostedNumber, words: &mut Dictionary, fill: &mut dyn TableFill);   // one relation's rows
}
// What it must be handed: where a file's cross-file contributions go (implemented by `project`; a value trait).
// A file with nothing that crosses calls none of these.
pub trait CrossFileSink<S: Tables> {
    fn rows(&mut self, file: FileId, crossing: CrossingOutput, rows: S::Packed, partial: &[PartialRead]);   // packed by execute
    fn none(&mut self, file: FileId, crossing: CrossingOutput, partial: &[PartialRead]);   // proved: no rows for it
    fn notes(&mut self, file: FileId, notes: Bytes);                                         // the language's project notes
    fn manifest(&mut self, file: FileId, text: ManifestText);                                // Cargo.toml, pyproject.toml, ...
}
```

### FACTORIES (not a contract)

```rust
// How an edge builds it, once: every long-lived collaborator goes in at `new`, the store factory among them (rule 3, form B:
// the use case holds screen's service, so its collaborators are one environment the edge names).
pub trait ScanEnv: Send + Sync { type Stores: StoreFactory; type ScreeningPass: ScreeningPass<..>; type Run: Run<<Self::Stores as StoreFactory>::Store>;
                                 type Bind: Bind; type PrepareScreens: PrepareScreensUseCase; type Locate: Locate; type Instruments: Instruments; }
impl<E: ScanEnv> ScanUseCaseImpl<E> { pub fn new(pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind,
                                              prepare: E::PrepareScreens, locate: E::Locate, kit: E::Instruments) -> Self; }   // decision 9, settled
ScreeningPassService::new(screen: Sc, kit: I)   // Sc: ScreenUseCase, I: Instruments
// [changed: RECHECK 29 Nov: J3: seven collaborators (PROFILING, RECONCILE 29 Nov); was `new(screen, run, stores, bind)` with four]
```

`Store` (and `S` in a value's type) is the worker's memory pool for tables (the `store` crate). It is fixed when the edge
builds the use case, by the factory it injects (`ryo_store::Stores`, or a test's fixture factory), not passed to any call; it
stays a type, never a `dyn` object, so the hot path makes no indirect calls.

## The contract: what it promises

1. **One file in, one answer out.** `scan` reads the file once and returns all its findings in one value. There is
   no callback per found row. What the cross-file phase needs goes to `CrossFileSink` during the same read.
2. **Set-up once per worker, never per file.** `open` binds the worker's programs, merges its reader plan, seeds its
   dictionary and makes the request's host tables, once, as build 139's visit set-up does (M8); it compiles nothing.
   `scan` binds nothing. [changed: REVIEW 29 Nov: J3: M8; was "Nothing is prepared per worker. `open` only reads the shared prepared rules; it never compiles, binds or copies them. It makes only the worker's own state (its store, from the injected factory, and its dictionary layer)."]
3. **Each fact is filled at most once per file**, and only if a rule or the screen actually reads it.
4. **Memory stays on its worker.** Tables are made in the worker's store, which `open` makes on that worker's thread
   from the injected factory and `close` ends there; no call hands a store in or out (DI 28 Nov), not even to the caller:
   what lint and project write goes in through store writers execute lends [changed: REVIEW 29 Nov: C2]
5. **Nothing is optional.** Every input is always handed; a part a file does not need is simply not called.
6. **It touches nothing outside.** No disk reads (the caller passes the file's bytes in), no cross-file state, no
   kept cache, no threads.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `execute` may depend on exactly 11 crates (`table`, `tree`, `symbols`, `relations`, `operators`, `plan`, `programs`, `screen`, `language`, `corpus`, `measure`) [changed: RECHECK 29 Nov: J3: + `measure`] [changed: REVIEW 29 Nov: J3: was 9, without `plan`]; any other import fails to build. Thread-safety (`Send`/`Sync`) and the fixed pool type are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-execute` and `nu-hex-execute` (inside: `inbound` → `application` → `domain`/`outbound`, never back); `layer-order` (application never imports inbound or edges). | pre-commit and CI |
| Contract tests in the crate | (a) the language is asked once per file; (b) a fact is filled at most once per file, and never if unread; (c) `scan` binds nothing after `open` (M8); (d) `open` writes each request's host tables once. Plus 99 of main's 149 boundary tests restated here and 13 of build 133's scan scenarios [changed: REVIEW 29 Nov: J3: was "(c) `open` binds nothing. Plus the restated boundary tests from main (149 there) and the 22 scan scenarios from build 133"]. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Should `execute` ask the language for the file itself, or be handed a file the language already opened?
   **It asks**: that keeps "one file" in one crate.
   Accepted 29 Nov (owner: accept all picks for now): `execute` asks the language for the file itself; "one file" stays in one crate.
2. No binding when a worker opens: **the prepared rules are frozen and only read**; binding and the reader plan are programs' load, once (perf row 13).
   Accepted 29 Nov (owner: accept all picks for now): no binding when a worker opens: the prepared rules are frozen and only read; binding and the reader plan are programs' load, once.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): `open` binds the worker's programs and merges its reader plan, once per worker, as build 139's visit set-up does (`check_session.rs:951-991`); programs owns the binding code and execute calls it at `open`. The frozen set every worker reads (perf row 13, a parked prototype, never measured on build 139) is a later perf iteration. The pick above is withdrawn.]
3. Who gives a file its share of the cross-file data? **`project`, through `ProjectTables` above**, so one crate
   builds that data once.
   Accepted 29 Nov (owner: accept all picks for now): `project` gives each file its share of the cross-file data, through `ProjectTables`.
4. The screen and the steps both fill a file's facts. **Two ports, one cache behind them**, with a test that a relation is filled at most once per file.
   Accepted 29 Nov (owner: accept all picks for now): two ports, one cache behind them, with a test that a relation is filled at most once per file.
5. Findings stay as tables in the worker's memory pool rather than a separate packed format. Made 28 Nov (owner: make it now): **yes.** Measured at
   the gate: row 18 on dagster, peak and retained answer bytes no worse than build 139 (58,324,039 bytes retained).
   [changed: MOVE 29 Nov (owner, 29 Nov: "i thought the entire point of this was to take what we already learned and just put it into a sensible architecture that would allow us to continue iteating on perf"; mechanisms.md M1): packed answer rows as today, owned by store: one `Row { layout, words, place }` per kept row, the layout shared per emit and the words in the answer dictionary behind its lock (`answer.rs:16-30`, `:100-105`, `:293-340`; `report.rs:5-9`), held in the store's `AnswerRows` (`Tables::Answers`, made once per rule per file by `Tables::answers` from the located table); `RuleAnswer::Rows { rows: S::Answers }`. Row 18 (retained answer rows 329 -> 58 MB) is these rows. Answers as store tables is a later perf iteration. The pick above is withdrawn.]
6. May crates in the same layer import each other when there's no loop (`execute` calls `screen`; `project` reads
   `execute`'s output)? **Yes**, written into the plan's import rules.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`execute` calls `screen`; `project` reads `execute`'s output), written into the plan's import rules.
7. Main's per-step counting interface (`ObserverPort`; nothing reads it on the perf branch): **drop the per-step
   part, keep per-file counts** in `ScanCounters`.
   Accepted 29 Nov (owner: accept all picks for now): main's per-step observer is dropped; per-file counts are kept in `ScanCounters`.
8. Running a rule and filling facts both need the worker's memory pool. **One pool, lent back and forth**: two pools
   would split the memory budget.
   Accepted 29 Nov (owner: accept all picks for now): one memory pool per worker, lent back and forth between running a rule and filling facts.
9. The scan use case holds the screen and the run as type parameters, against Tastemaker's `use-case-ports` (a use case holds each collaborator as `Arc<dyn ..Port>`). Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3: collaborators injected at `new` as generic parameters; this one, holding screen's service, takes one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112), and perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.
10. Build 133 warned when a rule's work in a file passed an allowance; the code is gone. **Not brought back**; a later feature.
   Accepted 29 Nov (owner: sure.): not brought back.
11. Three build 133 contracts had no fate: **the per-file scan is this crate's `scan`, the text ids are the run dictionary's,
   and the plan codec is dropped.**
   Accepted 29 Nov (owner: sure.): as recommended.
12. Build 133 had scan and load scenarios the restored files left out. **Restate the 17 whose behaviour exists**; the
   allowance, statistics and pack scenarios stay at build 133.
   Accepted 29 Nov (owner: sure.): 17 restated, 7 left at build 133.
13. Host rows carry text; lint must number it in the worker's dictionary as it builds the host tables. **Lend the dictionary
   mutably beside the store**, as build 139 does.
   Accepted 29 Nov (owner: sure.): the dictionary is lent mutably.
   [changed: REVIEW 29 Nov: C2: still lent mutably, now by `open` to lint's `HostTables::fill`, beside a store writer; `ScratchParts` (which handed out the store) goes]
14. A port execute calls (`HostTables`, `ProjectTables`) is lent the worker's dictionary and a store writer, as the
   language's fill is; the pattern's rule says no method takes a dictionary as an argument. **Lend them, as build 139 writes
   into the worker's run, and say so in the pattern.**
   Accepted 29 Nov (owner: "sure whatever those look fine"): execute lends `HostTables::fill` and `ProjectTables::file_tables` the worker's dictionary and the store writers for one call, as build 139 writes into the worker's run; PATTERN.md section 7: lent within one call, never kept (pick 1).

## Callers to update

Applied 28 Nov (DI, bead .114): lint opens each worker with `scan.open(inputs, WorkerShare)` (no store of its own), project's `receive` and `ProjectTables::file_tables` take the worker's `ScanScratch`; the SDK and the command line pass `Stores::new()` to `ScanUseCaseImpl::new` through their `ScanEnv`.

Applied 28 Nov (reconcile). project: `ProjectTables::file_tables` takes the file's notes as `&Bytes` (the bytes sent to `CrossFileSink::notes`; was `&FileNotes`), `ProjectInputs.observe` plain; language: `NumberedReader::visit`, `NamedRequest.project` take `&dyn FileProject` (already on its listing); lint step 5: every `ScanFile` gets a `FileLanguage`, `observe` and `project_tables`.

Applied 28 Nov (domain reconcile): `S: Tables` (was `TablePort<Writer: TableFill>`), `R: Run`; `src/domain/scanning/` is a concept with interface `Scanning` and its values out of `types/` (nu-hex 0.4.0).

Applied 29 Nov (REVIEW, C2): lint implements `HostTables` per request and hands them in `ScanInputs.hosted` (no host table of its own, no `ScanFile.hosted`), decodes through `ScanScratch::symbols`; project implements `ProjectTables::file_tables` over lent fills and takes `CrossFileSink::rows` packed. Listed in review.md for the reconcile pass.

**Full detail for a builder:** `sheet.md` (983 lines) and `api.txt` (225 lines). You don't need them to decide.
