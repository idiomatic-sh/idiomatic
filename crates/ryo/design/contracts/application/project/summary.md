# project: one page
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.151; review.md): the page now matches api.txt (host tables are packed, the crate imports 11 crates with `tree`, 36 boundary tests); the code moves into seven small internal parts so no file passes 400 lines; one new decision (11: where the project population's cells live). No public line changed.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): this crate calls relations' `Description` (`needs_notes`) and the operators' `Profile` ledger (around the population and the cross-file run), as build 139's executor did; named on the listing's CALLS line. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

**What it does.** It owns the cross-file phase of a lint call: the rules that look across files. It holds what each file
hands over until its last reader. It reads the project's own facts (its manifests and layout) once per project. It runs
the cross-file rules once, after the last file, for every request of the call.

**Where that code is today.** Spread through the executor: the hand-over (`frontier.rs`), the project read
(`project.rs`), the joined input (`finish/population.rs`), the cross-file evaluation (`finish/session.rs` and its
helpers), the release and repeat bookkeeping (`replay/readers.rs`, `closed_workers.rs`) and one 223-line driver method,
`finish_projects`: about 4,400 lines and 183 public items, with no contract. It also reads the disk, which leaves.



**How it is measured.** Its services take the measuring kit through `new` (`CrossFileUseCaseImpl::new`, `ProjectPopulationUseCaseImpl::new`, `ReceiveUseCaseImpl::new`, `SpreadService::new`) and call it at 25 named points (`cross_file.project_population`, `cross_file.population.files`, `cross_file.population.entries`, `cross_file.population.observe`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What the crate offers: three use cases, one method each (TM 28 Nov), at ryo_cross_file::inbound::use_cases::<dir>::interface.
// `lint` calls them.
pub trait ProjectPopulationUseCase<S: Tables>: Send + Sync {   // PICKS 29 Nov, pick 4: the cells in the store
    /// Once per project per run, before the first file: the project's own facts, lent to each file's visit.
    fn project_population<'a>(&'a self, programs: &'a Programs, inputs: ProjectInputs<'a>) -> ProjectPopulation<'a, S::Packed>;
}
// DI 28 Nov (PATTERN.md rule 3): no method takes a store or is generic over one.
pub trait ReceiveUseCase<S: Tables>: Send + Sync {
    /// Once per file, after `scan`: pack what the file sent into the worker's store and keep it in its hand-over.
    fn receive(&self, file: FileHandover<'_, S>, scratch: &mut ScanScratch<'_, S>);   // the worker's scratch: store and layer
}
pub trait CrossFileUseCase: Send + Sync {
    type Store: Tables;   // the store of the factory injected at `new`
    /// Once per run, after the last file: run every request's cross-file rules over all the hand-overs; each job
    /// opens its own stores from that factory, on its own thread.
    fn cross_file(&self, run: CrossFileRun<'_, Self::Store>, handed: Handovers<Self::Store>)
        -> Result<CrossFileAnswers<Self::Store>, CrossFileError>;
}
// The hand-over: one per worker; one intake per file, given to execute's `scan` as its `CrossFileSink`.
impl<S: Tables> Handover<S> { pub fn new(programs: &Programs) -> Self; pub fn file(&mut self) -> FileHandover<'_, S>; }
impl<S: Tables> ryo_execute::CrossFileSink<S> for FileHandover<'_, S> { /* rows, none, notes, manifest */ }
pub struct Handovers<S>(pub Vec<Handover<S>>);
// The project's facts: lent to each file through execute's port; may this rule read them per file?
impl<K: TableRead + Send + Sync + 'static> ryo_execute::ProjectTables for ProjectPopulation<'_, K> { /* file_tables: the file's packed blocks read in place into the lent writers */ }
impl<K> ProjectPopulation<'_, K> { pub fn per_file(&self, rule: RuleOrdinal) -> ProjectReach; }   // PerFile | WholeProject
// What goes in.
pub struct ProjectInputs<'a> { inventory: &'a [FilePath], observe: &'a (dyn FileProject + Sync) }
pub struct CrossFileRun<'r, S> { programs: &'r Programs, requests: &'r [CrossFileRequest<'r, S>],
                                 budget: &'r (dyn Fn(RuleOrdinal) -> BudgetCheck + Sync) }   // Fits | Exceeds
pub struct CrossFileRequest<'r, S> { project: RequestProject<'r>, rules: &'r [RuleOrdinal],
                                     files: &'r [RequestFile<'r>], hosted: &'r [S::Packed] }   // REVIEW 29 Nov: packed, as api.txt (was S::Table)
pub enum RequestProject<'r, P: ryo_execute::ProjectTables + ?Sized = dyn ryo_execute::ProjectTables> { Read(&'r P), NotRead }   // PICKS 29 Nov, pick 4; FIXES 29 Nov: generic (read per file in the run), lint's P is ProjectPopulation<'_, S::Packed>
// CrossFileRun<'r, P> and CrossFileRequest<'r, P> carry the same P; cross_file<P>(&self, CrossFileRun<'_, P>, ..) [changed: FIXES 29 Nov: was `Read(&'r dyn ryo_execute::ProjectTables)`]
pub enum RequestFile<'r> { Read { file: FileId, version: &'r FileVersion }, Unread(FileId) }
// What comes out, once per run.
pub struct CrossFileAnswers<S> { rules: Vec<CrossFileAnswer<S>>, words: FrozenDictionary, unread: Box<[RequestUnread]>,
                                 workers_cpu: ChildCpu }   // PICKS 29 Nov: per request; RECHECK 29 Nov: the jobs' CPU for `project=`
pub struct RequestUnread { request: RequestNumber, files: Box<[Refused]> }
pub struct CrossFileAnswer<S> { request: RequestNumber, rule: RuleOrdinal, answer: RuleAnswer<S>, skipped, partial }  // [changed: FACT 29 Nov: was `partial_files, unknown`; `partial: Box<[CrossFilePartial]>`, each partial read with its file or the repository]
pub enum CrossFileError { WorkersFailed }
```

### PORTS

```rust
// The part the use case is handed through `CrossFileEnv` (PROFILING 29 Nov), swappable: where the call's cross-file work
// runs (the scheduler's workers for a large cohort, else one store); `SpreadService` is the crate's own. [changed: RECHECK 29 Nov: J3, A2: was "none"]
pub trait CrossFileSpread<S: Tables>: Send + Sync { fn spread(&self, jobs: CrossFileJobs<'_, S>) -> Result<JobAnswers<S>, CrossFileError>; }
```

### FACTORIES (not a contract)

```rust
// How an edge builds it, once (PROFILING 29 Nov): every service takes the kit `I: Instruments`. [changed: RECHECK 29 Nov: J3: was the three-argument `new` with the scheduler]
trait CrossFileEnv { type Stores: StoreFactory; type Locate: Locate; type Spread: CrossFileSpread<..>; type Instruments: Instruments; }
impl<E: CrossFileEnv> CrossFileUseCaseImpl<E> { pub fn new(language: Arc<dyn LanguagePort>, stores: E::Stores, locate: E::Locate, spread: E::Spread, kit: E::Instruments) -> Self; }
SpreadService::new(scheduler: Arc<dyn SchedulerPort>, kit: I)          // the cross-file jobs on the scheduler's workers
ProjectPopulationUseCaseImpl::new(language: Arc<dyn LanguagePort>, stores: F, kit: I)   ReceiveUseCaseImpl::new(kit: I)
```

`S: Tables` is the worker's memory pool for tables (the `store` crate). What crosses between workers is packed
(`S::Packed`), so no pool or unpacked table ever leaves its thread.

## The contract: what it promises

1. **The cross-file rules run once per run**, over every request at once, after the last file; never per file.
2. **A held table is released after its last reader**, in any request, inside `run`; no caller releases anything.
3. **Answers never depend on worker timing.** Hand-overs are joined in file order, so the same files give the same
   answers on one worker or ten.
4. **The project's facts are read once per project**, and each file's visit sees exactly the slice `run` reads.
5. **One answer type.** A cross-file rule answers with execute's `RuleAnswer`, as a per-file rule does, plus the files
   it skipped or read in part.
6. **No disk, no cache.** The disk is seen only through the `FileProject` handed in; no carried row is kept between runs.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `cross_file` may depend on exactly 12 crates (`table`, `tree`, `symbols`, `relations`, `operators`, `plan`, `programs`, `execute`, `language`, `scheduler`, `corpus`, `measure`) [changed: RECHECK 29 Nov: J3: + `measure`]; any other import fails to build. Thread-safety (`Send`/`Sync`) and the packed hand-over are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-cross_file` and `nu-hex-cross_file` (RECONCILE 29 Nov: was `crate-project`, `nu-hex-project`; inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | Restated from main: 36 boundary tests, the hand-over release cases (8 + 3 rows), withheld-input refusals (3 rows), the cross-file service tests (11) and budget tests (3), 8 compile-fail checks. Carried from the tip: 3 tests (release after last reader; a file's slice equals what `run` reads; the per-file route). One acceptance feature (1 test, 2 scenarios). Still to write: a shared contract test with planted bugs, a peak-memory test, and allocation and crossing tests of `receive`, `cross_file` and `file_tables`. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); the cross-file memory gains (peak 9,488 → 1,874 MiB; dagster 1,245 → 477 MiB) kept. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. The language contract already has a `ProjectUseCase` (a language reading its manifests). **Rename this crate
   `cross_file`**; its trait is already `CrossFileUseCase`.
   Accepted 29 Nov (owner: accept all picks for now): the crate is renamed `cross_file`: package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`; its trait is already `CrossFileUseCase`.
2. How a carried table crosses workers. **A finished table frozen read-only, which any worker reads with no copy**; no spill adapter is built (store decision 3).
   Accepted 29 Nov (owner: accept all picks for now): a carried table crosses workers as a finished table frozen read-only, read by any worker with no copy; no spill adapter is built.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): a carried table leaves the worker as build 139 carries it: `Tables::pack` is `World::carry` (`frontier.rs:304-405`), once per file per crossing at `CrossFileSink::rows`, into `S::Packed`, the tip's `population::Block`; the coordinator re-numbers each worker's blocks once (`Tables::renumber`, the tip's `CarriedBlock::receive`; `World::receive`, `frontier.rs:498-555`), and cross-file kernels read the joined blocks in place (`Population`); no `lend`. A frozen read-only table any worker reads is a later perf iteration. The pick above is withdrawn.]
3. Carried rows are never kept between runs; on an unchanged rerun the last cross-file answers are replayed and this
   phase is not entered. **Yes, as reworded.** Measured at the gate (decision 6).
4. The disk lookups for the project (today's `Environment`, `Authority`) **move to the corpus crate**, offered as the
   language's `FileProject`; this crate and execute see only that.
   Accepted 29 Nov (owner: accept all picks for now): the project's disk lookups (`Environment`, `Authority`) move to the corpus crate, offered as the language's `FileProject`.
5. Main's per-rule memory budget guard has no caller at the tip. **Restore it** as `CrossFileRun.budget`; a refused rule
   answers "over budget".
   Accepted 29 Nov (owner: accept all picks for now): main's per-rule memory budget guard is restored as `CrossFileRun.budget`; a refused rule answers "over budget".
6. The warm and one-edit runs. Measured at the gate: **Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md) beyond their measured noise floor, build 139 re-measured in the same window (gate-outcome.md)** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars), this sheet and the cache's together.
7. `project` imports `execute`, a crate in the same layer. **Allow same-layer imports when there is no loop**, written
   into the plan.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`project` imports `execute`), written into the plan.
8. Who works out a cross-file finding's line and column? **`run` does**, from the bytes each file was read with, using
   locate code shared with execute.
   Accepted 29 Nov (owner: accept all picks for now): `run` works out a cross-file finding's line and column from the bytes each file was read with, using the locate code shared with execute.
9. The tip's reuse of one rule's intermediate result in another (no measured gain of its own): Made 28 Nov (owner:
   make it now): **not carried**; no listing has a line for it.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M17): `Reuse` is carried: a node result seeded from the reuse memo (`session.rs:205-221`) through operators' `FileBuffers::seed`; dropping it is a later perf iteration. The pick above is withdrawn.]
10. Files a cross-file rule could not read were reported once per call. **Per request**, so each report says its own.
   Accepted 29 Nov (owner: sure.): per request.
11. Where the project's own facts are kept between files. Today they sit in a plain list per file, outside the memory pool
   for tables, which the "hot data stays in the store" rule refuses. **Keep them in the pool**, packed once per file, so
   each file's share is read from there (this changes four public lines here and the callers in lint, the SDK and the
   command line). The other way: keep today's plain list and exempt this one folder from the rule.
   Accepted 29 Nov (owner: "sure whatever those look fine"): A: the store holds them: `ProjectPopulationUseCaseImpl<P, F>::new(language, profile, stores)` opens a store for the read, the language fills it through `RowWriter`, each relation is packed once per file (`Tables::pack`), and `ProjectPopulation<'a, S::Packed>` holds the blocks; `file_tables` writes each file's share into the lent writers by reading the block in place (build 139's `slice`), so execute's `ProjectTables` signature is unchanged; lint holds `Arc<dyn ProjectPopulationUseCase<S>>` directly and lends the population to the cross-file run as `&dyn ProjectTables`.

## Callers to update

Applied 28 Nov (DI, bead .114): lint calls `receive(handover, &mut scratch)` and `cross_file(run, handovers)` (no store, no opener); execute's `ProjectTables::file_tables` hands the worker's `ScanScratch`; the SDK and the command line pass a clone of their `Stores` to `CrossFileUseCaseImpl::new`.

Applied 28 Nov (reconcile). lint steps 6-7: `Handover::file()` handed to `scan` as its `CrossFileSink`, then `receive(handover, &mut scratch)` (DI 28 Nov; was `receive(handover, store, words)`); `CrossFileRequest` with `RequestProject`/`RequestFile`; `observe` always given. corpus 5b: the bridge over every request's corpus value is its `FileProject` (no memo-less second one). execute sheet: `CrossFileSink`/`FileHandover` throughout. screen: `CrossFileSink::none` (already).

Applied 28 Nov (domain reconcile): `S: Tables`, `&impl Lookup`, `Run::run`; concepts `population/` (`Population`) and `carry/` (`Carry`, was `handover/`) under nu-hex 0.4.0.

**Full detail for a builder:** `sheet.md` (about 890 lines) and `api.txt` (about 190 lines). You don't need them to decide.
