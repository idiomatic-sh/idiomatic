# table: one page

**What it does.** Says what a table is (columns, their kinds, rows, cells), in logical words only. It holds no data and runs no code: the store implements it, every other crate reads it.

**Where that code is today.** The executor's `Table` in `finish.rs` (4,388 lines, about 210 of them the table, cells
public as `cols`, touched on 206 lines in 35 files), and `fact_view.rs` (214 lines). It is not a contract today.
The file's syntax tree, which this crate also held until 28 Nov, is `domain/tree` (the owner: "just make the split now").



**How it is measured.** It takes no measuring kit: it has no service of its own crossed per file, step, worker or request; its once-per-file work is called by services that hold the kit and place the point at the call. It is measured out of process by crate and by its bench. [new: PROFILING 29 Nov] Its contract's calls are measured at the store's points (`store.tables.*`, `store.writer.*`, `store.fill.*`), since the store implements them; its bench times its own two values, `Shape` and `WordMap`. [changed: RECHECK 29 Nov: N36: the bench named]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. Domain pattern
(28 Nov): one contract concept, `tables/` (`interface.rs`, `types.rs`, `errors.rs`, the value `shape/value.rs`, and
`fixtures/contract.rs`; no `service.rs`, because the store implements it); `lib.rs` re-exports every name flat, so callers
write `ryo_table::Tables`, `ryo_table::CellWord` as before.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// The types other crates' signatures name (full form in api.txt):
// ByteSpan, Half, NameText, Offset, Position
```

### PORTS

```rust
// tables/interface.rs: what the store must offer (implemented by `store`, handed in by an edge).
pub trait Tables {
    type Table: Clone;  type Reader<'t>: TableRead + Copy;  type Prepared;
    type Writer: TableWrite<Table = Self::Table> + TableFill;     // a language's fill goes straight into the writer
    type Packed: TableRead + Send + Sync + 'static;               // a file's carried table, the form that leaves its worker
    type Answers: TableRead + Send + Sync + 'static;              // a rule's kept rows in one file, packed (today's answer rows)
    /// Once per step, at prep: the store's form of the step's column list.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Once per table per set: read it (a reader holds no state).
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>;
    /// Once per new table, with the room the caller expects (0: unknown); `write_retained` for a table kept past its
    /// step: columns at exactly that room, not from the worker's pool (today's `Table::retained`, seven sites).
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Once per set: first of equal rows kept, in order; the same table back if none repeats.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;
    fn release(&mut self, table: Self::Table);   // once per table, when done: back to the worker's pool
    /// Once per file per crossing, in the worker (today's `World::carry`).
    fn pack(&mut self, table: &Self::Table) -> Self::Packed;
    /// Once per carried block, at the coordinator: File cells through `files`, Symbol cells through `words`.
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self::Packed;
    // [changed: RECHECK 29 Nov: J3: the two maps are named values (RECONCILE 29 Nov), as api.txt:75; was `&[CellWord]` twice]
    /// The cross-file run's input: the packed pieces in file order, read in place, none copied.
    fn population(&mut self, pieces: &[&Self::Packed]) -> Self::Table;
    /// Once per rule per file: the kept rows, packed (today's `typed` per kept row).
    fn answers(&mut self, table: &Self::Table) -> Self::Answers;
}
// [changed: REVIEW 29 Nov: J3: matches api.txt after MOVE 29 Nov: `lend` gone; `write_retained`, `renumber`, `population`,
// `Answers`, `answers` added; `Packed` is `'static`]
// Why this shape: crossed once per step or per table, per cell only through the `Copy` handles, statically (measured:
// 0.07% faster on fastapi, 0.29% on dagster); a test gets the reference store over plain columns; a packed read-only
// store could replace the pooled one without a caller changing.
// Its handles, in the same file (traits `Tables` names, so they need no directory of their own).
pub trait TableRead {    // per set, except `cell` and a cursor's `at`, which are per cell and never fail
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;   // a cursor: once per column per set
    fn kind(&self, column: ColumnNumber) -> CellKind;  fn rows(&self) -> RowCount;
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    // NOCOPY 28 Nov: no `column_into`: a column is read in place by `column` and `at`, never copied out of the store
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
// store_factory/interface.rs (DI 28 Nov, PATTERN.md rule 3): what a service is handed at `new` to open one store per worker.
pub trait StoreFactory: Sync {           // implemented by `store` (`Stores`); a test hands a fixture factory
    type Store: Tables;                  // no `Send`: a store never leaves the worker that opened it
    fn worker(&self, share: WorkerShare) -> Self::Store;   // once per job per worker, on that worker's thread
}
pub struct WorkerShare(pub Count);       // the job's active workers, which share the run's table memory
// Why this shape: reads and writes per set, `cell`/`at` the only per-cell calls and both inlined; `Copy` handles
// cannot hide state; `TableFill` is object safe because the language boundary cannot be generic, and it is crossed per
// column.
// tables/shape/value.rs: a step's column list.
pub struct Shape { columns: Rc<[ShapeColumn]> }      // From<Vec<ShapeColumn>>, columns(); Clone is a reference count (SPIKE 29 Nov)
// (private, not on the public API: `Shape::column_number`, the one refusal, once per step at prep; REVIEW 29 Nov: J3)
// tables/types.rs: plain data.  pub struct ShapeColumn { pub name: ColumnName, pub kind: CellKind }  pub struct CellWord(pub u64);  ...
```

### FACTORIES (not a contract)

```rust
// none
```

Private now: 2 items leave the public surface, among them those this page showed: `Shape::column_number`, `TableError`. Each is listed with its reason under NO LONGER PUBLIC in api.txt.

Why this shape: the lookup by name is the shape's own behaviour, so the shape is a value that owns it, and a reader
never needs names.

`S: Tables` is a type parameter, never `dyn`: the store is fixed at build time and per-cell reads cost no indirect call.

## The contract: what it promises

1. **No layout leaks.** No signature says how cells are stored; only the store knows.
2. **Crossed per set, not per row.** Writes, dedup and column reads are one call per table; only `cell` and `at` are per cell.
3. **Nothing is built per cell.** Readers and cursors are `Copy`, so one with hidden state does not compile.
4. **A column name is checked once, at prep.** `Shape::column_number` is the only call that can refuse; reads never fail.
5. **Memory stays on its worker.** Only a `Packed` table or a rule's `Answers` crosses threads; a worker's tables go back to its own pool. [changed: REVIEW 29 Nov: J3: `Answers` (MOVE 29 Nov, M1) added]
6. **The store is injected, never passed.** A service is handed a `StoreFactory` at `new` and opens each worker's store
   in that worker's scratch; no call of another crate takes a store or is generic over one (DI 28 Nov), so a second
   store (columnar, packed) swaps in at the edge with no contract change.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `table` may depend on no other crate (IMPORTS: none); any import fails to build. `Copy` readers, the `Send + Sync` packed form and the generic store are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker: the `domain` spec (`domain-table` entry, `contracts = ["tables", "store_factory"]`) | `concept@0.2.0`: `tables/` and `store_factory/` each have `interface.rs` and `fixtures/contract.rs` and, being contracts, no `service.rs` [changed: REVIEW 29 Nov: D3]; files named only by primitive; `Shape` at `shape/value.rs`. `no-default-trait-methods`: no interface method has a body, so a new method breaks every store and fixture until it answers. `root-declares`: `lib.rs` is `mod` and `pub use` only. `no-hex-folders`, `domain-dependencies`, `io-at-boundary`. Workspace rule `static-domain-interfaces`: no crate holds `Tables` or a handle as `dyn`, except `TableFill`. Plus `crate-table`. | pre-commit and CI |
| Contract tests in the crate | One case file every store runs (`tables/fixtures/contract.rs`), over every call of `Tables` and its handles, and one every store factory runs (`store_factory/fixtures/contract.rs`); 5 restated from main and the tip (a cell; the by-name refusal; allocations do not grow; `distinct` twice), plus lent and owned columns agree; the six no-copy cases; `gather`/`append`/`matching`; the packed table, `renumber`, `population`, `answers`, `write_retained`; 2 `compile_fail` (a reader holds no state; the layout is out of reach). tests.tsv has them all. [changed: REVIEW 29 Nov: I3, J3: was "over 12 calls ... Still to write"] | every test run |
| The gate against build 139 | Same findings; no more than +0.2% instructions on fastapi and dagster. **Measured:** the contract's third try (variant C) was 0.07% faster on fastapi and 0.29% faster on dagster than today, same findings (`spike-c.md`). Measured at the gate: `pack`, `renumber`, `population` and `answers` inside the same image [changed: REVIEW 29 Nov: J3: was `pack`/`lend`], the same +0.2% bar, and row 18 held (peak no more than 1,510.0 MiB, retained answer rows no more than 58,324,039 bytes). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Should the interface show how cells are stored (today's `cols`)? **No: logical words only.**
   Accepted 29 Nov (owner: accept all picks for now): no layout in the interface: logical words only (no `cols`, no `cells`); the store is handed in.
2. Is `table` its own crate in the domain layer? **Yes**: the kernels live in domain and may not import the store.
   Accepted 29 Nov (owner: accept all picks for now): `table` is its own crate in the domain layer, so the kernels in domain never import the store.
3. The table contract stood on its spike, which failed twice before variant C ran. Measured at the gate: **the whole listing (variant C plus `pack`/`lend`) at +0.2% instructions or less on fastapi and dagster against build 139, same findings**; a check, not a choice.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4, M6): the listing measured at the gate is variant C plus build 139's moved hand-over and answers (`pack` as `World::carry`, `renumber`, `Answers`) and `column_into`; `lend` is gone, so the combined spike measures only U1 (scope-table-spike-c2.md, Narrowed 29 Nov). The pick above is withdrawn.] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): `column_into` goes again: the keyed antijoin reads its keys by cursor inside the kernel, so the listing measured at the gate has no `column_into`; the narrowed spike (bead .121) prices that read against build 139's copy]
4. Where does a typed cell (`Value`) and its word encoding live? Made 28 Nov (owner: make it now): **on `relations`,
   final, as relations decision 3 picks**: the measurement did not touch typed cells, every listing already names
   `ryo_relations::FileId`/`NodeId`, and this crate keeps `CellWord` and `CellKind` only.
5. The packed form and opening a tree. Made 28 Nov (owner: make it now): **opening a tree is `ryo_tree::FileTree::writer`
   (no table line)**. Measured at the gate: `lend` and the packed reader at +0.2% instructions or less on fastapi and
   dagster against build 139, row 18's peak 1,510.0 MiB and 58,324,039 retained bytes held.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): `Tables::Packed` is build 139's `population::Block`, made by `pack` as `World::carry` makes it (once per file per crossing, in the worker); `lend` leaves the listing (build 139 never re-owns a packed table); `Tables::renumber` is `CarriedBlock::receive`, the coordinator's one re-numbering per block; `Tables::Answers` and `answers` hold the packed answer rows (execute decision 5). The pick above is withdrawn.]
6. Removing duplicate rows ("rows as a set") was operators' code over the table's cells. **It is the table's `Tables::distinct`**, confirmed by variant C.
   Accepted 29 Nov (owner: accept all picks for now): "rows as a set" is the table's `Tables::distinct`; operators decide when a step is a set.
7. The crate held two things, tables and the tree. Made 28 Nov (owner: make it now): **split; the tree is
   `domain/tree`**, so a tree change never reopens the measured table contract.

(The interface's name, its file layout and `column_number`'s home are settled by the domain pattern, PM 28 Nov; not yours to decide.)

## Callers to update

Applied 28 Nov (DI, bead .114): `store` implements `StoreFactory` (`Stores::worker(WorkerShare)`); execute (`ScanEnv::Stores`), project (`CrossFileUseCaseImpl<F>`) and operators (`FileBuffers::open`) take it; lint no longer holds an opener.

Applied 28 Nov (domain reconcile): `TablePort` -> `Tables` (bounds, calls and the `<Writer: TableFill>` bound dropped) in execute, project, screen, lint, store (its `impl ryo_table::Tables for Store`, V66), cli, operators, plan, relations, tree and the shared pages; `column_number` and `Shape { columns }` had no caller outside this crate.

**Full detail for a builder:** `sheet.md` (section 5u for this change, 5t Files for the tree) and `api.txt`. You don't need them to decide.
