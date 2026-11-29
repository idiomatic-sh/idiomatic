# sdk: one page
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): `ryo::linter::{Glob, GlobSchema, PathGlobsError}` are re-exported from lint (the path globs moved there from corpus); the composition hands lint its own `path_globs::factory::globset()`.
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `query::describe`, `operator::{list, describe}`, `relation::{list, describe}` and the `ryo::operator` and `ryo::relation` resources go with their tests (api.txt header and NO LONGER PUBLIC; moves.tsv and tests.tsv rows say so); `describe` leaves IMPORTS. Tastemaker stays on its pinned Ryo release (brief item 8). Sections below that name these calls are the record.

**What it does.** The library a user of Ryo calls (Tastemaker, the benchmarks). It builds every part of the linter
once, wires them together and hands each call to the crate that does the work; it does no linting itself.

**Where that code is today.** `crates/ryo/crates/sdk`: 6,809 Rust lines. About 2,000 of the 2,523 lines under
`resources/linter` are the driver's session, admission, call cache, path globs, file walk and measurement, kept in a
thread-local map and reached through a function pointer on the scheduler's thread. All of that leaves; the SDK keeps
the wiring and the public names. Most of its 739 public items (the language-author surface) move to `language`.

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// The linter: two calls only (owner, 24 Nov).
impl Linter {
    /// Once per process: build and wire every part (rules, screen, scan, cross-file, corpus, cache, pool, stores).
    pub fn new(languages: Languages, pool: WorkerPool, cache: Cache) -> Self;
    /// Once per round of work: lint every request; one answer per request, in order.
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
}
// The caller's own choices: the only types defined here besides `Linter` and `RunError`.
#[non_exhaustive] pub enum Cache { None, At(PathBuf) }   // no kept cache, or one kept in this directory
pub struct Workers(pub NonZeroUsize);
pub struct WorkerPool(..);                                // opaque: a scheduler and its worker count
impl From<Workers> for WorkerPool;                        // start our own pool of this size
impl WorkerPool { pub fn over(scheduler: Arc<dyn SchedulerPort>, workers: WorkerCount) -> Self; }  // the caller's own pool (TM 28 Nov)
// The query and catalog calls, each composed once per call.
/// Once per `ryo query run`: one query over a project, answered as a table.
pub fn query::run(languages: Languages, pool: &WorkerPool, memory: MemoryBudget, request: RunRequest)
    -> Result<RunReport, RunError>;
/// Once per query a user writes: is it valid, and if not, where and why.
pub fn query::validate(languages: &Languages, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
/// Once per call: the reference for the query language, its operators and its relations.
pub fn query::describe() -> Result<DescribeReport, DescribeError>;
pub fn operator::list() -> Result<ListOperatorsReport, ListOperatorsError>;
pub fn operator::describe(request: DescribeOperatorRequest) -> Result<DescribeOperatorReport, DescribeOperatorError>;
pub fn relation::list() -> Result<ListRelationsReport, ListRelationsError>;
pub fn relation::describe(languages: Languages, request: DescribeRelationRequest)
    -> Result<DescribeRelationReport, DescribeRelationError>;
#[non_exhaustive] pub enum RunError { Evaluate { .. }, Io { what: Port, .. }, Language { .. },
    MemoryBudgetExceeded { .. }, PathNotText { .. }, Query { .. }, TooLarge { .. } }
// Every other name a user writes is re-exported from its one owner, at today's paths (117 names).
pub use ryo_lint::{LintRequest, LintReport, LintError, Rule, Finding, Corpus, ..};   // as ryo::linter::*
pub use ryo_validate::{ValidateRequest, ValidateReport, ValidateError};               // as ryo::query::*
pub use ryo_describe::{ColumnWords, RelationReadability, ..};                       // as ryo::relation::*
pub use ryo_ryoql::{RyoQlQuery, Attribution, ..}; pub use ryo_plan::RuleId; // ..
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

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `sdk` may depend on exactly 17 crates (`lint`, `validate`, `describe`, `programs`, `ryoql`, `plan`, `operators`, `relations`, `table`, `screen`, `execute`, `project`, `language`, `store`, `cache`, `corpus`, `scheduler`) plus `rayon` and `thiserror`; never the executor or a language. `Send + Sync` is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line (134 items). A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-sdk` and `nu-hex-sdk`; the `sdk` spec with a new re-export allowlist naming the 117 re-exports; `edges-apart` (the command line stops depending on the SDK). | pre-commit and CI |
| Contract tests in the crate | The tip's 42 end-to-end lint tests with a real language, carried (one is the "on disk before it returns" gate); `query run`'s 3 tests carried; validate's 2 restated; main's 8 cache-directory-skip cases restored. New: a refused rule answered with validate's reason; stores opened with the workers actually active; `Send + Sync`; `lint(vec![])` does no work; no third method on `Linter`. | the crate's tests |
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
5. One home for query text and the checked names. **ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.**
   Accepted 29 Nov (owner: accept all picks for now): ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.
6. Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ..) belong to `table`. **Keep them in
   `table`** (its contract passed its measurement); never SDK copies.
   Accepted 29 Nov (owner: accept all picks for now): the eight table names stay in `table`; never SDK copies.
7. The plan lets an edge import inbound crates and the factories it wires, yet a user cannot build a `LintRequest`
   without lower names such as `RuleId`. **Widen the rule: an edge may also re-export the types an inbound request or
   report names.**
   Accepted 29 Nov (owner: accept all picks for now): the rule is widened: an edge may also re-export the types an inbound request or report names.

## Callers to update

Applied 28 Nov (reconcile). lint keeps its `LintParts` names `disk_corpus`/`given_corpus` (lint owns the struct); this sheet's 5 and 5s use them in place of `disk`/`given`.

Applied 28 Nov (domain reconcile): `Ld` over the domain `*Service`s, validate composed through its ports, `query run` headings from `JudgedQuery`, `ryo::operator::{OperatorCatalog, OperatorCatalogService}` re-exported (136 items).

**Full detail for a builder:** `sheet.md` (490 lines) and `api.txt` (260 lines). You don't need them to decide.
