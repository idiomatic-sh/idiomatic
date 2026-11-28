# Adversarial review: domain/table (bead ryo-fmx3.1.13.23.4.52, 28 Nov)
Reviewer wrote nothing here. Read: COMMON.md, sheet.md, api.txt, review.md, perf-gains.tsv, spike.md, the spike's scope
(2.1-2.11), store sheet 5 and decision 4, operators/language listings where they name `ryo_table`. Code read with
`git show` at f4ae3bd802, 2a207464c and the spike's B commit 03bc6b2660 (branch claude/spike-table-port; evidence only).
The revised signatures were compiled as a scratch file (rustc 1.98, edition 2024, outside the repository): a mock store
with an owned and a lent reader, and the spike's three callers (ksel_one, the antijoin's gather, knock, view_cols::cell)
written generic over the port. It compiles and runs; a reader holding `OnceCell<Shape>` fails `Copy` with E0204.

## Blocking
**A1. The listing is variant A, the variant measured at +2.213% on dagster.** api.txt:13-36 has no `ColumnRead`, no
`TableRead::column`, no prepared shape: spike.md:172-179 records D1 and D2 as the changes that brought fact_view and
malloc back to the control's figures, and the sheet never took them. Fix (applied): D1 and D2 are on the listing, the
prepared shape named `TablePort::Prepared` (not a second `Shape`: one word, one concept).

**A2. A reader is built per cell and costs about 28 Ir each time (spike.md:135, F8: +0.9 B on dagster).** Cause in the
contract: `TableRead::shape(&self) -> &Shape` (api.txt:23) makes a truthful reader carry a cached shape, so
`FactRead { fact, shape: OnceCell<Shape> }` (`shape: OnceCell<Shape>,  @03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:22`)
has drop glue. `view_cols::cell` makes one per cell
(`FactRead::from(t).cell(RowNumber(row as usize), ColumnNumber(col as u32)).0  @03bc6b2660:crates/ryo/crates/executor/src/finish/view_cols.rs:60`). And `shape()` has no
truthful body for a lent reader at all (F1, table_store.rs:163 panics). Fix (applied): `shape()` leaves the reader;
`TableRead::kind(&self, ColumnNumber) -> CellKind` replaces its one live use (the tip's `Fact::ty`, fact_view.rs:166);
names come from the step's shape (operators `PhysicalPlan::shape`). `TablePort::Reader<'t>: TableRead + Copy` and
`ColumnRead: Copy`: the compiler then refuses any reader or cursor with state or drop glue (E0204), so building one per
cell is a register copy, and the tip's `Fact` (already `Copy`, fact_view.rs:149-150) fits unchanged.

**A3. The dedup reads by `cell` on every comparison of a sort (+0.17 B, spike.md:136); the concept has no line.**
"A table's rows as a set, the first of equal rows kept, in order" exists three times: main's
`pub fn kept_once(table: &mut Table) {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/distinct_rows/service.rs:20`,
the tip's `pub fn distinct(t: Table) -> Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3720`, and
ksel_one's inline sort (`idx.sort_unstable_by(|a, b| {  @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:1147`).
With no contract line, a caller rebuilds it from per-cell reads
(`let at = |r: u32, c: usize| rd.cell(RowNumber(r as usize), ColumnNumber(c as u32)).0;  @03bc6b2660:crates/ryo/crates/executor/src/finish/select_kernel.rs:1185`).
Fix (applied): `TablePort::distinct(&mut self, Self::Table) -> Self::Table`, one call per set; the store runs today's
loop over its own layout with its own per-worker scratch, and gives the same table back when nothing repeats. Owner
check recorded as decision 6 (main had it in operators).

**A4. `write(&Shape)` carries no room, so the writer guessed (+0.16 B, spike.md:137; row 37 at risk).** The spike took
columns at the first gather with that gather's row count
(`w.table.get_or_insert_with(|| Table::with_rows(names.clone(), tys.clone(), rows))  @03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:195`),
while the tip takes them at the step with the room each site already passes: ksel_one `self.empty` (room 0) then
`col.reserve(n)` (select_kernel.rs:1110, :1114), the antijoin `with_rows(.., keep.len())` (antijoin_kernel.rs:223).
Fix (applied): `TablePort::write(&mut self, &Self::Prepared, RowCount) -> Self::Writer`, the tip's `empty_rows(.., n)`
argument (`pub fn empty_rows(&mut self, run: &mut Run, node: usize, n: usize) -> R<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1952`);
columns are taken at `write`; `gather` reserves its rows. Each site passes what it passes today.

**A5. `read(&'t self, ..)` ties every reader to a borrow of the store (F3).** With `write(&mut self)`, ksel_one had to
open its second writer before its reader (`// finding F3: the second writer is opened before the reader of the same store  @03bc6b2660:crates/ryo/crates/executor/src/finish/select_kernel.rs:1180`)
and every routed function needed a block before the next `write`. No store needs its own state to read: the lent
column cache and `matching`'s index live with the table (store sheet 5). Fix (applied):
`fn read<'t>(&self, &'t Self::Table) -> Self::Reader<'t> where Self: 't`; the reader borrows the table only (compiled:
a reader stays alive across `write` and `distinct`).

**A6. `TablePort::Table` cannot be shared, but the kernels share tables.** The antijoin returns the left itself
(`return l.clone();  @2a207464c:crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:217`) or the prepared empty
table, and the table allocation is pooled (`pub fn rc(t: Table) -> Rc<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:104`;
row 37 "pools for columns, tables"). With an opaque, non-`Clone` table a generic caller must wrap it in its own `Rc`,
and the store loses that pool. Fix (applied): `type Table: Clone`, a shared handle; a clone never copies cells (store
decision 4 (e)).

## Not blocking (all applied unless said)
- N1. `RowNumber(pub usize)` against the tip's `u32` row lists: every gather widened the list into a thread-local copy
  (`row_numbers`, F2). Fix: `RowNumber(pub u32)`; a caller's selection list is `Vec<RowNumber>` (store decision 4 (f)).
- N2. `TableError` is returned by no drafted signature (a half-way state; the sheet says "refused at `write`", and
  `write` returns no `Result`). Fix: its live producer is the tip's name lookup
  (`pub fn col(&self, name: &str) -> Result<usize, crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:276`),
  now on the logical shape: `ryo_table::column_number(&Shape, NameText<'_>) -> Result<ColumnNumber, TableError>`; the
  variant carries the name. Main's refused-column case row is restated against it.
- N3. `TableFill::column(&[CellWord])` copies every filled column, against row 25 ("provider columns lent without a
  copy"; today `pub struct FilledColumn(pub Vec<CellWord>);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:277`
  is handed over whole). Fix: `TableFill::column(&mut self, Vec<CellWord>)`, still object-safe (store decision 4 (h)).
- N4. `gather` twice on one writer was undefined (F4), and the spike's `append` read by `cell` per cell. Fix (sheet):
  `gather` and `append` append rows; a store reads `from` by one cursor per column, never by `cell`.
- N5. Section 9 said both "CROSSED: per cell" and "per set, not per cell". Fix: per cell only through `cell` and
  `ColumnRead::at` (static, a `Copy` reader, nothing built); `column` per column per set; everything else per set.
- N6. Section 7 lacked rows 42 (antijoin and union kernels) and 43 (select kernels): both live, both the spike's paths.
  Added, with the aim-3 list updated (a dedup change now lands in the store alone).
- N7. The lent reader is named `FactRead::from(fact)`, not obtained through any port (F5). Not fixable here: see below.
- N8. Two live properties still have no line: row 18's packed, sendable table and opening/closing a tree (store
  decision 4 (c), (d)). Recorded as decision 5 with a recommendation; inventing them unmeasured would be a guess.

## What the third spike variant (C) must prove
Base: B (03bc6b2660) plus exactly the revised lines (A2-A5, N1): readers and cursors `Copy` with no `OnceCell`,
`kind` for `shape`; `distinct` on the port, ksel_one's dedup calling it with the tip's loop (select_kernel.rs:1138-1172)
moved verbatim into table_store with thread-local scratch; `write(&Prepared, RowCount)` with columns taken at `write`
(ksel_one room 0, the antijoin `keep.len()`); `read(&self)`; `RowNumber(u32)` and `row_numbers` gone. Not routed:
`Table: Clone` (Table stays the tip's, `Rc` caller-side as in B: NOT TESTED [shared_handle]), `finish::distinct`'s two
interpreter callers (NOT TESTED [distinct_interp]), `TableFill`, union.
1. Inputs first: `g59latest63-<c>.root/.files` repointed at build/corpora so fastapi, django and pandas run; NOISE
   (build 139 counted twice) on fastapi AND dagster within 0.05% (dagster's -0.076% calibration is unexplained).
2. PASS: C at most +0.200% against build 139 and against the control on both fastapi and dagster; findings byte-equal
   on all five gates.
3. Expected against actual, by mechanism, exclusive Ir against the control (dagster): `view_cols::cell` within 0.05%
   (B +854 M); ksel_one's sort closures and the store's `distinct` together within 0.05% (B +0.17 B); `Table::with_rows`
   + `Writer::gather` + `empty_rows` within 0.05% (B +0.16 B); fact_view and `_rjem_malloc` still at the control (B's
   gain kept). Total expected: -0.25% to +0.05% against the control. A mechanism outside its bound is reported with
   what it teaches, before anything else is changed.
4. Crossings (count build): `distinct` equals the number of deduplicating ksel_one calls; `owned_cell` falls by the
   dedup's share (about 76.8 M of B's 107 M `cell`); `fact_cell` unchanged (30.3 M) at about the control's Ir per cell.
5. The compiler holds A2: `Reader<'t>: Copy` and `ColumnRead: Copy` in table_port.rs, and no `{ }` block added for a
   reader's borrow before a `write` (acceptance grep on the diff for `finding F3`).
If C fails with A2-A4 inside their bounds, the remaining lever is in the callers (operators: the per-cell callers of
`view_cols::cell` hold one cursor per call site; multi-key `knock` takes cursors once per set), not a contract change.

## Needs other sheets (not edited here)
- outbound/store api.txt:29-57, 93-98: `WorkerReader::shape` -> `kind`; `WorkerReader`/`WorkerColumn` are `Copy`;
  `read(&self, ..)`; `write(&PreparedShape, RowCount)`; the conditional D1/D2 group becomes unconditional and the
  associated type is `Prepared`; `Store::distinct`; `WorkerTable: Clone` (shared handle, `recycle::rc` inside);
  `TableFill::column` by value; `RowNumber` is `u32`.
- domain/operators: dedup through `TablePort::distinct` (its `distinct_rows` concept); column lookups by name at prep
  through `ryo_table::column_number` on `PhysicalPlan::shape`, never on a table; selection lists `Vec<RowNumber>`.
- outbound/language api.txt:106, :270 and languages: `FactSource::fill` hands each column over by value.
- application/execute (and store): the file's lent relation is reached through the store's reader (`TableRead + Copy`),
  not `fact_view::Fact` (F5); the store sheet's filled `WorkerTable` read by `read` is the intended path.

## Could not fix
fastapi, django and pandas were never counted, so every revised line stays UNPROVEN until variant C passes; the packed
table and tree opening (N8) wait on decision 5.
