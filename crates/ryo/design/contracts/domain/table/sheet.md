# domain/table
STATUS: drafted (28 Nov 2026; reviewed, not agreed). UNPROVEN until `domain/table/spike.md` records a pass.
Revised after review.md (28 Nov): template headings and a CROSSED line, `TableFill::row` dropped (one `column` call per column, no per-row `dyn`), section 7 re-checked row by row against perf-gains.tsv with the aim-3 list, the false Asymptote claim replaced by the lock to add, the typed-cells question recorded for the spike, and the stale "no checks" notes rewritten.
Adversarial review (28 Nov): the listing was the spike's variant A (+2.213% on dagster), so it now takes B's cursor and prepared shape and removes the three costs B left (a reader built per cell, the dedup read by cell, the writer's guessed room) with `Copy` readers that carry no shape, `TablePort::distinct` and a room on `write`; variant C must prove it (adversarial-review.md; changed passages are marked **ADV**).
System review (28 Nov): this sheet now owns three things other sheets waited on: `TableFill::take` (the pooled column, settled once; rows 24, 25, 37), `TablePort::Packed` with `pack`/`lend` (the one sendable form of a table; rows 18, 23), and every tree call a reader or walker makes with the tree's own words moved down from the language, which breaks the language<->store cycle; `TableRead::Column` is renamed `Cursor` (section 5s; system-review.md).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139).
Read-only: `git show <rev>:<path>`. No checkout. Quotes are `@rev:path:line`.

## 1. Owns
What a table is, in logical words only: its columns, their kinds, its rows, and its cells.
(One thing. It does not own how cells are laid out; that is the store's job.)

## 2. On main (f4ae3bd802)
The row table is the concept's current home.
- `crates/ryo/crates/values/src/domain/rows/types.rs:10-16` — `pub struct Table { kinds, cells, count }`
  — "Flat row values; ownership/publication policy belongs to the caller."
  — `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/types.rs:10`
- Row indexing types: `values/src/domain/rows/types.rs:4` (`pub struct RowIndex(pub usize)`),
  `:7` (`pub struct RowCount(pub usize)`).
- Writing rows: `relations/src/domain/relations/types.rs:276` —
  `pub trait Rows<Row> { fn write(&mut self, row: Row); ... }`
  — `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:276`
- Writer bundle: `relations/src/domain/relations/types.rs:260` — `pub trait RowWriter` (macro-generated).
- Implementers and callers: not yet mapped (see Not checked).
- Tests: not yet mapped.

## 3. On the perf branch (2a207464c)
The computed table is a column table, and it is in the proof-of-concept crate.
- `crates/ryo/crates/executor/src/finish.rs:147-153` —
  `pub struct Table { pub names: Names, pub tys: Tys, pub cols: Vec<Vec<u64>>, pub n: usize }`
  — "A column table." — `@2a207464c:crates/ryo/crates/executor/src/finish.rs:148`
- Constructor: `finish.rs:217-221` — `pub fn retained(names: Names, tys: Tys, rows: usize) -> Self`
  — `@2a207464c:crates/ryo/crates/executor/src/finish.rs:217`
- Cell kinds: `finish.rs` `pub enum Ty` (line ~101) and `pub struct V(Ty2, u64)` (line ~123).
  Exact lines to be confirmed in the next pass.
- Callers: `.cols` is touched on 179 lines in 25 files (from the plan; not re-counted here).

## 4. What changed between them
- MAIN has a row table (`kinds`, `cells`, `count`), the TIP has a column table (`names`, `tys`, `cols`, `n`).
- The TIP's table has public fields; MAIN's has public fields too.
- Move from row to column layout: builds 92 to 125 (per plan §10.3, rows 5 and 22; not independently re-verified).
- Lost that should not have been: the two `rows` case rows (`the_cell_at_a_column_is_the_value_there`,
  `a_column_past_the_row_is_refused`) and four service functions (`row_in`, `reset`, `positions`, `cell`), deleted
  between the revisions, not moved (section 6b); and the two operators benches that timed kernels over tables
  (section 8a).

## 5. The drafted public interface
The listing is `domain/table/api.txt` beside this sheet (**ADV:** 70 `pub` lines above `# NO LONGER PUBLIC`, 62 before
the adversarial review counted the same way; the earlier "47" counted another way; review.md had dropped `TableFill::row`;
OWNER 28 Nov no Option added six lines, section 5t). This part explains every line of it that is changed or new. Nothing here is
agreed, and nothing here is proved: the whole part is UNPROVEN until `domain/table/spike.md` records a pass
(see decision 3 and Not checked).

**The claim it starts from.** The plan's Appendix A §3.1 (`next/build/ports/stage2/contracts/PLAN.md:1061-1091`)
drafts `TablePort`, `TableRead`, `TableWrite`, `TreeRead`, `TreeWrite`. I checked each name against both
revisions: `pub trait TablePort`, `pub trait TableRead` and `pub trait TableWrite` appear in **no** `.rs` file at
either revision (`git grep -l` over `crates/ryo/*.rs` at both: no hit). So the three traits are `@new`, as the
first draft said. `pub struct ColumnNumber` is likewise absent at both revisions: `@new` as a name, though it is
main's `ColumnIndex` renamed. `pub struct Shape` exists at both revisions but means something else — a
language's expression-shape index, `@f4ae3bd802:crates/ryo/crates/language/src/domain/shapes/types.rs:21`
(`pub struct ShapeIndex(pub(super) RefCell<RetainedKeyIndex<Position, ShapeWord>>);`) — so the drafted `Shape`
is `@new` and the word collides; see Not checked.

### 5a. What is handed in: the store's contract

```
pub trait TablePort {                                                  @new
    type Table: Clone;                               // ADV: opaque, a shared handle; a clone never copies cells
    type Reader<'t>: TableRead + Copy where Self: 't; // ADV: + Copy
    type Prepared;                                   // ADV: the spike's D2
    type Writer: TableWrite<Table = Self::Table>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;                       // ADV: D2, once per step
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't; // ADV: borrows the table only
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;  // ADV: D2 plus the room
    fn distinct(&mut self, table: Self::Table) -> Self::Table;                    // ADV: rows as a set, per set
    fn release(&mut self, table: Self::Table);
}
```
**ADV (28 Nov), why each changed line, from the failed spike (spike.md:135-146) and its code at 03bc6b2660.** These
signatures were compiled in a scratch file against a mock store and the spike's callers (adversarial-review.md).
- `Reader<'t>: TableRead + Copy`. Variant B's lent reader carried `shape: OnceCell<Shape>,`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:22` to answer `shape()`, and `view_cols::cell`
  builds one per cell: `f.fact(usize::from(i)).map_or(NULL, |t| FactRead::from(t).cell(RowNumber(row as usize), ColumnNumber(col as u32)).0)`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/view_cols.rs:60`. That was about 28 Ir per fact cell, +0.9 B on
  dagster (finding F8). With `Copy`, a reader with state or drop glue does not compile (E0204), so a reader built per
  cell is a register copy; the tip's lent-or-owned reader is already `#[derive(Clone, Copy)]`
  (`pub enum Fact<'a> {` `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:150`).
- `read(&self, &'t Self::Table)`. B's `read(&'t self, ..)` held the store borrowed for the reader's life, so ksel_one
  opened its second writer first (`// finding F3: the second writer is opened before the reader of the same store`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/select_kernel.rs:1180`). Reading needs nothing of the store's: the
  lent column cache and `matching`'s index live with the table (store sheet 5).
- `Prepared`, `prepare`. The spike's D2 (spike.md:177-179): writing from a lent `&Shape` copied names and types into
  every table (+1.2 B in A); B's prepared shape brought malloc back to the control. Named `Prepared`, not B's
  `type Shape`, so `Shape` stays one concept.
- `write(&Self::Prepared, RowCount)`. B took columns at the first gather with that gather's count
  (`w.table.get_or_insert_with(|| Table::with_rows(names.clone(), tys.clone(), rows))`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:195`): +0.16 B. Today each site passes its room when
  it makes the table, `pub fn empty_rows(&mut self, run: &mut Run, node: usize, n: usize) -> R<Table> {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:1952` (ksel_one passes 0, `let mut out = self.empty(run, node)?;`
  `@2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:1110`, then `col.reserve(n);`
  `@2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:1114`; the antijoin passes the kept count,
  `let mut out = Table::with_rows(l.names.clone(), l.tys.clone(), keep.len());`
  `@2a207464c:crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:223`). The room is per table, so it is on
  `write`, not on the prepared shape; columns are taken at `write`, and `gather` reserves its rows.
- `distinct`. B's dedup compared rows by `cell` inside a sort
  (`let at = |r: u32, c: usize| rd.cell(RowNumber(r as usize), ColumnNumber(c as u32)).0;`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/select_kernel.rs:1185`): +0.17 B. The concept is one and lives in
  three places: main's `pub fn kept_once(table: &mut Table) {`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/distinct_rows/service.rs:20`, the tip's
  `pub fn distinct(t: Table) -> Table {` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:3720` and ksel_one's
  sort (`idx.sort_unstable_by(|a, b| {` `@2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:1147`). One
  call per set: the store runs the loop over its own layout with its own per-worker scratch and gives the same table
  back when no row repeats. When a step is a set stays the operators' decision. Placement: decision 6.
- `Table: Clone`. The antijoin answers with its left itself, `return l.clone();`
  `@2a207464c:crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:217`, and the table allocation is pooled,
  `pub fn rc(t: Table) -> Rc<Table> {` `@2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:104` (row 37). With
  a non-`Clone` table a generic caller wraps its own `Rc` and the store loses that pool (store decision 4 (e)).
`release` was the first draft's one method with a live counterpart (**ADV:** `write` and `distinct` now have theirs,
above): on the tip a table's columns go back to the worker's
thread-local pool in `Drop`, and the pooling is `Table::release`:
```
pub fn release(&mut self) {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:258
impl Drop for Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:209
```
with the pool itself at `pub const POOL_CELLS: usize = 1 << 22;`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:163`, `pub const CLASSES: usize = 20;`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:186` and
`pub fn take_col(p: &mut ([Vec<Vec<u64>>; CLASSES], usize), n: usize) -> Vec<u64> {`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:192`. **None of that is in the drafted interface**: the
pool is the store's, and `release` is the one word the contract needs for it. That is perf gain 37 (pools for
columns and tables, -14 to -17%) kept behind one call — see section 7.

### 5b. Reading: `TableRead`

```
pub trait TableRead {                                                  @new
    type Cursor<'c>: ColumnRead where Self: 'c;                 // ADV: the spike's D1; SYS 28 Nov: renamed
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>; // ADV: once per column per set (SYS 28 Nov: `Cursor`, was `Column`)
    fn kind(&self, column: ColumnNumber) -> CellKind;           // ADV: replaces shape()
    fn rows(&self) -> RowCount;
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    fn column_into(&self, column: ColumnNumber, into: &mut Vec<CellWord>);
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
}
pub trait ColumnRead: Copy { fn at(&self, row: RowNumber) -> CellWord; }   // ADV: the spike's D1, Copy
```
Each line against what exists:
- **ADV:** `column()` and `ColumnRead::at` are the spike's D1 (spike.md:173-176): A resolved the lent column on every
  `cell` (+2.4 B on dagster); B's cursor brought fact_view back to the control. They are the tip's
  `pub fn get(self, column: usize) -> Column<'a> {` `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:117`
  and `pub fn at(self, row: usize) -> u64 {` `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:30`. A
  cursor is taken once per column per set: on a lent column `get` also counts a read toward translating the whole
  column (fact_view.rs:140), so `column(c).at(r)` per cell is wrong as well as slow.
- **ADV:** `kind()` replaces the first draft's `shape(&self) -> &Shape`, which stood for two public fields of the tip's
  table: `pub names: Names,`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:149` and `pub tys: Tys,`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:150`, whose types are
  `pub type Names = Rc<Vec<String>>;` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:143` and
  `pub type Tys = Rc<Vec<Ty>>;` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:144`. A reader cannot answer
  names truthfully (a lent fact has kinds and no names: the spike's lent `shape()` panics,
  `self.shape.get_or_init(|| panic!("not exercised: a lent fact carries kinds but no column names"))`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:163`, finding F1), and caching a shape on the reader
  is what cost the spike a reader per cell. Kinds are the tip's `pub fn ty(self, column: usize) -> Ty {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:166`; names and width come from the step's shape (the
  operators listing's `PhysicalPlan::shape`), read once at prep, as variant B already did for ksel_one's width.
- `rows()` replaces `pub n: usize,` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:152`, typed as main's
  `pub struct RowCount(pub usize);` `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/types.rs:7`.
- `cell()` is main's
  `pub fn cell(row: &[Value], index: ColumnIndex) -> Result<Value, RowsError> {`
  `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service.rs:14` **without the `Result`**, because a
  column number is checked once, by name, at prep (**ADV:** `column_number`, section 5e; the first draft said "at
  `write`", which returns no `Result`) and not per cell; and without `Value`, the 16-byte tagged cell
  (`pub enum Value {` `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:176`, with
  `const _: () = assert!(size_of::<Value>() == 16, "a cell is sixteen bytes");` at
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:194`). A caller reads a `CellWord` and
  the column's `CellKind` from the shape. Rationale: the tip already works in words, not tagged cells
  (`pub cols: Vec<Vec<u64>>,` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:151`), and AWB measured
  0.401 s per run for tagged reads and 0.165 s for widening (sheet 7 of CONTRACT-SHEETS.md, alternative C).
- `column_into()` is the live per-set read, behind the port:
  `pub fn extend_into(self, out: &mut Vec<u64>, n: usize) {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:46` and
  `pub fn translated(self) -> Vec<u64> {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:59`, over
  `pub enum Column<'a> {` `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:21`. This is the call
  that keeps gain 39 (native reads as columns, Django 16.29 -> 13.93): one typed pass per column instead of
  `pub fn at(self, row: usize) -> u64 {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:30`, which is per cell.
- `matching()` is `@new`. It is the one call the drafted set adds that no live signature matches: the rows of a
  column with one key, so select and the joins never ask per row. Its live equivalent is inside the executor's
  index machinery, not a public call.

### 5c. Writing: `TableWrite`

```
pub trait TableWrite {                                                 @new
    type Table;
    fn row(&mut self, cells: &[CellWord]);
    fn column(&mut self, cells: &[CellWord]);
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    fn append(&mut self, from: &impl TableRead);
    fn finish(self) -> Self::Table;
}
```
**ADV:** `gather` and `append` append rows: each call adds `rows.len()` (or `from.rows()`) rows, and `columns.len()` is
the writer's width (the spike left a second `gather` undefined, finding F4). A store reads `from` by one cursor per
column (`from.column(c)`, then `at` per row), never by `cell`: the spike's `append` read by `cell` per cell
(table_store.rs:226-233 at 03bc6b2660; not exercised).
- `row()` is both sides' row append, as a trait method: main's
  `pub fn push_row(table: &mut Table, row: &[Value]) {`
  `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service.rs:38` (unchanged at the tip,
  `pub fn push_row(table: &mut Table, row: &[Value]) {`
  `@2a207464c:crates/ryo/crates/values/src/domain/rows/service.rs:12`) and the tip executor's
  `pub fn push_row(&mut self, row: &[u64]) {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:279`.
- `column()` generalises `pub fn push_const_col(&mut self, x: u64, n: usize) {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:252` from one repeated word to a given column.
- `gather()` and `append()` are `@new`. They are the reason the contract can be crossed per set: select,
  project and the joins are one `gather`, union is one `append`.
- `finish()` replaces the tip's three constructors:
  `pub fn retained(names: Names, tys: Tys, rows: usize) -> Self {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:218`,
  `pub fn with(names: impl Into<Names>, tys: impl Into<Tys>) -> Self {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:223` and
  `pub fn with_rows(names: impl Into<Names>, tys: impl Into<Tys>, n: usize) -> Self {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:227`. **ADV:** the row-count hint those carry (gain 37's
  "columns taken with that room") is `write`'s `RowCount` (section 5a); the spike settled that it must be in the
  signature (a writer that guesses its room cost +0.16 B on dagster).

`TableFill` is the object-safe part of `TableWrite`, as the plan states
(`next/build/ports/stage2/contracts/PLAN.md:1338`), and has **one method, `column`** (`@new`). The first draft also gave
it `row`; review.md (table row of section C) dropped it: `TableFill` is the one place a caller holds the sink as
`&mut dyn TableFill` (a language's `FactSource::fill`, outbound/language 5d), so `row` would be a `dyn` call per row,
which breaks the owner's rule (per file or per set, never per row) and puts perf rows 3 and 12 at risk. A language's
fill gathers each column in its own buffer and hands it over with one `column` call; `TableWrite::row` (generic, never
`dyn`) is unchanged. **ADV:** the column crosses **by value**, `fn column(&mut self, cells: Vec<CellWord>)`, still
object-safe: today the filled column is handed over whole, `pub struct FilledColumn(pub Vec<CellWord>);`
`@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:277`, and `&[CellWord]` would copy every filled column
once, against perf row 25 ("provider columns lent without a copy"; store decision 4 (h)).

### 5d. The tree: `TreeRead`, `TreeWrite`

These two are the only drafted traits whose every method is a live call, so they are tagged `[perf]` in
api.txt, not `[new]`. Today they are free functions over a nominal type:
`pub struct NodeTable(pub(crate) NodeTableEngine);`
`@2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:31` and
`pub struct NodeTableBuilder<'a>(pub(crate) BuilderState<'a>);`
`@2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:287`. Reading, each becoming a
`TreeRead` method (the `table: &NodeTable` first parameter becomes `&self`):
```
pub fn kind_of(table: &NodeTable, id: Position) -> KindBits {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:945
pub fn parent_of(table: &NodeTable, id: Position) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:965
pub fn span_of(table: &NodeTable, id: Position) -> ByteSpan {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:989
pub fn field_of(table: &NodeTable, id: Position) -> FieldCode {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1021
pub fn subtree_end_of(table: &NodeTable, id: Position) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1070
pub fn children_of(table: &NodeTable, id: Position) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1095
pub fn ids_of_kind(table: &NodeTable, kind: KindBits) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1125
pub fn ids_of_field(table: &NodeTable, field: FieldCode) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1155
pub fn node_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1306
pub fn element_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1327
```
Writing, each becoming a `TreeWrite` method:
```
pub fn enter_node(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:295
pub fn leave_node(builder: &mut NodeTableBuilder<'_>, end: Offset) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:381
pub fn token(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:496
pub fn node_property(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:619
pub fn diagnose(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:705
```
and the pair that opens and closes a build, which the drafted traits do NOT carry (an open question):
```
pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43
pub fn finished<'b>(builder: &'b mut NodeTableBuilder<'_>) -> &'b NodeTable {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:862
```
**Finding:** the tip's `node_table` service is 1,578 lines with 42 `pub fn`, and the draft names 15 of them.
The other 27 (`ordinal_of`, `kind_codes`, `field_codes`, `parent_ids`, `starts`, `ends`, `kinds_present`,
`decoded_of`, `property_of`, `implied_of`, `acceptance_of`, `syntax_error_count`, `own_end`, `is_token`,
`embedded_segments`, `classify_fields`, `classify_written_fields`, `embed`, `enter_implied_node`,
`enter_unlocated_node`, `decoded_token`, `node_property_fmt`, `diagnose_with_metadata`,
`set_syntax_acceptance`, `structured`, `text_of` and `builder`/`finished` above) have no line in the draft.
Several are plainly layout (`kind_codes`, `parent_ids`, `starts`, `ends` hand out `&[u16]` / `&[u32]`
directly). Whether the tree belongs on this sheet at all, or is a second concept, is for the owner; this
sheet keeps the plan's claim and records the gap. Note also that `node_table` does not exist on main:
`crates/ryo/crates/language/src/domain/node_table/service.rs` is absent at `f4ae3bd802` (`git show` fails:
`fatal: path ... does not exist in 'f4ae3bd802'`), so every `TreeRead`/`TreeWrite` line is a tip-only quote.

### 5e. The types that cross it

`CellKind` is carried over unchanged, six variants, from
`pub enum CellKind {` `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:219`
(`Node, Symbol, File, Span, Number, Flag`; the same at the tip,
`pub enum CellKind {` `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:220`). It moves
down out of `relations`, as the plan says (Appendix A §3.3). The cell word is the tip's
`pub struct CellWord(pub u64);` `@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:289`,
which exists on the tip only (`git grep -l "pub struct CellWord"` at `f4ae3bd802`: no hit).
`RowCount` is main's verbatim (above); `RowNumber` is main's
`pub struct RowIndex(pub usize);` `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/types.rs:4` renamed
(**ADV:** and narrowed to `u32`, the width of the tip's row lists, e.g. ksel_one's `sel: &[u32]` (select_kernel.rs:1106),
so a selection list is a `Vec<RowNumber>` and no gather widens it: the spike widened every list into a thread-local
copy, finding F2, store decision 4 (f));
`ColumnNumber` is main's `pub struct ColumnIndex(pub u32);`
`@f4ae3bd802:crates/ryo/crates/values/src/domain/plan_parts/types.rs:54` moved out of `values::plan_parts`
and renamed. `Count`, `KindBits`, `Offset`, `Position`, `PropertyId` are main's verbatim at
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:58,42,24,28,377`. `FieldCode` is
main's `pub struct FieldId(pub u16);`
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:372` renamed to the word the tip's
tree service already uses. `ByteSpan` is main's
`pub struct Span {` `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:167` renamed, so
that `Span` the cell kind and `ByteSpan` the tree's stretch are not one word. `Shape` and `ColumnName` and
`NameText` are `@new`. `NameText` is this listing's by review.md B2 (one word for a borrowed name text; the relations,
language and store listings name `ryo_table::NameText`, and the symbols listing does not define it). The one error type is main's
`pub enum RowsError {` `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/errors.rs:5` renamed
`TableError`, one variant. **ADV:** the first draft kept it "because the shape check at `write` can still refuse a
column", but `write` returns no `Result`, so nothing produced it (a half-way state). Its live producer is the tip's
lookup by name, `pub fn col(&self, name: &str) -> Result<usize, crate::check_session::refusal::Refusal> {`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:276` (`.col(` on 52 lines of the executor, by `git grep`, mostly
inside the interpreter's step bodies), which leaves the table with the names: it
becomes `pub fn column_number(shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError>` (`@new` as a
signature), and the variant carries the name, `NoSuchColumn { name: ColumnName }`.

### 5f. How it is built

Nothing, except **ADV:** `column_number`, one pure function over the logical `Shape`. No constructor. `outbound/store` implements `TablePort`; an edge
builds the store and hands it in; callers are generic over `S: TablePort`, never `dyn`. That is the whole
reason the crate is in `domain` (plan §3.1: operators, in `domain`, cannot import `outbound/store`).

### 5g. What stops being public, and the counts

| Side | Public items in the concept today | Stop being public / move |
|---|---|---|
| main `f4ae3bd802`, `values::domain::rows` (`types.rs`, `service.rs`, `errors.rs`) | **10** (3 types, 6 functions, 1 error) | 7 |
| main `f4ae3bd802`, the layout types in `relations` the plan moves down | 3 (`FactColumn`, `ColumnsView`, `Value`) | 3 |
| perf tip `2a207464c`, the table concept in `executor/src/finish.rs:90-300` | **26** (counted by `^pub (struct|enum|fn|trait|type|const)` and `^    pub fn ` in that range) | 17 |
| drafted | **ADV: 70** `pub` lines in api.txt above `# NO LONGER PUBLIC` (62 before the adversarial review, same count) | — |

Named, with why, in api.txt's `# NO LONGER PUBLIC` section. The three that matter most:
`pub cols: Vec<Vec<u64>>,` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:151` (the layout word the
contract must not expose — check 2 of section 9), `pub struct V(Ty2, u64);`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:123` with `pub enum Ty {`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:101` and
`pub fn ty_of(k: CellKind) -> Ty {` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:110` (a second kind
type and the translation between it and `CellKind`: one kind word survives, so `ty_of` has nothing to do), and
`pub struct ColumnsView<'a> {` `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:362`
with `pub struct FactColumn(pub Vec<u64>);`
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:357` (replaced by
`TablePort::Reader<'t>`, which is the store's own type and not a borrowed `&[FactColumn]`).

One crate-internal contract of main is replaced here (review.md section D, ledger "no-home" row):
```
pub(crate) trait RepresentationsItem: Sync {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/table_model/collections/representations/interface.rs:10
```
(main's cell, row and bulk reads of a table model) is replaced by `TableRead` (`cell`, `column`, `column_into`, `matching`):
fate `replaced-by: ryo_table::TableRead`.

**Typed cells are not on this listing, on purpose, until the spike decides** (review.md section B, "Typed cells").
`Value`, `to_bits`/`from_bits`, `NodeId`, `FileId`, `Integer`, `Flag` and the cross-file `Name` stay on the relations
listing as a marked group with no home; this listing reads and writes `CellWord`s and a column's `CellKind` only.
Decision 4 records the question and the review's recommendation.

### 5s. System review (SYS 28 Nov)
Settled here once for every sheet (system-review.md S1-S3; lines tagged "SYS 28 Nov" in api.txt):
- **S1, the pooled column.** `TableFill::take(&mut self) -> Vec<CellWord>` lends the next spare column of the fill's
  shape (cleared, room kept); the filler pushes into it and hands it back with `column(Vec<CellWord>)` by value. The
  tip's spare is per relation and per worker (`Packet::spare`, packet.rs:157, :231); the store keeps it per
  `Prepared`. Both calls are object safe, one per column: the `&mut dyn TableFill` crossing stays per column, never per
  row, and no fill allocates per file per column (rows 24, 25, 37). The language, the store and execute follow this
  line; execute's fill sink is the store's writer itself, so the copy of every column the adversarial review found
  (execute N7) is gone.
- **S3, the sendable form.** `TablePort::Packed: TableRead + Send + Sync + 'static` (read in place on any thread, no store needed), `pack(&mut self, &Table) -> Packed` once per
  table that leaves a worker, `lend(&mut self, &Packed) -> Table` once per job per packed table. A worker's `Table`
  stays not `Send` (the store's pools are thread-local); only `Packed` crosses the scheduler. Project's `Handover`
  holds packed tables and its `run` opens one store per job; lint's `S` is not `Send` (store review S4, lint L7,
  project V2). This is the carrier of row 18 (retained answer rows 329,091,157 -> 58,324,039 bytes; the tip's
  `population::Words`, finding F7) and of row 23's shared population. UNPROVEN until variant C prices `lend`.
- **S2, the tree.** One owner for the tree's contract: this listing (`TreeRead`, `TreeWrite` and their words); the
  store owns the layout (`FileTree`, `FileTreeWriter`, concrete, implementing both, with every call also inherent).
  Calls added, quoted from the tip:
pub fn decoded_of(table: &NodeTable, id: Position) -> Option<NameText<'_>> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1360
pub fn embedded_segments(table: &NodeTable) -> impl Iterator<Item = EmbeddedSpan> + '_ {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1550
pub fn implied_of(table: &NodeTable, id: Position) -> Implied {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1413
pub fn is_token(table: &NodeTable, id: Position) -> bool {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1513
pub fn kinds_present(table: &NodeTable) -> &KindsPresent {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1285
pub fn own_end(table: &NodeTable) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1481
pub fn property_of(table: &NodeTable, id: Position, property: PropertyId) -> Option<NameText<'_>> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1384
pub fn starts(table: &NodeTable) -> &[u32] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1245
pub fn ends(table: &NodeTable) -> &[u32] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1265
pub fn syntax_error_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1451
pub fn decoded_token(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:523
pub fn diagnose_with_metadata(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:743
pub fn embed(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:828
pub fn enter_unlocated_node(builder: &mut NodeTableBuilder<'_>, kind: KindBits, field: FieldCode) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:353
pub fn node_property_fmt(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:653
pub fn set_syntax_acceptance(builder: &mut NodeTableBuilder<'_>, acceptance: SyntaxAcceptance) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:774
  `starts`/`ends` become `starting_at`/`ending_at(Offset) -> &[Position]` (the probes execute's file version builds,
  `by_start`/`by_end`, now inside the store's tree), so no raw column crosses. `classify_written_fields` (a closure
  over the concrete tree, go only), `kind_codes` (a raw `&[u16]`) and `ordinal_of` (answers relations' `ChildOrdinal`)
  stay inherent on the store's tree: their callers name the concrete `ryo_store::FileTree`. The words moved down
  from the language with the tree, so the store imports no language type and the cycle (store S6, store decision 1)
  is gone:
pub enum Implied {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:192
pub struct KindsPresent(pub Vec<PresenceWord>);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:221
pub struct EmbeddedRoot(pub Position);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:246
pub struct EmbeddedText<'a> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:262
pub struct EmbeddedSpan {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:384
pub struct DiagnosticCode(pub &'static str);  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:31
pub enum DiagnosticPhase {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:35
pub enum TreeImpact {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:44
pub struct DiagnosticMetadata {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:58
pub enum SyntaxAcceptance {  @2a207464c:crates/ryo/crates/language/src/domain/elements/types.rs:100
  `Diagnostic<'a>` is new: what `syntax_error_rows` read from the store's private `diagnostics` field. `TreeRead` has
  generic methods now (`embedded_segments`, `diagnostics`), so it is used statically only (every caller is already
  generic or concrete: operators' `PlanInputs::Tree: TreeRead`, execute and the screen over the store's `FileTree`).
  Whether the tree half becomes its own crate is decision 7.
- **Rename (shared vocabulary B2).** `TableRead::Column<'c>` is `TableRead::Cursor<'c>`.

### 5t. No Option (OWNER 28 Nov)
Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a
configuration ocnern like that" / "optional is moronic". The listing had two `Option<` in its public lines, both tree
reads quoted above, each a sorted-records lookup that answers `None` for "nothing recorded". Each now names its two
cases (api.txt lines tagged `[changed: OWNER 28 Nov no Option: ..]`; six lines added, the two enums and their variants):
- `decoded_of(&self, Position) -> TokenText<'_>`, `enum TokenText<'a> { Decoded(NameText<'a>), AsWritten }`. `Decoded`
  is the text the parser's library gave the token (written by `decoded_token`, e.g. an escaped string); `AsWritten`
  (was `None`) means the token's text is its source bytes at `span_of`. Most callers already treat `None` that way:
  `node_table::decoded_of(file.table, *token).unwrap_or_else(|| written(file, *token))` (python
  `literal_expression/composition.rs:56`, `raw_format/composition.rs:40`, `shape_facts/service.rs:246` at 2a207464c).
- `property_of(&self, Position, PropertyId) -> PropertyText<'_>`, `enum PropertyText<'a> { Recorded(NameText<'a>),
  Unrecorded }`. `Recorded` is a property the parser wrote with `node_property`/`node_property_fmt`; `Unrecorded` (was
  `None`) means no such property on the node. Callers read it as `""` (html `file_view/service.rs:37`, `:44`) or as a
  flag that is off (typescript `bindings/service.rs:149`).
The store's inherent copies of both calls (outbound/store api.txt) must follow; recorded in summary.md, "Callers to update".

## 6. Proof it brings
Short answer: **almost none carries, and the gap is the biggest risk on this sheet.** The concept's own tests
are 2 case rows on main and 0 at the tip; everything that really exercises a table is a test of another
crate, written against that crate's table type.

### 6a. What the concept has on main (f4ae3bd802)
One test file, two `#[test]` entries over a 2-row case table:
```
fn succeeds() {  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:38
fn refuses() {  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:42
```
with the two rows
```
        name: CaseName("the_cell_at_a_column_is_the_value_there"),  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:18
        name: CaseName("a_column_past_the_row_is_refused"),  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:24
```
Both test `cell()` only. No acceptance feature, no scenario, no allocation test, no doctest on the type.
Counted across the whole `values` crate: 30 `#[test]`; of those, the table-ish concepts are `rows` 2,
`compact_table` 3 (`service_test.rs` 2 + `service_test/access_test.rs` 1), `table_words` 3
(`service_test.rs` 2 + `service_test/packing_test.rs` 1).

### 6b. What the concept has at the tip (2a207464c)
**Zero.** `crates/ryo/crates/values/src/domain/rows/service_test.rs` does not exist at `2a207464c` (`git
cat-file -e` fails: `fatal: path 'crates/ryo/crates/values/src/domain/rows/service_test.rs' exists on disk,
but not in '2a207464c'`), and `crates/ryo/crates/values/src/domain/rows.rs` at the tip no longer declares the
module (main declares `#[cfg(test)] mod service_test;`, the tip does not). `git diff f4ae3bd802 2a207464c --
crates/ryo/crates/values/src/domain/rows/` is `service.rs | 35 +----` and `service_test.rs | 44 ----`:
**the two tests of the row table were deleted, not moved.** That is a loss section 4's "lost that should not
have been: none identified yet" did not have: it should now read "the two `rows` case rows". The same diff
shows `row_in`, `reset`, `positions` and `cell` deleted from `service.rs`, leaving only `column_in` and
`push_row`.
The whole `values` crate falls from 30 `#[test]` on main to 18 at the tip; `compact_table` and `table_words`
have 0 at the tip (`git grep -c '#\[test\]'` over those three directories at `2a207464c` returns nothing).
The tip's executor has 49 `#[test]` in 21 files, and the two that are actually about a table's cells are
```
    fn reserved_cells_are_not_file_dictionary_offsets() {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:181
    fn file_columns_match_owned_cells_in_the_executor_namespace() {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:193
```
The second is the one test on either side that states the property `TableRead` needs: a lent column and an
owned column answer the same cell for every row. It must be carried, restated against `TableRead::cell` and
`column_into`.

### 6c. The proof that is really about tables, and lives elsewhere (main)
main's operators crate is the only place a table is tested as a table, and every one of those tests names
`ryo_values::domain::rows::types::Table`:
- 166 `#[test]` in the crate; 35 of them under `inbound/use_cases/run/use_case_test*` (the per-operator seam
  tests: `axis`, `closure`, `graphs`, `held_rows`, `kinds`, `ordered_match`, `relational`, `render`,
  `shared_index`, `streaming`, `text_map`, `tree_rows`, `fed`, `cross_kind`, `worklist`).
- 2 acceptance features, 2 scenarios each (`plan/acceptance.feature`, `run/acceptance.feature`).
- One allocation test, run alone in its process with `dhat` as the global allocator, whose single case is
  `        "allocation::operators::allocations_do_not_grow_with_rows_or_the_graph",`
  `@f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19`. **This is the test that proves the pooling
  the drafted `release` has to keep**, and its subject is the buffers that hold the tables:
  `    pub(crate) nodes: Vec<Option<ryo_values::domain::rows::types::Table>>,`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:33` and
  `    pub(crate) pool: KeptPool<ryo_values::domain::rows::types::Table>,`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:45`, with the
  caps `pub(crate) const KEPT_ROOM: usize = 1 << 12;`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:7` and
  `pub(crate) const POOL_TABLES: usize = 256;`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:15`.
- 88 files in the operators crate name `domain::rows::types` (by `git grep -l`, counted by crate: operators
  88, execution 31, derived 31, execution_domain 29, execution_runtime 24, core 18, values 8). None of those
  crates exists at the tip except `execution`, `execution_domain`, `core` and `values`.

### 6d. Carried, restated, missing

| Proof | Source | Fate |
|---|---|---|
| `the_cell_at_a_column_is_the_value_there` | `@f4ae3bd802:.../rows/service_test.rs:18` | **carried**, restated against `TableRead::cell` (no `Result`: the "refused" twin moves to `write`) |
| `a_column_past_the_row_is_refused` | `@f4ae3bd802:.../rows/service_test.rs:24` | **restated** (**ADV**) as a `column_number` refusal (`TableError::NoSuchColumn { name }`) at prep, since `cell` no longer returns a `Result` and `write` returns none |
| `file_columns_match_owned_cells_in_the_executor_namespace` | `@2a207464c:.../finish/fact_view.rs:193` | **carried**, restated: a lent reader and an owned reader answer the same `cell` and the same `column_into` for every row |
| `reserved_cells_are_not_file_dictionary_offsets` | `@2a207464c:.../finish/fact_view.rs:181` | stays with the store (it is about the word namespace, not the table contract) |
| `allocations_do_not_grow_with_rows_or_the_graph` | `@f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19` | **restated** against `TablePort::release` + `write`: a port contract test (`fixtures/contract.rs`) every store adapter runs, with `dhat` alone in its process. Without it, gain 37 has no gate |
| the 35 operator seam tests | main `operators/.../run/use_case_test*` | belong to the operators sheet, but each must be rewritten generic over `S: TablePort` — they construct `Table { kinds, cells, count }` literals today |
| a `gather`/`append`/`matching` case table | — | **MISSING**. Three of the five hot calls are `@new` and nothing on either side tests them |
| `distinct` (**ADV**) | main's `distinct_rows/service_test.rs` (beside `kept_once`, not read) | **restated** against `TablePort::distinct`: first of equal rows kept, in order; the same table back when none repeats; one and two columns and wider |
| a reader and a cursor hold no state (**ADV**) | — | held by the compiler: `Reader<'t>: Copy`, `ColumnRead: Copy` (a reader with a `OnceCell` fails E0204); a `compile_fail` doctest states it |
| a `TreeRead`/`TreeWrite` contract test | — | **MISSING**. The tip's `node_table` has tests nowhere in the 1,578-line service file (no `#[test]` in it) |
| an acceptance feature / scenario | — | **MISSING** on both sides for the row table; main's two operator features test the operator, not the table |
| a `compile_fail` doctest that the layout cannot be reached | — | **MISSING**, and it is the check that makes "no layout word" (section 9) hold by machine rather than by review. Precedent: `pub struct ShapeIndex(pub(super) ...)` is held that way (`compile_fail,E0616` at `@f4ae3bd802:crates/ryo/crates/language/src/domain/shapes/types.rs:13`) |

**What this means for the owner.** The table is the one concept every other sheet writes its interface
against, and it is the concept with the least proof of its own on either side: 2 case rows on main, 0 at the
tip. The 166 tests that do exercise tables are in a crate that was deleted (`operators` is absent at
`2a207464c`), written against a type the draft removes. So the contract's proof has to be built, not moved:
one port contract test (`fixtures/contract.rs`) that every store adapter runs, covering `cell`,
`column`/`at`, `kind`, `column_into`, `matching`, `row`, `column`, `gather`, `append`, `finish`, `distinct`, `release`
(**ADV**: the cursor, `kind` and `distinct` added), plus the carried allocation row. Section 11 lists this as open.

## 7. Perf gains it carries
Re-checked row by row against `perf-gains.tsv` (the first draft cited plan §10.3 only). No row's crate column names
`domain/table`: the table is an interface, and the code of every gain below lives in the store, operators, the language
or programs. What each row needs from this listing (the tsv's `depends_on_in_the_interface`, quoted short):

| Row | State, crates (tsv) | Measured (tsv) | What it needs of the table contract | Where the draft keeps it |
|---|---|---|---|---|
| 18 | live; execute, store | peak 1,845.1 -> 1,510.0 MiB; retained answer rows 329,091,157 -> 58,324,039 bytes | "answers leave a file as typed, packed tables per rule, once per file; no per-row callback" | a table is written per set (`gather`, `append`, `column`) and handed on whole; nothing here is per row. The packed, sendable form is the store's and has no line here yet (store sheet decision 4 (d)) |
| 22 | live; store, operators, symbols | set-ups 557,238 -> 24,973 (-5.645 CPU-s); regex calls 325.3 M -> 8.7 M (-2.338 CPU-s) | "a file's columns and indexes are set up once and shared by every program on it" | `matching` lets the store build one column's index once and keep it with the table; the shape (`Shape`) is read, not copied. The symbol half is the dictionary's (symbols sheet) |
| 25 | live; programs, store | start-up django 166.1 -> 77.6 ms, hono 37.3 -> 12.5; fastapi 0.97 -> 0.86 CPU-s | "provider columns lent without a copy" | a language fills through `TableFill::column`; **ADV:** the column crosses by value (`Vec<CellWord>`), so no copy per column remains. UNPROVEN: no spike variant routes a fill ([lent_constructor] NOT TESTED) |
| 30 | live; operators | fixed cost a call -8.0 to -17.7%; second half -5.0 to +1.0% | "a join reads the language's base view in place (columns lent without a copy)" | the join reads through `TableRead` (`column_into`, `matching`) of whatever reader the store hands, a filled table included; no copy into a computed table first |
| 32 | live; operators, programs | cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s; rows entered 369.5 M -> 0.25 M | "a row-id list borrows the language's own index" | `matching(column, key, into)` answers the rows of a key from the store's index, written into the caller's reused `Vec<RowNumber>`; the borrow itself is the store's |
| 33 | live; languages/python, store | first half django 1.826 -> 0.703, dagster 3.878 -> 1.560 | "the tree writer takes nodes in one pass (child ids by parent)" | `TreeWrite` (`enter_node`, `token`, `leave_node`) is the one-pass writer, the tip's calls unchanged; implemented by the store's `FileTreeWriter` |
| 37 | live; store, sdk, cli | jemalloc -14 to -17%; second-half allocations -67 to -73% | "tables released on the worker that made them (per-worker pools)" | `TablePort::release`; the pool and its size classes are the store's. **ADV:** `write(&Prepared, RowCount)` carries the room each site passes today (`empty_rows(.., n)`), columns taken at `write`; the spike's guessed room cost +0.16 B. `Table: Clone` keeps the table pool (`recycle::rc`) inside the store. Variant C measures it |
| 39 | live; language, symbols | django 16.29 -> 13.93 CPU-s; native_get 229.2 M -> 12.5 M calls | "a language's reads cross as whole columns, one call per column" | `column_into` (read) and `TableFill::column` (fill), one call per column; no per-row `dyn` now that `TableFill::row` is gone |
| 54 | live; store, scheduler | ten workers, peak down 7 to 10% (fastapi 997 -> 933 MiB, dagster 3,140 -> 2,829; SYS 28 Nov: the one-worker 1,257.5 -> 480.1 MiB is row 7's, perf-gains review) | "the store's pool budget is divided among the active workers" | nothing here: the share is the store's (`Stores::worker`), the count the scheduler's. Recorded so the row has a line on every sheet it touches |
| 42 (**ADV**) | live; operators | django 32.68 -> 24.82 CPU-s | "a kernel prepared once per step (n-ary union, antijoin)" | the antijoin's `knock` is generic over `R: TableRead` with cursors (spike B: antijoin_kernel 0.74 -> 0.69 B against the control); its output is one `gather` into a writer of the step's `Prepared` shape with the kept count as room, or the left shared (`Table: Clone`). Union is `append` plus `distinct`, not exercised by any spike ([union] NOT TESTED, 0.98% of dagster) |
| 43 (**ADV**) | live; operators | django select 17.30 -> 16.73 s | "select prepared once per plan node" | `filter` reads a computed table by cursor (spike B: select_kernel 2.454 B, equal to the control); ksel_one projects with one `gather` and dedups with one `distinct` (the spike's dedup by `cell` cost +0.17 B); the step's `Prepared` shape and width are made at prep |

Room for gains not yet had: none of the parked rows (13) needs a table line; the shared prepared plan holds a `Shape`
per step, which the store may prepare once (D2, store sheet section 5).

**Aim 3: past changes that would have landed inside this crate alone under the draft.** None: this crate has no
implementation, so a perf change lands in the store (rows 22, 37, 54 and the pool commits `712f78c3bd`, `7ba74b8bb1`,
`e0d0dbb81b`, `2bb45169ab`) or in operators (rows 30, 32) without touching this listing, which is the point of the
crate. **ADV:** with `distinct` on the port, a change to how rows are deduplicated (the tip's one/two-column hashing
in `finish::distinct`, ksel_one's sort) lands in the store alone. **Changes that would still cross this listing:** row 22
(store, `matching`, operators, symbols); row 18's packed table (a new associated type on `TablePort`, decision 5).
Rows 25 and 37 no longer cross: the column by value and the room on `write` are now in the listing (**ADV**).

## 8. Benchmarks that cover it
Nothing benchmarks the table contract by name today. What exercises it is (a) three Rust benches that
construct a table type directly, (b) the four whole-run images whose instruction counts are the spike's and
the regroup's real gate, and (c) the per-language provider bench that fills columns. All three groups are
read-only facts here; the sheet-22 inventory (`contracts/benchmarks/sheet.md`) is the authority.

### 8a. What reaches a table type today, by name

| Benchmark | Where | What it names today | After the draft |
|---|---|---|---|
| operators `kernels` | `crates/ryo/crates/operators/benches/performance/kernels/bench.rs` (main only) | `use ryo_values::domain::rows::types::{RowCount, Table};` `@f4ae3bd802:crates/ryo/crates/operators/benches/performance/kernels/bench.rs:30`, building row tables in `fn defines(rows: usize, names: &[String], texts: &TextResources) -> Table {` `@f4ae3bd802:crates/ryo/crates/operators/benches/performance/kernels/bench.rs:39` | builds its rows through `TableWrite::row`/`column` on a handed-in store; the workload (selects keyed on one name column, a projection, a union, an antijoin, an extension, a join, a counted grouping, three probes, repeated-row drops, two text kinds) is unchanged |
| operators `graphs` | `crates/ryo/crates/operators/benches/performance/graphs/bench.rs` (main only) | the same import at `@f4ae3bd802:crates/ryo/crates/operators/benches/performance/graphs/bench.rs:21`, building edges in `fn edge_rows(pairs: impl Iterator<Item = (u32, u32, i64)>, texts: &TextResources) -> Table {` `@f4ae3bd802:crates/ryo/crates/operators/benches/performance/graphs/bench.rs:30` | the same, through `TableWrite` |
| python `fillers` | `crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs` (tip) | fills columns, not tables: `    self, CellWord, Column, Count, FactAnswer, FillExtent, FilledColumns, NodeTable, Relation,` `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:13`, over `    let walk = ryo_python::walk();` `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:271` | unchanged in what it measures (ns-per-element and growth-percent per relation); **no Asymptote lock holds these measures at either revision** (benchmarks sheet, section 4 and G11: the bench is not even registered at the tip). The lock to add: register `fillers` as a `[[bench]]` of the python crate and seed its `ns-per-element`, `ns-per-element-4n` and `growth-percent` entries in a lock of the in-repo `bench` operation (`crates/ryo/.asymptote/operations/`), as benchmarks decision 5 asks before the build; `NodeTable` becomes `impl TreeWrite`, `FilledColumns` becomes a `TableFill` sink. Note this is also the only caller of `walk()` outside a doctest, which is sheet 3's open item |

**Both operators benches are gone at the tip.** `crates/ryo/crates/operators` does not exist at
`2a207464c` (the crate list at the tip is `benchmark, benchmark_contracts, core, engine, execution,
execution_domain, executor, language, matching, query_language, relations, sdk, values`), and no bench under
`crates/ryo/crates` at the tip replaces them: the tip's benches are `benchmark/benches/performance{,/engine,
/evidence,/execution,/linter}`, `core/benches/performance{,/corpus,/scheduler}`,
`query_language/benches/performance.rs`, `sdk/benches/performance.rs` and the `executor/benches/lint_image`
image package. **So the two benches that measure the kernels over tables exist only on main, and nothing at
the tip measures a kernel over a table at all.** That is a finding for `perf-gains.tsv`: gains 42 (union and
antijoin kernels, Django 32.68 -> 24.82), 43 (two select kernels, 17.30 -> 16.73) and 30 (equijoin bound at
plan load) have no bench on the side they are live on.

### 8b. The images: what actually gates the draft
The spike's and the regroup's measurement is the whole-run image, not a divan bench. The image package is
`crates/ryo/crates/executor/benches/lint_image`, built with the release profile (`lto = "fat"`,
`codegen-units = 1`), three binaries `vec`, `vec_ts`, `vec_rust` over one entry
`pub fn run(` `@2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:39`. A fourth image, `tm`, is
named beside them in the test that keeps their inputs honest:
`const IMAGES: [&str; 4] = ["tm", "vec", "vec_ts", "vec_rust"];`
`@2a207464c:crates/ryo/crates/executor/tests/image_sources.rs:5` — a test asserting the linked-image
dependency files hold the actual inputs of all local crates, which is itself a check the regroup must keep
passing as files move between crates.
These images produce the gate cells recorded in `build/ports/stage2/gates.tsv` (build 139 row, head
`2a207464c`): fastapi 2.20/2.19 CPU-s, dagster 20.47/19.89, django 9.16/8.89, pandas 10.47/10.93, tm one
worker 22.885/22.618, start-up 341.3/317.9 ms, peak 267.8/267.3 MiB (fastapi). The spike's bar is **+0.2%
instructions or less on fastapi and dagster** against the kept build-139 programs. The build-139 row also
records `pairs_quiet: NO except tm ten workers and start-up`, so the CPU cells of that row were not taken in
a quiet window; the spike needs its own quiet window.

### 8c. How each keeps measuring the same thing through the regroup

| Group | How it survives |
|---|---|
| the four images (`tm`, `vec`, `vec_ts`, `vec_rust`) | they call the SDK, not a table type: `ryo = { package = "idiomatic-sh-ryo-sdk", features = ["bench-hooks"] }`. Nothing in `api.txt` is named by them, so the draft cannot break them. They are the measure of "not lost" |
| `executor/tests/image_sources.rs` | must be updated as files move, and is the check that no new crate smuggles an input into an image |
| operators `kernels`, `graphs` | must be **restored from main** with the operators crate and rewritten generic over `S: TablePort`. Until then the kernels have no bench |
| python `fillers`, `manifest_reading` | unchanged measures; the type names in their imports change |
| `benchmark/benches/performance/{engine,evidence,execution,linter}` | measure ports of the benchmark crate (its engine, evidence, execution and linter adapters), not tables: untouched by this sheet |
| `core/benches/performance/{corpus,scheduler}` | the corpus and scheduler ports: untouched |
| `query_language/benches/performance.rs`, `sdk/benches/performance.rs` | both are empty divan mains at the tip (no `#[divan::bench]` registered): nothing to keep |
| the retention matrix `crates/ryo/benchmarks/retention/edit_matrix.py` | a process-level comparison of a retaining run against ordinary evaluation on isolated corpus copies; names no Rust type, so untouched |
| Asymptote ratchets | hold **none** of the python `fillers` measures today (benchmarks sheet G11). The lock to add, before the build: the `fillers` `[[bench]]` registered and its `ns-per-element`, `ns-per-element-4n`, `growth-percent` measures seeded in the `bench` operation's lock (`crates/ryo/.asymptote/operations/`); the names stay as the bench writes them |

## 9. Checks
IMPORTS: none
CROSSED: per cell
(domain imports only domain, and table is first in the domain order. Crossing (**ADV**, made consistent): `prepare`
once per step; `write`, `gather`, `append`, `TableWrite::column`, `column_into`, `matching`, `distinct`, `finish`,
`release` once per step's table (per set); `TableRead::column` once per column per set; per cell only `cell`,
`ColumnRead::at`, the `TreeRead` reads, and `TreeWrite` per tree element, always static (callers generic over
`S: TablePort` / `impl TreeRead`), never `dyn`, and nothing is built per cell (a reader and a cursor are `Copy`). The
one `dyn` is `TableFill`, crossed once per column of a fill. `check-graph.py` confirms the IMPORTS line.)
- Layout words in signatures: the TIP's `cols: Vec<Vec<u64>>` is a layout word. A drafted interface must not expose it.
- Crossing frequency (**ADV**): per set, except the two static per-cell reads above. The spike (spike.md:112) computes
  that a `dyn` on them would add about +0.7% on dagster, so `TableRead` keeps its GAT (not object-safe) on purpose.
  Unproven until variant C passes.

## 10. Decisions for the owner
1. **Table layout in the interface.** The TIP exposes `cols` publicly; MAIN exposes `cells` publicly.
   Proposal: neither. The store is handed in; the interface is logical only. Example: `executor/src/finish.rs:148`.
2. **Whether `table` is a crate in domain.** Plan §3.1 says yes, because operators (domain) cannot import the store.
3. **The spike.** The table contract is unproven until the spike passes (+0.2% instructions or less). **ADV:** it
   failed (A +2.213%, B +0.494% on dagster; fastapi not counted). The listing now carries B's two changes and the three
   that remove what B left; variant C, specified in adversarial-review.md ("What the third spike variant must prove"),
   is the next measurement. Recommendation: run C before any sheet that names `ryo_table` is agreed.
4. **Typed cells: where `Value` and its encodings live** (review.md section B, "Typed cells"; owner to decide with the
   spike). Example:
   pub fn to_bits(value: Value) -> Bits {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:253
   and `from_bits` are called by the language crate and by python, rust and typescript to encode a typed cell; this listing makes `Value` non-public and
   reads `CellWord` plus the column's `CellKind`. Why: one definition of how a node, file, span, number or flag is
   written as a word, and no 16-byte tagged cell in a hot path. What we get if they move here: the encoding beside
   `CellKind` and `CellWord` (the relations and store sheets' pick). **Review's recommendation, which this draft
   follows:** decide with the table spike; until then they stay on the relations listing as a marked group with no
   home (relations api.txt, "typed cells"), and nothing on this listing names them.
5. **(ADV) Two live properties with no line: a packed table that leaves the worker, and opening a tree.** Example:
   row 18 (answers leave a file as packed tables; peak 1,845.1 -> 1,510.0 MiB) and the project's carried populations
   need the store's packed form (`population::Words`, the third layout, spike finding F7); a language opens a tree with
   `pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {`
   `@2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43`, which no trait here carries. Why it
   matters: without them a generic caller must name `ryo_store` (review.md B10). **Recommendation:** add both to
   `TablePort` as the store sheet's decision 4 (c), (d) draft them (`type Packed: Send + Sync`, `pack`, a reader over
   it; `type Tree`, `type TreeWriter<'t>`, `tree`, `finished`), and price the packed reader with the same per-cell
   rule (a `Copy` reader, cursors per column) in the variant after C; not added now, because neither is measured.
6. **(ADV) Where "rows as a set" lives.** Example: main had it in operators,
   `pub fn kept_once(table: &mut Table) {` `@f4ae3bd802:crates/ryo/crates/operators/src/domain/distinct_rows/service.rs:20`;
   this listing makes it `TablePort::distinct`. Why: written in operators over the contract it reads every cell of
   every compared row through `cell` (the spike: +0.17 B on dagster); in the store it is today's loop over the layout.
   What we get: one definition of the concept and no per-cell crossing; operators still decide when a step is a set.
   **Recommendation:** take it (applied on the listing), confirmed by variant C.

7. **(SYS) Is the tree a second crate, `domain/tree`?** Example: this listing now carries two concepts, the table
   (`TablePort`, `TableRead`, `TableWrite`, `TableFill`) and the tree of one file (`TreeRead`, `TreeWrite` with 27
   calls and 11 words moved from the language, section 5s). Nothing in one reads the other: no tree call names a
   table type and no table call names a tree word except `Position`, `Offset`, `Count`. Why: aim 3 (a perf change to
   the tree's indexes should not reopen the table contract variant C is proving) and "one thing" per sheet. What we
   get: `ryo_tree` beside `ryo_table` in `domain`, imported by store, language, operators, screen and execute; the
   move is a prefix change on these lines, no signature changes. Pick: **yes, split**, at the build, after variant C
   decides the table half.

## 11. Not checked
Carried from the first draft, plus what this pass added. Nothing below is a claim; each line is a thing a
later pass must settle.

**Still not checked from the first draft**
- Implementers and callers of main's `Table` and the tip's `Table`. Partly narrowed this pass, not finished:
  by `git grep -l "domain::rows::types"` at `f4ae3bd802` the file counts by crate are operators 88,
  execution 31, derived 31, execution_domain 29, execution_runtime 24, core 18, values 8; at `2a207464c`
  only four files name `domain::rows` at all (`core/src/domain/finish/service.rs`,
  `execution_domain/src/domain/spelling/service.rs`, its `service_test.rs`, and
  `values/src/domain/table_words/types.rs`). The tip's executor table is touched on **206 lines in 35
  files**, all under `crates/ryo/crates/executor/src/` (`git grep -E "\.cols"` at `2a207464c`), the heaviest
  being `finish.rs` 75, `finish/select_kernel.rs` 16, `pair_summary/exact.rs` 10, `finish/ordered_dfs.rs` 9,
  `finish/antijoin_kernel.rs` 9, `finish/worklist.rs` 8. **The first draft's figure of "179 lines in 25
  files" (taken from the plan) does not match: the count at `2a207464c` is 206 lines in 35 files.** Neither
  number is a per-call count, and no list of which call each line makes has been built.
- Tests on both sides: now counted (section 6) but not read. 166 `#[test]` in main's operators, 49 in the
  tip's executor across 21 files, 30 -> 18 in `values`. Which of the 35 operator seam tests can be restated
  without an operators crate is not checked.
- Exact line numbers for `Ty` and `V` on the tip: **now checked and fixed.** `pub enum Ty {` is
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:101` (the draft said "line ~101") and
  `pub struct V(Ty2, u64);` is `@2a207464c:crates/ryo/crates/executor/src/finish.rs:123` (the draft said
  "~123"). Also exact now: `pub enum Ty2 {` at `:125`, `pub fn ty_of(k: CellKind) -> Ty {` at `:110`.
- The drafted interface (section 5): **now written**, and unverified in the ways listed below.
- **ADV:** the spike has since run and failed (spike.md; decision 3). The paragraph below is the first draft's and is
  kept for its history. The spike: not run. `domain/table/spike.md` does not exist. The three code paths the plan names for it all
  exist at the tip and were confirmed present this pass (`finish/view_cols.rs`, `finish/fact_view.rs`,
  `finish/antijoin_kernel.rs`, `finish/symbol_predicate.rs`, `finish/select_kernel.rs`), but the measurement
  script the plan cites, `build/one-engine/scripts/price.py`, is **not in the product repository at
  `2a207464c`** (`git ls-tree` finds nothing under `build/one-engine/scripts`): where the instruction-count
  tool lives is not checked.

**Added by this pass**
- `matching`, `gather` and `append` are `@new` with no live counterpart found. Whether the executor's index
  machinery already has an equivalent shape (and therefore whether these three are a rename rather than an
  invention) is not checked; I looked only at public signatures, not at the kernel bodies.
- **ADV, settled:** `write` now takes `RowCount` (section 5a); the spike measured a writer that guesses its room at
  +0.16 B. Still not checked: whether the pooled/plain choice (`retained`, columns not pooled) must also be visible to
  a caller, or stays the store's own (store sheet 5).
- **ADV, not checked:** that the store's real reader (the store sheet's `WorkerReader`, one enum for computed and filled
  tables) keeps owned reads as cheap as B's `OwnedColumn(&[u64])`: an enum cursor matches its variant per `at`. Variant
  C uses two reader types, as B did; the store sheet must say which it builds.
- `Shape` the drafted type collides with `ShapeIndex`/`ShapeClasses`/`ShapeKey` in `language`
  (`@f4ae3bd802:crates/ryo/crates/language/src/domain/shapes/types.rs:21`), a different concept (a file's
  expression-shape index). Whether the word is free is for the owner; not checked against the tastemaker
  naming rules.
- `TreeRead`/`TreeWrite` name 15 of the 42 `pub fn` in the tip's
  `crates/ryo/crates/language/src/domain/node_table/service.rs` (1,578 lines). The other 27 have no fate on
  this sheet, and four of them (`kind_codes`, `field_codes`, `parent_ids`, `starts`, `ends`) hand out raw
  `&[u16]`/`&[u32]` slices, which is layout. Whether the tree is this crate's second concept or a crate of
  its own is **not settled**, and `builder`/`finished` (opening and closing a build) have no drafted line.
- `node_table` does not exist on main, so the whole tree half of the draft rests on tip-only quotes. What
  main's equivalent is (`language/src/domain/elements/service.rs` has 36 `pub fn` including `kind_at`,
  `parent_at`, `children`, `end_at`, `element_count`, over `pub struct Elements` at
  `@f4ae3bd802:crates/ryo/crates/language/src/domain/elements/types.rs:114`) and whether `TreeRead` should be
  drafted from it instead is not checked.
- The counts in section 5g: the "26 public items" at the tip is a mechanical count of
  `^pub (struct|enum|fn|trait|type|const)` and `^    pub fn ` within `finish.rs:90-300`, a range I chose by
  reading. A different range gives a different number; nobody has agreed where the table concept ends in that
  4,388-line file.
- Section 4's "lost that should not have been: none identified yet" is now wrong: the two `rows` case rows
  (`the_cell_at_a_column_is_the_value_there`, `a_column_past_the_row_is_refused`) and four service functions
  (`row_in`, `reset`, `positions`, `cell`) were deleted between the revisions. Whether anything else of the
  concept was lost is not checked; I diffed only `values/src/domain/rows/`.
- Benchmarks: the two operators benches exist on main only, and nothing at the tip benchmarks a kernel over a
  table. Whether gains 42, 43 and 30 have any gate at the tip is not checked (it belongs in
  `perf-gains.tsv`). `query_language/benches/performance.rs` and `sdk/benches/performance.rs` register no
  `#[divan::bench]` at the tip; whether that is deliberate is not checked.
- The `tm` image is named in `executor/tests/image_sources.rs:5` but its binary is not in the `lint_image`
  package (which declares `vec`, `vec_ts`, `vec_rust`). Where `tm` is built is not checked.
- Checks (rewritten after review.md; the earlier "no check script exists" was stale): `check-quotes.py`,
  `check-types.py` and `check-graph.py` exist under `contracts/checks/` and were run over the folder for this revision.
  `check-quotes.py` checks only quotes written `text  @rev:path:line` on one line; the older quotes in this sheet that
  put the code and its `@rev` on two lines (sections 5 and 6) were verified by hand with `git show`, not by the script.
  `check-graph.py` passes the `IMPORTS: none` line; `check-types.py` finds no type of this listing defined twice.
- The pool items in api.txt's `# NO LONGER PUBLIC` (`POOL_CELLS`, `CLASSES`, `take_col`, `PoolBudget`) are the
  store's to retire (store sheet section 11); they stay listed here only as what the tip's table concept exposed.
- Store decision 4 asks this listing for further lines ((b) a prepared shape with the row hint, (c) opening and
  closing a tree, (d) a sendable packed table, (e) `Table: Clone` as a shared handle, (g) a per-worker maker, (h)
  `TableFill::column` by value, and `RowNumber(pub u32)`). **ADV:** taken now: (a) D1, (b) as `prepare` plus the room
  on `write`, (e), (h) and `RowNumber(pub u32)`. Not taken: (c) and (d), decision 5; (g), because a per-worker store is
  made by the edge's factory closure (`Fn() -> S`, the pattern review.md B7 gives lint's corpus), which needs no trait.
- **ADV, not checked:** the 157 lines naming `.names` and 117 naming `.tys` in the tip's executor (`git grep -c`) were not
  sorted into "a table's" and "a step schema's"; removing `shape()` from the reader assumes every name read can come
  from the step's shape at prep, as the spike's one routed name read (ksel_one's width) did.

