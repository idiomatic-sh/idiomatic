# Adversarial review: inbound/lint (bead ryo-fmx3.1.13.23.4.67, 28 Nov)
Reviewer wrote nothing here. Read: COMMON.md, lint sheet.md and api.txt in full, review.md, perf-gains.tsv,
domain/table/spike.md, and the listings lint names (programs, screen, execute, project, corpus, cache, scheduler, store,
table, symbols, language, relations, ryoql) with the adversarial reviews already written for them. Code read with
`git show` at TIP 2a207464c (`X` = crates/ryo/crates/executor/src, `S` = sdk/src/resources/linter/lint) only.
Checks before: quotes 1,578/0, graph 21/0, types 577 with 1 defined twice (`Corpus`, see "Needs other sheets" 6).
Checks after: quotes 1,592/0, types 578/0, graph 21/0.

## Blocking (contract viability)
**L1. No edge can hold the composed use case; the trait is not object safe.** api.txt:27 had `rows<M: MemoryPort>`, a
generic method, so `dyn LintUseCase` is impossible. sdk sheet.md:168-174 holds "one `LintUseCaseImpl<..>` with every
type parameter fixed", but two of its parameters are closures (`corpus`, `stores`: `move || stores.worker()`) and the
corpus is an opaque factory return: none can be a field's type on stable Rust. The cache and scheduler reviews patched
two of the parts (`Box<dyn CachePort>`, `Arc<dyn SchedulerPort>`); the closures stay unnameable.
Fix (applied): `rows(&self, RunRequest, &dyn MemoryPort)` (crossed twice per call; main had `Arc<dyn MemoryPort>`); the
edges build the use case inside one function and keep `Box<dyn LintUseCase>`: one indirect call per `lint` call.
**L2. The store opener and the store bound do not compile against the store.** api.txt:39 `St: Fn() -> S`, `S:
TablePort + Send`; store api.txt (after S3/S4): `Stores::worker(&self, WorkerCount)`, `Store` is not `Send`, by design
(its pool is its thread's, X/finish.rs:159). Execute also needs `S: TablePort<Writer: TableFill>` (execute api.txt:25).
Fix (applied): `St: Fn(WorkerCount) -> S + Send + Sync`, called inside each job with `min(workers, shards)` (the tip's
`PoolBudget::for_workers(shards.len())`, X/check_session/worker.rs:127, :194) and dropped inside the job (scheduler
review A2); `S: TablePort<Writer: TableFill>`, no `Send`.
**L3. One corpus per request loses the per-root memo and cannot be one type.** api.txt:39 `Cf: Fn(&RootPath,
CorpusListing, Vec<CorpusFile>) -> Co`, called per request. The tip shares one root id and one `Environment` across every
request of a call over the same root (S/session/entry.rs:439), and a `Given` request needs the memory adapter, a disk one
the ignore adapter (two opaque types, one `Co`). The corpus review (C1-C3) already moved the listing to
`inventory(listing)` and made both factories return one `ryo_corpus::CorpusAdapter`.
Fix (applied): `Cf: Fn(Option<&RootPath>, Vec<CorpusFile>) -> Co + Send + Sync`, called once per distinct (root, given
files) per call (`None`: a `Given` corpus); `inventory(listing)` once per request.
**L4. The impl was unsound in form.** `LintUseCaseImpl<.., Co, .., S>` carried two parameters used by no field (needs
`PhantomData`), `Cf`/`St` were `Sync` only (the impl must be `Send + Sync` for `LintUseCase: Send + Sync`), and the
`Debug` line implied bounds closures cannot meet. Fix (applied): nine parameters, as `LintParts`; `Co` and `S` are the
closures' outputs, named on the `impl` (constrained through the `Fn` output); `Debug` unbounded; the call-to-call state
of decision 4 behind one lock taken at the start and end of a call.
**L5. One `scan` cannot serve requests with different host rows.** Sheet step 5 computed a file's enabled rules "as
the union over the requests that list it", but execute's `ScanFile.hosted: &[S::Table]` (execute api.txt:51) is one set
of host tables per scan. The tip binds host tables per binding inside one visit (`let tables = host(binding, &mut
run)?;`, X/check_session.rs:957), so one parse serves every request. Under the draft, either requests with different
host rows get each other's answers (wrong), or lint scans the file once per host-row set, re-lending the tree each time
(a parse per request, against row 17's batch). Fix (applied in lint): rules that read no host relation
(`Programs::reads(..).hosted` empty) run once per file for all requests; host-reading rules once per distinct host-row
set; each request's host tables made once per job. The parse-once form needs execute (Needs other sheets 1).
**L6. A load and a screen need language data no listing hands out.** `LoadRequest.languages: &[LinkedLanguage]`
(programs api.txt:34) and `ScreenLanguage { kinds, fields, words, relations: Offered }` (screen api.txt:72) are built by
lint per language, but language api.txt has neither `LanguageConnection::linked()` (programs sheet.md:500 assumes it) nor
any read of a language's kind and field names, word projection or per-relation `Offered`. A builder would invent them.
Not fixable here (Needs other sheets 2).
**L7. Cross-file hand-overs over a store that is not `Send`.** project api.txt `receive` needs `S::Table: Send`,
`run(.., &mut [S])` needs `S: Send` (its V2); store S4 says neither holds, and the scheduler review says stores made in
the scan's jobs may not be the cross-file jobs' threads. Lint's step 7 cannot be composed until project/store settle it
(store decision 4 (d), a packed `Send` table). Not fixable here (Needs other sheets 3).

## Performance (live rows touching lint: 6, 10, 14, 17, 19, 50, 51, 52, 54; parked 13, 53; 2)
**P1. Row 50/51: reads on one thread, before the scheduler, all bytes held.** Step 5 read "per distinct file version"
before step 6's `SchedulerPort::run`. The tip reads inside each shard's `visit` (`versions`, X/check_session.rs:726-771,
called per shard) and drops the bytes after. Fix (applied): reads inside the job; grouping by (corpus value, path), by
identity with one `stat` per member only for one path under two values (X/check_session.rs:782); sharding by size x
requests as `dispatch` (worker.rs:107-133).
**P2. Row 10: the file key re-hashed content per scope.** Step 5 keyed a file "over the scope, name, mode and content":
N requests listing a file meant N blake3 passes over its bytes, row 10's cost. Fix (applied): one content key per file
version per call; the file key hashes the 16-byte scope key, path, executable bit and content key. One `KeptKey` per
distinct rule text per call (cache review N-b) restated in step 2.
**P3. Row 14: pre-load reads and the memory bound.** A full hit before `load` needs every file's content key first.
Fix (applied): only a request with a kept scope reads early (spread over workers); hits drop their bytes, misses keep
them for their scan (no second read, memory scales with misses); a cold run reads nothing early. The warm cell is still
the review's done-when (decision 6).
**P4. Row 54: the share's divisor.** `Stores::new(workers)` divided by the edge's count, not the job's active count:
Tastemaker's small rounds kept 1/10 of the pool where the tip keeps 1/k. Fixed by L2.
**P5. Decoding per cell (the spike's lesson).** The draft said decoding reads "through the store's reader (per set)"
without saying how. Fix (applied): one `TablePort::read` per answer table, one `column` cursor per column, `at` per cell,
generic over `S`; nothing built per cell (store reader is `Copy`, spike F8). Decoding per (request, rule) as the tip's
`deliver` (S/session/entry.rs:726-771): parity, not a loss; decoding once per (file, ordinal) is room inside lint.
**Survive as drafted:** row 6 (one `LoadRequest`, no admission in lint), 17 (`Vec` in, in order, one spread), 19 (one
`prepare` per language per call), 13 parked (one `&Programs` to every job), 52 (`keep` before return), 2/53 (behind
`CachePort`). The `ryo::node_counters` event: the tip sums per-file visits only (X/check_session.rs:1651, worker.rs:223),
which is what summing `ScanCounters` gives; cross-file runs were never counted.
**Crossings after the fixes:** `lint` 1 indirect per call; factory once per (root, given); `inventory` per request;
`load` 1; `prepare` per language; opener/`open`/`close` per job; `read`, `scan`, `receive`, cache lookup per file
(`scan` once more per host-row set only where rules read host relations); `run`, `keep` 1. None per row or cell.

## Not blocking (applied)
- Footer named `ryo_language::LanguageName`; the lines use `ryo_relations::LanguageName` (relations api.txt:190): fixed.
- Step 3 matched programs' old `RuleRefusal::MissingParameter`; now `Plan(PlanError::Unplanned(NotGiven))`, packs grouped
  by `RyoQlQuery::modules()`, `RuleSource.rule/.role/.observes` (programs and ryoql reviews).
- Step 4/5 pass `ScreenLanguage.number`, `EnabledRule.every_row`, `Prepared.paths` (screen and execute reviews).
- Step 7: one `CrossFileRequest` per request, `project_population` per (root, authority, inventory), `per_file` routing.
- Decision 4: concurrent calls on one `Linter` now run in parallel (the tip serialised them on the owner thread); the
  private state is locked only at the call's edges.
- Section 6 gains the tests that pin L1, L2, L5, P1 and P3.

## Needs other sheets (not edited here)
1. **application/execute**: `EnabledRule` gains the index of its request's host tables and `ScanFile.hosted` becomes
   `&[&[S::Table]]` (likewise `observe`/`project_tables` per request), so one `scan` serves every request listing a file,
   as the tip's per-binding host (L5). Also the split borrow of `ScanScratch` into `&mut S` and `&Dictionary` that
   `receive` needs (project review V3).
2. **outbound/language**: `LanguageConnection::linked() -> &ryo_programs::LinkedLanguage` (or the facts to build it) and
   the data for `ryo_screen::ScreenLanguage` (kind and field names, word projection, per-relation `Offered`) (L6).
3. **application/project, outbound/store, domain/table**: hand-overs and cross-file answers must leave their jobs in a
   `Send` form, or `run` must take the store opener and decode in the job; today project's `S: Send` bounds and store's
   not-`Send` `Store` contradict (L7; store decision 4 (d)).
4. **edges/sdk**: `Linter` holds `Box<dyn LintUseCase>` built in `new` (sheet 5a, api.txt:24); `Stores::new()` and
   `move |active| stores.worker(active)`; the corpus closure `Fn(Option<&RootPath>, Vec<CorpusFile>) -> ryo_corpus::CorpusAdapter`.
5. **edges/cli**: composes the same way; `rows(.., &memory::sysinfo(budget))` coerces to `&dyn MemoryPort` unchanged.
6. **outbound/corpus**: settled during this review: its opaque value, first named `ryo_corpus::Corpus` (a clash with
   lint's request `Corpus`, which SDK users write as `ryo::linter::Corpus`), is now `CorpusAdapter`; check-types passes.
