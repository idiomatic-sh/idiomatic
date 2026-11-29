# lint: one page
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.157, REVIEW-CHECKLIST.md; review.md beside the sheet): `query run`'s call is its own use case, `RowsUseCase::rows(request)`, with the memory port given when it is built (A2, C1, C3); promises 2 and 5 now say what build 139 does and the listing keeps (screens per worker job, M14; the thread-local session on the owner thread, M19); the crate count is 15. Lines changed end `[changed: REVIEW 29 Nov: ..]`.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the path globs move here whole from corpus (the Tastemaker finding `plugin-schemas`: their `schemas.rs` must stand at a port, and the port, `PathGlobsPort`, is lint's): `Glob`, `GlobSchema`, `PathGlobs`, `PathGlobsError`, `ListedNumber`, the `TryFrom<GlobSchema> for Glob` in `src/outbound/path_globs/schemas.rs`, the globset adapter behind `factory::globset()`; build 139's `PathFilter` unchanged (promise 7). Lint also calls the operators' `Profile` (`flush` once per round, as build 139's session did). [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

**What it does.** Takes a list of lint requests (rules plus the files to check), runs them all as one job, and hands
back one report, or one refusal, per request, in the order they were asked. The same run answers `query run` as one
finished table (`rows`). [changed: REVIEW 29 Nov: A2]

**Where that code is today.** Inside the SDK, not in a crate of its own: the SDK's lint folder is 2,523 lines, most of
it one 911-line file that keeps a hidden session per linter in a thread-local map and drives the executor directly.
Core's old `LintUseCase` trait (541 lines with its types) has no implementor; the new crate puts the call behind it.



**How it is measured.** Its services take the measuring kit through `new` (`LintUseCaseImpl::new`, `RowsUseCaseImpl::new`) and call it at 16 named points (`lint.lint`, `lint.rows`, `lint.rows.memory`, `lint.lint.admit`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (6). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What the crate offers, at ryo_lint::inbound::use_cases::{lint, rows}::interface (TM 28 Nov). The SDK's `Linter` calls `lint`;
// the SDK's `query::run` and the command line's `query run` call `rows`. REVIEW 29 Nov (A2, C1, C3): one method each; the
// memory budget is given when the rows use case is built, not per call.
pub trait LintUseCase: Send + Sync {
    /// Once per call: many requests in, one result per request out, in request order.
    fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;   // [changed: RECHECK 29 Nov: J3: the listing's answer; the `LintRound` below is withdrawn] PICKS 29 Nov, pick 7: LintRound { reports: Vec<Result<LintReport, LintError>>, ledger: LedgerLines }  // [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
}
pub trait RowsUseCase: Send + Sync {
    /// Once per `query run`: run the queries over a folder and answer the finished table, held to a memory budget.
    fn rows(&self, request: RunRequest) -> Result<RunReport, LintError>;
}
// What goes in.
pub struct LintRequest { source_language, root, rules: BTreeMap<RuleId, Rule>, files, hosted, corpus: Corpus, .. }
pub struct Rule { query: RyoQlQuery, parameters, include, exclude, .. }
pub enum Corpus { Given(Vec<CaseSource>), Disk(CorpusListing) }
pub struct RunRequest { root, queries: Vec<RyoQlQuery>, limit: RowLimit }   // RowLimit::DEFAULT is 20
// What comes out.
pub struct LintReport { findings: Vec<Finding>, unread, unknowns, skipped }
pub struct Finding { rule: RuleId, subject: Slot, key, place: Place, columns }
pub struct RunReport { columns: Vec<Heading>, rows: Vec<Row>, unread, total, shown }
pub enum LintError { Unrunnable { id, reason }, MissingParameter { id }, Rule { id, error }, TooLarge { .. }, .. } // 16
// The crate's measuring points, each with its stable name (`lint.lint.read` ..), PROFILING 29 Nov. [changed: RECHECK 29 Nov: J3]
pub enum LintPoint { Lint, Rows, Memory, Admit, AdmitChunk, Globs, Kept, Load, Route, Job, Read, HostTables, CrossFile, Keep, Decode, DecodeChunk }
```

### PORTS

```rust
// What the rows use case is built with: how much memory there is (its own port; `outbound::memory::factory::sysinfo` is the real one).
pub trait MemoryPort: Send + Sync {
    fn budget(&self) -> Result<MemoryBytes, MemoryError>;
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError>;
}
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
// PICKS 29 Nov: pick 5: no `CachePort` here: lint holds the cache's own `ryo_cache::..::CachePort`; pick 4: no `PopulationPort`:
// lint holds `Arc<dyn ryo_cross_file::..::ProjectPopulationUseCase<S>>`; pick 7: `lint` answers `LintRound { reports, ledger }`.  // [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
// FIXES 29 Nov: no `CorpusPort` here either (pick 5's fix applied to corpus): `disk_corpus` and `given_corpus` return
// `Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort>`, the corpus's own port, with no forwarding adapter.
pub trait PathGlobsPort: Send + Sync {
    fn compile(&self, &[Glob]) -> Result<PathGlobs, PathGlobsError>;
    fn parse(&self, &Glob) -> Result<(), PathGlobsError>;
    fn select(&self, &[ryo_language::FilePath], &[&PathGlobs], &PathGlobs, &mut Vec<ListedNumber>);
}
// DATAFLOW 29 Nov: the glob types are lint's (moved from corpus); a glob is made only through `Glob::try_from(GlobSchema)`, in schemas.rs.
pub struct Glob;  pub struct GlobSchema(Box<str>);  pub struct PathGlobs;  pub struct ListedNumber(u32);
pub enum PathGlobsError { Refused { glob: GlobSchema, reason: GlobRefusal } }
```

### FACTORIES (not a contract)

```rust
// How an edge builds it, once: every crate lint calls, named, in one struct.
// `disk_corpus(root, beside)` makes a corpus over a folder; `given_corpus(files)` one over files held in memory.
// FIXES 29 Nov: each returns the corpus's own `CorpusPort`, boxed; the scan's `share(inputs)` is called once per call, `open(&shared, share)` per job.
// TM 28 Nov: what is crossed once per call or request is an `Arc<dyn ..Port>` (LoadPort, ScreensPort, PopulationPort are lint's
// own, one adapter each). DI 28 Nov (PATTERN.md rule 3, form B): the three use cases lint holds are one environment the edge
// names; lint holds no store and no opener: the factory is injected into scan and cross-file, which open the worker stores.
pub trait LintEnv: Send + Sync { type Scan: ScanUseCase; type Receive: ReceiveUseCase<..the scan's Store..>;
                                 type CrossFile: CrossFileUseCase<Store = ..the scan's Store..>;
                                 type Spread: SpreadUseCase; type Instruments: Instruments; }
pub struct LintPorts<E: LintEnv> { languages, load, population, scan: E::Scan, receive: E::Receive,
                                   cross_file: E::CrossFile, disk_corpus, given_corpus, globs, cache, refusal, scheduler,
                                   spread: E::Spread, workers, instruments: E::Instruments }
// [changed: RECHECK 29 Nov: J3: as api.txt: + `Spread`, `Instruments` (the kit, `ryo_scheduler::GateKit` in the product), `refusal`; no `screens` (RECONCILE 29 Nov)]
impl<E: LintEnv> LintUseCaseImpl<E> { pub fn new(ports: LintPorts<E>) -> Self; }   // decision 7, settled
pub struct RowsPorts<E: LintEnv> { lint: LintPorts<E>, memory: Arc<dyn MemoryPort> }   // REVIEW 29 Nov: A2, C1
impl<E: LintEnv> RowsUseCaseImpl<E> { pub fn new(ports: RowsPorts<E>) -> Self; }
pub fn print_measurement();   // benchmark builds only: prints the `CHECK_SESSION live` line
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
pub fn memory::factory::sysinfo(MemoryBudget) -> impl MemoryPort;
pub fn load::factory::programs<L: ryo_programs::Load + 'static>(L) -> impl LoadPort;
// [changed: RECHECK 29 Nov: J3: `screens::factory::screen` and `ScreensPort` are gone (RECONCILE 29 Nov: execute prepares the screens)]
pub fn path_globs::factory::globset() -> impl PathGlobsPort;   // DATAFLOW 29 Nov: the globset adapter itself, moved from corpus
```

The per-file parts are type parameters fixed at build time (no indirect call per cell); edges hold one `Box<dyn LintUseCase>` or `Box<dyn RowsUseCase>`.

## The contract: what it promises

1. **N requests in, N results out, in order.** A refused request gets its own error; the others still answer.
2. **One preparation per call.** Every request's rules become one load and the files are spread over the workers
   once, however many requests there are; each worker prepares the screens once per language, as build 139 does.
   [changed: REVIEW 29 Nov: J3, M14: was "screens are prepared once per language"]
3. **The cache is asked first.** A request whose files and rules are all kept is answered without loading or running
   anything; whatever the cache should keep is on disk before `lint` returns.
4. **Each file is read once per pass, inside its worker, and a call makes one pass over its files, as build 139 does**
   [changed: SEMANTIC 29 Nov (bead .163): was "Each file is read once per call", which forbade a phase before the per-file
   one (REVIEW-CHECKLIST.md M4: whole-program knowledge first, then per-file rules using it), since that phase reads every
   file first; today's figure is unchanged (one pass, so once per call); a second pass is an owner decision with its own
   gate figures (semantic.md)], and no bytes are held between steps: memory follows the
   files being worked on, not the workspace. What crosses files goes to `project` during that one read. Each worker's
   store is opened by the scan use case from its injected factory (`scan.open(inputs, share)`, the share being the
   job's active workers); lint never holds or passes a store.
5. **What one call keeps for the next is lint's own.** The last prepared rules, screens and glob matchers sit in a
   thread-local session reached on the worker pool's owner thread, as build 139 does; nothing of it is public, and a call
   made from inside another scheduler job does not deadlock. [changed: REVIEW 29 Nov: J3, M19: was "No thread-local
   session, no run on the owner thread; two callers on one linter run side by side", which MOVE 29 Nov withdrew]
6. **Rules in `rows` and in every request are numbered by their query's place, from 1**, so an edge can find and word a refused rule.
7. **One path-glob implementation**, with the fast literal and prefix search, giving the same files as a plain scan
   (moved from corpus with the path globs, DATAFLOW 29 Nov; was corpus' promise 6).

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `lint` may depend on exactly 16 crates, `measure` (the kit) among them [changed: RECHECK 29 Nov: J3: was 15] (and `globset`, for the path globs, DATAFLOW 29 Nov) (`table`, `tree`, `symbols`, `relations`, `operators`, `ryoql`, `plan`, `programs`, `screen`, `execute`, `project`, `language`, `corpus`, `cache`, `scheduler`): no other inbound crate and no `store`. A compile-time check that `Box<dyn LintUseCase>` and `Box<dyn RowsUseCase>` are `Send + Sync`. [changed: REVIEW 29 Nov: J3: was "14 crates", without `tree`] | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-lint` and `nu-hex-lint`; the stale `pipeline` spec re-pointed at this crate; the stale lint allocation entry re-pointed or removed with a reason. | pre-commit and CI |
| Contract tests in the crate | The contract test every implementor runs (3 cases); main's 19 use-case tests (97 cases), 4 scenario examples and `open`'s 3 tests restated; the SDK's 42 lint tests carried; the whole-path allocation test restored. New seam tests: one load per call for N requests; one screen per language; a full cache hit calls neither load nor scan; `rows` checks memory before reading (in the rows use case's own tests); a nested call at 1, 2 and 10 workers; files shared by requests with different host rows. The command line's 45 frozen `query run` answers prove `rows` byte for byte. From corpus (DATAFLOW 29 Nov): the globs contract (3 rows), its globset adapter (2 tests), the globs fake (1 test), `select` equals a plain scan. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Many request words (rule id, path, parameter name, language name) are defined twice today, once in the SDK and once
   in the crate that owns the idea. **One definition each, in its owner; lint keeps only lint's own words.**
   Accepted 29 Nov (owner: accept all picks for now): one definition per request word, in its owner; lint keeps only lint's own words.
2. `query run` needs the same run as lint but prints a table. **A second call, `rows`, that returns the finished
   table**, with the memory budget passed to that call only; the SDK's `Linter` still shows only `new` and `lint`.
   [changed: REVIEW 29 Nov: A2, C1, C3: the second call is its own use case, `RowsUseCase`, and the budget's port is given
   when the rows use case is built (the edges build one per `query run`); only it holds the port, so the pick stands]
   Accepted 29 Nov (owner: accept all picks for now): a second call, `rows`, returns the finished table, with the memory budget passed to that call only.
3. Today an identical later call is answered from a short list of past answers: a second cache, whose hashing cost
   about 600 million instructions to reuse 205 of 46,831 calls. Made 28 Nov (owner: make it now): **drop it.** Measured
   at the gate: the Tastemaker check at one and ten workers no slower than build 139 beyond its noise floor (gate-outcome.md; floor only: Tastemaker stays pinned, so it measures the old SDK).
4. What one call keeps for the next. **Kept answers live in the cache; lint privately keeps the last prepared rules
   and glob matchers behind a short lock.** No thread-local session, and nothing of it public.
   Accepted 29 Nov (owner: accept all picks for now): kept answers live in the cache; lint privately keeps the last prepared rules and glob matchers behind a short lock; no thread-local session.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M19): lint keeps its last `Programs`, `Screens` and glob matchers in a thread-local session reached on the pool's owner thread, as build 139's `SESSIONS` (`session/entry.rs:3-5`); what the session holds is smaller (decision 3 and the cache's decision 1); a lock with no owner thread is a later perf iteration. The pick above is withdrawn.]
5. Contracts lint no longer calls: `OpenUseCase` folds into lint, the row writer goes to the command line, the
   line/column helper to `execute`. **As listed; `OpenUseCase` needs your yes**, since a designed use case is folded.
   Accepted 29 Nov (owner: accept all picks for now): as listed: `OpenUseCase` folds into lint, the row writer goes to the command line, the line/column helper to `execute`.
6. Warm reruns: build 139 answers a Django rerun in 68.8 ms CPU (measured 28 Nov, one worker; the stage-3 bar is 32 ms); the drafted cache measured 87 ms. Measured at the gate: **Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md) beyond their measured noise floor, build 139 re-measured in the same window (gate-outcome.md)** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars),
   with the cache replaying cross-file answers; if either is slower, the sheets change, not the bar.
7. The lint use case keeps its scan, receive and cross-file use cases generic against Tastemaker's `use-case-ports`; every other collaborator is an `Arc<dyn ..Port>`. Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3, form B: one environment `LintUseCaseImpl<E: LintEnv>`; the store opener `St` goes, since the factory is injected into scan and cross-file). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112); perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.
8. Main's report also carried per-call work counts, rows per feature, cross-file hand-overs and project dependencies; nothing
   fills them at the tip. **Drop all four.**
   Accepted 29 Nov (owner: sure.): drop all four; the code behind them stays behind.
9. The report names `rows`, `columns` (query run's table, a finding's columns, a host's rows) and `Slot` (a value or
   nothing) read like the layout words the review checklist bans (B5). They are the SDK's names for what users see, not
   how memory is laid out. **Keep the names; the layout rule is about storage.**
   Accepted 29 Nov (owner: "sure whatever those look fine"): the report keeps `rows`, `columns` and `Slot`: they are lint's report words for what users see, not a memory layout; checklist B5 is about storage.

## Callers to update

REVIEW 29 Nov (A2, C1): the SDK's `query::run` and the command line's `query run` compose `RowsUseCaseImpl::new(RowsPorts { lint, memory: Arc::new(sysinfo(budget)) })`, hold `Box<dyn RowsUseCase>` and call `rows(request)`; the SDK's `Linter` is unchanged (review.md, Needs other crates).

Applied 28 Nov (DI, bead .114): the SDK's and the command line's compositions name a `LintEnv` marker type over their `ScanUseCaseImpl<ScanEnv>`, `ReceiveUseCaseImpl` and `CrossFileUseCaseImpl<Stores>`, and pass `Stores::new()` to the scan's and the cross-file's `new` (no `stores` field in `LintPorts`).

Applied 28 Nov (reconcile). sdk 5 and 5s: `disk_corpus`/`given_corpus` (lint's names kept); cli 5: `disk_corpus` over `factory::ignore`, `given_corpus` over `factory::memory`, no `Some`/`None` arms.

Applied 28 Nov (domain reconcile): `Load`, `Lookup`, `S: Tables`; `RuleRefusal::Plan(PlanError::Refused(..))` is a new refusal at load.

**Full detail for a builder:** `sheet.md` and `api.txt` (164 public lines). You don't need them to decide. [changed: REVIEW 29 Nov: J3: the line counts were stale]
