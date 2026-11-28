# store: one page

**What it does.** Owns the tables during a run: how their cells sit in memory, where that memory comes from and where
it goes back to, plus the syntax tree of the file being read.

**Where that code is today.** Scattered: about 3,150 lines inside the executor (`finish.rs`, `recycle.rs`,
`population.rs`, `fact_view.rs`, `file_version.rs`) and the tree in the language crate (`node_table`, 1,977 lines),
with 160 public items, mostly public fields and free functions (`Table { pub cols: Vec<Vec<u64>> }`, a thread-local
column pool). The new crate puts all of it behind the table traits, with every field private.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. The traits
are the `table` crate's; this crate implements them and adds no trait of its own.

```rust
impl Stores {
    pub fn new() -> Stores;                                   // once per run, at the edge
    pub fn worker(&self, active: WorkerCount) -> Store;       // once per job per worker: its share of the pool
}
// A worker's memory pool for tables. Dropping it gives the share back.
impl TablePort for Store {      // Table = WorkerTable, Reader = WorkerReader, Writer = WorkerWriter, Packed = PackedTable
    fn prepare(&mut self, shape: &Shape) -> PreparedShape;                     // once per step: the shared shape
    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter; // once per table: columns from the pool
    fn read<'t>(&self, table: &'t WorkerTable) -> WorkerReader<'t>;            // any time, even per cell: a pointer copy
    fn distinct(&mut self, table: WorkerTable) -> WorkerTable;                 // once per table: repeated rows dropped
    fn release(&mut self, table: WorkerTable);                                 // once per table: columns back to the pool
    fn pack(&mut self, table: &WorkerTable) -> PackedTable;                    // once per table leaving the worker
    fn lend(&mut self, packed: &PackedTable) -> WorkerTable;                   // once per packed table taken in
}
impl TableRead for WorkerReader<'_> { fn rows(..); fn kind(..); fn cell(..); fn column(..); fn matching(..); .. } // per cell
impl TableWrite for WorkerWriter { fn row(..); fn column(..); fn gather(..); fn append(..); fn finish(self) -> WorkerTable; }
impl TableFill for WorkerWriter { fn take(&mut self) -> Vec<CellWord>; fn column(&mut self, c: Vec<CellWord>); } // per filled column

// The tree of one file: cleared between files, never reallocated.
impl FileTree { pub fn writer(&mut self, kinds: Count) -> FileTreeWriter<'_>; }  // once per file, for the parser
impl TreeWrite for FileTreeWriter<'_> { fn enter_node(..); fn token(..); fn leave_node(..); .. } // per element parsed
impl TreeRead for FileTree {
    fn kind_of(&self, at: Position) -> KindBits; ..           // per element: kind, parent, span, ... (about 20 reads)
    fn decoded_of(&self, at: Position) -> TokenText<'_>;      // per token: `Decoded(text)` or `AsWritten`
    fn property_of(&self, at: Position, p: PropertyId) -> PropertyText<'_>; // per node: `Recorded(text)` or `Unrecorded`
}
```

A `WorkerTable` and everything made from it stay on the worker that made them; only `Stores`, `PackedTable` and
`FileTree` cross threads.

## The contract: what it promises

1. **No layout leaks.** No signature names a column vector, a pool or a word slice; every type is opaque, so a layout
   or pool change touches this crate only.
2. **Reads cost nothing to start.** A reader or column cursor is a pointer copy; reading a cell builds nothing.
3. **Memory is recycled on its worker.** A released or dropped table's columns go back to that worker's pool, and a
   steady loop over files allocates nothing after the first file.
4. **Each worker gets a fair share.** The pool is split among the workers active in a job, so a small job keeps a
   bigger share; dropping a `Store` gives its share back.
5. **One table type for everything.** Computed and filled tables are read by the same reader; a filled column is
   adopted without a copy.
6. **A table leaves its worker only packed**, and reads back exactly the words written.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `store` may depend on exactly 3 crates (`table`, `relations`, `scheduler`) plus `rustc-hash`; any other import fails to build. Which types may cross threads is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-store` and `nu-hex-store` (an outbound crate imports domain crates and, if decision 5 holds, other outbound crates). | pre-commit and CI |
| Contract tests in the crate | The store contract test every store adapter runs: rows read back, a released table is gone, a new file sees nothing of the last, a steady file loop allocates nothing. Plus main's 4 room and 7 pool rows, the tree's 11 case rows and its index test, lent and owned columns answer alike. New: the per-worker share, free readers, a packing round trip, which types are `Send`, the layout unreachable. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse; instructions in this crate no more than 0.2% worse. Packed answers (peak 1,845 -> 1,510 MiB), the per-worker share (peaks 7 to 10% lower) and the pools (allocations 67 to 73% fewer) must hold. | once, at the end of the build |

## Your decisions (my pick in bold)

1. The `table` crate still lacks two lines the store needs: open and close a tree through the port, and a per-worker
   maker so `lint` can hand out stores without naming this crate. **Add both to `table`.**
2. Who measures process memory (`MemoryPort`)? **`lint`, not the store**: the store owns one thing, tables.
3. Where the pools live. **Thread-local inside the store, as today's measured code.** Main's disk-spill store is not
   built now; the contract test is written so it can plug in later.
4. A language's file words are translated on every read today. **Take the `symbols` sheet's fix (the language writes
   the run's words)**, so the store drops the translation and never imports `symbols`.
5. The store imports `scheduler`'s `WorkerCount`, one outbound crate importing another. **Allow same-layer imports
   when there is no loop**, rather than define the count twice.
6. Every table line is unproven until the speed spike passes (variant B failed at +0.49% against +0.2%; variant C
   not yet run). **Run variant C before building.**

## Callers to update

Applied 28 Nov (reconcile). Nothing on a sheet: `domain/table` already returns `TokenText` and `PropertyText`. At the build: the `decoded_of` and `property_of` call lines in the html, python and typescript walkers and the screen's `decoded_of` read match on the enum.

**Full detail for a builder:** `sheet.md` (626 lines) and `api.txt` (186 lines). You don't need them to decide.
