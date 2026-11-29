# store: one page

**What it does.** Owns the run's tables in memory. Where their cells sit and the pool their columns come from are one
concern here, because the pool is a pool of columns. [changed: REVIEW 29 Nov: H1: one thing, said without "and"]

**Where that code is today.** Scattered: about 3,150 lines inside the executor (`finish.rs`, `recycle.rs`,
`population.rs`, `fact_view.rs`, `file_version.rs`), with 106 public items (160 with the tree, which is `domain/tree`'s
since 28 Nov), mostly public fields and free functions (`Table { pub cols: Vec<Vec<u64>> }`, a thread-local
column pool). The new crate puts all of it behind the table traits, with every field private.



**How it is measured.** Its services take the measuring kit through `new` (`Stores::new`) and call it at 22 named points (`store.factory.worker`, `store.tables.prepare`, `store.tables.write`, `store.tables.write_retained`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. The traits
are the `table` crate's; this crate implements them and adds no trait of its own.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// none
```

### PORTS

[changed: REVIEW 29 Nov: J3: restated from api.txt as it now is: `lend` is gone (MOVE 29 Nov, M4); `write_retained`, `renumber`,
`population` and `answers` were missing; `Stores::new` is the factory, below]

```rust
// DI 28 Nov: the table's factory contract; the edge injects `Stores` at `new` into scan and cross-file, which open stores.
// RECHECK 29 Nov: J3: every store type carries the measuring kit `I` (PROFILING 29 Nov); `write_filled` and the named
// renumbering maps added; was `Stores`, `Store`, .. without `<I>` and `renumber(.., &[CellWord], &[CellWord])`.
impl<I: Instruments> StoreFactory for Stores<I> {   // Stores: Send + Sync + Clone; a clone shares the one run budget
    type Store = Store<I>;
    fn worker(&self, share: WorkerShare) -> Store<I>;         // once per job per worker, on its thread: its share of the pool
}
// A worker's memory pool for tables. Dropping it gives the share back. Not Send.
impl<I: Instruments> Tables for Store<I> {  // Table = WorkerTable<I>, Reader = WorkerReader<'t, I>, Prepared = PreparedShape,
                         // Writer = WorkerWriter<I>, Packed = PackedTable, Answers = AnswerRows
    fn prepare(&mut self, shape: &Shape) -> PreparedShape;                       // once per step: the shared shape
    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter;   // once per table: columns from the pool
    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter; // a table kept past its step: exact room, not pooled
    fn write_filled(&mut self, shape: &PreparedShape, room: RowCount, words: &WordMap) -> WorkerWriter; // a filled table; the file's word map for the lent column's translation
    fn read<'t>(&self, table: &'t WorkerTable) -> WorkerReader<'t>;              // any time, even per cell: a pointer copy
    fn distinct(&mut self, table: WorkerTable) -> WorkerTable;                   // once per table: repeated rows dropped
    fn release(&mut self, table: WorkerTable);                                   // once per table: columns back to the pool
    fn pack(&mut self, table: &WorkerTable) -> PackedTable;                      // once per file per crossing, in the worker
    fn renumber(&mut self, packed: PackedTable, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> PackedTable; // once per block, at the coordinator
    fn population(&mut self, pieces: &[&PackedTable]) -> WorkerTable;            // the cross-file pieces read as one table
    fn answers(&mut self, located: &WorkerTable) -> AnswerRows;                  // once per rule per file: the packed answer rows
}
impl TableRead for WorkerReader<'_> { fn rows(..); fn kind(..); fn cell(..); fn column(..); fn matching(..); } // per cell
impl TableRead for PackedTable { .. }  impl TableRead for AnswerRows { .. }    // read in place, on any thread
impl ColumnRead for WorkerColumn<'_> { fn at(..); }                             // per cell
impl TableWrite for WorkerWriter { fn row(..); fn column(..); fn gather(..); fn append(..); fn finish(self) -> WorkerTable; }
impl TableFill for WorkerWriter { fn take(&mut self) -> Vec<CellWord>; fn column(&mut self, c: Vec<CellWord>); } // per filled column
```

### FACTORIES (not a contract)

```rust
impl<I: Instruments> Stores<I> { pub fn new(instruments: I) -> Stores<I>; }   // once per run, by the SDK and the command line only (RECHECK 29 Nov: J3: was `new()`)
```

The point type (USE CASES section of api.txt): `pub enum StorePoint` with 22 variants (`FactoryWorker`, `TablesPrepare`, ..),
each with its stable name (`store.tables.prepare`, ..). [changed: RECHECK 29 Nov: J3: not shown before]

A `WorkerTable` and everything made from it stay on the worker that made them; only `Stores`, `PackedTable` and
`AnswerRows` cross threads.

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
| Rust compiler and `Cargo.toml` | `store` may depend on exactly 2 crates (`table`, and `measure` for the kit; DI 28 Nov: `scheduler` goes; RECHECK 29 Nov: J3: was "exactly 1 crate") plus `rustc-hash`; any other import fails to build. Which types may cross threads is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-store`, `nu-hex-store` and the allowlist (`idiomatic-sh-ryo-table` and `idiomatic-sh-ryo-measure`, tm-entries.md:125); `no-cell-copies`: the rule's scope is the crates that read tables through the contract, and the store implements the contract (it owns the cell layout), so the rule's checks are about the store's callers [changed: VERIFY 29 Nov: was "the allowlist (`idiomatic-sh-ryo-table` only); `no-cell-copies` exempts this crate"]; `test-only-features` keeps the measure fixtures out of release (the `crossings` feature is gone, PROFILING 29 Nov settlement 5; RECHECK 29 Nov: J3). | pre-commit and CI |
| Contract tests in the crate | The store contract test every store adapter runs: rows read back, a released table is gone, a new file sees nothing of the last, a steady file loop allocates nothing. Plus main's 4 room and 7 pool rows, lent and owned columns answer alike. New: the per-worker share, free readers, a packing round trip, which types are `Send`, the layout unreachable. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); instructions in this crate no more than 0.2% worse. Packed answers (peak 1,845 -> 1,510 MiB), the per-worker share (peaks 7 to 10% lower) and the pools (allocations 67 to 73% fewer) must hold. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Is a file's tree the store's? Made 28 Nov (owner: make it now): **no: `domain/tree` holds it**; the store loses its tree section and no longer imports relations.
2. Who measures process memory (`MemoryPort`)? **`lint`, not the store**: the store owns one thing, tables.
   Accepted 29 Nov (owner: accept all picks for now): `lint` measures process memory (`MemoryPort`), not the store.
3. Where the pools live. Made 28 Nov (owner: make it now): **thread-local inside the store, as today's measured code.**
   No disk-spill store is built; the contract test takes the adapter as a parameter, as main's did.
4. The `table` crate lacked two lines the store needed: open and close a tree, and a per-worker maker. Made 28 Nov
   (owner: make it now): **the tree is `domain/tree`'s, opened by `FileTree::writer` (no port line); the per-worker
   maker is the opener closure lint and project already take (`Fn(WorkerCount) -> S`), no trait.** The store holds no
   tree. DI 28 Nov (bead .114; owner: dependency injection "makes testing so much easier"): the maker part is superseded:
   **the maker is the table's `StoreFactory`, which `Stores` implements, injected at `new`** (PATTERN.md rule 3).
5. A language's file words are translated on every read today. Made 28 Nov (owner: make it now): **the `symbols`
   sheet's fix (the language writes the run's words)**, so the store drops the translation and never imports `symbols`.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M13): the store keeps build 139's translation: a lent Symbol column is translated into the run's numbers once per column through the word cache (`fact_view.rs`; `packet.rs:376-392`; perf row 39), and the language keeps its `FileWords`. The pick above is withdrawn.]
6. The store imported `scheduler`'s `WorkerCount`, one outbound crate importing another. Settled 28 Nov (DI, bead
   .114): **no longer asked**: `worker` takes the table's `WorkerShare`, and the store imports `table` only.
7. Every table line rests on the speed measurement. Measured at the gate: **instructions in this crate no more than
   +0.2% on fastapi and dagster against build 139** (variant C ran: -0.068% / -0.294%, marked invalid by its noise
   bound), with `pack`/`renumber` inside the same image (RECONCILE 29 Nov, table's REVIEW 29 Nov item 1: `lend` is gone, M4).
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): with `pack` (build 139's `World::carry`), `renumber`, `answers` and `column_into` inside the same image; no `lend`. The pick above is withdrawn.] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): no `column_into` in the image; the keyed antijoin's keys are read by cursor]
8. **How a file's word map reaches the store's translation.** Decision 5's MOVE line keeps build 139's translation in the
   store: a lent Symbol column is read through the word cache, once per column (`fact_view.rs:25`, `Column::Words(&[CellWord],
   &[u32], &FxHashMap<u32,u32>, u32)`: the cells, the base words' run ids, the file's own words' run ids, the base count; perf
   row 39, django 16.29 -> 13.93 CPU-s). No listing line hands those maps to the store: `TableFill` has only `take` and
   `column`, and `Tables::write` takes a shape and a room. The symbols listing says the column's caller translates; the
   language and this sheet say the store does. **My pick: the store translates, as `fact_view` does today**, and execute
   hands it the file's map once per file through one table-listing call, e.g. `Tables::write_filled(&mut self, &Self::Prepared,
   RowCount, &ryo_table::WordMap) -> Self::Writer`, `WordMap` an opaque table value made by execute from the file's `Dictionary`
   and the worker's (as `packet.rs:104-120` makes it). Why: the cache and its one-pass translation stay where build 139 reads
   lent columns, behind the cursor; nothing is copied out. Needs table, execute and symbols (review.md).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the store translates, as `fact_view` does today: execute builds the file's `ryo_table::WordMap` from the file's `Dictionary` and the worker's (`Dictionary::base`, `FrozenDictionary::same`, as packet.rs:104-120) and hands it once per file through the table listing's one call `Tables::write_filled(&mut self, &Self::Prepared, RowCount, &WordMap) -> Self::Writer` (through `FileBuffers::write_filled`); answers' Symbol cells are then the run's words, decoded through `ScanScratch::symbols`.

## Callers to update

Applied 28 Nov (DI, bead .114): the SDK and the command line hand `Stores::new()` (and a clone) to `ScanUseCaseImpl::new` and `CrossFileUseCaseImpl::new`; nothing else calls `worker`.

Applied 28 Nov (the split): the tree section left for `domain/tree`; the language, languages and execute name `ryo_tree::FileTree`. At the build: the `decoded_of` and `property_of` call lines in the html, python and typescript walkers and the screen's `decoded_of` read match on the enum (`domain/tree`).

Applied 28 Nov (domain reconcile): `impl ryo_table::Tables for Store`; `src/domain/tables/` implements table's contract (V66), its values in `tables/<name>/value.rs` (nu-hex 0.4.0, sheet 5u).

**Full detail for a builder:** `sheet.md` and `api.txt` (96 public lines; RECHECK 29 Nov: J3: was 65). You don't need them to decide.
