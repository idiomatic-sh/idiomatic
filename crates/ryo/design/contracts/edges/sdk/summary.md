# sdk: one page
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.159; review.md): this page is restated against the listing as it stands (J3): the
describe calls are gone from it, the counts are the script's, the composition is the one the data-flow probe checks
(sheet 5r), and two questions are new (8, 9). [changed: REVIEW 29 Nov: J3: the page still showed `query::describe`,
`operator::*`, `relation::*`, `ryo_describe` re-exports, 17 crates with describe and rayon, 134 items and a `nu-hex-sdk` entry]
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): `ryo::linter::{Glob, GlobSchema, PathGlobsError}` are re-exported from lint.
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `query::describe`,
`operator::{list, describe}`, `relation::{list, describe}` and the `ryo::operator` and `ryo::relation` resources go with
their tests. Tastemaker stays on its pinned Ryo release (brief item 8).

**What it does.** The library a user of Ryo calls (Tastemaker, the benchmarks). It builds every part of the linter
once, wires them together and hands each call to the crate that does the work; it does no linting itself.

**Where that code is today.** `crates/ryo/crates/sdk`: 6,809 Rust lines. About 2,000 of the 2,523 lines under
`resources/linter` are the driver's session, admission, call cache, path globs, file walk and measurement, kept in a
thread-local map and reached through a function pointer on the scheduler's thread. All of that leaves; the SDK keeps
the wiring and the public names. Most of its 739 public items (the language-author surface) move to `language`.



**How it is measured.** It composes the measuring kit and hands a clone to every service's `new`, and opens two points of its own on the kit the linter holds, `sdk.linter.new` and `sdk.linter.lint` ([changed: RECHECK 29 Nov: N50: was "It holds no point of its own"]): `InstrumentsOff` (every tool off) in the product and gate images [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters], and the caller's kit through `Linter::instrumented`: the metered images, or any SDK user who depends on `ryo_profile` and passes its kit [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]. It is measured out of process by crate and by its bench. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match: 117 public
lines, 95 of them re-exports and 22 the SDK's own; no port, no factory [changed: RECHECK 29 Nov: J3: was 116 and 21; `Linter::instrumented` was not counted].

Three kinds, shown apart (owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the
contract this crate offers; PORTS the contract it needs or implements; FACTORIES is not a contract, only the wiring an
edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// The linter: two calls only (owner, 24 Nov).
impl Linter {
    /// Once per process: build and wire every part (rules, screen, scan, cross-file, corpus, cache, pool, stores).
    pub fn new(languages: Languages, pool: WorkerPool, cache: Cache) -> Self;
    /// Once per round of work: lint every request; one answer per request, in order.
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
    /// As `new`, with the measuring kit given by the caller: the opt-in (depend on `ryo_profile`, pass `ryo_profile::outbound::instruments::factory::on()`); `new` is all off.  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]   // [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
    pub fn instrumented<K: Instruments>(languages: Languages, pool: WorkerPool, cache: Cache, kit: K) -> Self;  // [changed: RECHECK 29 Nov: J3: replaces `ledger` (dropped, PROFILING 29 Nov O2), which the block still showed; `instrumented` is on the listing]
}
// The caller's own choices: the only types defined here besides `Linter` and `RunError`.
#[non_exhaustive] pub enum Cache { None, At(PathBuf) }   // no kept cache, or one kept in this directory
pub struct Workers(pub NonZeroUsize);
pub struct WorkerPool(..);                                // opaque: a scheduler and its worker count
impl From<Workers> for WorkerPool;                        // start our own pool of this size
impl WorkerPool { pub fn over(scheduler: Arc<dyn SchedulerPort>, workers: WorkerCount) -> Self; }  // the caller's own pool
// The two query calls, each composed once per call.
/// Once per `ryo query run`: one query over a project, answered as a table.
pub fn query::run(languages: Languages, pool: &WorkerPool, memory: MemoryBudget, request: RunRequest)
    -> Result<RunReport, RunError>;
/// Once per query a user writes: is it valid, and if not, where and why.
pub fn query::validate(languages: &Languages, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
#[non_exhaustive] pub enum RunError { Evaluate { .. }, Io { what: Port, .. }, Language { .. },
    MemoryBudgetExceeded { .. }, PathNotText { .. }, Query { .. }, TooLarge { .. } }
// Every other name a user writes is re-exported from its one owner, at today's paths (95 lines).
pub use ryo_lint::{LintRequest, LintReport, LintError, Rule, Finding, Corpus, RunRequest, RunReport, ..};  // ryo::linter, ryo::query
pub use ryo_validate::{ValidateRequest, ValidateReport, ValidateError};                                  // ryo::query
pub use ryo_ryoql::{RyoQlQuery, QueryText, RefusedQuery, Attribution, ..}; pub use ryo_plan::{RuleId, WrittenText};
pub use ryo_language::{Languages, LanguageConnection, Recognition, SourcePath, PrimaryFileRole, ..};      // ryo::linter (PICKS 29 Nov, pick 10: was ryo::linter, ryo::languages)
#[cfg(feature = "bench-hooks")] pub use ryo_lint::print_measurement;                                      // ryo::linter
```

### PORTS

```rust
// none
```

### FACTORIES (not a contract)

```rust
// none
```

## The contract: what it promises

1. **Two calls on the linter, no more.** `Linter` has `new` and `lint`; a third method fails a compile check.
2. **Everything is wired once.** `new` builds every part; `lint` is one call into the lint crate. Nothing crosses the
   SDK per file, per row or per cell.
3. **On disk before it returns.** When `lint` returns, everything the cache keeps is written, so a host may skip
   dropping the linter or exit at once.
4. **One definition per name.** The SDK copies no type; every type a user writes is its owner's, re-exported.
5. **The caller picks the cache and the pool; nothing below may.** The SDK names no allocator and keeps no state.
6. **Safe to share across threads.** `Linter` and `WorkerPool` are `Send + Sync`.
7. **A refused rule is worded where build 139 words it.** Lint asks the SDK's validate, through a port lint declares,
   only for a rule it refuses; a spanned refusal is `LintError::Rule`, anything else `Unrunnable` (sheet 5r; the port is
   requested from lint).

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `sdk` may depend on exactly 16 crates (`lint`, `validate`, `programs`, `ryoql`, `plan`, `operators`, `relations`, `table`, `screen`, `execute`, `cross_file`, `language`, `store`, `cache`, `corpus`, `scheduler`) plus `thiserror`; never the executor, a language (outside its tests) or `rayon`. `Send + Sync` is checked too. | every build |
| The listing check | The built crate's public API, read with all features as build 139 reads it, must equal `api.txt` line for line (117 lines; [changed: RECHECK 29 Nov: J3: was 116]). A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-sdk` and the `idiomatic.arch/sdk` spec (the edge's crate kind, PATTERN.md section 4) with its re-export allowlist regenerated from the 95 `pub use` lines; the package allowlist; `edges-apart` (the command line stops depending on the SDK). | pre-commit and CI |
| Contract tests in the crate | The tip's 42 end-to-end lint tests with a real language, carried (one is the "on disk before it returns" gate); main's 25 lint-entry cases restated; `query run`'s 3 tests carried; validate's neutral refusal cases; main's 8 cache-directory-skip cases restored. New: a refused rule answered with validate's reason; stores opened with the workers actually active; a fake scheduler through `WorkerPool::over`; `Send + Sync`; `lint(vec![])` does no work; no third method on `Linter`; one crossing per call. 90 tests in this crate. | the crate's tests |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Re-export the lower crates' types, or keep SDK copies kept in step by mapping code (about 700 lines today)?
   **Re-export**: one definition each and the mapping goes; the cost is that a change in `lint` is an SDK version change.
   Accepted 29 Nov (owner: accept all picks for now): the SDK re-exports the lower crates' types; the mapping code goes.
2. Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? It puts a `rayon` type in the public API, but lets Tastemaker
   run the linter on its own pool. TM 28 Nov (Tastemaker's `no-sync-in-public-api`, `client-at-adapter`): **drop it and add
   `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`**: Tastemaker builds `rayon_over(pool)` in its own composition, so still one
   pool in one process, and no `rayon` type in the SDK.
   Accepted 29 Nov (owner: accept all picks for now): `From<Arc<rayon::ThreadPool>> for WorkerPool` is dropped; `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` is added.
3. The corpus is per request. Settled by review B7: **lint takes a corpus factory**, called per request.
4. What `ryo::languages` keeps. **Three names (`LanguageConnection`, `LanguageName`, `Recognition`)**; `reads` and
   `skipped` become public methods of the language crate's `Languages`, and the benchmark asks a language through it.
   Accepted 29 Nov (owner: accept all picks for now): `ryo::languages` keeps three names (`LanguageConnection`, `LanguageName`, `Recognition`); `reads` and `skipped` become methods of the language crate's `Languages`.
   [changed: REVIEW 29 Nov: J3: the listing carries five: the three plus `SourcePath` and `PrimaryFileRole`, which the benchmarks write (SYS 28 Nov); see 8]
5. One home for query text and the checked names. **ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.**
   Accepted 29 Nov (owner: accept all picks for now): ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.
6. Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ..) belong to `table`. **Keep them in
   `table`** (its contract passed its measurement); never SDK copies.
   Accepted 29 Nov (owner: accept all picks for now): the eight table names stay in `table`; never SDK copies.
7. The plan lets an edge import inbound crates and the factories it wires, yet a user cannot build a `LintRequest`
   without lower names such as `RuleId`. **Widen the rule: an edge may also re-export the types an inbound request or
   report names.**
   Accepted 29 Nov (owner: accept all picks for now): the rule is widened: an edge may also re-export the types an inbound request or report names.
8. (REVIEW 29 Nov) Do the five `ryo::languages` names stay a resource of their own, or join `ryo::linter` beside
   `Languages`? A file of only re-exports is what Tastemaker's `hollow-artifacts` refuses, so the build's `tm check`
   cannot pass as drafted. **Fold them into `ryo::linter`**: one file fewer; every caller already rewrites these paths.
   Cost: today's `ryo::languages::*` paths change.
   Accepted 29 Nov (owner: "sure whatever those look fine"): fold them into `ryo::linter`: the five names are re-exported there beside `Languages`; `src/resources/languages.rs` goes, so `hollow-artifacts` has nothing to refuse; today's `ryo::languages::*` paths change.
9. (REVIEW 29 Nov) The review's A2 says each use case is one trait with one method. The SDK's are entry functions
   (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as its Tastemaker spec places them and as you set on
   24 Nov ("new" and "lint"). **A2 reads "entry" for an edge**; making them traits would make every user import a trait
   to call `lint`.
   Accepted 29 Nov (owner: "sure whatever those look fine"): checklist A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as its Tastemaker spec places them; no trait to import.

## Callers to update

Applied 28 Nov (reconcile). lint keeps its `LintParts` names `disk_corpus`/`given_corpus` (lint owns the struct); this sheet's 5 and 5s use them in place of `disk`/`given`.

Applied 28 Nov (domain reconcile): `Ld` over the domain `*Service`s, validate composed through its ports, `query run` headings from `JudgedQuery`.

Needed (REVIEW 29 Nov, review.md "Needs other crates"): lint declares `RefusalPort` and `Refusal` and takes `refusal` in
`LintPorts`; the command line fills it as this crate does; the data-flow paths stop giving the SDK a language and a
`rayon_over` it does not build.

**Full detail for a builder:** `sheet.md` (about 620 lines) and `api.txt` (about 300 lines). You don't need them to decide.
