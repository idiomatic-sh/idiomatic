# inbound/query: Technical Requirements

## 1. Purpose

`inbound/query` (package `idiomatic-sh-ryo-query`, library `ryo_query`) owns repository-wide RyoQL query execution
and tabular row projection over the pure in-memory engine (`ryo_engine::{Scan, CrossFile}`).

It provides two inbound use cases:
- `QueryUseCase::query`: executes a batch of `QueryRequest` slots over disk or given corpora, returning one
  `Result<QueryReport, QueryError>` per slot with bounded cross-run/in-process caching, warm-cache reuse,
  file-edit invalidation, glob routing, cross-file evaluation, and structured refusals.
- `RowsUseCase::rows`: captures a resident-memory budget cap, runs queries over a repository root, and projects
  emitted rows into a truncated `RunReport` with unioned column headings.

## 2. Scope

| In | Out |
|---|---|
| Nine-step query pipeline (`admit`, `globs`, `kept`, `load`, `route`, `scan`, `cross_file`, `keep`, `decode`) | Parsing, typechecking, or validating RyoQL queries directly (`ryo_ryoql`, `ryo_validate`) |
| Bounded LRU `SessionCache` (64 admitted rule groups) and framed payload encoding (`answer_codec`) | Table storage implementation (`ryo_store` is never imported) |
| Concrete `ryo_engine::{RuleBudget, CrossFileSpread}` services (`ResidentBudget`, `SchedulerCrossFileSpread`) | Language grammar implementations (`crates/languages/adapters/*`) |
| Outbound ports & adapters (`cache`, `corpus`, `load`, `memory`, `path_globs`, `query_headings`, `refusal`, `scheduler`, `session_report`) | SDK / CLI presentation and edge composition (`crates/edges/{sdk,cli}`) |

## 3. Architecture & Invariants

- **Static collaborator dispatch**: `QueryUseCaseImpl<E: QueryEnv>`, `RowsUseCaseImpl<E: RowsEnv>`, and
  `PipelineService<E: PipelineEnv>` bind every outbound port, engine collaborator, and `instrumentation::Instruments`
  kit statically through environment traits with no global `static` or `thread_local!` state in `src/`.
- **Cache soundness & fault tolerance**: `compute_scope_key` exhaustively hashes every `CorpusQueryRequest` input
  (canonicalized sorted paths, file content/mode/read-failure tags, hosted relation rows, rule parameters &
  observation bindings, project repository/inventory/search-scope, and corpus mode). Walk-time unreadable entries
  are never baked into cached payloads, out-of-inventory disk observations are recorded and re-validated on cache
  hit, reports containing `Unstable` reads are never published, `rows` suppresses publication when post-run memory
  exceeds budget, on-disk updates hold an advisory `File::lock()`, and unreadable or corrupt cache files degrade
  to cache misses rather than failing queries.
- **Strict instrumentation balance**: All 45 declared measuring points across `query`, `rows`, `budget`, `spread`,
  and the 9 outbound ports enter and leave in strict per-thread LIFO nesting order (discovered directly from
  declared constants and proven in `tests/points/main.rs`).
- **Bounded memory & linear allocation scaling**: `SessionCache` evicts least-recently-used entries past 64
  admitted rule groups, and heap allocations scale linearly across both file count (16 vs 64 files) and rule count
  (1 vs 4 rules) with zero retained heap leaks on warmed runs (proven in `tests/allocations/main.rs` via DHAT).
- **Four-corpus replay verification**: All 24 hex components (`2` inbound, `3` application, `4` domain, `15` outbound
  adapters — with `scheduler::factory::rayon` sharing `rayon_over`'s implementation) replay deterministically
  across `dagster` (warm cache hit), `django` (edit invalidation), `ruff` (refusal), and `vscode` (include/exclude
  globs + cross-file), alongside Divan cold-execution N/4N growth and provider variant benchmarks for `cache`,
  `corpus`, `scheduler`, and `session_report`.
