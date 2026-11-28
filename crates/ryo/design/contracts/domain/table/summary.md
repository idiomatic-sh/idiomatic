# table: one page

**What it does.** Says what a table is (columns, their kinds, rows, cells) and what one file's syntax tree is, in
logical words only. It holds no data and runs no code: the store implements it, every other crate reads it.

**Where that code is today.** The executor's `Table` in `finish.rs` (4,388 lines, about 210 of them the table, cells
public as `cols`, touched on 206 lines in 35 files), `fact_view.rs` (214 lines), and the tree's 42 free functions in
the language's `node_table/service.rs` (1,578 lines). Neither is a contract today.

## The public API
Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// What the store must offer (implemented by `store`, handed in by an edge).
pub trait TablePort {
    type Table: Clone;  type Reader<'t>: TableRead + Copy;  type Prepared;  type Writer: TableWrite;
    type Packed: TableRead + Send + Sync;                         // the one form that may leave its worker
    /// Once per step, at prep: the store's form of the step's column list.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Once per table per set: read it (a reader holds no state).
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>;
    /// Once per new table, with the room the caller expects (0: unknown).
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Once per set: first of equal rows kept, in order; the same table back if none repeats.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;
    fn release(&mut self, table: Self::Table);   // once per table, when done: back to the worker's pool
    /// Once per table leaving its worker; `lend` once per job on the worker receiving it.
    fn pack(&mut self, table: &Self::Table) -> Self::Packed;  fn lend(&mut self, packed: &Self::Packed) -> Self::Table;
}
pub trait TableRead {    // per set, except `cell` and a cursor's `at`, which are per cell and never fail
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;   // a cursor: once per column per set
    fn kind(&self, column: ColumnNumber) -> CellKind;  fn rows(&self) -> RowCount;
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    fn column_into(&self, column: ColumnNumber, into: &mut Vec<CellWord>);
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
}
pub trait ColumnRead: Copy { fn at(&self, row: RowNumber) -> CellWord; }
pub trait TableWrite {   // per set: whole rows, columns, selections
    fn row(&mut self, cells: &[CellWord]);  fn column(&mut self, cells: &[CellWord]);
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    fn append(&mut self, from: &impl TableRead);  fn finish(self) -> Self::Table;
}
pub trait TableFill {    // the one `dyn` sink, a language's fill; once per column
    fn take(&mut self) -> Vec<CellWord>;  fn column(&mut self, cells: Vec<CellWord>);   // borrow, fill, hand back
}
/// Once per step, at prep: a column's number by name. The one refusal.
pub fn column_number(shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError>;

// One file's tree (the store's `FileTree`): 21 reads and 11 one-pass writes, per node, always static.
pub trait TreeRead { fn kind_of(&self, at: Position) -> KindBits;  fn decoded_of(&self, at: Position) -> TokenText<'_>;
                     fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_>;  .. }
pub trait TreeWrite { fn enter_node(..); fn token(..); fn leave_node(..); .. }
pub enum TokenText<'a> { Decoded(NameText<'a>), AsWritten }   // the library's text, or the source bytes
pub enum PropertyText<'a> { Recorded(NameText<'a>), Unrecorded }
pub struct Shape { columns: Vec<(ColumnName, CellKind)> }     pub struct CellWord(u64);
```

`S: TablePort` is a type parameter, never `dyn`: the store is fixed at build time and per-cell reads cost no indirect call.

## The contract: what it promises

1. **No layout leaks.** No signature says how cells are stored; only the store knows.
2. **Crossed per set, not per row.** Writes, dedup and column reads are one call per table; only `cell` and `at` are per cell.
3. **Nothing is built per cell.** Readers and cursors are `Copy`, so one with hidden state does not compile.
4. **A column name is checked once, at prep.** `column_number` is the only call that can refuse; reads never fail.
5. **Memory stays on its worker.** Only a `Packed` table crosses threads; a worker's tables go back to its own pool.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `table` may depend on no other crate (IMPORTS: none); any import fails to build. `Copy` readers, the `Send + Sync` packed form and the generic store are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-table` and `nu-hex-table` (inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | One port contract test every store runs, over 12 calls; 5 carried from main and the tip (a cell; the by-name refusal; lent and owned columns agree; allocations do not grow; `distinct`); 1 `compile_fail` that a reader holds no state. Still to write: cases for `gather`/`append`/`matching`, a tree test, a `compile_fail` that the layout is out of reach. | `cargo test` |
| The gate against build 139 | Same findings; no more than +0.2% instructions on fastapi and dagster. **Measured:** the contract's third try (variant C) was 0.07% faster on fastapi and 0.29% faster on dagster than today, same findings (`spike-c.md`). Not yet priced: `pack`/`lend`. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Should the interface show how cells are stored (today's `cols`)? **No: logical words only.**
2. Is `table` its own crate in the domain layer? **Yes**: the kernels live in domain and may not import the store.
3. Where does a typed cell (`Value`) and its word encoding live? The measurement did not touch it. **Here, beside
   `CellWord` and `CellKind`**, as the relations and store sheets pick: one place says how a value becomes a word.
4. The packed form is listed but unmeasured; opening a tree has no call. **Price `lend` before the build; add tree open/close with decision 5.**
5. The crate holds two things, tables and the tree, and neither reads the other. **Split the tree into
   `domain/tree` at the build**, so a tree change never reopens the measured table contract.

## Callers to update

Applied 28 Nov (reconcile). outbound/store already lists `decoded_of -> TokenText` and `property_of -> PropertyText`; nothing else to change.

**Full detail for a builder:** `sheet.md` (749 lines) and `api.txt` (179 lines). You don't need them to decide.
