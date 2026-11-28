# Adversarial review: edges/sdk (bead ryo-fmx3.1.13.23.4.70, 28 Nov 2026)
Reviewer: fresh; wrote nothing here. Read: COMMON.md, sdk sheet.md and api.txt, review.md, perf-gains.tsv,
domain/table/spike.md, and the listings (and adversarial reviews, where present) of every crate the interface names:
lint, validate, describe, programs, ryoql, plan, operators, relations, table, screen, execute, project, language,
store, cache, corpus, scheduler. Code at TIP 2a207464c (MAIN f4ae3bd802 for main's claims), `git show`/`git grep` only.
Checks before the fixes: quotes 1,578 / 0; types 577 / 1 (`Corpus`, transient: gone on re-run); graph 21 / 0.

## Blocking
**A1. `Linter`'s one field cannot be written (sheet 5a, 9 "not `dyn`", 11; api.txt:24).** `Linter` is a public,
non-generic struct, so its field must name every type parameter of `ryo_lint::LintUseCaseImpl<Ld, Sc, Ex, Pj, Cf, Co,
Gl, Ca, Sd, St, S>`. Four cannot be named on stable Rust: the two closures (`Cf`, the corpus factory; `St`, `move ||
stores.worker()`), and the factories that return `impl Trait`: `ryo_corpus::factory::globset()` (corpus api.txt:74),
`ryo_cache::{discard, file}` (cache api.txt:67-68), `ryo_scheduler::{rayon, rayon_over}` (scheduler api.txt:40-41).
The sheet's "every type fixed at compile time ... even that one crossing is not `dyn`" does not compile.
Fix (applied, 5a): the field is spelled out: `Cf` and `St` are `Box<dyn Fn(..) + Send + Sync>`, `Ca` is `Box<dyn
CachePort>` (cache's forwarding impl, api.txt:28), `Sd` is `Arc<dyn SchedulerPort>` (scheduler's, api.txt:21), `Co`
is the named `ryo_corpus::CorpusAdapter`, `S` is `ryo_store::Store`. `Gl` needs corpus to name its matcher (below).
Cost: each is crossed once per call, per (root, given files), per scheduler job or per set; never per file, row or
cell, so the spike's lesson is not touched.
**A2. `WorkerPool` "holds one concrete scheduler, no `dyn`" (5b; api.txt:33; decision 2).** Same cause: `rayon_over`
returns an opaque type. Fix (applied): keep the tip's shape,
`pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11`
(fields private); `From<Workers>` goes through `ryo_scheduler::rayon(workers_to_start(..))` as the tip does
(`composition.rs:35`), not through a rayon pool made first. Decision 2 now asks only whether the rayon type stays public.
**A3. The SDK cannot word a refused rule after `lint` returns (5d, decision 1; lint api.txt `LintError::Rule`).**
`Linter::lint` moves the `Vec<LintRequest>` into `LintUseCase::lint`; when `Unrunnable { id, reason }` comes back, the
rule's query and the request's host declarations are gone. The tip words it inside the session, query in hand
(`match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200`).
The only SDK-side way is to clone every rule's query and every request's host declarations before every call: a copy
per request per call on the success path, on the Tastemaker rounds of row 17. Fix: lint takes one more part,
`refuse: Rf` with `Rf: Fn(&RyoQlQuery, &[HostedRelation]) -> Option<RefusedQuery> + Sync`, which the SDK composes over
`ValidateUseCaseImpl` and lint calls only for an `Unrunnable` rule, borrowing (applied here; Needs other sheets 1).
**A4. The stores closure no longer matches the store (5a, 5b, 7 row 54, api footer).** Store's listing now has
`Stores::new()` and `Stores::worker(&self, WorkerCount)`, given the workers active in each job (store adv S3: the tip's
`PoolBudget::for_workers(shards.len())` per job). The draft's `Stores::new(pool's WorkerCount)` divides once by the
pool size, so a Tastemaker round with fewer files than workers keeps a tenth of the pool instead of a half: row 54's
budget (and row 37's pooling) lost. Fix (applied): `Stores::new()` once in `new`, handed as `move |active|
stores.worker(active)`; lint's `St: Fn(WorkerCount) -> S` and `S` without `Send` (Needs other sheets 1).
**A5. The corpus closure cannot be written against the corpus listing (5a, decision 3).** Lint's `Cf: Fn(&RootPath,
CorpusListing, Vec<CorpusFile>) -> Co`; corpus now has `ignore(RootPath, Vec<CorpusFile>, SkippedDirectories) ->
CorpusAdapter` (listing moved to `inventory`) and `memory(Vec<CorpusFile>, GivenProjectInventory) -> CorpusAdapter`.
Lint's signature gives the edge no `GivenProjectInventory` and no word that a request is `Given`, so a given corpus
cannot be built. Fix (applied SDK side): one closure over both factories, returning `CorpusAdapter`, skipping the
linked languages' `skips()` and the cache directory (`store_skip`); its argument list is lint's to fix (Needs 1).
**A6. The 28 `operator` and `relation` re-exports name types `ryo_describe` does not define (api.txt:152, :157).**
`Reading`, `Reason`, `Choice`, `Requirement` do not exist; `OperatorDescription`, `Purpose`, `Example`,
`FieldDescription`, `FieldName` are `ryo_operators`'; `Holds`, `KindWord`, `UnknownName` are `ryo_relations`';
`DescribeRequest` cannot be one re-export for two resources (sheet 11 knew). Fix (applied): one line per type under
its definer's name (decision 1: one name per concept): `ryo::operator::DescribeOperatorRequest`,
`ryo::relation::RelationReadability`, ...; `OperatorName` moves from `ryo::query` to `ryo::operator` (it is what
`OperatorSummary.name` carries; `DescribeOperatorRequest.name` is now text). Tastemaker's adapter is the one product
caller (`name: ryo::query::OperatorName(name.0.clone()),  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:209`):
its edits are in sheet section 8.
**A7. A caller cannot build a host relation (api.txt:47, :92).** `HostRelation.declaration` is `HostedRelation {
name, columns: Vec<HostedColumn> }` (relations api.txt:185-186); the SDK re-exported `HostedRelation` but not
`HostedColumn`, and 5c said `HostColumn` folds into `HostedRelation`. The Ruff benchmark builds host columns today.
Fix (applied): `pub use ryo::linter::HostedColumn = ryo_relations::HostedColumn`.
**A8. `Languages` is needed three times and is not `Clone` on its listing (5a, 5d).** `LintParts.languages`,
`CrossFileUseCaseImpl<Languages, _>` and the validate behind `refuse` each take a `LanguagePort` by value; language
api.txt:91 lists `Languages(pub Vec<LanguageConnection>)` with no `Clone`, and `LanguageConnection` has private fields.
The tip's SDK type derives it (`#[derive(Clone, Debug, Default)]`, `sdk/src/domain/language/types.rs:175`). Needs 3.

## Not blocking
- N1. `impl Debug for Linter` must be written by hand (a boxed closure is not `Debug`); lint's listed
  `impl Debug for LintUseCaseImpl` must not bound its parts by `Debug`. Noted in 5a.
- N2. `ryo::languages::LanguageName` and the footer said the language crate defines it; relations does
  (relations api.txt:190). Fixed.
- N3. Section 11's "whether `QueryBundleError` refuses a blank text" is settled by ryoql api.txt:100 (`BlankRootText`);
  `RyoQlQuerySchemaError` goes. Fixed.
- N4. The table spike failed. The 8 UNPROVEN lines carry names only (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`
  inside `Cell::Span`), decoded once per finding at the end of a call; nothing reads a table through the SDK. They do
  not inherit the spike's per-cell cost, but they still stand on an unagreed crate: decision 6 added.
- N5. `query::validate(&Languages, ..)` clones `Languages` per call, as the tip does (`entry.rs:22`); not a recorded
  gain (validate adv N2). Unchanged.

## Performance (live rows touching the SDK: crate column edges/sdk, or SDK files on the tip)
| Row | Hot path through the drafted interface | Survives? |
|---|---|---|
| 2 | `Cache` picks `Box<dyn CachePort>` once in `new`; `read`/`keep` once per lint call | yes |
| 6 | the SDK's `admit` leaves; the one admission is lint's | yes, and the double admission goes |
| 10 | call cache and request keys leave the SDK for lint and cache; the SDK hashes nothing | yes (lint decides) |
| 17 | `Linter::lint(Vec)` is one `LintUseCase::lint(Vec)` call | yes after A3; as first drafted, a copy of every query per request per call |
| 37 | no allocator named; stores opened per job on the job's thread | yes after A4 and lint's `S` not `Send` |
| 52 | no `Drop` impl does work; every part's drop frees memory only; `keep` before return is lint's | yes |
| 54 | `Stores::new()` once; `worker(active)` per job | yes after A4; lost as first drafted |
| 13 (parked) | `Linter: Send + Sync` (all handles `Send + Sync`), the prepared set is lint's | room kept |
Crossings through the SDK: one per call (`lint`, `rows`, each catalog call); `dyn` handles crossed per call, per
(root, given files), per job and per set; never per file, row or cell; no copy of requests or reports.

## Needs other sheets (not edited)
1. **inbound/lint**: (a) a `refuse: Rf` part, `Rf: Fn(&ryo_ryoql::RyoQlQuery, &[ryo_relations::HostedRelation]) ->
   Option<ryo_ryoql::RefusedQuery> + Sync`, called only for an `Unrunnable` rule, answering `Rule { id, error }` when
   it gives `Some` (A3); `rows` uses it too; (b) `St: Fn(ryo_scheduler::WorkerCount) -> S + Sync` called per job with
   the active workers, and `S: TablePort` without `Send` (A4; store adv S3, S4); (c) `Cf`'s arguments as corpus asks:
   the root, the given files and whether the request is `Given` (with its `GivenProjectInventory`), returning `Co`,
   called once per distinct (root, given files) per call (A5; corpus adv item 1); (d) `impl Debug for
   LintUseCaseImpl` without `Debug` bounds on its parts (N1).
2. **outbound/corpus**: `factory::globset()` returns a named opaque type (as `CorpusAdapter` is), or the listing adds
   `impl<P: PathGlobsUseCase + ?Sized> PathGlobsUseCase for Box<P>`, so an edge can name `Gl` (A1).
3. **outbound/language**: `impl Clone for Languages` and `for LanguageConnection` (each holds `Arc`s), as the tip's
   SDK `Languages` derives it (A8).
4. **domain/operators**: `OperatorName::word` (already asked by describe adv item 1): Tastemaker reads an operator's
   name as text today (`operator.name.0`, adapter.rs:200) and the re-exported `OperatorSummary.name` is the enum (A6).
