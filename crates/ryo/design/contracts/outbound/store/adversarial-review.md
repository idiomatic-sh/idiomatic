# Adversarial review: outbound/store (bead ryo-fmx3.1.13.23.4.63, 28 Nov)
Reviewer wrote nothing here. Read: COMMON.md, store sheet.md and api.txt, review.md, perf-gains.tsv, domain/table/spike.md,
the table listing and its adversarial review (which revised `TablePort` after the spike), and the sheets that name this
crate: scheduler, lint, execute, project, operators, language, languages, screen, sdk. Code read with `git show` at
f4ae3bd802 and 2a207464c only. Checks before: quotes 1,529/0, types 572/0, graph 21/0.

## Blocking
**S1. The `impl ryo_table::TablePort for Store` lines do not match the trait any more; they do not compile.**
api.txt:29-57 implement the table listing as it was before its adversarial review. Today's trait (table api.txt:16-50)
has `type Prepared`, `prepare`, `read(&self, &'t Table) where Self: 't`, `write(&mut self, &Prepared, RowCount)`,
`distinct`, `Table: Clone`, `Reader<'t>: TableRead + Copy`, `TableRead::{column, kind}` (no `shape`), `ColumnRead: Copy`,
`TableFill::column(Vec<CellWord>)`, `RowNumber(u32)`. The store has `read(&'t self, ..)` (api.txt:30), `write(&Shape)`
(:32), `shape()` (:46), `TableFill::column(&[CellWord])` (:57), no `prepare`/`distinct`, no `Clone`, D1/D2 still
"conditional" (:90-98). Fix (applied): every impl line restated against the current trait; `PreparedShape`,
`WorkerColumn` and their lines made unconditional; `Store::distinct`; `impl Clone for WorkerTable` (one shared handle,
the tip's `recycle::rc` pool inside); `WorkerReader`/`WorkerColumn` are `Copy`.

**S2. A `Copy` reader cannot hold the lent column cache or the column index, but the sheet puts both "inside it".**
api.txt:40 and sheet 5 ("Inside it, and private: the lent column cache ... and one column's index for `matching`").
A `Copy` type cannot own a `OnceCell` (E0204, the table review's compiled finding). Today both live beside the table,
not in a reader: the cache per relation slot (`packet.rs:80`, `:137`) and the index per (relation, column) in the file
(`fact_list`, finish.rs:1019-1033). Fix (applied): both move into the table's shared inner (built on first use through
`&self`, `OnceCell`; the table is not `Send`), and `WorkerReader<'t>` is one pointer to that inner, so `read` per cell is
a pointer copy (spike F8: a reader with state cost about 28 Ir each time one was built). `matching` copying the rows into
`&mut Vec<RowNumber>` is today's cost too (`out.extend_from_slice(rows)`, finish.rs:1092): no loss.

**S3. The pool's share is divided by the wrong count (perf row 54).** The tip divides by the shards of THIS request:
`let mut shards = vec![Vec::new(); count.min(jobs.len())];` (worker.rs:127) and `PoolBudget::for_workers(shards.len())`
per job (:194). The draft divides once per run by the configured `WorkerCount` (`Stores::new(WorkerCount)`, api.txt:24),
so a request with fewer files than workers (Tastemaker's rounds, row 17; a one-file run on ten cores) keeps a tenth of
the pool where the tip keeps a half or all of it: fewer pooled columns, more allocations (row 37). Fix (applied):
`Stores::new()` takes nothing; `Stores::worker(&self, WorkerCount)` takes the workers active in this job, as the SDK sheet
already writes (`St: Fn(WorkerCount) -> S`, sdk sheet.md:342). Lint must pass it (Needs other sheets).

**S4. Lint requires `S: TablePort + Send`; the store's `Store` is not `Send`, by design.** lint api.txt:39 (`S:
ryo_table::TablePort + Send`), and project's `run(.., &mut [S], ..)` (project api.txt:28) lends the coordinator's slice of
stores to cross-file jobs. A store's pool is its thread's (`static POOL`, finish.rs:159) and its share is restored on the
thread that set it (`Drop for PoolBudget`); a `Store` moved to another thread would restore the wrong thread's limit.
As drafted, `ryo_store::Store` fails lint's bound at compile time. Fix: on this sheet, the not-`Send` promise is made
explicit with its reason and its compile-time test; on lint and project (Needs other sheets).

**S5. The fill sink loses either a copy or an allocation per filled column; the tip has neither (perf rows 25, 37).**
The tip fills into per-relation columns kept across the files of a worker: `pub spare: RefCell<FxHashMap<usize,
FilledColumns>>` (packet.rs:157), taken and cleared before each fill (`self.spare.borrow_mut().remove(&slot)`, :231),
written row by row (`column.0.push(CellWord(number.0));`, language fillers/types.rs:286) and returned at the file's end
(`clear`, :190). The table's `TableFill::column(&mut self, Vec<CellWord>)` removes the copy but makes the language
allocate a new `Vec` per column per file (the store keeps the old one). Fix: one more object-safe line on the table
listing, `TableFill::take(&mut self) -> Vec<CellWord>`: the next column of this shape's spare, cleared, its room kept,
which the language fills and hands back by `column`; two `dyn` calls per column, none per row, no copy, no steady-state
allocation. The store keeps a spare per prepared shape, outside the size-class pool (the tip's spare has no 1/16 cap).
Applied here as a pending line and decision 4 (i); the table and language lines are Needs other sheets.

**S6. The tree cannot move here as drafted (decision 1 A): its types are the language's, and its index probes have no
line.** `node_table/types.rs:7-8` imports `Diagnostics`, `DecodedProperty`, `OpenNode`, `SyntaxAcceptance` from the
language crate (and `service.rs:14` `DiagnosticMetadata`, `DiagnosticPhase`, `TreeImpact`); `ryo_relations`'
`EmbeddedMapping`, `Bytes`, `Span`, `ChildOrdinal` are not on the table listing either. The language listing imports
`ryo_store::FileTree` (language api.txt:31, :102-143), so the store importing the language is a cycle. And the tree's
probes by start, end and line (`by_start`/`by_end`, finish.rs:1060; `by_line`, :1071) have no `TreeRead` line, so a
caller would rebuild them per program (row 22); `by_line` needs the source's line starts (`self.line(src[p])`,
:1074), which are execute's, so it cannot live in `FileTree`. Fix (applied): the tree lines are marked conditional on
decision 1's precondition (the seven types moved to domain first, by name); `by_line` stays with execute's file
version; the two missing probes are decision 4 (j). The sheet's "neither imports the other" (section 9) is corrected.

## Not blocking (applied unless said)
- N1. `write`'s pooled/plain choice ("the store's choice", api.txt:32) had nothing to choose by. The 7 `retained` sites:
  two are the store's own population reads (population.rs:418, :561); five make tables that leave the file (frontier,
  contribution, demand, subject_scope, packet). Rule written: every `write` takes pooled columns with the room given;
  plain columns only inside the store's packing. The five sites' change is NOT MEASURED (sheet 11).
- N2. `cell` on a lent column keeps the tip's policy exactly (`Columns::cell`, fact_view.rs:82: translated whole after
  enough reads), `column` the tip's `get` + `cached` (count once per call). Spike A changed that point: +2.4 B dagster.
- N3. Two `WorkerWriter::column` lines (api.txt:52, :57) with one path: `TableWrite::column(&[CellWord])` and
  `TableFill::column(Vec<CellWord>)`. Legal, but a concrete caller with both traits in scope must name the trait (E0034).
  Kept (the table listing names both); stated.
- N4. Sheet 5 said `Stores::worker` is "one per worker"; under rayon a thread that waits may run a second job, so two
  stores nest on one thread. They nest LIFO as `PoolBudget` does today; the contract test pins it.
- N5. Decision 3's "pools in the value later land in this crate only" holds only if each table and writer carries a
  handle to its pool: `TablePort::Writer` has no lifetime, so a writer cannot borrow the `Store`. Stated.
- N6. Decision 4 restated: (a) D1, (b) D2, (e) `Clone`, (f) `RowNumber(u32)`, (h) column by value are taken by the table
  listing; (c), (d), (g) remain; (i) `take` and (j) tree probes added.
- N7. `Prepared` holds `Rc` (the tip's `Names`/`Tys`), so it is per worker; row 13 (parked) would share it. Room noted,
  not changed (`Arc` costs nothing per cell; decide with row 13).

## Perf rows, traced through the revised draft
| Row | Path | Survives? |
|---|---|---|
| 18 packed answers | `population::Words::pack`, blocks leave the worker | only with decision 4 (d) (a `Send` packed table); without it the carried and answer tables have no way out of a worker (S4) |
| 22 set up once per version | fact index per column in the table's inner; tree start/end probes | yes for facts if execute keeps one filled table per file version (shared by `Clone`); tree probes need 4 (j); by_line stays execute's |
| 25 lent provider columns | fill into the store's columns, read in place | yes with `take` (S5); with `column(Vec)` alone: one allocation per column per file |
| 33 one-pass tree writer | `FileTreeWriter` concrete in the language listing, a direct call per element | yes, if decision 1's precondition is met; else the tree stays in the language with the same writer |
| 37 pools | size classes, 1/16 cap, `Drop` returns, `Rc` pool, per-relation spare | yes: pooled `write` with the caller's room (table A4), `Clone` handle keeps `recycle::rc`, spare kept by S5 |
| 54 per-worker share | `Stores::worker(active)` | yes after S3; it was lost for small requests |

## Needs other sheets (not edited here)
- domain/table: `pub fn ryo_table::TableFill::take(&mut self) -> Vec<ryo_table::CellWord>` (S5); `TreeRead::starting_at` /
  `ending_at(&self, Offset) -> &[Position]` (S6, decision 4 (j)); decisions 4 (c) tree open/close, (d) packed `Send`
  table, (g) per-worker maker (table decision 5).
- inbound/lint api.txt:39: `St: Fn(ryo_scheduler::WorkerCount) -> S + Sync`, called in each job with the job's active
  worker count (`count.min(jobs.len())`); drop `+ Send` from `S` (S3, S4); lint sheet.md:266, :293-298, :398 likewise.
- application/project api.txt:28: `run` takes the store opener, not `&mut [S]`; each cross-file job opens its own store
  on its thread; `Handover<S>` holds packed tables (decision 4 (d)), never `S::Table` (project decision 2) (S4).
- outbound/language api.txt:106, :270 and languages: the fill takes each column with `take` and hands it back with
  `column` (S5); `ColumnsWriter` (fillers/types.rs:273) keeps its row-wise pushes into the taken columns.
- outbound/language and languages: until decision 1's precondition is met, `ryo_store::FileTree`/`FileTreeWriter`/
  `KindSet` in their signatures are conditional (S6).
- application/execute: one filled `WorkerTable` per relation per file version, shared by every program (`Clone`); the
  file version keeps `by_line` (S6, row 22).

## Could not fix
Variant C of the table spike has not run, so every `ryo_table` line stays UNPROVEN; the tree path was never exercised by
the spike (spike.md "NOT TESTED tree"). The packed table (row 18) and the tree's 20 undrafted functions wait on owner
decisions 1 and 4 (d).
