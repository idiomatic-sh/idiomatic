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
| Bounded `SessionCache` (64 scopes) and framed payload encoding (`answer_codec`) | Table storage implementation (`ryo_store` is never imported) |
| Concrete `ryo_engine::{RuleBudget, CrossFileSpread}` services (`ResidentBudget`, `SchedulerCrossFileSpread`) | Language grammar implementations (`crates/languages/adapters/*`) |
| Outbound ports & adapters (`cache`, `corpus`, `load`, `memory`, `path_globs`, `query_headings`, `refusal`, `scheduler`, `session_report`) | SDK / CLI presentation and edge composition (`crates/edges/{sdk,cli}`) |

## 3. Architecture & Invariants

- **Static collaborator dispatch**: `QueryUseCaseImpl<E: QueryEnv>`, `RowsUseCaseImpl<E: RowsEnv>`, and
  `PipelineService<E: PipelineEnv>` bind every port, engine collaborator, and `instrumentation::Instruments` kit
  statically. No `dyn` trait objects, no `Option` or `Arc` in public signatures, and no global `static`/`thread_local!`
  state in `src/`.
- **Strict instrumentation balance**: All 45 declared measuring points across `query`, `rows`, `budget`, `spread`,
  and the 9 outbound ports enter and leave strictly in balance on both success and error paths (proven in
  `tests/points/main.rs`).
- **Bounded memory & linear allocation scaling**: `SessionCache` evicts oldest entries past 64 scopes, and heap
  allocations scale linearly across N vs 4N distinct queries with zero retained heap leaks on warmed runs (proven in
  `tests/allocations/main.rs` via DHAT).
- **Four-corpus replay verification**: All 25 hex components (`2` inbound, `3` application, `4` domain, `16` outbound
  adapters) replay deterministically across `dagster` (warm cache hit), `django` (edit invalidation), `ruff` (refusal),
  and `vscode` (include/exclude globs + cross-file), alongside Divan N/4N growth and provider variant benchmarks for
  `cache`, `corpus`, `scheduler`, and `session_report`.
