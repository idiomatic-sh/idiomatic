# domain/table

The evidence for the table crate: what main and build 139 have, every quoted line the listing comes from, and why each
line of `api.txt` has its shape. spec.md states what the crate is; this sheet is where each fact comes from.

STATUS: drafted and reviewed; not agreed by the owner. The listing was priced by the table spike: variant A cost +2.213%
on dagster; variant B left three costs (a reader built per cell, the dedup read by cell, the writer's guessed room);
variant C (`Copy` readers that carry no shape, `Tables::distinct`, a room on `write`) has an invalid −0.068% fastapi
delta and
0.29% faster on dagster than build 139, same findings (domain/table/spec.md section 8; lines from the adversarial review
are marked **ADV**). The whole listing is measured at the gate (decision 3).
This crate owns `TableFill::take` (the pooled column; rows 24, 25, 37) and `Tables::Packed` with `pack`, `renumber`,
`population` and `write_answers` (the sendable forms of a table; rows 18, 23; section 5s), and the two values the store
and operators share, `ColumnIndex` and `InlineKey` (moved whole from build 139; ledger L34, L35). The tree is its own
crate,
`domain/tree` (decision 7); typed cells are relations' (decision 4). The crate is two contract concepts, `tables/`
(interface `Tables`, whose `Writer` is also a `TableFill`; the store implements it) and `store_factory/`, with `Shape` a
value owning `column_number` and every name re-exported flat (section 5u). `TableFill::row` is not drafted (one `column`
take and one submission per column, no per-row `dyn`).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139).
Read-only: `git show <rev>:<path>`. No checkout. Quotes are `@rev:path:line`.

## 1. Owns

What a table is, in logical words only: its columns, their kinds, its rows, its cells.
(One thing. It does not own how cells are laid out; that is the store's job. It does not own a file's syntax tree:
that is `domain/tree` (decision 7).)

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
- Move from row to column layout: builds 92 to 125 (per the plan, rows 5 and 22; not independently re-verified).
- Lost that should not have been: the two `rows` case rows (`the_cell_at_a_column_is_the_value_there`,
  `a_column_past_the_row_is_refused`) and four service functions (`row_in`, `reset`, `positions`, `cell`), deleted
  between the revisions, not moved (section 6b); and the two operators benches that timed kernels over tables
  (section 8a).

## 5. The drafted public interface

The listing is `domain/table/api.txt` beside this sheet (204 public lines above `# NO LONGER PUBLIC`: USE CASES 26,
PORTS 178, FACTORIES 0). This part explains every line of it that is changed or
new. Nothing here is agreed, and nothing here is proved: the whole part is UNPROVEN until the table spike
(gate-outcome.md section 8.9, S1) records a pass (see decision 3 and Not checked).

**The claim it starts from.** The plan's first draft drafts
`TablePort` (`Tables`, section 5u), `TableRead`, `TableWrite`, `TreeRead`, `TreeWrite` (the last two are
`domain/tree`'s, Made). I checked each name against both revisions: `pub trait TablePort`, `pub trait TableRead` and
`pub trait TableWrite` appear in **no** `.rs` file at either revision (`git grep -l` over `crates/ryo/*.rs` at both: no
hit). So the three traits are `@new`, as the first draft said. `pub struct ColumnNumber` is likewise absent at
both revisions: `@new` as a name, though it is main's `ColumnIndex` renamed. `pub struct Shape` exists at both revisions
but means something else — a language's expression-shape index,
`@f4ae3bd802:crates/ryo/crates/language/src/domain/shapes/types.rs:21`
(`pub struct ShapeIndex(pub(super) RefCell<RetainedKeyIndex<Position, ShapeWord>>);`) — so the drafted `Shape` is `@new`
and the word collides; see Not checked.

### 5a. What is handed in: the store's contract

```rust
/// The store's contract: what a table is to every caller, implemented by outbound/store and never named as `dyn`.
pub trait Tables {                                                     @new
    /// A table, as a shared handle; a clone never copies cells, so a step can hand a table on for free.
    type Table: Clone;                               // opaque, a shared handle; a clone never copies cells
    /// A reader of one table; `Copy`, copies a borrow without drop glue.
    type Reader<'t>: TableRead + Copy where Self: 't; // + Copy
    /// The store's form of a step's column list, made once per step; it keeps a clone of the shared `Shape`.
    type Prepared;                                   // the spike's D2
    /// A table being written, which is also the sink a host or project fill writes.
    type Writer: TableWrite<Table = Self::Table> + TableFill; // + TableFill (section 5u)
    /// A language's fill being written, ended only by `filled` before symbol binding (spec decision 10).
    type Filler: TableFill;                          // build 139's per-relation spare (packet.rs:226-241)
    /// A file's table in the form that leaves its worker; the only table that crosses threads.
    type Packed: StoredRead + Send + Sync + 'static;    // section 5s S3; build 139's `CarriedBlock` read as `SharedBlock`
    /// A rule's kept rows in one file, packed; how answers leave a file (row 18).
    type Answers: StoredRead + Send + Sync + 'static;   // build 139's packed answer rows (M1)
    /// Prepares a step's shape once, at prep, so no read checks a name again.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;                       // D2, once per step
    /// Reads a table; the reader borrows the table and holds nothing else.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't; // borrows the table only
    /// Opens a writer with the room the caller expects, from the worker's pool.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;  // D2 plus the room
    /// Reserves only the copied source width so computed tails supply their own storage.
    fn write_prefix(&mut self, shape: &Self::Prepared, room: RowCount, prefix: Count) -> Self::Writer;
    /// Opens a writer for a table kept past its step, at exactly that room and outside the pool.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer; // `Table::retained` (M47)
    /// Keeps the first of equal rows, in order: rows as a set in one call per set.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;                    // rows as a set, per set
    /// Traverses sorted unique words independently of the table and worker borrow.
    type DistinctKeys: ExactSizeIterator<Item = CellWord> + Clone + 'static;
    /// Shares the backing until the final handle drops, allowing one recursive batched probe.
    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys;
    /// Compares ordered pieces and schemas for repeat admission.
    fn same_rows(&self, a: &Self::Table, b: &Self::Table) -> PopulationEquality;
    /// Charges rows times max(width,1) with saturating multiplication.
    fn cells(&self, table: &Self::Table) -> Count;
    /// Hands a table back to the worker's pool (row 37).
    fn release(&mut self, table: Self::Table);
    /// Opens a language's fill of a step's shape from the shape's spare.
    fn write_filled(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Filler; // packet.rs:231-232
    /// Shares a structurally valid provider fill until the worker requests its bound view.
    type Validated: Clone;
    /// Checks nonempty width and all lengths against the first column before publishing the slot.
    fn filled(&mut self, fill: Self::Filler) -> Result<Self::Validated, TableError>;
    /// Lends the provider's original words so execute can validate extents in catalog order.
    fn raw<'t>(&self, slot: &'t Self::Validated) -> Self::Reader<'t> where Self: 't;
    /// Moves one snapshot into the slot on its first nonempty answered whole Symbol bind.
    fn bind_words(&mut self, slot: &Self::Validated, make: impl FnOnce() -> WordMap);
    /// Shares the bound view after all extent checks succeed.
    fn bound(&self, slot: &Self::Validated) -> Self::Table;
    /// Packs a file's table to leave its worker, once per file per crossing, handed what `World::carry` reads.
    fn pack<N: CarryNumbers>(&mut self, table: &Self::Table, home: CellWord, read: &[ColumnNumber], numbers: &mut N)
        -> Result<Self::Packed, TableError>;                                    // `World::carry` (M3; decision 9)
    /// Re-numbers a carried block's File cells, Node cells' file half, Symbol cells and home file once.
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self::Packed; // `CarriedBlock::receive` (M4); the two maps named (J3: the block said `&[CellWord]`)
    /// Reads packed pieces in file order, in place, of the step's prepared shape, as the cross-file run's input (row 23).
    fn population(&mut self, shape: &Self::Prepared, pieces: &[&Self::Packed]) -> Result<Self::Table, TableError>; // M5, L7
    /// Opens a rule's packed answer rows; execute moves each typed row once (row 18).
    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter; // `typed`, `Row.words` (M1)
    /// The pieces a key can be in, read in hand; whether a key names its file (M5; `find`, `can_probe`).
    fn pieces<'t>(&self, table: &'t Self::Table, column: ColumnNumber, key: CellWord) -> Self::Pieces<'t> where Self: 't;
    /// Whether a key of the column names its file, so only that file's pieces are read.
    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach;
}
```

The block matches api.txt's `Tables` lines: `lend` removed (M4), and `write_retained` (M47), `renumber` (M4),
`population` (dataflow.md D2, M5; the step's shape, ledger L7), `Answers` and `write_answers` (M1) added, each
explained by its api.txt tag and section 5s S3 below. **ADV, why each changed line, from the failed spike (the table
spike) and its code at 03bc6b2660.** These signatures were compiled in a scratch file against a mock store and the
spike's callers (the adversarial review).

- `Reader<'t>: TableRead + Copy`. Variant B's lent reader carried `shape: OnceCell<Shape>,`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:22` to answer `shape()`, and `view_cols::cell`
  builds one per cell:
  `f.fact(usize::from(i)).map_or(NULL, |t| FactRead::from(t).cell(RowNumber(row as usize), ColumnNumber(col as u32)).0)`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/view_cols.rs:60`. That was about 28 Ir per fact cell, +0.9 B on
  dagster (finding F8). With `Copy`, a reader owning a Vec or drop glue does not compile (E0204), so a reader built per
  cell is a register copy; the tip's lent-or-owned reader is already `#[derive(Clone, Copy)]`
  (`pub enum Fact<'a> {` `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:150`).
- `read(&self, &'t Self::Table)`. B's `read(&'t self, ..)` held the store borrowed for the reader's life, so ksel_one
  opened its second writer first (`// finding F3: the second writer is opened before the reader of the same store`
  `@03bc6b2660:crates/ryo/crates/executor/src/finish/select_kernel.rs:1180`). Reading needs nothing of the store's: the
  lent column cache and `matching`'s index live with the table (store sheet 5).
- `Prepared`, `prepare`. The spike's D2 (the table spike): writing from a lent `&Shape` copied names and types into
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

```rust
/// Build 139's pool release; `Tables::release` keeps it per worker.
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

```rust
/// Provides sequential reads on workers and on sendable packed and answer handles.
pub trait StoredRead {
    /// Logical width includes the two location columns on an answer.
    fn width(&self) -> Count;
    /// Identifies the encoding at this position.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// Counts rows without narrowing their exclusive bound.
    fn rows(&self) -> RowCount;
    /// Reads the named cell in place.
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
}
/// Adds worker-local column access and postings.
pub trait TableRead: StoredRead {
    /// Borrows one column for repeated reads.
    type Cursor<'c>: ColumnRead where Self: 'c;
    /// Opens a cursor once for this column.
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;
    // `column_into` removed (no column is copied out of the store)
    /// The rows whose cell in a column equals a key, into the caller's list: a population's whole-key read.
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
    /// The rows of a key, borrowed from the table's own index, built on the first ask (rows 22, 32; ledger L5).
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_>;
    /// Calls back per row holding the key and stops at the first `Hit` (a piece's probe; ledger L5).
    fn find(&self, column: ColumnNumber, key: CellWord, hit: impl FnMut(RowNumber) -> RowHit) -> RowHit;
}
/// A cursor on one column; `Copy`, so building one per cell is a register copy.
pub trait ColumnRead: Copy { fn at(&self, row: RowNumber) -> CellWord; }   // the spike's D1, Copy
```

Each line against what exists:

- **ADV:** `column()` and `ColumnRead::at` are the spike's D1 (the table spike): A resolved the lent column on every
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
  operators listing's `PreparedProgram::shape`), read once at prep, as variant B already did for ksel_one's width.
- `rows()` replaces `pub n: usize,` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:152`, typed as main's
  `pub struct RowCount(pub usize);` `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/types.rs:7`.
- `cell()` is main's
  `pub fn cell(row: &[Value], index: ColumnIndex) -> Result<Value, RowsError> {`
  `@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service.rs:14` **without the `Result`**, because a
  column number is checked once, by name, at prep (**ADV:** `column_number`, `Shape::column_number`, section 5e; the
  first draft said "at `write`", which returns no `Result`) and not per cell; and without `Value`, the 16-byte tagged
  cell (`pub enum Value {` `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:176`, with
  `const _: () = assert!(size_of::<Value>() == 16, "a cell is sixteen bytes");` at
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:194`). A caller reads a `CellWord` and
  the column's `CellKind` from the shape. Rationale: the tip already works in words, not tagged cells
  (`pub cols: Vec<Vec<u64>>,` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:151`), and AWB measured
  0.401 s per run for tagged reads and 0.165 s for widening (sheet 7 of CONTRACT-SHEETS.md, alternative C).
- **`column_into()` left the contract.** Owner: hot data is never copied outside the store "bc we're DIing the store
  around". It wrote a column into a `Vec<CellWord>` the caller owns, which is that copy; the table spike C counted it on
  dagster as `owned_column_into` 119,471 calls and `copied_cells` 2,007,200, all at the antijoin's keyed read
  (the table spike), which passes one store-owned sorted iterator to one batched probe. Gain 39 does not need it: the one
  typed pass over a lent column (below) is the store's own translation, kept inside the store behind its cursor (store
  api.txt `ColumnCache`), and a cursor read is +0.000% in the spike (`cell` group, H1). What follows is what it was: the
  live per-set read, behind the port: `pub fn extend_into(self, out: &mut Vec<u64>, n: usize) {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:46` and
  `pub fn translated(self) -> Vec<u64> {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:59`, over
  `pub enum Column<'a> {` `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:21`. This is the call
  that keeps gain 39 (native reads as columns, Django 16.29 -> 13.93): one typed pass per column instead of
  `pub fn at(self, row: usize) -> u64 {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:30`, which is per cell.
- The keyed reads are build 139's three, moved as they are (ledger L5; spec decision 15). `rows_of` is
  `pub fn get(&self, k: &u64) -> Option<&[u32]> {` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:3901`, a
  borrow of the index's rows, called per driver row by the select kernel
  (`Some(ix) => match ix.get(&key) {` `@2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:970`), the
  view entry and probe and the cold predicate. `find` is
  `pub fn find(&self, col: usize, key: u64, mut hit: impl FnMut(usize) -> bool) -> bool {`
  `@2a207464c:crates/ryo/crates/executor/src/finish/population.rs:288`, a piece's probe that stops at the first hit
  (`contains_keys`, the antijoin). `matching` is `matching_rows`, which clears the list and fills it
  (`hits.clear();` `@2a207464c:crates/ryo/crates/executor/src/finish/population.rs:458`): a population's whole-key
  read. None copies a row list but `matching`.

### 5c. Writing: `TableWrite`

```rust
/// Writing one table, per set: whole rows, columns and selections.
pub trait TableWrite {                                                 @new
    /// The table the writer finishes into.
    type Table;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Adds the shape's next column, whole, moved in (after `gather`/`append` filled the first columns).
    fn column(&mut self, cells: Vec<CellWord>);
    /// Appends the chosen rows and columns of another table in one call; why the contract is crossed per set.
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table.
    fn append(&mut self, from: &impl TableRead);
    /// Ends the write and answers the table.
    fn finish(self) -> Self::Table;
}
```

**ADV:** `gather` and `append` append rows: each call adds `rows.len()` (or `from.rows()`) rows, and fills the writer's
first columns: `columns.len()` source columns for `gather`, every source column for `append` (the spike left a second
`gather` undefined, finding F4). `TableWrite::column` then moves in each further whole column (ledger L8): build 139's
extend copies the source and pushes its computed column, `out.push_const_col(x, from.n);`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:2083`, and span-between, span-bounds and replace push theirs,
`out.cols.push(col);` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:2263`. A store reads `from` by one cursor per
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
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:252` from one repeated word to a given column, taken by value
  as `TableFill::column` is, so a computed column is moved, not copied. A store's writer is both, so a caller holding
  both bounds names the trait (`TableWrite::column(&mut out, cells)`).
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
, and has **one method, `column`** (`@new`). The first draft also gave
it `row`; the contract review (table row of section C) dropped it: `TableFill` is the one place a caller holds the sink
as `&mut dyn TableFill` (a language's `FactSource::fill`, outbound/language 5d), so `row` would be a `dyn` call per row,
which breaks the owner's rule (per file or per set, never per row) and puts perf rows 3 and 12 at risk. A language's
fill gathers each column in its own buffer and hands it over with one `column` call; `TableWrite::row` (generic, never
`dyn`) is unchanged. **ADV:** the column crosses **by value**, `fn column(&mut self, cells: Vec<CellWord>)`, still
object-safe: today the filled column is handed over whole, `pub struct FilledColumn(pub Vec<CellWord>);`
`@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:277`, and `&[CellWord]` would copy every filled column
once, against perf row 25 ("provider columns lent without a copy"; store decision 4 (h)).

### 5d. The tree: moved to `domain/tree`

Made (owner: make it now; decision 7): `TreeRead`, `TreeWrite`, their quotes from the tip's `node_table` service,
the 27 calls the first draft left without a line, and `builder`/`finished` are explained on `domain/tree/sheet.md`
(sections 5a-5c), where every one of the 42 tip functions now has a fate.

### 5e. The types that cross it

`CellKind` is carried over unchanged, six variants, from `pub enum CellKind {`
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:219` (`Node, Symbol, File, Span, Number, Flag`;
the same at the tip, `pub enum CellKind {` `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:220`).
It moves down out of `relations`, as the plan says (the plan's first draft). The cell word is the tip's
`pub struct CellWord(pub u64);` `@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:289`, which exists on
the tip only (`git grep -l "pub struct CellWord"` at `f4ae3bd802`: no hit). `RowCount` keeps main's width (above);
`RowNumber` is main's `pub struct RowIndex(pub usize);`
`@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/types.rs:4` renamed (**ADV:** and narrowed to `u32`, the width of
the tip's row lists, e.g. ksel_one's `sel: &[u32]` (select_kernel.rs:1106), so a selection list is a `Vec<RowNumber>`
and no gather widens it: the spike widened every list into a thread-local copy, finding F2, store decision 4 (f));
`ColumnNumber` is main's `pub struct ColumnIndex(pub u32);`
`@f4ae3bd802:crates/ryo/crates/values/src/domain/plan_parts/types.rs:54` moved out of `values::plan_parts` and renamed.
`Count`, `Offset`, `Position` keep main's widths at
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:58,24,28` (`KindBits`, `PropertyId` and
`FieldCode` are tree words and moved to `domain/tree`, Made). `ByteSpan` is main's `pub struct Span {`
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:167` renamed, so that `Span` the cell kind and
`ByteSpan` the tree's stretch are not one word. `Shape` and `ColumnName` and `NameText` are `@new`. `NameText` is this
listing's by the contract review B2 (one word for a borrowed name text; the relations, language and store listings name
`ryo_table::NameText`, and the symbols listing does not define it). The one error type is main's `pub enum RowsError {`
`@f4ae3bd802:crates/ryo/crates/values/src/domain/rows/errors.rs:5` renamed `TableError`, with ten variants.
One producer is the lookup by name,
`pub fn col(&self, name: &str) -> Result<usize, crate::check_session::refusal::Refusal> {`
`@2a207464c:crates/ryo/crates/executor/src/finish.rs:276` (`.col(` on 52 lines of the executor, by `git grep`, mostly
inside the interpreter's step bodies), which leaves the table with the names: it becomes
`pub fn column_number(shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError>` (`@new` as a signature),
and the variant carries the name, `NoSuchColumn { name: ColumnName, shape: Shape }`. the free function is the shape's
own method,
`Shape::column_number(&self, name: NameText<'_>)`, and `Shape` is a value (section 5u).

### 5f. How it is built

Nothing, except **ADV:** `column_number`, one pure function over the logical `Shape` (**DOMAIN:** `Shape::from` and
`Shape::column_number`, the value's construction and its checked read, section 5u). No service, no constructor.
`outbound/store` implements `Tables`; an edge builds the store and hands it in; callers are generic over `S: Tables`,
never `dyn`. That is the whole reason the crate is in `domain` (the plan: operators, in `domain`, cannot import
`outbound/store`).

### 5g. What stops being public, and the counts

| Side | Public items in the concept today | Stop being public / move |
|---|---|---|
| main `f4ae3bd802`, `values::domain::rows` (`types.rs`, `service.rs`, `errors.rs`) | **10** (3 types, 6 functions, 1 error) | 7 |
| main `f4ae3bd802`, the layout types in `relations` the plan moves down | 3 (`FactColumn`, `ColumnsView`, `Value`) | 3 |
| perf tip `2a207464c`, the table concept in `executor/src/finish.rs:90-300` | **26** (counted by `^pub (struct\|enum\|fn\|trait\|type\|const)` and `^    pub fn` in that range) | 17 |
| drafted | **204** public lines in api.txt above `# NO LONGER PUBLIC` (26 USE CASES, 178 PORTS, 0 FACTORIES) | — |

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
`Tables::Reader<'t>`, which is the store's own type and not a borrowed `&[FactColumn]`).

One crate-internal contract of main is replaced here (the contract review section D, ledger "no-home" row):

```rust
/// Main's crate-internal reads of a table model; replaced by `TableRead`.
pub(crate) trait RepresentationsItem: Sync {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/table_model/collections/representations/interface.rs:10
```

(main's cell, row and bulk reads of a table model) is replaced by `TableRead` (`cell`, `column`, `matching`;
`column_into` gone): fate `replaced-by: ryo_table::TableRead`.

**Typed cells are not on this listing** (Made, decision 4). `Value`, `to_bits`/`from_bits`, `NodeId`, `FileId`,
`Integer`, `Flag` and the cross-file `Name` are the relations listing's (`Half`, one half of a `CellWord`, is here:
relations decision 5); this listing reads and writes `CellWord`s and a column's `CellKind` only.

### 5s. System review

Settled here once for every sheet (DECISIONS.md; api.txt):

- **S1, the pooled column.** `TableFill::take(&mut self) -> Vec<CellWord>` transfers the next spare column of the fill's
  shape (cleared, room kept); the filler pushes into it and hands it back with `column(Vec<CellWord>)` by value. The
  tip's spare is per relation and per worker (`Packet::spare`, packet.rs:157, :231); the store keeps it per
  `Prepared`. Both calls are object safe, one take and one submission per column: the `&mut dyn TableFill` crossing
  stays per column, never per
  row, and warm fitting payload buffers are reused; cache metadata is per table (rows 24, 25, 37). The language, the
  store and execute follow this
  line; execute's fill sink is the store's writer itself, so the copy of every column the adversarial review found
  (execute N7) is gone.
- **S3, the sendable form.** `Tables::Packed: StoredRead + Send + Sync + 'static` (read in place on any thread, no store
  needed; build 139's `CarriedBlock`, read as a `SharedBlock`), made by `pack` (handed the table, its file, the
  columns the cut reads and the hand-over's `CarryNumbers`; decision 9) once per table that leaves a worker,
  re-numbered once by `renumber`, and read by a cross-file run through `population(&Prepared, &[&Packed])`; no packed
  table is re-owned as a worker's table (M4). A worker's `Table` stays not `Send`; only `Packed` and `Answers` cross
  the scheduler. Project's `Handover` holds packed tables and its `run` opens one store per job; lint's `S` is not
  `Send` (store review S4, lint L7, project V2). This is the carrier of row 18 (retained answer rows 329,091,157 ->
  58,324,039 bytes; the tip's `population::Words`, finding F7) and of row 23's shared population. The gate measures
  the packed reader in the whole-run image (decision 5's bar).

- **S2, the tree.** Made (owner: make it now): the tree's contract, its calls and its words, which S2 put here,
  are `domain/tree`'s (decision 7; `domain/tree/sheet.md` 5a-5f).
- **Rename (shared vocabulary B2).** `TableRead::Column<'c>` is `TableRead::Cursor<'c>`.

### 5t. No Option

The listing's two `Option<` returns were tree reads (`decoded_of`, `property_of`); their named answers `TokenText` and
`PropertyText` moved with them to `domain/tree` (its sheet 5e). The table listing has no `Option` in a public line.

### 5t. Tastemaker (bead ryo-fmx3.1.13.23.4.104)

No bare primitive, `Option` or `Arc` is left in a public line (owner: "no public contracts have plain types").

- `Shape.columns: Vec<ShapeColumn>` with `ShapeColumn { name, kind }` in place of `Vec<(ColumnName, CellKind)>`
  (`no-bare-tuples`, V10); same order; a caller writes `ShapeColumn { name, kind }` where it wrote `(name, kind)`.
- Rows V55 (`TablePort` has no adapter in its own crate) and V60 (its four handle traits beside it) of tm-entries.md
  section 5.15: resolved by the domain pattern (section 5u): `TablePort` is `Tables`, an interface of the contract
  concept `tables/`, not a port; the four handles are its handles under `kind-suffix` 0.2.0 and `interface-shape` 0.2.0.

**Files.** The concept tree (PATTERN.md; the domain pattern); every file is named by its primitive, the
concept and the value are directories, and each module file beside one holds `mod` lines only:

```text
crates/domain/idiomatic-sh-ryo-table/src/
├── lib.rs                     # `pub mod` of the four concepts and the flat `pub use` of the names on api.txt
├── column_index.rs            # `pub mod value; pub mod types; mod index_key; pub mod index_spare;` `pub(crate) mod constants;` and its test
├── column_index/              # one column's index, a value moved whole from build 139 (ledger L34)
│   ├── value.rs               # ColumnIndex (`build`, `from_keys`, `get`, `give_back`, `key_of`): finish.rs:3787-3927
│   ├── value_test.rs          # the index's unit tests
│   ├── types.rs               # IndexKey
│   ├── index_key.rs       # pub mod value;
│   ├── index_key/value.rs # key representation and conversions
│   ├── index_spare.rs         # `pub mod value;`
│   ├── index_spare/           # the holder's kept index buffers, a value (ledger L71)
│   │   └── value.rs           # IndexSpare (`keys`): the thread-locals of finish.rs:3794-3814
│   └── constants.rs           # the kept buffers' caps and the dense bound, pub(crate)
├── inline_key.rs              # `pub mod value;` `pub(crate) mod constants;` `#[cfg(test)] mod value_test;`
├── inline_key/                # a row's key held inline, a value moved whole from build 139 (ledger L35)
│   ├── value.rs               # InlineKey (`of`; `PartialEq`, `Eq`, `Hash` over the cells): inline_key.rs:1-54
│   ├── value_test.rs          # the key's unit test
│   └── constants.rs           # INLINE, pub(crate)
├── store_factory.rs           # `pub mod interface; pub mod types;` (section 5j)
├── store_factory/             # contract concept: outbound/store's `Stores` implements `StoreFactory`; no service.rs
│   ├── interface.rs           # StoreFactory (`type Store: Tables`, `worker`)
│   └── types.rs               # WorkerShare
├── tables.rs                  # `pub mod interface; pub mod types; pub mod constants; pub mod errors; pub mod shape; pub mod word_map;` `#[cfg(test)] mod errors_test;`
└── tables/                    # contract concept: outbound/store's `Store` implements `Tables`; no service.rs
    ├── interface.rs           # Tables; its handles StoredRead, TableRead, ColumnRead, TableWrite, TableFill; CarryNumbers (no default bodies)
    ├── types.rs               # ByteSpan, CellKind, CellWord, ColumnName, ColumnNumber, Count, FileRenumbering, Half,
    │                          # MatchedRows, NameText, Offset, Position, RowCount, RowHit, RowNumber, ShapeColumn,
    │                          # WordRenumbering
    ├── constants.rs           # NO_SPAN (ledger L12; relations re-exports it)
    ├── errors.rs              # TableError, public: ten refusals, Display with build 139's texts, Error
    ├── errors_test.rs         # each_refusal_prints_its_text
    ├── shape.rs               # `pub mod value;` `#[cfg(test)] mod value_test;`
    ├── shape/                    # the `shape` concept or value
    │   ├── value.rs           # Shape: one `Arc<[ShapeColumn]>`; `From<Vec<ShapeColumn>>`, `columns`, `column_number`
    │   └── value_test.rs      # main's `a_column_past_the_row_is_refused`, restated by name (section 6d)
    ├── half.rs  # pub mod value;
    ├── half/value.rs  # representation, conversions and const construction
    ├── name_text.rs  # pub mod value;
    ├── name_text/value.rs  # representation, conversions and const construction
    ├── offset.rs  # pub mod value;
    ├── offset/value.rs  # representation, conversions and const construction
    ├── position.rs  # pub mod value;
    ├── position/value.rs  # representation, conversions and const construction
    ├── cell_word.rs  # pub mod value;
    ├── column_name.rs      # pub mod value;
    ├── column_name/value.rs # owned spelling and conversions
    ├── cell_word/value.rs  # representation, conversions and const construction
    ├── column_number.rs  # pub mod value;
    ├── column_number/value.rs  # representation, conversions and const construction
    ├── count.rs  # pub mod value;
    ├── count/value.rs  # representation, conversions and const construction
    ├── row_count.rs  # pub mod value;
    ├── row_count/value.rs  # representation, conversions and const construction
    ├── row_number.rs  # pub mod value;
    ├── row_number/value.rs  # representation, conversions and const construction
    ├── word_map.rs            # `pub mod value;` `#[cfg(test)] mod value_test;`
    └── word_map/                 # the `word_map` concept or value
        ├── value.rs           # WordMap: compact slot snapshot
        ├── reserved_words.rs  # pub mod value;
        ├── reserved_words/    # reserved run ids
        │   └── value.rs       # ReservedWords: new, reserve
        └── value_test.rs      # base, own, reserved and absent words read as their run words
```

Outside src: the crate's tests folder holds the allocations binary (moves.tsv, `tests/allocations.rs`; tests.tsv),
which declares `dhat::Alloc` as its `#[global_allocator]` (build 139's counter; ledger L2; a dev-dependency) and runs
its private checks in tests/support/reads.rs over the local CountingStore. The performance bench measures table values.
The tree follows moves.tsv: `store_factory/` is a contract concept and so
declares its interface and types. The local allocation test imports
`tests/support/store.rs` and `tests/support/crossings.rs`. The crate exports its errors module and 39 flat names.
Placed by the `domain-table` entry (`idiomatic.arch/domain@0.1.0`, `contracts = ["tables", "store_factory"]`,
`item-trait = []`; tm-entries.md sections 2 and 5), not by nu-hex: no `inbound/`, `outbound/`, `application/` or
`domain/` folder.

### 5u. Domain pattern (bead ryo-fmx3.1.13.23.4.107)

The crate is one contract concept, `tables/` (the domain pattern; PATTERN.md). Each change on the listing,
and why:

- **`TablePort` is `Tables`.** A domain interface is named the UpperCamelCase of its concept directory, with no `Port`
  suffix (`kind-suffix` 0.2.0, kind `concept`); a `*Port` is an outbound port with an adapter in its own crate, which
  this is not (V55). Every call, associated type and bound is unchanged; callers rename `TablePort` to `Tables`.
- **`Writer: TableWrite<Table = Self::Table> + TableFill`.** Perf row 12's bound: execute's fill sink is the store's
  writer itself (section 5s S1), so a caller holding `S: Tables` fills a language's columns through `S::Writer` with no
  second bound, and all four handles hang from `Tables` (V60: a handle is a trait another trait of the file names as an
  associated-type or method bound, `interface-shape` 0.2.0). The store already lists `impl TableFill for WorkerWriter`.
- **`column_number(&Shape, NameText)` is `Shape::column_number(&self, NameText)`; `Shape` is a value.** A domain crate
  holds no public free function (`service.rs` exports only impls, and a contract concept has no service), and a
  `types.rs` type holds no inherent method. The lookup is the shape's own behaviour, the one refusal, once per step at
  prep, so `Shape` moves to `tables/shape/value.rs`, its field private, with `From<Vec<ShapeColumn>>` where a caller
  wrote `Shape { columns }` and `columns()` where it read `shape.columns`. Same order, same columns, no new check.
- **Paths.** Every line names its concept directory and primitive file (`ryo_table::tables::interface::Tables`,
  `ryo_table::tables::types::CellWord`); `src/lib.rs` re-exports all 39 names flat (`root-declares`), so every other
  `ryo_table::<Name>` a caller writes stays as it was. No type is added or removed beyond the two lines above.
- **Enforcement.** The `domain` spec (tm-entries.md section 5): `idiomatic.arch/concept@0.2.0` with `is-contract`
  (interface.rs), `no-default-trait-methods`, `root-declares`,
  `no-hex-folders`, `domain-dependencies` (table depends on no crate), `io-at-boundary`, and the workspace rule
  `static-domain-interfaces` with `dyn-allowed = ["ryo_table::TableFill"]` (the one `dyn`, per filled column).

### 5j. Injection (bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `` with
its old text.

- **A second contract concept, `store_factory/`** (src/store_factory/interface.rs and src/store_factory/types.rs).
  Outbound/store implements `StoreFactory: Sync` with `type Store: Tables` and
  `worker(&self, WorkerShare) -> Self::Store`; `WorkerShare(pub Count)` is the job's active workers (the table's word,
  since a domain crate cannot name the scheduler's `WorkerCount`). It replaces the opener closure `Fn(WorkerCount) -> S`
  lint held and project took per call (store decision 1's "no trait", superseded).
- **Why a trait and not the closure.** A service holding a factory names the store through it (`F::Store`), so no method
  needs `<S: Tables>`; a table test injects its own factory. The associated type
  `Store` asks no `Send`, so each store stays on the worker that opened it (the
  prototype's E0277 probe).
- **Five interface tests** (section 5 of PATTERN.md): callers execute (`ScanEnv::Stores`), project
  (`CrossFileUseCaseImpl<E: CrossFileEnv>`), operators (`FileBuffers::open`); crossed once per job per worker; the
  fixture is a recording factory; second backend: a columnar or packed store; words: no `Option`, no bare primitive.

**Surface (bead ryo-fmx3.1.13.23.4.115).** Owner: "the ONLY contracts that we should see are the use cases". api.txt now
has 204 public lines (26 USE CASES, 178 PORTS, 0 FACTORIES). Section 9 gives the consumer audit.
The crate owns the store contract and its vocabulary. `Tables` and
`StoreFactory` are PORTS: the store implements them, and operators, execute and project use them, several unrelated
crates, so they stay here. Everything an implementer builds or reads stays public (owner: "anything that might need to
be public, so you fulfill the adapters"): the reader, writer, cursor and fill traits, `Shape` and `Shape::columns` (the
store reads the shape it prepares), `CellWord`, `ColumnNumber`, `RowCount`. USE CASES holds only the values other
crates' use cases name (`ByteSpan`, `NameText`, `Offset`, `Position`, `Half`). `Shape::column_number` and `TableError`
are public: operators' prep resolves every column name through the one lookup, and `filled`, `pack`, `CarryNumbers` and
`population` refuse with `TableError`.

### 5v. Moved values: the column index, the row key, the absent span (ledger L34, L35, L12)

Three values that every keyed kernel shares move here whole, so the store and operators use one definition.

- `ColumnIndex` is build 139's `pub struct Index {` `@2a207464c:crates/ryo/crates/executor/src/finish.rs:3787`, with
  `build`, `from_keys` and `get` as they are; `get` answers `MatchedRows` (an absent key the empty slice, as every
  caller's `None => &[]`). Its kept buffers were thread-locals, `thread_local! {`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:3794`; a static is not allowed, so they are `IndexSpare`'s
  private fields, held per worker by the index's holder (the store's pool, operators' `FileBuffers`), and the `Drop`
  that recycled them is `give_back(self, &mut IndexSpare)`, with the same caps. `build_column` reads a store's lent
  column, so the store fills the spare's key list (`IndexSpare::keys`, build 139's `IX_SCRATCH.with(take)`) and calls
  `from_keys`. `ColumnIndex::key_of` (finish.rs:3914-3927) is the multi-column key; `IndexSpare` is its own value
  (ledger L71: PATTERN.md 6.2, one struct per `value.rs`, no `pub fn` outside an impl).
- `InlineKey` is build 139's `pub enum Key {` `@2a207464c:crates/ryo/crates/executor/src/finish/inline_key.rs:13`:
  cells inline up to four, else a `Vec`; it compares and hashes as its cells as a `[u64]` slice, so a set keyed by it
  holds and iterates its entries as build 139's (hand-written `PartialEq`, `Eq`, `Hash`). `List` stays operators'.
- `NO_SPAN` is relations' `pub const NO_SPAN: Span = Span {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:181`, beside its type; relations
  re-exports it.
- `MatchedRows` and `RowHit` are the words of the two keyed reads (section 5b): a borrowed row list and a probe's stop.

Each scalar occupies its own private value directory; types.rs re-exports its public name. In tables these are
half, name_text, offset, position, cell_word, column_name, column_number, count, row_count and row_number.
The index_key type belongs to column_index. Reciprocal From conversions preserve each representation and const
constructors preserve static use.

For upgrades.md section 6, move ColumnIndex::from_keys from finish.rs:3854 with its existing dense/sparse builder.
After sections 1 and 2, count fastapi one-worker calls and instructions using upgrades.md §6.3 (positive calls and
  full function attribution).
The reference is 109,162 calls and 548,984,111 instructions; the control costs about 391 M instructions. Gate Python
one-worker CPU beyond its noise floor and investigate any residual call excess before changing index code.

Ordinary write takes all columns in one pool borrow. write_prefix takes only source.width() in one borrow.
Append copies that prefix; take and resize a pooled constant tail, or adopt a computed tail directly.
AnswerWrite::answer adopts each boxed typed row and its location. CountingPieces yields selected borrowed pieces in
order, including zero. same_rows checks original schema, size, ordered piece lengths/homes and shared storage before
values; cells saturates rows times max(width, 1). each_key returns an owned sorted-distinct iterator for one
recursive batched probe.
Borrow<[CellWord]> supports allocation-free group hits and group emission. Constant primary equality still tests each
candidate in order until Hit. Only explicit false masks a payload. Pack resolves source paths/spellings in the
destination
transfer world, retaining raw NULL and refusing a missing destination absent id separately. Compact u32 ids snapshot
once per nonempty symbolic slot at bind. Retain the base by identity, intern only the new own suffix and clear it per
file.

## 6. Proof it brings

Short answer: **almost none carries, and the gap is the biggest risk on this sheet.** The concept's own tests
are 2 case rows on main and 0 at the tip; everything that really exercises a table is a test of another
crate, written against that crate's table type.

### 6a. What the concept has on main (f4ae3bd802)

One test file, two `#[test]` entries over a 2-row case table:

```rust
/// Main's runner for the row table's cases; its rows are restored as this crate's tests.
fn succeeds() {  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:38
/// Main's runner for the refusal case; restored as a test of `Shape::column_number`.
fn refuses() {  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:42
```

with the two rows

```rust
        /// Main's case: the cell at a column is the value there; restored by name.
        name: CaseName("the_cell_at_a_column_is_the_value_there"),  @f4ae3bd802:crates/ryo/crates/values/src/domain/rows/service_test.rs:18
        /// Main's case: a column past the row is refused; restored as the shape's refusal at prep.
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

```rust
    /// Reserved cells are not file dictionary offsets; the store's and execute's cell namespace, not this crate's.
    fn reserved_cells_are_not_file_dictionary_offsets() {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:181
    /// A local lent reader and an owned reader answer the same cells.
    fn file_columns_match_owned_cells_in_the_executor_namespace() {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:193
```

The second is the one test on either side that states the property `TableRead` needs: a lent column and an
owned column answer the same cell for every row. It must be carried, restated against `StoredRead::cell` and
`ColumnRead::at`.

### 6c. The proof that is really about tables, and lives elsewhere (main)

main's operators crate is the only place a table is tested as a table, and every one of those tests names
`ryo_values::domain::rows::types::Table`:

- 166 `#[test]` in the crate; 35 of them under `inbound/use_cases/run/use_case_test*` (the per-operator seam
  tests: `axis`, `closure`, `graphs`, `held_rows`, `kinds`, `ordered_match`, `relational`, `render`,
  `shared_index`, `streaming`, `text_map`, `tree_rows`, `fed`, `cross_kind`, `worklist`).
- 2 acceptance features, 2 scenarios each (`plan/acceptance.feature`, `run/acceptance.feature`).
- One allocation test, run alone in its process with `dhat` as the global allocator, whose single case is
  `"allocation::operators::allocations_do_not_grow_with_rows_or_the_graph",`
  `@f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19`. Operators owns this allocation workload.
  Its file buffers hold the tables:
  `pub(crate) nodes: Vec<Option<ryo_values::domain::rows::types::Table>>,`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:33` and
  `pub(crate) pool: KeptPool<ryo_values::domain::rows::types::Table>,`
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
| `the_cell_at_a_column_is_the_value_there` | `@f4ae3bd802:.../rows/service_test.rs:18` | **carried**, restated against `StoredRead::cell` (no `Result`: the "refused" twin moves to `write`) |
| `a_column_past_the_row_is_refused` | `@f4ae3bd802:.../rows/service_test.rs:24` | **restated** (**ADV**) as a `Shape::column_number` refusal (`TableError::NoSuchColumn { name, shape }`) at prep, since `cell` no longer returns a `Result` and `write` returns none |
| `file_columns_match_owned_cells_in_the_executor_namespace` | `@2a207464c:.../finish/fact_view.rs:193` | **carried**, restated: a lent reader and an owned reader answer the same `cell` and the same cursor `at` for every row |
| `reserved_cells_are_not_file_dictionary_offsets` | `@2a207464c:.../finish/fact_view.rs:181` | stays with the store (it is about the word namespace, not the table contract) |
| `allocations_do_not_grow_with_rows_or_the_graph` | `@f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19` | Operators carries the original workload. Table separately specifies `write_release_allocations_are_equal_at_n_and_4n` in tests/allocations.rs for warmed write and release. |
| the 35 operator seam tests | main `operators/.../run/use_case_test*` | belong to the operators sheet, but each must be rewritten generic over `S: Tables` — they construct `Table { kinds, cells, count }` literals today |
| a `gather`/`append`/`matching` case table | — | **MISSING**. Three of the five hot calls are `@new` and nothing on either side tests them |
| `distinct` (**ADV**) | main's `distinct_rows/service_test.rs` (beside `kept_once`, not read) | **restated** against `Tables::distinct`: first of equal rows kept, in order; the same table back when none repeats; one and two columns and wider read: main's test has 2 rows over one Number column (`a_repeated_row_is_kept_once_the_first_in_place`, `rows_without_repeats_are_kept_as_they_are`, `@f4ae3bd802:crates/ryo/crates/operators/src/domain/distinct_rows/service_test.rs:16` and :22); the two-column and wider rows are new, not restated (tests.tsv:7) |
| a reader and a cursor are Copy (**ADV**) | — | held by the compiler: `Reader<'t>: Copy`, `ColumnRead: Copy` (a reader with a `OnceCell` fails E0204); a `compile_fail` doctest states it |
| a `TreeRead`/`TreeWrite` contract test | — | Made: `domain/tree`'s (its section 6 carries the tree's 11 case rows from `node_table/service_test.rs`) |
| an acceptance feature / scenario | — | **MISSING** on both sides for the row table; main's two operator features test the operator, not the table |
| a `compile_fail` doctest that the layout cannot be reached | — | **MISSING**, and it is the check that makes "no layout word" (section 9) hold by machine rather than by review. Precedent: `pub struct ShapeIndex(pub(super) ...)` is held that way (`compile_fail,E0616` at `@f4ae3bd802:crates/ryo/crates/language/src/domain/shapes/types.rs:13`) |

**What this means for the owner.** The table is the one concept every other sheet writes its interface against, and it
is the concept with the least proof of its own on either side: 2 case rows on main, 0 at the tip. The 166 tests that do
exercise tables are in a crate that was deleted (`operators` is absent at `2a207464c`), written against a type the draft
removes. Table checks its ports with a private local store in tests/support/reads.rs, covering
`cell`, `column`/`at`, `kind`, `matching`, `row`, `gather`, `append`, `finish`,
`distinct`, `release` (`column_into` gone; the NOCOPY cases of 6e added) (**ADV**: the cursor, `kind` and `distinct`
added), plus the carried allocation row. Section 11 lists this as open.

### 6e. Hot data stays in the store: local table checks (bead ryo-fmx3.1.13.23.4.116; PATTERN.md section 8)

Owner: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". The compiler holds the shapes (api.txt header). These cases hold what it cannot see:
whether a read allocates and whether a clone copies cells. The cases run only in the table allocation binary.

The allocation test owns the following support:

- the counter is `dhat` (build 139's, core/src/outbound/scheduler/fixtures/fake.rs:53-55; ledger L2), a
  dev-dependency (`dhat = "=0.3.3"`). The test binary declares `dhat::Alloc` as its `#[global_allocator]`, reads
  `dhat::HeapStats::get().total_blocks` under `dhat::Profiler::builder().testing().build()` and holds one test, so no
  other test's allocations are counted.
- `tests/support/crossings.rs`: `Crossings`, the table spike C's counter set under its own names
  (domain/table/spec.md section 8 `CROSSED` lines). Set-level: `read`, `write`, `write_retained`, `prepare`, `distinct`,
  `release`, `pack`, `renumber`, `population`, `write_answers`, `gather`, `finish`, `row`, `column`, `append`,
  `matching`, `rows_of`, `find`, `fact_read`. Per cell: `owned_cell`, `fact_cell`, `owned_at`, `fact_at`. Per column:
  `owned_cursor`, `fact_cursor`.
  Sizes: `gathered_cells`. Counters expose fact_cell, fact_at, owned_cell and owned_at separately. A "fact" table is
  one made through `TableFill`, or a `population` over packed pieces; an
  "owned" table is one made by `write` or `write_retained` then `finish`. No counter counts copied cells: no call copies
  a column out of the store. `write_retained`, `population` and `write_answers` are counted like the other set-level
  calls.
- `tests/support/store.rs`: `CountingStore`, a fixture that implements `Tables` and `StoreFactory` and counts into
  `Crossings`. It withdraws full or prefix width in one borrow at open and adopts computed buffers, so it allocates
  nothing per cell itself.

| Case (`tests/support/reads.rs`) | What it asserts | Why |
|---|---|---|
| `a_reader_and_a_cursor_are_copy` | a `const` assertion `fn copy<T: Copy>() {}` instantiated at `S::Reader<'_>` and `<S::Reader<'_> as TableRead>::Cursor<'_>`; a `compile_fail` doctest: a reader holding a `Vec` does not implement the trait bound (E0204) | the compiler's layer, stated as a test so a weakened bound fails a named case |
| `reading_n_cells_allocates_nothing` | over a filled table of Number, Span and Flag columns and a computed table of N rows and two columns: `read`, `column`, then `at` on every row, then `cell` on every row, make 0 allocations, for N = 1,000 and N = 100,000 | a read never allocates, whatever the layout; a filled Node or Symbol column is installed only upon reaching its shared ask threshold (next rows) |
| `a_filled_node_or_symbol_column_is_translated_once` | Count actual installations: zero before reading, one per translated column after threshold, unchanged on second pass. | cold and warm values agree |
| `a_cloned_table_shares_its_cells` | `table.clone()` makes 0 allocations for N = 100,000; the clone reads the same cells; `release` of either leaves the other readable | `Table: Clone` is a handle, not a deep copy, which the compiler cannot see |
| `a_fill_reuses_its_spare` | a fitting warm take/push/submit reuses the same payload buffers; filled cache metadata is measured separately at fixed width | the fill path is the one owned cell list, and it is the store's own spare (perf rows 24, 25, 37) |
| `set_calls_allocate_per_set_not_per_cell` | after one warm-up at N = 100,000: `write` + `gather` + `finish` + `distinct` + `release` make the same number of allocations at N = 1,000 as at N = 4,000 and in the separate N = 100,000 stress case | the store's own copies (gather, distinct) stay inside it and are paid per set |
| `crossings_count_each_call_once` | 1 fact cell, 2 fact at, 3 owned cells, 4 owned at: deltas 1,2,3,4; cell_reads=4, cursor_reads=6; check set_calls and gathered_cells separately | local counter calibration in tests/allocations.rs |
| `keys_survive_one_batched_probe` | For [3,1,3,2] and [3,1,2], drop the reader, pass one owned handle to a recursive probe on the mutable store. Check len 3, independent clone position, yields [1,2,3], same answers with unequal duplicate payloads, backing reusable after final drop. | Table-local mock |
| `population_equality_compares_piece_content` | Same for equal content in distinct storage; Different for changed home, piece boundaries, value, row count or schema presence. | Table-local mock |
| `retention_charge_saturates` | Expect rows times max(width,1), including empty and zero-width shapes. Exercise the local charge helper at usize::MAX rows and width two; expect usize::MAX without materializing rows. | Table-local mock |
| `fact_reads_stay_borrowed` | After allocation windows, fill/read/release N=1000 and 4N real lent rows on the local counting store. For each row consume and verify one fact cell and one cursor at: deltas fact_cell=N, fact_at=N, owned_cell=owned_at=0, total reads=2N at each size. Calibrate owned reads separately. | Table-local mock |
| `constant_extend_reuses_room` | Warm equal room twice, open write_prefix, append the source, take a tail from the pool, resize and submit once. Zero warm tail-buffer allocations; measure computed span tails separately. | Table-local mock |
| `validated_slot_binds_once` | Count makers and dictionary-sized snapshot allocations: zero for validation alone, malformed dimensions, partial, empty and nonsymbol binds. One on first eligible Symbol, one snapshot moved into slot, zero new on repeat through a cloned slot. Check raw full words and column-order faults before/after Symbol. Count later translated-column installations separately. | Table-local mock |

Tests a work order copies into `tests.tsv` (columns: source_rev, source_path, test_name, destination_path, fate):

```text
- - a_reader_and_a_cursor_are_copy crates/domain/idiomatic-sh-ryo-table/tests/support/reads.rs new
- - reading_n_cells_allocates_nothing crates/domain/idiomatic-sh-ryo-table/tests/support/reads.rs new
- - a_cloned_table_shares_its_cells crates/domain/idiomatic-sh-ryo-table/tests/support/reads.rs new
- - a_fill_reuses_its_spare crates/domain/idiomatic-sh-ryo-table/tests/support/reads.rs new
- - a_filled_node_or_symbol_column_is_translated_once crates/domain/idiomatic-sh-ryo-table/tests/support/reads.rs new
- - set_calls_allocate_per_set_not_per_cell crates/domain/idiomatic-sh-ryo-table/tests/support/reads.rs new
- - crossings_count_each_call_once crates/domain/idiomatic-sh-ryo-table/tests/allocations.rs new
- - local_table_allocation_checks crates/domain/idiomatic-sh-ryo-table/tests/allocations.rs new
```

The binary declares dhat::Alloc and runs its private checks over CountingStore.

The private checks cover both port concepts;
each is a tests.tsv row.

| Case | File | What it asserts |
|---|---|---|
| `a_packed_table_reads_as_its_table` | `tests/support/reads.rs` | `pack(&t, home, read, &mut numbers)` read through `StoredRead` answers `t`'s rows, kinds and cells, a column not read as the absent word, File and Symbol cells through `numbers`; an empty table still asks `numbers.file(home)`; a Node cell past a position is refused `UnboundNode`; `Packed: Send + Sync + 'static` (const assertion); packing a table of N rows makes allocations independent of N per column |
| `renumber_maps_file_and_symbol_cells` | `tests/support/reads.rs` | `renumber(p, files, words)`: a File cell `f` reads `files[f]`, a Node cell's file half goes through `files` and its node half is kept, a Symbol cell `s` reads `words[s]`; the absent word and every other kind are unchanged; an empty block's home file is 0 (build 139's `CarriedBlock::receive`, finish/population.rs:628-671) |
| `a_population_reads_its_pieces_in_file_order` | `tests/support/reads.rs` | Verify provider disagreement before step mismatch. At fixed piece count, construction bytes and blocks stay independent of row count. Test before full materialization. |
| `answers_read_as_the_located_table` | `tests/support/reads.rs` | `write_answers`, a typed `row` per kept row and `finish` give the rows and kinds written; every cell reads back unchanged; `Answers: Send + Sync + 'static` (const assertion) |
| `a_retained_table_reads_as_written` | `tests/support/reads.rs` | `write_retained` then `finish` holds the same cells as `write` then `finish` over the same rows; it takes one allocation per column at its room, whatever was released into the pool before |
| `worker_handles_keep_separate_tables` | tests/support/reads.rs | Open local stores with shares one and four. Release the first table and read the second unchanged. |

## 7. Perf gains it carries

the C2 spike beat build 139 on total instructions (fastapi -0.16%, dagster -0.25 to -0.36%) but copied each step's
column names and types per prep (25.5k preps on fastapi, 53.9k on dagster), so fastapi's `core`/`alloc` rose over +0.2%
and dagster's peak rose 0.64 to 1.18%. The listing now makes `Shape` shared (one `Arc`, `Clone` a reference count,
`Send + Sync` so operators' `PreparedProgram` can hold it) and `prepare` keeps a clone, as build 139 shares the schema's
`Rc` (spec decision 8, REQ-TABLE-07). The store's landing gate re-measures it.

Re-checked row by row against `perf-gains.tsv` (the first draft cited the plan only). One row's crate column names
`domain/table`, row 18; the table is an interface, and the code of every gain below lives in the store, operators, the
language or programs. What each row needs from this listing (the tsv's `depends_on_in_the_interface`, quoted short):

| Row | State, crates (tsv) | Measured (tsv) | What it needs of the table contract | Where the draft keeps it |
|---|---|---|---|---|
| 18 | live; execute, store | peak 1,845.1 -> 1,510.0 MiB; retained answer rows 329,091,157 -> 58,324,039 bytes | "answers leave a file as typed, packed tables per rule, once per file; no per-row callback" | a table is written per set (`gather`, `append`, `column`) and handed on whole; the writer adopts one boxed row and location per kept row.  Kept by `Tables::Answers` and `Tables::write_answers` (build 139's packed answer rows, made once per rule per file, M1; the 58,324,039 retained bytes are these rows) and by `Tables::Packed` with `pack` and `renumber` for hand-overs (M3, M4) |
| 23 | live; project, store, operators, plan | 132.153 -> 120.127 CPU-s, peak 9,487.7 -> 1,874.2 MiB; then project 29.306 -> 3.565 | "shared project populations" | `Tables::population(&Prepared, &[&Packed]) -> Result<Table, TableError>` (the step's shape, ledger L7): build 139's `Population` over the packed pieces in file order, read in place, a piece shared and never copied (dataflow.md D2, M5); the lever (when and how the population is built) is the store's and project's  |
| 22 | live; store, operators, symbols | set-ups 557,238 -> 24,973 (-5.645 CPU-s); regex calls 325.3 M -> 8.7 M (-2.338 CPU-s) | "a file's columns and indexes are set up once and shared by every program on it" | `rows_of` lets the store build one column's `ColumnIndex` once, on the first ask, keep it with the table and lend its rows; the shape (`Shape`) is read, not copied. The symbol half is the dictionary's (symbols sheet) |
| 25 | live; programs, store | start-up django 166.1 -> 77.6 ms, hono 37.3 -> 12.5; fastapi 0.97 -> 0.86 CPU-s | "provider columns lent without a copy" | a language fills through `TableFill::column`; **ADV:** the column crosses by value (`Vec<CellWord>`), so no copy per column remains. UNPROVEN: no spike variant routes a fill ([lent_constructor] NOT TESTED) |
| 30 | live; operators | fixed cost a call -8.0 to -17.7%; second half -5.0 to +1.0% | "a join reads the language's base view in place (columns lent without a copy)" | the join reads through `TableRead` (`column` cursor, `rows_of`) of whatever reader the store hands, a filled table included; no copy into a computed table first, nor into the caller's buffer |
| 32 | live; operators, programs | cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s; rows entered 369.5 M -> 0.25 M | "a row-id list borrows the language's own index" | `rows_of(column, key)` borrows the rows of a key from the table's index, as build 139's `Index::get`; `find` stops at a piece's first hit; `matching` fills a list only for a population's whole key (ledger L5) |
| 37 | live; store, sdk, cli | jemalloc -14 to -17%; second-half allocations -67 to -73% | "tables released on the worker that made them (per-worker pools)" | `Tables::release`; the pool and its size classes are the store's. **ADV:** `write(&Prepared, RowCount)` carries the room each site passes today (`empty_rows(.., n)`), columns taken at `write`; the spike's guessed room cost +0.16 B. `Table: Clone` keeps the table pool (`recycle::rc`) inside the store. Variant C measures it |
| 39 | live; language, symbols | django 16.29 -> 13.93 CPU-s; native_get 229.2 M -> 12.5 M calls | "a language's reads cross as whole columns, one call per column" | `TableRead::column` (read: a `Copy` cursor, one call per column, the lent column's one-pass translation now the store's inside) and `TableFill::column` (fill), one call per column; no per-row `dyn` now that `TableFill::row` is gone |
| 54 | live; store, scheduler | ten workers, peak down 7 to 10% (fastapi 997 -> 933 MiB, dagster 3,140 -> 2,829; the one-worker 1,257.5 -> 480.1 MiB is row 7's, perf-gains review) | "the store's pool budget is divided among the active workers" | nothing here: the share is the store's (`Stores::worker`), the count the scheduler's. Recorded so the row has a line on every sheet it touches |
| 42 (**ADV**) | live; operators | django 32.68 -> 24.82 CPU-s | "a kernel prepared once per step (n-ary union, antijoin)" | the antijoin's `knock` is generic over `R: TableRead` with cursors (spike B: antijoin_kernel 0.74 -> 0.69 B against the control); its output is one `gather` into a writer of the step's `Prepared` shape with the kept count as room, or the left shared (`Table: Clone`). Union is `append` plus `distinct`, not exercised by any spike ([union] NOT TESTED, 0.98% of dagster) |
| 43 (**ADV**) | live; operators | django select 17.30 -> 16.73 s | "select prepared once per plan node" | `filter` reads a computed table by cursor (spike B: select_kernel 2.454 B, equal to the control); ksel_one projects with one `gather` and dedups with one `distinct` (the spike's dedup by `cell` cost +0.17 B); the step's `Prepared` shape and width are made at prep |

Room for gains not yet had: none of the parked rows (13) needs a table line; the shared prepared plan holds a `Shape`
per step, which the store may prepare once (D2, store sheet section 5).

Row 33 (the tree writer's one pass) is `domain/tree`'s since the split (Made; its sheet section 7).

**Aim 3: past changes that would have landed inside this crate alone under the draft.** None: this crate has no
implementation, so a perf change lands in the store (rows 22, 37, 54 and the pool commits `712f78c3bd`, `7ba74b8bb1`,
`e0d0dbb81b`, `2bb45169ab`) or in operators (rows 30, 32) without touching this listing, which is the point of the
crate. **ADV:** with `distinct` on the port, a change to how rows are deduplicated (the tip's one/two-column hashing in
`finish::distinct`, ksel_one's sort) lands in the store alone. **Changes that would still cross this listing:** row 22
(store, `rows_of` and `ColumnIndex`, operators, symbols); row 18's packed table (a new associated type on `Tables`,
decision 5). Rows 25 and 37 do not cross: the column by value and the room on `write` are in the listing (**ADV**).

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
| python `fillers` | `crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs` (tip) | fills columns, not tables: `self, CellWord, Column, Count, FactAnswer, FillExtent, FilledColumns, NodeTable, Relation,` `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:13`, over `let walk = ryo_python::walk();` `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:271` | unchanged in what it measures (ns-per-element and growth-percent per relation); **no Asymptote lock holds these measures at either revision** (benchmarks sheet, section 4 and G11: the bench is not even registered at the tip). The lock to add: register `fillers` as a `[[bench]]` of the python crate and seed its `ns-per-element`, `ns-per-element-4n` and `growth-percent` entries in a lock of the in-repo `bench` operation (`crates/ryo/.asymptote/operations/`), as benchmarks decision 5 asks before the build; `NodeTable` becomes `impl TreeWrite`, `FilledColumns` becomes a `TableFill` sink. Note this is also the only caller of `walk()` outside a doctest, which is sheet 3's open item |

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
| the four images (`tm`, `vec`, `vec_ts`, `vec_rust`) | Integration measures table through the SDK in each image. |
| `executor/tests/image_sources.rs` | must be updated as files move, and is the check that no new crate smuggles an input into an image |
| operators `kernels`, `graphs` | must be **restored from main** with the operators crate and rewritten generic over `S: Tables`. Until then the kernels have no bench |
| python `fillers`, `manifest_reading` | unchanged measures; the type names in their imports change |
| `benchmark/benches/performance/{engine,evidence,execution,linter}` | measure ports of the benchmark crate (its engine, evidence, execution and linter adapters), not tables: untouched by this sheet |
| `core/benches/performance/{corpus,scheduler}` | the corpus and scheduler ports: untouched |
| `query_language/benches/performance.rs`, `sdk/benches/performance.rs` | both are empty divan mains at the tip (no `#[divan::bench]` registered): nothing to keep |
| the retention matrix `crates/ryo/benchmarks/retention/edit_matrix.py` | a process-level comparison of a retaining run against ordinary evaluation on isolated corpus copies; names no Rust type, so untouched |
| Asymptote ratchets | hold **none** of the python `fillers` measures today (benchmarks sheet G11). The lock to add, before the build: the `fillers` `[[bench]]` registered and its `ns-per-element`, `ns-per-element-4n`, `growth-percent` measures seeded in the `bench` operation's lock (`crates/ryo/.asymptote/operations/`); the names stay as the bench writes them |

## 9. Checks

IMPORTS: none
CROSSED: per cell
A worker prepares once per step. Open, finish, release and deduplicate once per table. Append and gather cross
per batch; column writes and cursor opens cross per column. TableFill takes and submits once each per written column.
Keyed reads cross per key and predicates run per candidate row. Row writes cross per row; cell and at read one cell
with static dispatch. Direct or warm reads build nothing; the threshold-crossing translated read or first full
population read may allocate.
Copy permits references to shared mutable state. Runtime tests establish sharing and allocation bounds.

- Layout words in signatures: the TIP's `cols: Vec<Vec<u64>>` is a layout word. A drafted interface must not expose it.
- Crossing frequency (**ADV**): the rates above. The spike (the table spike)
  computes
  that a `dyn` on them would add about +0.7% on dagster, so `TableRead` keeps its GAT (not object-safe) on purpose.
  Measured at the gate: the whole listing, variant C's lines plus `write_retained`, `pack`, `renumber`, `population`,
  `Answers` and `write_answers`, `rows_of` and `find`, at +0.200% instructions or less on fastapi and dagster against
  build 139 (brief item 7). Per key: `rows_of`, `find` (`matching` per key); a keyed read is static, never `dyn`.

### External callers of the public surface

The audit covers the other listings, fit probes, shared dataflow paths and the build 139 move sources of all
14 importing crates. Public signature types, fields, variants, conversions and trait implementations remain
available to their callers.

| Items without a direct external call in the listing or probe inventory | Consumer or disposition |
|---|---|
| CountingStore, CountingTable, CountingValidated, CountingReader, CountingColumn, CountingWriter, CountingPieces, CountingKeys, Crossings | Private to the allocation test under tests/support. |
| from_le_bytes on Half, ColumnNumber, IndexKey, RowCount, RowNumber | Runtime conversions suffice. The query-language column constants in idioms and rewriting are left behind (ryoql moves 65, 114). |
| Offset::from_le_bytes | Crate-private for NO_SPAN. Consumers read the public sentinel and use From for runtime offsets. |
| NameText::literal, Position::from_le_bytes, CellWord::from_le_bytes | Static term names (relations terms/constants.rs:12), node expectation (language parse/fixtures/expected.rs:191–192), null word (executor check_session/refusal.rs:118). |
| ColumnIndex::key_of, InlineKey::of | Composite lookup at executor finish.rs:2895 and owned group key at :2023. |
| TableError::TooManyRows, TableError::UnboundNode | Store reports population overflow at finish/population.rs:403 and unbound origin at check_session/frontier.rs:366. |
| KeyReach::FilePieces, KeyReach::EveryPiece | Both results of the store's reach decision are required by finish/population.rs:468–487 and :519–525. |

## 10. Decisions for the owner

1. **Table layout in the interface.** The TIP exposes `cols` publicly; MAIN exposes `cells` publicly. Proposal: neither.
   The store is handed in; the interface is logical only. Example: `executor/src/finish.rs:148`. Accepted (owner: accept
   all picks for now): no layout in the interface: logical words only (no `cols`, no `cells`); the store is handed in.
2. **Whether `table` is a crate in domain.** the plan says yes, because operators (domain) cannot import the store.
   Accepted (owner: accept all picks for now): `table` is its own crate in the domain layer, so the kernels in domain
   never import the store.
3. **Price the table contract.** Dagster measured −0.294%; fastapi failed its noise check. S1 compares the owned
   sorted iterator in one recursive probe with the original copied column, including repeated left keys with
   different payloads. Require equal findings, zero key copies and G1 +0.2% on fastapi and dagster. **Pick:** measured.
4. **Typed IDs and logical words.** Relations owns FileId and NodeId. Table owns logical words and the vocabulary
   for spans, halves, names, offsets and positions. **Pick:** made.
5. **(ADV) Two live properties with no line: a packed table that leaves the worker, and opening a tree.** Example:
   row 18 (answers leave a file as packed tables; peak 1,845.1 -> 1,510.0 MiB) needs the store's packed form
   (`population::Words`, spike finding F7); a language opens a tree with
   `pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {`
   `@2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43`. Made (owner: make it now): opening a
   tree is `ryo_tree::FileTree::writer`, inherent on the concrete tree in `domain/tree`, so no `Tables` line opens a
   tree (store decision 4 (c) closed). Measured at the gate: the packed reader inside the whole-run image, at +0.200%
   instructions or less on fastapi and dagster against build 139, and row 18's figures held (peak no more than
   1,510.0 MiB, retained answer rows no more than 58,324,039 bytes). `Tables::Packed` is build 139's carried block
   (`CarriedBlock`, population.rs:572-577, read as a `SharedBlock`), made by `pack` as `World::carry` makes it (once per
   file per crossing, in the worker); build 139's worker-side `Block` (`Rc` names, `RefCell` postings,
   population.rs:158-167) stays the store's inside, so `Packed: Send + Sync` asks the store for sequential reads;
   each receiving worker block retains postings from first probe until store drop; no packed table is re-owned as a
   worker's table; `Tables::renumber` is
   `CarriedBlock::receive`, the coordinator's one re-numbering per block; `Tables::Answers` and `write_answers` hold the
   packed answer rows (execute decision 5). **Pick:** made.
6. **(ADV) Where "rows as a set" lives.** Example: main had it in operators, `pub fn kept_once(table: &mut Table) {`
   `@f4ae3bd802:crates/ryo/crates/operators/src/domain/distinct_rows/service.rs:20`; this listing makes it
   `Tables::distinct`. Why: written in operators over the contract it reads every cell of every compared row through
   `cell` (the spike: +0.17 B on dagster); in the store it is today's loop over the layout. What we get: one definition
   of the concept and no per-cell crossing; operators still decide when a step is a set. **Recommendation:** take it
   (applied on the listing), confirmed by variant C. Accepted (owner: accept all picks for now): "rows as a set" is the
   table's `Tables::distinct`; operators decide when a step is a set.

7. **(SYS) Is the tree a second crate, `domain/tree`?** Example: this listing carried two concepts, the table
   (`Tables`, `TableRead`, `TableWrite`, `TableFill`) and the tree of one file (`TreeRead`, `TreeWrite`, 32 calls and
   the words moved from the language). Nothing in one read the other but the cell words `Position`, `Offset`, `Count`.
   Made (owner: make it now; owner: "just make the split now"): **split.** `domain/tree` exists, second in the
   domain order; every tree line moved there (prefix only, plus the five lines its sheet 5f names); this listing holds
   tables only. The cell words `Position`, `Offset`, `ByteSpan`, `Count`, `NameText` stay here; `KindBits`, `FieldCode`,
   `PropertyId` moved with the tree.

8. **How a `Shape` is shared.** Example: build 139 shares a step's names and kinds behind one `Rc` (`pub type Names =
   Rc<Vec<String>>;`, finish.rs:143) and never copies them per table. Why: the store's `PackedTable` holds the step's
   `Shape` across threads (store decision 13), so the count must be atomic; the C2 spike copied the names per prepare
   and paid fastapi `core` +0.20% and dagster peak up to +1.18%. What we get: `Shape` behind one `Arc`, `Clone` a
   reference count at the places build 139 clones its two `Rc`s, `Send + Sync`; `prepare` keeps a clone and copies no
   column (REQ-TABLE-07). Transfer interns schemas by content and receipt interns local schemas. S1 measures the
   instruction, allocation, CPU and peak effects of the shared shape. **Pick:** made.

9. **What `pack` is handed.** Example: `World::carry(source, home, t, needed, syms, reader, words)`
   (frontier.rs:304-405) packs each column in one pass, re-numbering File, Node and Symbol cells as it goes. Why: the
   moved loop reads the file, the columns the cut reads and the hand-over's numbers per cell. What we get: `pack(&Table,
   home, read, &mut impl CarryNumbers) -> Result<Packed, TableError>`; `FileHandover::numbers` lends the mapper for the
   duration of pack. Its borrow ends before execute calls rows on the sink. **Pick:** made.

10. **When the store gets the word map.** Example: build 139 fills a relation (packet.rs:93), then snapshots the file's
   words as run words at bind (:104-120) and reads a cell through the words, the reserved words and the absent word
   (fact_view.rs:38-41). Why: only the first nonempty symbolic bind interns the unseen suffix after refreshing a
   changed base. What we get: `write_filled` answers a
   `Filler`; filled validates it, then bind_words installs its owned snapshot; `WordMap` holds base and own words
   and `ReservedWords`, read by
   `run_word`. **Pick:** made.

11. **Whether the name lookup is public.** Example: `Table::col(name)` (finish.rs:276-278) is the one name lookup. Why:
   a private lookup is dead code, and operators' prep would need a second. What we get: `Shape::column_number` and
   `TableError` public; operators' prep resolves every column name through it. **Pick:** made.

12. **Whether `matching` clears the caller's list.** Example: `matching_rows` clears the list first (population.rs:458),
   and the select kernel reuses one list across keys on that (select_kernel.rs:966-968). Why: the moved kernel relies on
   it. What we get: `matching` replaces what the list holds; it is a population's whole-key read, and every other keyed
   read borrows or stops at the first hit (decision 15). **Pick:** made.

13. **Who types a kept row's cells.** Example: `typed` (answer.rs:293-340) reads the run's paths, texts and absent word
   and builds each kept row's words once. Why: the store may not import the run's paths and texts. What we get: execute
   types each kept row and writes it once into the packed answer rows through `write_answers`. **Pick:** made.

14. **How a kernel reads a population.** Example: `find`, `contains_keys`, `neighbors` and `probe` loop over the pieces
   and read each in hand (population.rs:490-567; keyed.rs:80-87; antijoin_kernel.rs:93-104; finish.rs:3430-3432), and
   `make_` reads `full()` (finish.rs:1724-1727). Why: build 139's read, moved as it is. What we get: `pieces(table,
   column, key)` and `reach` hand the pieces, each probed by `find`; a key that is the absent word reads every piece
   (population.rs:499); a whole read reads `full()`. **Pick:** made.

15. **How a kernel reads the rows of a key.** Example: the select kernel borrows `Index::get`'s slice per driver row
   (select_kernel.rs:965-973, also finish.rs:1091, view_entry.rs:72, view_probe.rs:191, cold_pred.rs:324-327), and a
   piece is probed by `ColumnBlock::find`, which stops at the first hit (population.rs:288-338, :536-549). Why: the
   code's way (ledger L5); a copy per key into the caller's list was an unrecorded change. What we get: `rows_of`
   (borrowed, from the table's own index built on the first ask), `find` (calls back, stops at `Hit`); `matching` stays
   for a population's whole key. **Pick:** made.

16. **How a writer is given computed columns.** Example: extend copies the source then pushes its constant column, and
   span-between, span-bounds and replace push their computed `Vec<u64>` (finish.rs:2072-2089, :2253-2303). Why: the
   code's way (ledger L8). What we get: `gather`/`append` fill exactly the source prefix (append uses source.width()),
   with one pool borrow at write_prefix. For a constant tail take and resize a pooled buffer;
   TableWrite::column adopts that or a computed column. Ordinary write takes all output columns at open. **Pick:** made.

17. **Where the column index and the row key live.** Example: build 139's `Index` (finish.rs:3787-3927) is called by the
   store's table reads and operators' per-file indexes, and `inline_key::Key` by grouping kernels.
   Why: one definition per concept (ledger L34, L35); no thread-local, so the index's kept buffers sit in the holder's
   `IndexSpare` (its own value, `keys`; ledger L71). What we get: `ColumnIndex` (`key_of`), `IndexSpare`, `IndexKey`
   and `InlineKey` here, moved whole, the same caps. **Pick:** made.

18. **How the word map's shares are counted.** Example: build 139 holds `Rc<FxHashMap<u32, u32>>` per worker run
   (reader.rs:44-48), built at bind per worker (check_session.rs:888-889). Why: the code's way; nothing crosses threads.
   What we get: only the reserved map shares through Rc; WordMap owns its compact slot snapshot. **Pick:** made.

19. **What population checks.** Compare every provider, including empty ones, against the first. On disagreement
    return ProviderShapesDiffer with both shapes. Accumulate nonempty lengths with checked usize addition. Compare the
    result to the prepared step only after collecting; return ShapesDiffer on mismatch. Zero pieces use the prepared
    shape (population.rs:398-405; session.rs:77-80). **Pick:** made.

20. **Index construction at first build.** Move from_keys with the dense/sparse body and reuse caps. Price its calls
    after the filter and step-buffer upgrades. Owner D7: “i thought we were aligning on moving the speed upgrades
    in right off the bat”. **Pick:** accepted.

21. **Self-contained tests and probes (D8).** Owner: “we should just assume that contract is correct and we're
    just running that crate”. Table declares no Cargo features, exports no test code and keeps its tests and mocks
    local. **Pick:** accepted.

## 11. Not checked

Carried from the first draft, plus what this pass added. Nothing below is a claim; each line is a thing a
later pass must settle.

Still not checked from the first draft:

- Implementers and callers of main's `Table` and the tip's `Table`. Partly narrowed this pass, not finished: by
  `git grep -l "domain::rows::types"` at `f4ae3bd802` the file counts by crate are operators 88, execution 31, derived
  31, execution_domain 29, execution_runtime 24, core 18, values 8; at `2a207464c` only four files name `domain::rows`
  at all (`core/src/domain/finish/service.rs`, `execution_domain/src/domain/spelling/service.rs`, its `service_test.rs`,
  and `values/src/domain/table_words/types.rs`). The tip's executor table is touched on **206 lines in 35 files**, all
  under `crates/ryo/crates/executor/src/` (`git grep -E "\.cols"` at `2a207464c`), the heaviest being `finish.rs` 75,
  `finish/select_kernel.rs` 16, `pair_summary/exact.rs` 10, `finish/ordered_dfs.rs` 9, `finish/antijoin_kernel.rs` 9,
  `finish/worklist.rs` 8. **The first draft's figure of "179 lines in 25 files" (taken from the plan) does not match:
  the count at `2a207464c` is 206 lines in 35 files.** Neither number is a per-call count. Listed by the form of each
  use (`git grep -o` over the 206 lines, 217 uses): 105 cell reads `.cols[c][r]` (the cursor's `at`, or `cell`), 41
  column slices `.cols[c]` and 8 `.cols[c].iter/len` (`TableRead::column`), 2 column clones (the keyed antijoin's key
  copy, replaced by a store-owned iterator for one recursive probe: mechanisms.md M6 REMOVED), 17
  `.cols.len`/`is_empty` (the shape's width), 25
  `.cols.iter`/`iter_mut` over all columns (a gather or a per-column write), and 19 writes (`push`, `extend`, `resize`,
  `retain`, `drain`, `=`; `TableWrite`/`Writer`); every one of the 35 files is claimed by a work-order row
  (checks/coverage.py). Main's `Table` users move nothing: main's table is not the moved mechanism (mechanisms.md).
- Tests on both sides: now counted (section 6) but not read. 166 `#[test]` in main's operators, 49 in the tip's executor
  across 21 files, 30 -> 18 in `values`. Which of the 35 operator seam tests can be restated without an operators crate
  is not checked. every test of main's operators is accounted for by checks/tests-coverage.py (its files are restored):
  104 carried and 167 restated in domain/operators/tests.tsv, 3 restated here, 6 in outbound/store (tests-coverage.tsv);
  the tip executor's 49 `#[test]` in 21 files each have a row (28 carried, 16 restated, 5 dropped, over 10 crates), and
  values' 18.
- Exact line numbers for `Ty` and `V` on the tip: **now checked and fixed.** `pub enum Ty {` is
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:101` (the draft said "line ~101") and
  `pub struct V(Ty2, u64);` is `@2a207464c:crates/ryo/crates/executor/src/finish.rs:123` (the draft said
  "~123"). Also exact now: `pub enum Ty2 {` at `:125`, `pub fn ty_of(k: CellKind) -> Ty {` at `:110`.
- The drafted interface (section 5): **now written**, and unverified in the ways listed below.
- **ADV:** the spike has since run and failed (the table spike; decision 3). The paragraph below is the first draft's
  and is kept for its history. The spike: not run. the table spike does not exist. The three code paths the plan names
  for it all exist at the tip and were confirmed present this pass (`finish/view_cols.rs`, `finish/fact_view.rs`,
  `finish/antijoin_kernel.rs`, `finish/symbol_predicate.rs`, `finish/select_kernel.rs`), but the measurement script the
  plan cites, `build/one-engine/scripts/price.py`, is **not in the product repository at `2a207464c`** (`git ls-tree`
  finds nothing under `build/one-engine/scripts`): where the instruction-count tool lives is not checked.

Added by this pass:

- `matching`, `gather` and `append` are `@new` with no live counterpart found. Whether the executor's index machinery
  already has an equivalent shape (and therefore whether these three are a rename rather than an invention) is not
  checked; I looked only at public signatures, not at the kernel bodies. renames of live code: `matching` is the
  population whole-key collecting read; `rows_of` borrows the one-column index from `File::fact_list` /
  `Index::build_column` then `get`
  (`@2a207464c:crates/ryo/crates/executor/src/finish.rs:1019-1028`, :3847); `gather` is the antijoin's kept-rows copy
  (`@2a207464c:crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:215-231`: the table itself when all rows are
  kept, the prepared empty one when none, else each column extended by the kept row numbers) and `view_cols::gather`;
  `append` is a block's rows appended (`@2a207464c:crates/ryo/crates/executor/src/finish/population.rs:139`) and the
  union kernel's concatenation.
- **ADV, settled:** `write` now takes `RowCount` (section 5a); the spike measured a writer that guesses its room
  at +0.16 B. Still not checked: whether the pooled/plain choice (`retained`, columns not pooled) must also be visible
  to a caller, or stays the store's own (store sheet 5). visible: build 139 picks at the call site (`Table::retained` at
  seven sites, `with`/`with_rows` elsewhere, `finish.rs:218`), so the listing gains `Tables::write_retained`
  (mechanisms.md M47, REVERT), the store's `Store::write_retained`.
- **ADV, not checked:** that the store's real reader (the store sheet's `WorkerReader`, one enum for computed and filled
  tables) keeps owned reads as cheap as B's `OwnedColumn(&[u64])`: an enum cursor matches its variant per `at`. Variant
  C uses two reader types, as B did; the store sheet must say which it builds.
- `Shape` the drafted type collides with `ShapeIndex`/`ShapeClasses`/`ShapeKey` in `language`
  (`@f4ae3bd802:crates/ryo/crates/language/src/domain/shapes/types.rs:21`), a different concept (a file's
  expression-shape index). Made (owner: make it now): `ryo_table::Shape` keeps the name: no drafted listing
  defines another type named `Shape` (the language's are `ShapeIndex`, `ShapeClasses`, `ShapeKey`), and `check-types.py`
  finds it once. Not checked against the Tastemaker naming rules.
- The tree's open items (the 42 `node_table` functions, main's `Elements`) moved to `domain/tree/sheet.md` section 11
  with the split (Made); every one of the 42 now has a fate there.
- The counts in section 5g: the "26 public items" at the tip is a mechanical count of
  `^pub (struct\|enum\|fn\|trait\|type\|const)` and `^    pub fn` within `finish.rs:90-300`, a range I chose by
  reading. A different range gives a different number; nobody has agreed where the table concept ends in that
  4,388-line file.
- Section 4's "lost that should not have been: none identified yet" is now wrong: the two `rows` case rows
  (`the_cell_at_a_column_is_the_value_there`, `a_column_past_the_row_is_refused`) and four service functions (`row_in`,
  `reset`, `positions`, `cell`) were deleted between the revisions. Whether anything else of the concept was lost is not
  checked; I diffed only `values/src/domain/rows/`. checked over every table module of main's `values` (`compact_table`,
  `row_texts`, `rows`, `table_words`): besides `rows` (`cell`, `positions`, `reset`, `row_in` gone; its 2 case rows
  restored in tests.tsv:3-4), `compact_table` (a packed-words table read without decoding the whole population, 292
  lines) was deleted with its only reader, the old executor's table model (e03543c1c8); its role at build 139 is the
  population's packed blocks, which mechanisms.md M3 and M5 move into the store, and its 2 test files (10 case rows) are
  now restated in outbound/store/tests.tsv against `Packed` reads; `row_texts` and `table_words` are at the tip.
- Benchmarks: the two operators benches exist on main only, and nothing at the tip benchmarks a kernel over a table.
  Whether gains 42, 43 and 30 have any gate at the tip is not checked (it belongs in `perf-gains.tsv`).
  `query_language/benches/performance.rs` and `sdk/benches/performance.rs` register no `#[divan::bench]` at the tip;
  whether that is deliberate is not checked. gates at build 139: rows 42 and 43 are held by `quiet-nine.py` over the
  `vec` images (whole-process CPU and peak) and row 30 by Callgrind (`price-line-run.py`), per the benchmarks sheet's
  part 7 table; nothing benches a kernel alone. `query_language/benches/performance.rs` and `sdk/benches/performance.rs`
  are the alpha template's divan main with no workload, unchanged since the first commit (1cd5de7fea; `git log`), so not
  a removal.
- The `tm` image is named in `executor/tests/image_sources.rs:5` but its binary is not in the `lint_image` package
  (which declares `vec`, `vec_ts`, `vec_rust`). Where `tm` is built is not checked. `name = "tm"` is the binary of
  `crates/tastemaker/benchmarks/project/live/Cargo.toml` (and of `crates/tastemaker/cli/Cargo.toml`) at 2a207464c; the
  lint_image package does not build it.
- Checks (rewritten after the contract review; the earlier "no check script exists" was stale): `check-quotes.py`,
  `check-types.py` and `check-graph.py` exist under `contracts/checks/` and were run over the folder for this revision.
  `check-quotes.py` checks only quotes written `text  @rev:path:line` on one line; the older quotes in this sheet that
  put the code and its `@rev` on two lines (sections 5 and 6) were verified by hand with `git show`, not by the script.
  `check-graph.py` passes the `IMPORTS: none` line; `check-types.py` finds no type of this listing defined twice.
- The pool items in api.txt's `# NO LONGER PUBLIC` (`POOL_CELLS`, `CLASSES`, `take_col`, `PoolBudget`) are the
  store's to retire (store sheet section 11); they stay listed here only as what the tip's table concept exposed.
- Store decision 4 asks this listing for further lines ((b) a prepared shape with the row hint, (c) opening and closing
  a tree, (d) a sendable packed table, (e) `Table: Clone` as a shared handle, (g) a per-worker maker, (h)
  `TableFill::column` by value, and `RowNumber with private u32`). **ADV:** taken now: (a) D1, (b) as `prepare` plus
  the room on
  `write`, (e), (h) and `RowNumber with private u32`; (d) taken by the system review. Made: (c) closed by the split
  (`ryo_tree::FileTree::writer`); (g) not taken, because a per-worker store is made by the edge's factory closure
  (`Fn() -> S`, the pattern the contract review B7 gives lint's corpus), which needs no trait. (g) was taken after this
  line, by `StoreFactory::worker(WorkerShare)` is on this listing (api.txt:93-95) and lint's listing has no `Fn() -> S`;
  so every line store decision 4 asked for is on the listing: (a) `column` cursor, (b) `prepare` plus the room on
  `write` (and `write_retained`, M47), (c) `ryo_tree::FileTree::writer`, (d) `Packed: Send + Sync` with `pack` and
  `renumber` (M3, M4), (e) `Table: Clone`, (g) `StoreFactory`, (h) `TableFill::column(Vec<CellWord>)`, `RowNumber(pub
  u32)`.
- **ADV, not checked:** the 157 lines naming `.names` and 117 naming `.tys` in the tip's executor (`git grep -c`) were
  not sorted into "a table's" and "a step schema's"; removing `shape()` from the reader assumes every name read can come
  from the step's shape at prep, as the spike's one routed name read (ksel_one's width) did. build 139 states the
  invariant that settles it: a table's names and kinds are its step's schema, shared and never copied
  (`Names = Rc<Vec<String>>`, "shared with its step's schema",
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:142-144`), so a name read on a table is a read of its step's
  shape. Sorted by receiver: 69 of the 157 `.names` lines read a schema or layout (`sc`, `schema`, `lsc`, `rsc`, `ssc`,
  `esc`, `osc`, `layout`, `header`, `snapshot`), 42 a table's shared names (`t`, `table`, `l`, `out`, `left`, `right`,
  ...), 15 the whole-session store's own (`check_session/replay/stored.rs`, which mechanisms.md M26 replaces by the
  findings-only store), and the rest views, expressions and population pieces whose names are a crossing's schema.

**From the other crates' reviews.**

Applied to this crate from the other crates' "Needs other crates" lists:

- `Tables::renumber(&mut self, Self::Packed, FileRenumbering<'_>, WordRenumbering<'_>)`: the two maps are named (store's
  item 1, B5). Each contract concept declares its interface without a service.
  Execute moves its first eligible snapshot into the validated worker slot. Packed answers expose
  sequential payload and location reads.

**Measuring** (spec.md section 9; PATTERN.md section 9).

Takes no kit (one line, settlement 2): **takes no `I: Instruments`.** The value methods execute inside measured caller
boundaries. Every point of the table contract is placed by its implementer, inside
`ryo_store`'s code, named by `StorePoint` (bead .13). This file classifies each contract call so the store's points and
the callers' "no point here" lines agree.

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- `Tables::read` (a reader is a pointer copy): none: per-table
- `StoredRead::cell`: none: per-cell
- `ColumnRead::at`: none: per-cell
- `StoredRead::kind`, `StoredRead::rows`: none: per-table or column
- `TableRead::column` (the cursor): none: per-column
- `TableRead::matching`: none: per-key
- `TableRead::rows_of`, `TableRead::find` (one key): none: per-key
- `ColumnIndex::get` (one key), `InlineKey::of` (one row): none: per-row
- `AnswerWrite::answer` runs per kept row under answer publication.
- `CarryNumbers::file` and `word` run per mapped File and Symbol cell under pack; file also resolves home.
- `TableWrite::row`: none: per-row
- `WordMap::own` (one file word): none: per-token
- `WordMap::run_word` (one cell's word): none: per-token
- `ReservedWords::reserve` (one reserved word): none: per-token

Swappable parts injected through `new`: swap the store as a whole (columnar, packed).

Bench and allocation counter (N35, N36, N53): `benches/performance.rs` times the crate's own code, `shape/from`,
`shape/columns`, `shape/clone`, `word_map/new`, `word_map/own`, `word_map/run_word`, `column_index/build`,
`column_index/get`, `inline_key/of`, at N and 4N; the contract's calls are timed by the store's bench through `Stores`.
`ColumnIndex::build` and `from_keys` run once per table and column set and are timed at their caller's point. The
allocation binary counts through `dhat` (ledger L2), a dev-dependency; `[dependencies]` holds rustc-hash only.
