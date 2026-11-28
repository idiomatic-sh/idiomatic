# Adversarial review: application/execute (bead ryo-fmx3.1.13.23.4.60, 28 Nov)
Reviewer wrote nothing here. Read: COMMON.md, sheet.md and api.txt in full, review.md, perf-gains.tsv, table/spike.md, and
the listings execute names (table incl. its 28 Nov adversarial revision, symbols, relations, operators, plan, programs,
screen, project, language, corpus, store, lint). Code read with `git show` at f4ae3bd802 and 2a207464c only.
Line numbers below are api.txt after the fixes (A = api.txt, S = sheet.md).

## Blocking
**B1. The worker's store is unreachable: operators' `FileBuffers` owns it and lends it to no one.** Operators draft
`FileBuffers::new(S)` (store by value) with only `ended`, `rows`, `new` public, and `run(.., &mut FileBuffers<S>,
&mut impl PlanInputs, ..)` with `PlanInputs::facts(&self, ..)`. Execute needs the store for: the per-file fill (the
language writes into `&mut dyn TableFill`, a writer of the store), reading hosted tables, writing answer and carried
tables, `ScanScratch::store` (A:54), `ProjectTablesPort::file_tables(.., &mut S, ..)` (A:37) and `close -> S` (A:31).
During `run` the store is mutably borrowed through `FileBuffers`, so the fill behind `PlanInputs` cannot write at all.
The tip fills through a `RefCell` around the supplier (`lazy.supplier.borrow_mut().fill_columns(..)`, packet.rs:251)
into tables it owns by `Rc`, so it never meets this. Perf rows 12 and 37 depend on it. Fix (other sheet, decision 8
added): `FileBuffers::{store, into_store}` and the store passed by `run` to the inputs when a relation is asked
(`PlanInputs::facts(&mut self, RelationInput, &Demand, &mut S)` answering a table handle read via `S::read`). The
operators listing's own comment on `run` names a `PlanInputs::fill` it does not list.

**B2. `open` per language could not be called: one worker has one store.** A:32 took one `Prepared.language` and the
store by value, so a worker reading N languages needed N scratches and N stores, while lint's `St` opens one store per
job and the store sheet's `Stores::worker` one per thread; lint's sheet calls `open` once per job. N scratches also mean
N `FileBuffers` over the one merged plan and N dictionary layers whose ids above the frozen count disagree, so an
answer's or carried table's Symbol cells would decode against the wrong layer. Fix (applied): `open` once per worker
with `Prepared.languages` (A:45-46), readers opened on first use (as `:1618`), `ScanFile.language` (A:51),
`Prepared.unclaimed` for the tip's `reader_id = None`.

**B3. `every_row` is missing.** The tip keeps every emitted row for `query run` and one per rule, subject and key
otherwise (`Query.every_row`, query.rs:44; session.rs:534, :565); programs hands it to execute ("how execute treats a
rule"), and no execute line takes it. Fix (applied): `EnabledRule.every_row` (A:49).

**B4. `ScanCounters::{step_runs, nodes_made}` cannot be filled (aim 2).** The benchmark readers take `runs`/`nodes`
from the `ryo::node_counters` event; the tip counts both per file in every build (`exec.stats.total_runs`,
`exec.made`, check_session.rs:1651-1652). Operators keep `NodeCounters`/`take_counters` crate-internal outside the
`profile` feature and `run` returns `()`. Fix (other sheet): operators expose per-file counts (e.g. two `NodeTotal`
reads on `FileBuffers`), no clock.

**B5. A kernel's ask cannot be mapped to what supplies it.** `PlanInputs::facts` is keyed by operators'
`RelationInput`; the language fills by catalog `Relation`, named tables by `RelationName`/`FileRelation`, project
tables by `Relation` (A:37), hosted by `HostedNumber`. `Programs` is opaque and exposes no map (plan's
`Plan.relations` is plan's), and `RuleReads` has no project reads (the tip's `Bound.layout`, check_session.rs:1396),
so execute cannot build the `&[Relation]` it hands `file_tables`. Fix (other sheet): programs adds the per-language
source of each `RelationInput` and the project relations each rule reads, both bound at load.

**B6. "Already located" had no place in the type.** A:62 said rows are located but `RuleAnswer::Rows` names only a
table; the tip carries `Row.place: (u32, u32)` (answer.rs:104). A builder would invent where line and column go. Fix
(applied): the answer table is the emit's columns plus two `CellKind::Number` columns (line, column).

**B7. The impl cannot satisfy `ScanUseCase: Send + Sync`.** `RunUseCase` is only `Sync`. Fix (applied): A:40 states
`R: RunUseCase + Send`.

**B8. The store's writer is not known to be a `TableFill`.** `FactSource::fill` takes `&mut dyn TableFill`; table's
`TablePort::Writer` is bound only by `TableWrite`, so generic execute code cannot hand it over. Fix (applied): every
`S` is `S: TablePort<Writer: TableFill>` (A header); lint's `S` bound must say the same (other sheet), or table makes
it a `TablePort` bound.

**B9. Locating needs tree reads no listing has.** The tip's `locate` uses `node_table::implied_of` and `own_end`
(answer.rs:217); neither `TreeRead` nor the store's `FileTree` lists them (store api: 20 functions "wait on the table
sheet's tree half"). Fix (other sheet): table/store add the two reads.

**B10. `Resources::path` had no source.** A kernel reads a `File` cell's text for any file of the run (the tip's
shared `run.paths`, host_columns.rs:28); `ScanFile.path` is only the current file. Fix (applied): `Prepared.paths`.

## Not blocking (applied unless said)
- N1. Carried inputs keyed per (rule, input) carried equal crossings once per rule; programs now binds
  `CrossingOutput` (the tip's `identify`, check_session.rs:676). `CarriedInput.output` (A:65). Rows 7/23.
- N2. `FileRefusal::Relation` named a catalog `Relation`; the tip keys named errors by schema name
  (check_session.rs:1354). Now `RelationName` (A:85).
- N3. `ScanError::NotLent { cause: PartialCause }` put the language's error in a partial-read cause; now
  `NotDelivered` and `Walk(WalkError)`.
- N4. `ScanScratch::symbols` claimed to replace `answer::Words`; symbols decision 5 gives answers a small kept
  dictionary. Reworded (A:55): the worker's never-cleared layer; lint re-interns what it keeps.
- N5. IMPORTS said "no store", but `NumberedReader::visit` takes `&mut ryo_store::FileTree`. store added; one tree
  kept per scratch and reused (store: "cleared between files, never reallocated").
- N6. Spike lesson stated where answers are built: column cursors and `gather`, prepared shapes once per worker
  (`TablePort::prepare`), never a reader or shape per cell or per file (S 5d, 9).
- N7. Not applied (table/language): `TableFill::column(&[CellWord])` makes the store copy each column the language
  built; the tip's language writes straight into the executor's `FilledColumn(Vec<CellWord>)`. A copy per filled cell
  on row 12's path: measure, or give the language the store's column to fill.
- N8. The scratch is not `Send` (each language's `Box<dyn NumberedReader>`); stated: opened and closed on one thread.
- N9. Not applied (project): `receive` takes `Carried<S>` by value, so its `inputs` Vec is allocated per file; a
  drained `&mut Carried<S>` would reuse it. Small.

## Perf trace (live rows touching execute)
| Row | Survives the draft? |
|---|---|
| 6 | yes: no admission here |
| 9 | yes: nothing kept past `scan` |
| 12 | **no, until B1** (fill cannot write into the store during `run`); N7 copy unmeasured |
| 13 | yes after B2 (one scratch, one layer, one `FileBuffers` per worker; binding at load) |
| 18 | yes: one table per rule per file; place in columns (B6); one copy per answer, as the tip's `answer::typed` |
| 20 | yes if operators release a node after its last reader among the file's running rules (not verified) |
| 22, 24 | yes: one frame and one lend per file |
| 37 | **no, until B1** (`into_store`) |
| 38, 41 | yes: inside `run`, one crossing per emitted root |
| 7 | yes, improved by N1 |
| node_counters event | **no, until B4** |
Per-cell work through a contract: none new besides N7; the answer build and symbol translation are today's.

## Needs other sheets
- domain/operators: `FileBuffers::store(&mut self) -> &mut S`, `FileBuffers::into_store(self) -> S`; the fill inside
  `run` given the store (decision 8; B1); per-file run and made counts outside the `profile` feature (B4).
- domain/programs: per-language source of each `RelationInput` (filled relation, named relation, project relation,
  host, tree) and each rule's project relations (B5).
- domain/table and outbound/store: `implied_of`, `own_end` on the tree read (B9); `TablePort::Writer: TableFill`, or
  lint states it (B8); the fill copy (N7).
- inbound/lint: `S: TablePort<Writer: TableFill>`; `open` once per job over every language matches its step 6; pass
  `EnabledRule.every_row` and `Prepared.paths` (its `FileId` numbering).
- application/project: `CarriedInput.output` replaces `(rule, input)`; its cross-file `RuleAnswer::Rows` take the same
  two place columns; `FileRefusal::Relation` now names a `RelationName` (its R1 text).
- application/screen: `prepare` for files no language claims (`Prepared.unclaimed`).
