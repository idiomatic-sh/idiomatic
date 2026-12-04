# outbound/store

The evidence for the store's contract: what main (f4ae3bd802) and the perf branch (2a207464c, build 139) hold, what the
draft keeps, and why. spec.md states the contract; this sheet carries the quotes behind it. The tree (`FileTree`,
`FileTreeWriter`, `KindSet`) is domain/tree's (decision 1), so the store imports no language type. Every pick is
accepted (owner: "Accept all picks for now is good"); variant C of the table spike ran (-0.068% fastapi, -0.294% dagster
instructions against build 139; mechanisms.md M25 KEEP).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`. `X` below is `crates/ryo/crates/executor/src` at TIP.
Bead: ryo-fmx3.1.13.23.4.14.

## 1. Owns

The run's tables in memory.
(One thing: the layout of a table's cells and the pool its columns come from are one concern here, because the pool is a
pool of columns and only the layout knows what a column is. It does not own what a table means (domain/table), what is
kept between runs (outbound/cache), or
how much memory the process may use (decision 2).)

## 2. On main (f4ae3bd802)

**There is no crate called store on main.** The owner decided that "THE STORE provides the tables during a
run" (`build/ports/stage2/CRATES-AND-CONTRACTS.md` line 109). On main the concept is spread over five places, and one
of them is a designed store port:

- **The facts port**, `execution_runtime/src/outbound/facts` (2,908 lines with tests, 7 `#[test]`; 23 public items):
  each worker's own handle for the rows of the file it reads, and the cross-file finish where the workers' kept words
  meet. Two adapters (memory, and spill to a directory), one contract fixture every adapter runs, one divan bench.

  ```text
  /// Main's designed store port, the value an edge builds once; `Stores` takes its place as the table's `StoreFactory`.
  pub trait FactsPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:12
      /// Opens a worker's handle; the draft keeps the shape as `StoreFactory::worker`, without the `Box` or the error.
      fn worker(&self) -> Result<Box<dyn FactsWorker>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:18
  /// Main's per-worker handle; the draft maps it onto `ryo_table::Tables` on `Store`.
  pub trait FactsWorker: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:34
      /// Hands out writable columns, a layout word; replaced by `Tables::write` and `TableFill`.
      fn columns_mut(&mut self) -> Result<ColumnsMut<'_>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:41
      /// Reads one relation's rows, also a layout word; replaced by `Tables::read` and `TableRead`.
      fn rows(&self, relation: Relation) -> Result<ColumnsView<'_>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:49
      /// Keeps words for the workers' meeting; replaced by the packed table that leaves a worker (`pack`).
      fn keep(&self, bucket: Bucket, words: WordsToKeep<'_>) -> Result<(), FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:56
      /// Gives the worker's tables back; kept as `Tables::release`.
      fn release(&mut self) -> Result<(), FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:63
      /// Ends a worker and hands its kept words on; replaced by `PackedTable` and `renumber`.
      fn finished(self: Box<Self>) -> Result<Box<dyn FactsFinish>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:70
  /// Reads what the workers kept after the files; project now reads packed tables instead.
  pub trait FactsFinish: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:74
      /// Answers one bucket's kept rows; replaced by reading packed tables.
      fn kept(&self, bucket: Bucket) -> Result<super::types::KeptBucket, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:80
      /// Answers where one bucket's rows came from; replaced by reading packed tables.
      fn sources(&self, bucket: Bucket) -> Result<super::types::KeptSources, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:88
  /// Main's contract test over one adapter; the draft restates it over `Tables` and `PackedTable`.
  pub fn check(adapter: &dyn FactsPort) {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:336
  ```

  Its own doc says what the owner asked for: "a port is called once for a file, never for a row" (interface.rs:35-36).
  Its words are row-shaped and layout (`ColumnsMut`, `ColumnsView`), the thing the owner said "blew up the contracts".
  Composed by the SDK, which let the caller pick where it spills:
  `Spill::Kept(path) => Arc::new(facts::factory::spill(path.clone())),`
  `@f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:112`. Callers: files naming it in core
  23, `execution_runtime` 28, `execution` 9, the command line 11, the SDK 2 (`git grep -l`).
- **The row table** `values::domain::rows::Table { kinds, cells: Vec<Value>, count }`: the table sheet's (section 2
  there); not repeated here.
- **The pool of tables and buffers**, inside operators: `operators/src/domain/kept_room` (521 lines with tests, 222
  without; 3 `#[test]` over 11 case rows; 0 public items, 19 `pub(crate)` items, 2 of them traits). Its two
  crate-internal contracts:

  ```text
  /// Main's room a worker's buffer keeps past a file; kept as a crate-internal concept over the size classes.
  pub(crate) trait KeptRoom {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:14
  /// Main's poolable item (fits, held, emptied); kept crate-internal beside `KeptRoom`.
  pub(crate) trait Poolable: Default {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:79
  impl Poolable for Table {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:89
  /// Main's per-worker buffer pool; folds into `ColumnPoolService`.
  pub(crate) struct KeptPool<T> {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types/kept_pool/value.rs:7
  pub(crate) const KEPT_ROOM: usize = 1 << 12;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:7
  pub(crate) const POOL_INDEXES: usize = 64;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:12
  pub(crate) const POOL_TABLES: usize = 256;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:15
  pub(crate) const POOL_TABLE_KINDS: usize = 64;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:18
  ```

  Implemented by `Vec`, `hashbrown::HashTable`, `VecDeque` (KeptRoom) and the row `Table` (Poolable). Held by the
  worker's buffers: `pub(crate) pool: KeptPool<ryo_values::domain::rows::types::Table>,`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:45`, and the index
  pools `pub(crate) struct IndexPools {`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/shared_index/value.rs:15`. Callers: 20 files
  of operators name `kept_room`, `KeptPool`, `Poolable` or `KeptRoom` (by `git grep -l`); no other crate.
- **The tree of one file**: `language/src/domain/elements` (1,088 lines with tests, 2 `#[test]`):
  `pub struct Elements {`  `@f4ae3bd802:crates/ryo/crates/language/src/domain/elements/types.rs:114` ("its syntax tree
  in pre-order, column by column, 28 bytes for each element"). Decision 1: the tree is `domain/tree`'s (Made).
- **A memory probe** `MemoryPort` (core, 412 lines with tests, 5 `#[test]`), which the plan's first draft and
  section 8.2 list as store code: `pub trait MemoryPort: Send + Sync {`
  `@f4ae3bd802:crates/ryo/crates/core/src/outbound/memory/interface.rs:7`, two methods (`budget`, `resident_bytes`).
  On main it is called by core's file analysis, cross-file phase and storing services and composed by the command
  line: `let memory: Arc<dyn MemoryPort> = Arc::new(memory::factory::sysinfo(budget));`
  `@f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:62`. It measures the process, not a table
  (decision 2).

Proof on main: the facts contract fixture's 9 case rows, run against both adapters (plus 3 adapter tests and 2 on its
fake), for example

```text
        /// Main's contract case: rows appended are read back; restated over `Stores`.
        name: CaseName("appended_rows_are_read_back"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:294
        /// Main's contract case: a new file sees nothing of the last; restated over `Stores`.
        name: CaseName("the_next_file_replaces_the_rows_of_the_one_before"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:300
        /// Main's contract case: releasing first keeps nothing; restated over `Stores`.
        name: CaseName("releasing_before_appending_keeps_nothing"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:312
        /// Main's contract case: words wait until the finish; restated over the packed table.
        name: CaseName("words_wait_in_a_bucket_until_the_finish"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:306
```

the facts bench, "the memory adapter and the spill adapter ... back to back ... so the fastest is chosen by
measurement" (`execution_runtime/benches/performance/facts/bench.rs:3-4`, `fn read_keep_and_finish` at :58); the 11
pool rows, for example

```text
        /// Main's room case: a buffer within the cap keeps its room; restated over the size classes.
        name: CaseName("a_buffer_within_the_cap_keeps_its_room_emptied"),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/service_test.rs:27
        /// Main's pool case: a dropped table is kept for the next node; restated over the size classes.
        name: CaseName("a_dropped_table_is_kept_emptied_for_the_next_node"),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types/kept_pool/value_test.rs:39
```

and two allocation tests, each alone in its process with `dhat`:

```text
        "allocation::operators::allocations_do_not_grow_with_rows_or_the_graph",  @f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19
        "allocation::language::reading_allocates_as_the_parser_library_does",  @f4ae3bd802:crates/ryo/crates/language/tests/allocation.rs:16
```

Tastemaker entries on it: none by name; `kept_room` sat under `crate-operators` and `nu-hex-operators`
(`crates/ryo/tastemaker.toml` lines 116-117 at main), the tree under `crate-language` (line 130).

## 3. On the perf branch (2a207464c)

Everything is inside the proof-of-concept executor, plus the tree in the language crate. About 3,150 lines without
tests in the ranges below; 160 public items (counted by `^\s*pub (fn|struct|enum|type|const|trait|static)`):

| Piece | Where | Public items |
|---|---|---|
| the computed table, the column pool, the worker's share | `X/finish.rs:100-292` | 25 |
| one column's index (rows by key) and its kept buffers | `X/finish.rs:3784-3990` | 12 |
| list, answer and row-list pools | `X/finish/recycle.rs` (133 lines) | 9 |
| packed columns and blocks (a table that leaves a file) | `X/finish/population.rs:36-370` | 30 |
| lent (filled) columns read in place | `X/finish/fact_view.rs:1-175` | 18 |
| a file version's raw tree columns and tree indexes | `X/finish/file_version.rs:1-129` | 10 |
| the tree and its writer (Made: `domain/tree`'s) | `crates/ryo/crates/language/src/domain/node_table/{types,service,constants}.rs` (1,977 lines) | 54 |
| a language's fill sink | `crates/ryo/crates/language/src/domain/facts/types.rs:265-277` | 2 |

The contract actually called is no contract: public fields and free functions.

```text
/// Build 139's table, every field public; becomes the opaque `WorkerTable`.
pub struct Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:148
    /// The column vectors, the layout word no signature may name; private inside `WorkerTable`.
    pub cols: Vec<Vec<u64>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:151
    static POOL: RefCell<([Vec<Vec<u64>>; CLASSES], usize)> = const { RefCell::new(([const { Vec::new() }; CLASSES], 0)) };  @2a207464c:crates/ryo/crates/executor/src/finish.rs:159
pub const POOL_CELLS: usize = 1 << 22;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:163
    static POOL_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(POOL_CELLS) };  @2a207464c:crates/ryo/crates/executor/src/finish.rs:167
/// Build 139's per-worker share of the pool; becomes `Store`, set on the job's thread (perf row 54).
pub struct PoolBudget(usize);  @2a207464c:crates/ryo/crates/executor/src/finish.rs:172
    /// Divides the pool by the workers active in the job; kept as `StoreFactory::worker(WorkerShare)`.
    pub fn for_workers(workers: usize) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:175
impl Drop for PoolBudget {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:180
pub const CLASSES: usize = 20;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:186
/// Takes a cleared column from its size class; becomes `ColumnPool::take`.
pub fn take_col(p: &mut ([Vec<Vec<u64>>; CLASSES], usize), n: usize) -> Vec<u64> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:192
impl Drop for Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:209
    /// Makes a table with exact, unpooled room for tables kept past their step; kept as `write_retained`.
    pub fn retained(names: Names, tys: Tys, rows: usize) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:218
        let cols = (0..names.len()).map(|_| Vec::with_capacity(rows)).collect();  @2a207464c:crates/ryo/crates/executor/src/finish.rs:219
    /// Makes a table with room for `n` rows from the pool; becomes `Tables::write`.
    pub fn with_rows(names: impl Into<Names>, tys: impl Into<Tys>, n: usize) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:227
    /// Copies a whole table; dropped, since a clone now shares.
    pub fn copy(&self) -> Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:239
    /// Gives a table's columns back to the pool; kept as `Tables::release`.
    pub fn release(&mut self) {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:258
                if cap == 0 || cap > POOL_CELLS / 16 || *cells + cap > POOL_LIMIT.with(std::cell::Cell::get) {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:267
/// One column's row index; kept inside the table, built on the first `matching` (perf row 22).
pub struct Index {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3787
pub const IX_CELLS: usize = 1 << 20;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3801
    /// Builds an index over one column; called once per column by `matching`.
    pub fn build_column(n: usize, column: fact_view::Column<'_>) -> Index {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3847
/// Builds a join's index over several columns; stays operators' scratch.
pub fn table_index(f: &mut File<'_>, tn: usize, t: &Table, cols: &[usize]) -> Rc<Index> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3936
pub const KEEP: usize = 1 << 14;  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:12
pub const ROW_CELLS: usize = 1 << 20;  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:22
/// Hands out a pooled row-number list; operators' `FileBuffers`, not the store's.
pub fn rows_with(fill: impl FnOnce(&mut Vec<u32>)) -> Rc<Vec<u32>> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:26
/// Takes column lists from their pool; private inside `ColumnPoolService`.
pub fn take_cols(k: usize) -> Vec<Vec<u64>> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:76
/// Wraps a table in its shared handle; `WorkerTable` is that handle.
pub fn rc(t: Table) -> Rc<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:104
/// Recycles a table's allocation when its last handle drops; kept as `WorkerTable`'s drop.
pub fn recycle(mut r: Rc<Table>) {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:123
/// All representations decode to the exact canonical u64, including public nulls.  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:38
pub enum Words {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:40
/// The bytes of a stored block, shared across threads; part of the packed form.
pub type BlockBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:52
    /// Packs one column's words into the narrowest form; kept in `packed_words` (perf row 18).
    pub fn pack(v: std::borrow::Cow<'_, [u64]>) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:104
/// A packed table's columns; becomes `PackedTable` (M3).
pub struct ColumnBlock<C> {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:158
/// The worker's packed block form; carried as `PackedTable`.
pub type WorkerBlock = ColumnBlock<Arc<[Words]>>;  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:169
/// Build 139's column view with one arm per storage form; becomes the Copy `WorkerColumn`.
pub enum Column<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:21
    /// The lent-column arm with the file's word maps; why the store translates once through the word cache (M13).
    Words(&'a [CellWord], &'a [u32], &'a rustc_hash::FxHashMap<u32,u32>, u32),  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:25
    /// Reads one cell of a table view; kept as `WorkerReader::cell`.
    pub fn cell(self, column: usize, row: usize) -> u64 {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:82
/// Caches a lent column's translation; kept inside the filled table (perf row 39).
pub fn cached<'a>(cache: &'a ColumnCache, column: usize, lent: Column<'a>) -> Column<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:133
/// Build 139's reader over an owned or lent table; becomes the Copy `WorkerReader`.
pub enum Fact<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:150
/// A file version's tree columns and caches; the tree half goes to domain/tree, the rest to execute.
pub struct FileVersion<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:6
    /// The tree's node kinds column; domain/tree's.
    pub kind: &'a [u16],  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:13
    /// The tree's start-offset index, built once per version; domain/tree's (perf row 22).
    pub by_start: RefCell<Option<Index>>,  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:20
/// The language's node table; becomes domain/tree's `FileTree`.
pub struct NodeTable(pub(crate) NodeTableEngine);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:31
/// The node table's builder; becomes `FileTree::writer`.
pub struct NodeTableBuilder<'a>(pub(crate) BuilderState<'a>);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:287
/// Opens a node table for a file; replaced by `FileTree::writer`.
pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43
/// Finishes a node table; replaced by the tree writer's finish.
pub fn finished<'b>(builder: &'b mut NodeTableBuilder<'_>) -> &'b NodeTable {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:862
/// A language's filled columns; replaced by `WorkerWriter` through `TableFill`.
pub struct FilledColumns(pub Vec<FilledColumn>);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:265
/// One filled column of words; adopted by `TableFill::column` without a copy (perf row 25).
pub struct FilledColumn(pub Vec<CellWord>);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:277
```

The worker's share is set inside the executor's file job:
`let _budget = finish::PoolBudget::for_workers(shards.len());`
`@2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194`. A table's columns go back to the pool
**of the thread that drops it** (`Drop for Table`), so a table is released on the worker that made it. Two kinds of
allocation exist: `with`/`with_rows` take pooled columns by size class; `retained` allocates columns that are not
taken from the pool (used for tables that outlive the file: 7 call sites in `check_session/frontier.rs`,
`finish/population.rs`, `finish/session/{contribution,demand}.rs`, `finish/subject_scope.rs`, `reader_run/packet.rs`).

Callers: the computed table's `.cols` on 206 lines in 35 files of the executor (table sheet, re-counted there);
`recycle::` in 9 executor files; `PoolBudget` in 1 (`worker.rs`); `NodeTable`/`NodeTableBuilder` in 23 files of the
language crate, 14 of the executor, 9 of relations, 4 of the SDK and 100 across the nine languages (python 24, json
12, markdown 12, css 11, html 11, go 8, toml 8, typescript 8, rust 6). The only live memory-probe caller is the SDK:
`let port = ryo_core::outbound::memory::factory::sysinfo(budgeted(memory));`
`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:33`.

Proof at the tip: **no test of the pool** (none in `finish.rs:100-292`, none in `recycle.rs`; no `tests/allocation.rs`
anywhere in the Ryo crates at the tip). What exists: the two `fact_view` tests (the table sheet's), the tree's one
`#[test]` over 11 case rows,

```text
        /// The tree's id-order case; carried by domain/tree.
        name: CaseName("nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order"),  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:91
/// The tree's case-table runner; carried by domain/tree.
fn succeeds() {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:331
```

(the table sheet says the tree has "tests nowhere"; it has these, in `service_test.rs`), and one tree-index test,
`fn parent_probe_includes_each_attached_root_and_concrete_child() {`
`@2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:132`. Tastemaker: the executor under
`crate-executor` (`crates/ryo/tastemaker.toml` line 105 at the tip), the tree under `crate-language` (line 120).

## 4. What changed between them

| Change | Commit (date) | Effect |
|---|---|---|
| the column pool, by size class | `712f78c3bd` (11-22) "the column pool by size class, columns taken by the room a table needs" | part of perf row 37 |
| answers, lists, file buffers and indexes reused (recycle.rs) | `e0d0dbb81b` (11-22) | part of row 37 |
| the pool's room back to 32 MB | `7ba74b8bb1` (11-22) | row 37: jemalloc -14 to -17%, second-half allocations -67 to -73% |
| the tree as a node table in the language contract | `3097109506` (11-20) | the tree's layout moved from `Elements` to `NodeTable` |
| child ids placed by parent and ordinal | `fd83be7ee0` (11-23) | row 33: first half django 1.826 -> 0.703 |
| provider columns borrowed, read in place | `9ab067a702` (11-23) | row 25 (with `24665d03e4`, `61371d6edf`) |
| a version's node columns, text and indexes lent to each program | `7b201b7869` (11-23) | row 22's table half |
| packed blocks; typed plans on shared populations | `a28abaab18` (11-24) | row 18: peak 1,845.1 -> 1,510.0 MiB |
| the column budget divided among the active file workers | `2bb45169ab` (11-25) | row 54 |
| executor moved into `crates/ryo/crates/executor` | `f2869d1f74` (11-26) | renames only |
| operators deleted, `kept_room` with it | `fc94354b0c` (11-26) | main's pool contracts and 11 rows gone |
| the old executor deleted, the facts port with it | `861c7de10e` (11-26) "the execution use case, prepare, file_dag, the facts, observer and operators ports ... go" | main's store port, its two adapters, its contract fixture and its bench gone |

**Lost that should not have been:** main's designed store port (`FactsPort`, `FactsWorker`, `FactsFinish`), its spill
adapter (the SDK's `Spill::Kept(path)` choice went with it), its 9-row contract fixture and its bench, deleted on
"never run on the benches" evidence the owner ruled out; main's two crate-internal pool contracts (`KeptRoom`,
`Poolable`) and their 11
case rows; every allocation test (main had them in operators, core, language, `execution_runtime` and the nine
languages; the tip has none), so perf row 37 has no gate at the tip. The tip's pool replaced main's with a better
measured policy (size classes, a total-cell budget per worker) but with no test of its own.

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

`api.txt` beside this sheet: **12 types and 1 factory a caller names** (`Stores`, `Stores::new`, `Store`,
`PreparedShape`, `WorkerTable`, `WorkerReader`, `WorkerColumn`, `WorkerWriter`, `WorkerFiller`, `WorkerPieces`,
`PackedTable`, `AnswerRows`, `AnswerRowsWriter`), plus the `impl` lines and the method lines of the table listing's
traits implemented (131 public lines: 30 USE CASES (`StorePoint`), 92 PORTS, 9 FACTORIES). On main: 23 public (the
facts port) plus 19 crate-internal (`kept_room`, not carried: decision 3). On the tip: 160, of which the tree's 54 are
`domain/tree`'s.

**The claim it starts from.** The plan's first draft: `impl Tables for Store`, TreeRead/TreeWrite
for its node table, and `pub fn store(budget: MemoryBudget, workers: WorkerCount) -> Store`, "one per worker".
Checked against the code and corrected in five places (the fifth, Made: the node table is `domain/tree`'s, not the
store's): (1) there is no memory budget in the pool today: its total
is the constant `POOL_CELLS` (32 MB, tuned: "c8 tried 64 MB: no fewer misses, 37 MB more live", finish.rs:162), and
the only input is the worker count, so the constructor takes `WorkerCount` alone; (2) a worker's store is made **on
the worker's thread** (its pools are the thread's), so the edge cannot build it and hand it over: it builds `Stores`
(Send + Sync) once, and each worker calls `Stores::worker()` on its own thread, which is main's
`FactsPort::worker()` shape restored; (3) the plan names "`MemoryPort`" as store code: it is not (decision 2);
(4) the appendix does not mention main's facts port, the one designed store contract on either side: the draft
restores its shape (one value per run, one handle per worker, "a port is called once for a file, never for a row")
and replaces its row-shaped words with the table listing's.

**What the store offers, line by line.**

- `Stores::new(P, I)` and `StoreFactory::worker(WorkerShare)`: main's `FactsPort` and `FactsPort::worker` without
  `Box<dyn>` and without an error (a memory store cannot fail to open), joined with the tip's `PoolBudget::for_workers`:
  the `Store` a job gets sets that thread's share of the pool (`POOL_CELLS / active`), and dropping it restores the
  share as `Drop for PoolBudget` does. The count is the workers active in this job, not the run's: the tip shards each
  request over
  `let mut shards = vec![Vec::new(); count.min(jobs.len())];  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:127`
  and divides by `shards.len()`; a count fixed once per run (the first draft's `Stores::new(WorkerCount)`) gave a
  one-file request on ten cores a tenth of the pool. Two stores opened on one thread (a rayon thread that waits may run
  another job) nest LIFO as `PoolBudget` does. The pools stay **thread-local inside the store**
  (decision 3, Made): that is the measured policy, kept unchanged, and the only place that knows it. A generic caller
  (lint, which hands each job's store to execute's `open`) holds an opener `Fn(WorkerCount) -> S` (the SDK sheet's
  form), or `worker` on a trait: decision 4 (g). **Not `Send`, on purpose:** a `Store` moved to another thread would
  restore the wrong thread's share and fill the wrong pool, so lint's `S: Tables + Send` and project's coordinator
  slice `&mut [S]` refuse this store as drafted (the adversarial review S4; Needs other sheets there).
- Main's `FactsWorker` maps onto `Store` as `Tables`: `columns_mut` -> `write` (and `TableFill`), `rows(relation)`
  -> `read` of the filled table, `release` -> `release`. Its `keep`, `finished` and `FactsFinish::{kept, sources}`
  (words that outlive the worker, met after the files) are the packed sendable table of decision 4 (d), which the
  project sheet asks for too (its R3 and decision 2).
- `impl Tables for Store` (restated against the table listing as revised after the spike):
  `prepare(&Shape) -> PreparedShape` once per step per worker (D2); `write(&PreparedShape, RowCount)` folds the tip's
  three constructors and takes the shape's columns there, from the pool by size class, with the room the caller
  passes (the tip's `with_rows(.., n)`; 0 is the tip's `with`); every fill of the writer writes those columns in order
  (decision 16). Plain, unpooled columns (the tip's `retained`) come from `write_retained`, called at build 139's seven
  sites (mechanisms.md M47): six make tables that outlive the file (two of them the population reads,
  `population.rs:418`, `:561`) and one, the packet's transposed fill (`reader_run/packet.rs:572`), is per file.
  `read(&self, &'t WorkerTable)` borrows the table only, so
  a reader stays alive across `write` (spike F3). `distinct` is the tip's `finish::distinct`, its set of three or more
  columns keyed by `ryo_table::InlineKey` (L35); ksel_one's sort stays operators' select kernel (the spike's dedup by
  `cell` cost +0.17 B on dagster).
  `release` is `Table::release` + `recycle::recycle`; dropping a `WorkerTable` without `release` still returns its
  columns (the tip's `Drop for Table`), so a caller that forgets costs nothing but the answer allocation's reuse.
- `WorkerTable`: the tip's `Table` with every field private, behind one shared handle: `Clone` shares, never copies
  cells (the table listing's `Table: Clone`; the tip's callers hold `Rc<Table>` and the store recycles that
  allocation, `recycle::rc`). Not `Send`. Its inner holds what today sits beside a table in the file: the lent column
  cache (a lent column read about as often as it has rows is translated once, `fact_view.rs:133`; today per relation
  slot, `packet.rs:80`) and one `ryo_table::ColumnIndex` per column for `rows_of`, `matching` and `find`, built on
  first use through `&self` from the store's `IndexSpare` and kept for the table's life (the tip's
  `Index::build_column` / `File::fact_list`, per (relation, column) in the file; perf row 22 "columns and indexes set
  up once per file version", kept if execute holds one filled table per relation per file version and every program
  reads that one). `rows_of` borrows the key's rows, as the tip's callers borrow `Index::get`'s slice
  (`Some(ix) => match ix.get(&key) {  @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:970`);
  `matching` fills a caller's list for the whole-key read (ledger L5).
- `WorkerReader<'t>`: **one reader for a computed table and for a filled one**, as the tip's `Fact`
  already is (`Owned` | `Lent`), and `Copy` as `Fact` is: one pointer to the table's inner, holding no cache, index or
  shape (a `Copy` type cannot own a `OnceCell`; the spike's `OnceCell<Shape>` reader cost about 28 Ir each time one was
  built per cell, F8). `kind(c)` replaces `shape()` (a filled table has kinds, no names, F1). `column(c)` gives a
  `WorkerColumn` (D1, the tip's `fact_view::Column`, `Copy`), the read counted once per call as the tip's `get` +
  `cached` do; `cell` keeps the tip's `Columns::cell` translation point unchanged (spike A moved it: +2.4 B dagster).
- `WorkerWriter`: `TableWrite` for computed tables, and **`TableFill` for a language's fill**. That replaces the
  language's `FilledColumns(pub Vec<FilledColumn>)`: `FactSource::fill(.., out: &mut FilledColumns)` becomes a fill
  into the store's writer (the language listing holds it as `&mut dyn TableFill`, crossed once per column: `TableFill`
  has only `column` since the contract review), and `finish()` gives a
  `WorkerTable` that `read` lends in place. This is how perf row 25 ("provider columns lent without a copy") is kept:
  the filled columns are the store's own from the start, so there is nothing to borrow. The table listing
  hands the column over by value (`TableFill::column(Vec<CellWord>)`, decision 4 (h) taken), which removes the
  copy but not the allocation: the tip fills into columns kept per relation across a worker's files,
  `pub spare: RefCell<FxHashMap<usize, FilledColumns>>,  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:157`
  taken and cleared before each fill,
  `let mut columns = self.spare.borrow_mut().remove(&slot).unwrap_or_default();  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:231`
  and written row by row,
  `column.0.push(CellWord(number.0));  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:286`.
  By value alone, the language allocates every column of every file anew. Decision 4 (i) adds `TableFill::take`: the
  next column of this shape's spare, cleared, room kept, filled by the language (row by row, as today) and handed back
  by `column`: two `dyn` calls per column, none per row, no copy, no steady-state allocation. The spare is kept per
  `PreparedShape`, outside the size-class pool (the tip's spare has no 1/16 cap).
- The tree (decision 1): Made (owner: make it now), `FileTree`, `FileTreeWriter` and `KindSet` are
  `domain/tree`'s, with their quotes and the start/end probes (`domain/tree/sheet.md` 5c). Nothing of the tree is here.

**The relations sheet's question (typed cells).** Five crates encode a typed cell through `to_bits` / `from_bits`
(`pub fn to_bits(value: Value) -> Bits {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:253`,
`pub fn from_bits(kind: CellKind, bits: Bits) -> Value {`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:267`; callers in language, python, rust,
typescript and values), and the table listing makes `Value` non-public. **The store offers no typed cell.** It takes
and gives `CellWord`s; a column's `CellKind` is in the `Shape`. How a node, a file, a span, a number or a flag is
written as a word is the same for every layout (a row store and a column store write the same word), so it is
logical, not layout. Made (owner: make it now; table decision 4, relations decision 2): the typed cells stay on
the relations listing, final. The store's one promise about words is the tip's: it never re-encodes; a
packed column decodes to the exact word written (`population.rs:38`, quoted in section 3). Likewise
`ryo_relations::Words(pub Vec<u64>)` ("values written as numbers so they can leave a file", which the relations
sheet proposes for this crate) has no caller at the tip (`git grep` finds only its definition); its live concept is
the store's packed form, which stays private (decision 4 (d)). No public line here.

**What the store does not take, and where it goes** (each named in api.txt's `# NO LONGER PUBLIC`): the row-number
lists' pool (`rows_with`, `recycle_rows`, `no_rows`): kernel scratch, operators' `FileBuffers`; a join's hash over
several columns (`index_of`, `table_index(.., cols: &[usize])` over `ryo_table::ColumnIndex`): operators';
`ColumnIndex`, `IndexSpare` and `InlineKey` themselves: domain/table (L34, L35, L71); `FileBufs` and the thread-local
`SPARE_BUFS` (per-file maps kept for the next file): operators' `FileBuffers`, which the operators sheet already
gives the worker's store (`FileBuffers::new(store)`); which files contribute to a `Population` and when it is released:
project (its packed pieces, `CarriedBlock`, `CarriedSchemas` and the read over many pieces as one are the store's,
behind decision 4 (d), as the project sheet's R3 asks); the version's source bytes, file number and text caches in
`FileVersion`: execute.

**The two changes the spike forced** (gate-outcome.md section 8.9, S1, the table spike "Forced changes"), now taken
by the table listing (the store's lines are no longer conditional):

- **D1, a column cursor** (`ColumnRead::at(row)`, `TableRead::column(c)`): the store's cursor is the tip's
  `fact_view::Column<'a>` (`Owned | Numbers | Nodes | Words`), whose representation is matched once per column and
  then read per row; for a packed column it is `population::Words::at`. Lines: `WorkerColumn<'c>` (`Copy`), its `at`,
  and `WorkerReader::column`. Nothing is handed out but the cursor.
- **D2, a shape prepared once per step** (`Tables::Prepared`, `prepare`, `write(&Self::Prepared, RowCount)`): the
  store's prepared shape is the tip's `(Names, Tys)` pair, `Rc`-shared with the step's schema:
  "`never copied per table`"
  (`/// 7: a table's column names and types, shared with its step's schema (never copied per table).`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:142`). Line: `PreparedShape`. It also holds the fill's spare
  columns for its shape (decision 4 (i)). It holds a clone of the step's `ryo_table::Shape`, which is shared behind one
  `Arc` (a reference count; table decision 8), so no column name or kind is copied per prepare; the spare columns keep
  it on its worker (not Send).

### 5s. System review

- **The tree (S2).** Made: `domain/tree`'s, with the 11 words S2 moved and `FileTree: Send + Sync`.
- **`take` (decision 4 (i) taken, S1).** One spare list per `PreparedShape`, kept across a worker's files, as
  `Packet::spare`. An undemanded column is never taken and stays empty (row 3).
- **`PackedTable`, `pack`, `renumber` (decision 4 (d), S3; M3, M4).** The carrier of row 18. There is no `lend`: the
  coordinator re-numbers a block once with `renumber`, and a population reads packed pieces in place (M5). Project's
  `Handover` holds `PackedTable`s and each cross-file job
  opens its own `Store` (`run` takes the opener, not `&mut [S]`), so no `Store` ever leaves its thread (scheduler A2).

### 5o. Owner: no Option

The listing's two `Option<` returns were tree reads; they moved with the tree to `domain/tree` (its sheet 5e). The
store listing has no `Option` in a public line.

### 5u. Domain pattern

- **Renames followed** (the domain pattern): the store implements `ryo_table::Tables` (was `TablePort`);
  every call,
  associated type and bound is unchanged, and `Tables::Writer` now names `+ TableFill`, which `WorkerWriter` already
  implements
  (`take`, `column`). The impl line carries `..`; the rest of the page says `Tables`.
- **V66** (tm-entries.md section 5.15, resolved by the domain pattern): `ryo_table::Tables` is a domain contract, not
  a port, so
  the store is not an adapter: it implements it as a concept of its own domain, names kept.
- **nu-hex 0.4.0** (tm-entries.md 5b): `src/domain/tables/` is the implementing side of table's contract concept. It
  has no `interface.rs` of its own (its interface is `ryo_table::Tables`, so `nu-hex-store` lists it in `implements` as
  `{ concept = "tables", crate = "ryo_table", interface = "Tables" }`, nu-hex 0.4.0's table form; the impl with its
  four associated types `Table = WorkerTable`, `Reader<'t> = WorkerReader<'t>`, `Prepared = PreparedShape`,
  `Writer = WorkerWriter` type-checks in the stub workspace): `service.rs`
  holds `impl ryo_table::Tables for Store` and the handle impls (`TableRead`, `ColumnRead`, `TableWrite`, `TableFill`
  for the worker values); every other file is a value of its own, each `value.rs` one struct, each file under 400
  lines (section 5t): `stores`, `store`, `prepared_shape`, `worker_table`, `worker_reader`, `worker_column`,
  `worker_writer`, `worker_filler`, `worker_pieces`, `packed_table`, `answer_rows` (public), and `worker_room`,
  `kept_indexes`, `packed_words`, `piece_block`, `population`, `carried_block` (private); the pool is its own concept
  `column_pool/` (`interface.rs` `ColumnPool`, `service.rs` `ColumnPoolService`); `tables/constants.rs` holds
  `POOL_CELLS`, `CLASSES`, `KEEP`, `NULL`. `src/lib.rs`: `pub mod domain;` and the flat re-exports of the twelve
  public types. Five tests: callers = every `S: Tables`
  (operators, execute, project, lint); crossed per step and per table, per cell only through the `Copy` handles,
  statically;
  fixture = the table contract's reference store, which `fixtures/contract.rs` runs beside this one; second backend =
  the packed
  read-only form (`PackedTable`); no `Option`, no bare primitive.

### 5t. Files (checklist D2, D3, D4)

Placed by `nu-hex-store` (`idiomatic.arch/nu-hex` 0.4.0,
`concept-implements = [{ concept = "tables", crate = "ryo_table",
interface = "Tables" }]`). One concept implementing table's contract (`tables/`: no `interface.rs`, its interface is
`ryo_table::Tables`; `service.rs` holds every `impl ryo_table::*`), the injected pool as a concept of its own
(`column_pool/`), and one value directory per struct, each `value.rs` one struct with its
inherent methods and private parts, every file under the 400-line rule (`idiomatic.arch/file-length`). Sizes are the
source
ranges of `moves.tsv` at their revision. Every path is under `crates/ryo/crates/outbound/idiomatic-sh-ryo-store/`.

**Files.**

```text
crates/ryo/crates/outbound/idiomatic-sh-ryo-store/src/
├── lib.rs                       # pub mod domain; #[cfg(test)] mod cases; the flat pub use of the twelve public types
├── cases.rs                     # the case-table harness, #[cfg(test)] only (copied per crate, as on main)
├── domain.rs                    # pub mod tables; pub mod column_pool;
└── domain/   # the directory of the files below it
    ├── tables.rs                # mod lines of every file below (moves.tsv:7)
    ├── tables/   # the directory of the files below it
    │   ├── types.rs             # pub enum StorePoint and its From<StorePoint> for PointName, the one place a point name is written
    │   ├── service.rs           # impl ryo_table::Tables for Store; StoreFactory for Stores; TableRead, ColumnRead, TableWrite, TableFill for the values
    │   ├── service_test.rs      # ryo_table's contract cases over Stores; a population's pieces; main's packed block rows
    │   ├── value_test.rs        # ryo_table's store_factory cases over each worker store
    │   ├── constants.rs         # POOL_CELLS, CLASSES, KEEP, NULL as typed counts
    │   ├── fixtures.rs          # #[cfg(test)] pub(crate) mod contract;
    │   ├── fixtures/   # the directory of the files below it
    │   │   └── contract.rs      # the store's port contract check(stores): main's facts cases restated over Tables and PackedTable
    │   ├── stores.rs            # pub mod value; #[cfg(test)] mod value_test;
    │   ├── stores/   # the directory of the files below it
    │   │   ├── value.rs         # pub struct Stores: new, Clone; Send + Sync assertions
    │   │   └── value_test.rs    # a store takes its share of the pool
    │   ├── store.rs             # pub mod value; #[cfg(test)] mod value_test;
    │   ├── store/   # the directory of the files below it
    │   │   ├── value.rs         # pub struct Store: the share set on its thread, restored on drop (PoolBudget); its WorkerRoom; not Send
    │   │   └── value_test.rs    # main's memory adapter rows
    │   ├── worker_room.rs       # mod value;
    │   ├── worker_room/   # the directory of the files below it
    │   │   └── value.rs         # struct WorkerRoom: the store's IndexSpare, kept index allocations, a PieceBlock per packed table (L34, L36)
    │   ├── prepared_shape.rs    # pub mod value;
    │   ├── prepared_shape/   # the directory of the files below it
    │   │   └── value.rs         # pub struct PreparedShape: a clone of the step's shared Shape; the fill's spare columns
    │   ├── worker_table.rs      # pub mod value;
    │   ├── worker_table/   # the directory of the files below it
    │   │   └── value.rs         # pub struct WorkerTable: the shared handle, fields private, Drop returns columns; compile_fail doctest
    │   ├── kept_indexes.rs      # mod value; #[cfg(test)] mod value_test;
    │   ├── kept_indexes/   # the directory of the files below it
    │   │   ├── value.rs         # struct KeptIndexes: one ryo_table::ColumnIndex per column, built on the first keyed read (finish.rs 3958-3989; L71)
    │   │   └── value_test.rs    # an index is built once per column and kept for the table's life
    │   ├── worker_reader.rs     # pub mod value; #[cfg(test)] mod value_test;
    │   ├── worker_reader/   # the directory of the files below it
    │   │   ├── value.rs         # pub struct WorkerReader: Copy, one pointer; the lent column cache and its one-pass translation (fact_view.rs 1-175)
    │   │   └── value_test.rs    # lent and owned columns answer alike; reserved cells; a reader and a column are Copy
    │   ├── worker_column.rs     # pub mod value;
    │   ├── worker_column/   # the directory of the files below it
    │   │   └── value.rs         # pub struct WorkerColumn: Copy, the representation matched once per column
    │   ├── worker_writer.rs     # pub mod value; #[cfg(test)] mod value_test;
    │   ├── worker_writer/   # the directory of the files below it
    │   │   ├── value.rs         # pub struct WorkerWriter: fills the columns write took, in order; Drop gives them back
    │   │   └── value_test.rs    # a refused fill frees its columns; the spare keeps what an earlier fill gave back
    │   ├── worker_filler.rs     # pub mod value;
    │   ├── worker_filler/   # the directory of the files below it
    │   │   └── value.rs         # pub struct WorkerFiller: a language's fill over the shape's spare, ended by filled
    │   ├── worker_pieces.rs     # pub mod value;
    │   ├── worker_pieces/   # the directory of the files below it
    │   │   └── value.rs         # pub struct WorkerPieces: the readers pieces hands out
    │   ├── packed_words.rs      # mod value; #[cfg(test)] mod value_test;
    │   ├── packed_words/   # the directory of the files below it
    │   │   ├── value.rs         # enum Words: one packed column, by width (population.rs 36-49, 103-151)
    │   │   └── value_test.rs    # every packed form reads back the word written
    │   ├── packed_table.rs      # pub mod value;
    │   ├── packed_table/   # the directory of the files below it
    │   │   └── value.rs         # pub struct PackedTable: the packed block and pack (population.rs 166-170, 205-238; World::carry)
    │   ├── piece_block.rs       # mod value;
    │   ├── piece_block/   # the directory of the files below it
    │   │   └── value.rs         # struct PieceBlock: a packed block on one store, its postings and find (population.rs 152-165, 287-370)
    │   ├── population.rs        # mod value;
    │   ├── population/   # the directory of the files below it
    │   │   └── value.rs         # struct Population: the packed pieces read as one table, its whole form lazy (population.rs 374-571)
    │   ├── carried_block.rs     # mod value; #[cfg(test)] mod value_test;
    │   ├── carried_block/   # the directory of the files below it
    │   │   ├── value.rs         # struct CarriedBlock: a block's one re-numbering at the coordinator, renumber (population.rs 628-671)
    │   │   └── value_test.rs    # a declaration is told by its content, not by the room it was in (population.rs 674-710)
    │   ├── answer_rows.rs       # pub mod value; #[cfg(test)] mod value_test;
    │   └── answer_rows/   # the directory of the files below it
    │       ├── value.rs         # pub struct AnswerRows, AnswerRowsWriter: the rows' cells, written once per kept row (answer.rs 101-105)
    │       └── value_test.rs    # a located table's answer rows read back its cells and places
    ├── column_pool.rs           # pub mod interface; pub mod types; pub mod service; #[cfg(test)] mod service_test;
    └── column_pool/   # the directory of the files below it
        ├── interface.rs         # pub trait ColumnPool: Clone + Send + Sync { type Share; share, list, take, give }
        ├── types.rs             # pub struct PoolColumns
        ├── service.rs           # pub struct ColumnPoolService (zero-sized; its state thread-local as today): the size-class pool, the column-list pool, rc and recycle
        └── service_test.rs      # main's room and pool rows over give; a retained table takes no pooled column
```

**Outside the source tree.** `Cargo.toml`; `tests/{allocations,crossings,translation}.rs` (one `#[test]` each, alone in
its process); `tests/points.rs` (`store_enters_every_point`); `tests/pool.rs` (the injected pool);
`benches/performance.rs` and `benches/performance/store/bench.rs`. No `errors.rs` (no failure of its own, api.txt), one
`types.rs` only, `tables/types.rs` for `StorePoint` (every other public type is a value), no `use_case.rs` (no use
case), no `adapters/` (V66: the store implements a domain
contract in its own concept).

### 5j. Injection (PATTERN.md rule 3)

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `..` with
its old text.

- `impl ryo_table::StoreFactory for Stores` (`type Store = Store`): `worker(&self, ryo_table::WorkerShare) -> Store`
  replaces the inherent `worker(&self, ryo_scheduler::WorkerCount)`; the share is still the job's active workers
  (store S3, perf row 54), now in the table's word.
- `impl Clone for Stores`: two services hold the factory (execute's scan and project's cross-file); a clone shares the
  one run budget and its pools, never a second budget.
- The imports are `table` alone (section 9): the scheduler was imported for `WorkerCount` alone (decision 6 is no
  longer asked).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". USE CASES: none of its own, only the
point type
`StorePoint`. PORTS: everything public is the domain contract the store implements (`ryo_table::Tables`, `TableRead`,
`TableWrite`, `TableFill`, `ColumnRead`, `StoreFactory`), with the types an implementation names, and the injected
`ColumnPool`. FACTORIES: `Stores::new`, which the edge calls once and injects, and `ColumnPoolService::new`.

**Where each listing line comes from** (build 139 = 2a207464c; main = f4ae3bd802):

| Listing item | Build 139 or main source |
|---|---|
| `Stores<P, I>`, `StoreFactory::worker(WorkerShare)` | main's `FactsPort: Send + Sync` (`facts/interface.rs:12`) and `facts::factory::memory() -> impl FactsPort`; `FactsPort::worker(&self) -> Result<Box<dyn FactsWorker>, FactsError>` made concrete; the share is the job's active workers |
| `Store<P: ColumnPool, I>` and its share guard | main's `FactsWorker` (`facts/interface.rs:34`); the tip's thread-local `POOL`, `POOL_LIMIT` and the RAII share `PoolBudget` (finish.rs:155-184): the store holds `P::Share`, whose drop restores the thread's share (main's `FactsWorker::release` / `finished`) |
| `ColumnPool::{share, take, give}`, `PoolColumns`; `ColumnPoolService`, `PoolShare` | the tip's `PoolBudget::for_workers` (finish.rs:170-184), `with_rows` taking a table's columns in one borrow (finish.rs:231-235, `take_col` :192-207) and `release` giving them back in one borrow under the 1/16 cap and the share (finish.rs:258-274, recycle.rs:76-100); build 139's thread-local size-class pool, moved as it is (store decision 11) |
| `Tables::prepare`, `PreparedShape` | a clone of the step's shared `Shape`, as the tip's `(Names, Tys)` pair is `Rc`-shared with the step's schema, "never copied per table" (finish.rs:142); holds a fill's spare columns |
| `Tables::write` | the tip's `Table::with`, `Table::with_rows(.., n)` (columns from the pool by size class with the room the caller passes; 0 = unknown, the tip's `with`) |
| `Tables::write_retained` | the tip's `Table::retained(.., rows)`: exact room, not pooled, for the seven kinds of table build 139 makes so (finish.rs:218) |
| `Tables::write_filled`, `filled`, `WorkerFiller` | the tip's `fill_into` (packet.rs:226-241): the spare taken and cleared, the language's fill, the shape check refused (`TableError`); the file's `WordMap` handed at `filled` for the lent column's translation (decision 8) |
| `Tables::distinct` | the tip's `finish::distinct(t: Table) -> Table` and ksel_one's inline sort (select_kernel.rs:1138-1172); the same table back when no row repeats |
| `Tables::release`, `WorkerTable::drop` | `Table::release(&mut self)` and `recycle::recycle(Rc<Table>)`; a clone that is not the last only drops its count |
| `Tables::read`, `WorkerReader` (Copy) | the tip's `fact_view::Fact<'a> { Owned(&Table), Lent { rows, columns, kinds } }` (`fact_view::Fact::Owned(&Table)`, `Fact::Lent { .. }`) and `fact_view::Columns<'a>`, made opaque: one pointer to the table's inner (a `Copy` type cannot own a `OnceCell`, E0204); the impl repeats the trait's `where Self: 't` (E0195) |
| `WorkerReader::cell`, `kind`, `rows` | `fact_view::Fact::cell(self, column: usize, row: usize) -> u64`, `fact_view::Fact::ty(self, column: usize) -> Ty` and `Table.tys` (replacing `shape(&self) -> &Shape`), `fact_view::Fact::len(self) -> usize` and `Table.n` |
| `WorkerReader::column`, `WorkerColumn::at` | `fact_view::Columns::get(self, column: usize) -> Column<'a>` with `cached`; `fact_view::Column<'a> { Owned, Numbers, Nodes, Words }` (fact_view.rs:20), matched once per column; `fact_view::Column::at(self, row: usize) -> u64` |
| `WorkerTable<P, I>` (Clone shares) | the tip's `finish::Table { pub names, pub tys, pub cols, pub n }`, fields private behind one shared handle (the tip's `Rc<Table>` from `recycle::rc`), with the lent column cache (`ColumnCache`, packet.rs:80) and each column's index |
| `WorkerWriter::row`, `TableFill::column` | `Table::push_row(&mut self, row: &[u64])`, `Table::push_const_col(&mut self, x: u64, n: usize)`; the language's `values::rows::Table { pub kinds, pub cells, pub count }` and `FilledColumns` |
| `TableFill::take` | the tip's `Packet::spare` per relation (packet.rs:157, :231), kept across a worker's files |
| `Tables::pack`, `Tables::Packed`, `PackedTable` | build 139's `World::carry` (check_session/frontier.rs:304-405) into the tip's `population::Block` (`ColumnBlock<Vec<Words>>`) (M3) |
| `Tables::renumber` | build 139's `CarriedBlock::receive` (finish/population.rs:628-640) (M4) |
| `Tables::population`, `pieces`, `reach`, `WorkerPieces` | build 139's `Population` (finish/population.rs:341-560), resolved once per reader (M5); `pieces` is `find`'s piece choice and `reach` is `can_probe` (:468-527), so the moved kernels read each piece in hand (`contains_keys`, `neighbors`, `probe`, :536-567); a whole read is `full()` (:415-428) |
| `Tables::write_answers`, `Tables::Answers`, `AnswerRows`, `AnswerRowsWriter` | build 139's `Reported.rows` and its `Row.words` (finish/answer.rs:101-105, finish/answer/report.rs:5-9), each kept row written once as `typed` builds it (answer.rs:293-340); `typed`, `Layout` and `Words` are execute's (store decision 9) |
| `StorePoint`, `From<StorePoint> for PointName` | new: the crate's points; no `PointName(` outside the types line |
| `Stores::new(P, I)` | called once per run by the two edges (SDK `Linter::new`, the command line), which inject it at scan's and cross-file's `new`; the edges hand `InstrumentsOff` in the product and gate images, a real adapter in the measuring (`*_metered`) images |

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 4 room rows (`KeptRoom`) | `@f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/service_test.rs:27` and siblings | **restated** over the size-class pool's `give` (the tip's caps: a column past `POOL_CELLS / 16` or past the worker's share is dropped); `KeptRoom` itself is not carried (decision 3) |
| 7 pool rows (`KeptPool`, `Poolable`) | `@f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types/kept_pool/value_test.rs:39` and siblings | **restated** over the size-class pool: a released table's columns are taken by the next table of the same class; a column too big, or past the share, is freed; the pool keeps no more than its total |
| allocation: no growth with rows or the graph | `@f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19` | **restated** as the store's port contract test (`fixtures/contract.rs`, alone in its process with `dhat`): a steady file loop of `write`/`gather`/`release` allocates nothing after the first file. It is the gate of perf row 37; the operators sheet restates its own over `FileBuffers<S>` |
| the tree's 11 case rows, its index test, main's reading-allocation test | `node_table/service_test.rs:91`, `file_version.rs:132` (tip), `language/tests/allocation.rs:16` (main) | Made: `domain/tree`'s (its section 6) |
| a lent and an owned column answer the same cells | `X/finish/fact_view.rs:193` | the table sheet's contract case; the store runs it (filled `WorkerTable` against a computed one) |
| reserved cells are not file dictionary offsets | `X/finish/fact_view.rs:181` | the store's **only if** the translation of a language's words stays in the reader (decision 5); otherwise it goes with the words |
| the per-worker share (`Stores::worker`) | none on either side | **MISSING**: stores opened with two active workers each keep at most `total / 2`, with one active the whole; two stores nested on one thread restore LIFO; dropping a store restores the share |
| a fill reuses its shape's spare (`TableFill::take`) | tip `packet.rs:651` (`assert!(packet.spare.borrow().contains_key(&id))`) | **restated** if decision 4 (i) is taken: a second file's fill of the same relation allocates no column |
| a reader is `Copy` and built per cell for free | none | **MISSING**: a compile-time `Copy` assertion (a `const` fn bound, no new crate) on `WorkerReader` and `WorkerColumn`, and the dhat allocation test reading a filled table by `cell` allocates nothing |
| facts contract: rows read back, the next file replaces the last, releasing keeps nothing | `@f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:294`, `:300`, `:312` | **restated** in the store's port contract test (`fixtures/contract.rs`, run by every store adapter, as main's `check(adapter)` was): a filled table reads back what was written; a released table's rows are gone; a new file's table does not see the last file's |
| facts contract: kept words wait in a bucket, proofs follow bytes across workers, packed words come back as kept, a worker finished alone holds what it kept, sources (6 rows) | `contract.rs:276`-`:324` (main) | **restated** against the packed sendable table of decision 4 (d) if it is taken; the frontier-proof half is the cache's and project's |
| facts adapters (memory 1, spill 2) and the fake (2) | main `facts/adapters/*/adapter_test.rs`, `fixtures/fake_test.rs` | memory: carried as the store's own test; spill and fake: with a spill adapter, if one is built (decision 3) |
| packing round trip | none on either side | **MISSING**: every packed form (`Constant`, `Sequence`, `Byte`, `Short`, `Int`, `Full`) reads back the exact word written, nulls included |
| a carried shape is told by its content | tip `X/finish/population.rs:681` (`a_declaration_is_told_by_its_content_not_by_the_room_it_was_in`) | **carried** with the packed form (decision 4 (d)), as the project sheet proposes |
| `Stores` is `Send + Sync`; `Store`, `WorkerTable`, readers and writers are not `Send` | none | **MISSING**: a `compile_fail` doctest (precedent: `NodeTable`'s `compile_fail,E0603` at node_table/types.rs:16) |
| the layout cannot be reached | none | **MISSING**: a `compile_fail` doctest on a private field of `WorkerTable` |

**Hot data stays in the store (PATTERN.md section 8).** `column_into` left the table
contract (table api.txt). The lent column's one-pass translation (`extend_into`, `translated`, `ColumnCache`) is the
store's own
code, read through `WorkerColumn::at`. The store proves the rule two ways:

- **The table's NOCOPY contract cases** (table sheet 6e), run over `Stores` in `tests/allocations.rs`. That binary
  declares
  `dhat` as its global allocator (ledger L2) and holds one `#[test]`. It covers the cases where a read allocates
  nothing, a clone
  shares, a fill reuses its spare, and set calls allocate per set.
  `tests/translation.rs` and `tests/crossings.rs` are binaries of their own, one `#[test]` each, so no test counts
  another's allocations.
- **No `crossings` feature.** The crate has no cargo feature. Its crossing test (`tests/crossings.rs`) counts through
  `RecordingInstruments` over the store's own points (`Stores::new(pool, RecordingInstruments::new())`), the same
  scripted
  sequence as the table fixture's `crossings_count_each_call_once`; the gate's symbol check (gate-nocopy.md G4) finds no
  `Crossings` symbol in a release image.

| Case | What it asserts | Fate |
|---|---|---|
| `store_runs_the_nocopy_contract_cases` | the six cases of table 6e over `Stores` and a filled and a computed `WorkerTable` | **new** |
| `crossings_on_the_real_store_match_the_fixture` | the same scripted sequence as table 6e `crossings_count_each_call_once`, on `Store` built with `RecordingInstruments`: equal counts | **new** |
| `a_lent_column_is_translated_once_inside_the_store` | `column` then `at` on every row of a lent column, twice: the translation runs at most once per column, and the reads allocate nothing after it | **new** (gain 39's mechanism, now behind the cursor) |

Tests a work order copies into `tests.tsv`:

```tsv
-	-	store_runs_the_nocopy_contract_cases	crates/outbound/idiomatic-sh-ryo-store/tests/allocations.rs	new
-	-	crossings_on_the_real_store_match_the_fixture	crates/outbound/idiomatic-sh-ryo-store/tests/crossings.rs	new
-	-	a_lent_column_is_translated_once_inside_the_store	crates/outbound/idiomatic-sh-ryo-store/tests/translation.rs	new
```

## 7. Perf gains it carries

Every row of `perf-gains.tsv` whose crate column names `outbound/store`: rows 9, 13, 18, 22, 23, 25, 32, 37, 54 (all
live but
13, parked), and row 39, which mechanisms.md M13 gives the store; row 33, the tree writer, is `domain/tree`'s.
row 39 is the store's by M13

| Row | Gain (measured, from the tsv) | What of it is here | What in the draft keeps it |
|---|---|---|---|
| 9 | keep switch, parked parse cache and retention eviction removed: ryo check engine CPU 19.00 -> 16.61 s, peak 1,747.6 -> 1,478.5 MiB | the memory budget entering only at the worker's store, never as a driver flag | `StoreFactory::worker(WorkerShare)` on `Stores` (the share per job, as `PoolBudget::for_workers`); no keep switch on any line. row added |
| 18 | typed admission and packed answer rows: peak 1,845.1 -> 1,510.0 MiB, retained answer rows 329,091,157 -> 58,324,039 bytes | the packing: `population::Words::pack` (constant, sequence, byte, short, int widths), the blocks that carry a file's tables out, and the packed answer rows | `Tables::pack` (build 139's `World::carry`, M3) into `PackedTable`, `renumber` (M4), and `Tables::write_answers` into `AnswerRows` (build 139's `Reported.rows`, M1); each private inside, read in place through `TableRead`.  The admission and answer-layout half is execute's |
| 22 | columns and indexes set up once per file version: set-ups 557,238 -> 24,973 (-5.645 CPU-s) | one column's index, kept with the table; the tree's raw columns and indexes (`FileVersion`) | `rows_of`, `matching` and `find` build a column's `ryo_table::ColumnIndex` once and keep it in the table's shared inner (a `Copy` reader holds none), its buffers in the store's `IndexSpare`; the tree's start and end probes live inside `ryo_tree::FileTree` (one per file version, read by every program; decision 4 (j) taken); the line probe stays with execute's file version. Holds only if execute keeps one filled table per relation per file version and shares it by `Clone` (execute sheet). The symbol-test half is operators' and symbols' |
| 23 | shared project populations: 132.153 -> 120.127 CPU-s, peak 9,487.7 -> 1,874.2 MiB | the packed pieces read as one table with no copy, the whole form made only when an operator needs it | `Tables::population(&PreparedShape, &[&PackedTable]) -> WorkerTable` over build 139's `Population` (M5), a piece shared, never copied; a packed block's postings made once per store and shared by every population on it (L36); `pieces`, `reach` and `find` read a piece in hand. The subject restriction is project's, plan's and operators' |
| 25 | provider columns borrowed: start-up django 166.1 -> 77.6 ms; fastapi 0.97 -> 0.86 CPU-s | the filled columns read in place | the language fills the store's `WorkerWriter` (`TableFill`); `finish()` gives a `WorkerTable` read by `WorkerReader` with no copy. no copy since the column is handed by value; no allocation per column per file only with decision 4 (i) (`take` from the shape's spare, the tip's `Packet::spare`). The typed-plan binding half is programs' |
| 32 | row-id lists borrow the provider's index: cold-list django 2.144 -> 0.961 s | one column's index kept with the table, its rows handed out by key | `TableRead::rows_of` on `WorkerReader` borrows the key's rows from the index (`ryo_table::ColumnIndex`) built once per column on first ask and kept in the table's shared inner (L5). The filter compilation half is operators' and programs' |
| 37 | pools for columns, tables and per-file buffers: jemalloc -14 to -17%, second-half allocations -67 to -73% | the column pool by size class, its 32 MB total and 1/16 cap, the column-list and answer pools, the index buffers, the fill's spare columns | `release` (and drop) return to the worker's pools; `Store` is per worker and its tables are not `Send`, so a table goes back to the worker that made it; the pool's policy is private (decision 3). `write` takes the columns with the caller's room (the spike's guessed room cost +0.16 B on dagster); the shared `Clone` table keeps `recycle::rc`'s pool; the fill's spare needs decision 4 (i). The allocator stays the binaries' choice (`#[global_allocator]` in the command line, the benchmark crate, Tastemaker's command line and the lint images); per-file buffers are operators' `FileBuffers` |
| 54 | per-worker budget `PoolBudget::for_workers`: ten workers, peak down 7 to 10% (fastapi 997 -> 933 MiB, dagster 3,140 -> 2,829; the one-worker 1,257.5 -> 480.1 MiB is row 7's) | the share of the pool per active worker | `StoreFactory::worker(WorkerShare)` on `Stores`, given by execute's `ScanWorkers::open` in each job the workers active in it (`count.min(jobs.len())`, as the tip's `shards.len()`; mechanisms.md M22).  The first draft's once-per-run count lost the larger share of small requests |
| 39 | text cells to symbol ids through a word cache: django 16.29 -> 13.93 CPU-s, `native_get` 229.2 M -> 12.5 M calls | the lent column's one-pass translation through the word cache (mechanisms.md M13, decision 5) | `WorkerColumn::at` over the translated column, the cache in the filled table's inner (`fact_view.rs`); the file's word map comes in with `Tables::filled(.., &WordMap)` (decision 8) |

Room it must keep for gains not yet had: the many-workers prototype (row 13, parked) froze plan, constants and symbol
tables once; nothing of the store was shared there (pools stay per worker), so the draft needs nothing more for it.

**Which past changes would have landed inside this crate alone under the draft.** `712f78c3bd` and `7ba74b8bb1`
(size classes; the pool's room): pool policy only, inside the store. `e0d0dbb81b` (lists, answers, indexes reused):
the table and index parts inside the store; the per-file buffers part in operators. `2bb45169ab` (budget per worker):
inside the store once lint already passes the job's active `WorkerCount` (today it also touched `worker.rs`). The
packing of
`a28abaab18`: inside the store. **Would still cross:** `9ab067a702` (row 25) needs the language's
fill and the programs' binding; row 22's symbol half is operators' and symbols'; row 39's word translation crosses
store, symbols and execute: decision 8 gives the map one way in (`filled`), and decision 5 keeps the translation
here.

## 8. Benchmarks that cover it

| Benchmark | What it calls in this crate's code today | After the draft |
|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` (`executor/benches/lint_image`) and `tm`: the Python Ruff, TypeScript Oxlint and Rust Clippy runs and the Tastemaker check, with their case suites and parity | everything here runs on every file (pools, tables, readers, the tree); they name nothing of it: they call the SDK (`idiomatic-sh-ryo-sdk`, feature `bench-hooks`) | unchanged in what they measure; the SDK composes the store (`Stores::new` once; each worker's store through execute's `ScanWorkers::open`, `StoreFactory::worker`) . They are the measure of "not lost": peak memory (rows 18, 37, 54) and CPU (rows 22, 25, 33, 37) against the kept build-139 images |
| the `benchmark` crate (`tools/benchmark` after the move) and `benchmark-collector` | no store name (`git grep` for `finish::Table`, `PoolBudget`, `recycle::`, `NodeTable`, `node_table::` finds none) | unchanged |
| python `fillers` (`crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs`; per relation `ns-per-element`, `growth-percent`; **no Asymptote lock holds them** and no build target compiles the bench at the tip, benchmarks sheet G11; the lock to add: register it as a `[[bench]]` of the python crate and seed its measures in the `bench` operation's lock, `crates/ryo/.asymptote/operations/`, as benchmarks decision 5 asks before the build) | `NodeTable::default()`, `FilledColumns::default()`, `node_table::element_count` through the SDK's `ryo::languages` re-export (bench.rs:13, :54, :57, :79) | `ryo_tree::FileTree::default()`, a `TableFill` of ryo_table's fixture `CountingStore` (the contract's own fixture store, not a concrete store) as the fill sink and `TreeRead::element_count` (languages/moves.tsv:322): the same measure, and no store: a library crate names no concrete store, not even as a dev-dependency (PATTERN.md section 7) ; no-cell-copies applies to fixtures and tests too (owner: "No, no exception"): was a collecting `TableFill`, a fixture holding the filled columns' cells |
| operators `kernels`, `graphs` (main only; to be restored by the operators sheet) | build row tables directly (`ryo_values::domain::rows::types::Table`) | name no store: they build their inputs through the table's reference store (`ryo_table` `fixtures`), as main's built plain row tables; the real layout is timed by the store's own bench (below) and the lint images  |
| the facts bench (main only: `execution_runtime/benches/performance/facts/bench.rs`, `read_keep_and_finish`, 113 lines) | main's store adapters back to back (memory, spill in a directory, spill in the temporary one): two workers fill a few files, keep words, finish | gone at the tip (`861c7de10e`). **Restored** as the store's bench: two workers fill, read, release and pack a few files' tables through `Stores`/`Store`; with a spill adapter (decision 3) it again takes the fastest by measurement. It times the store alone, which nothing at the tip does |

Stderr keys and tracing events (checklist G2): the store's code at build 139 writes none (`eprintln`, `tracing::` and
the log
macros: 0 in `finish.rs`, `finish/recycle.rs`, `finish/population.rs`, `finish/fact_view.rs`, `finish/answer.rs`); the
gate reads
this crate only through G1's per-crate split, which places instructions by source file through the work orders' map
(`checks/crate-map-from-moves.py`), so nothing here must be kept. stated

## 9. Checks

IMPORTS: table, measure
IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments`
(each crate's spec.md section 9; PATTERN.md section 9)
CROSSED: per cell
(`scheduler` goes: `Stores::worker` takes the table's `WorkerShare` (it implements `ryo_table::StoreFactory`), so
decision 6 (the same-layer import) is no longer asked. No `symbols`: decision 5, Made.)

- **Directions.** outbound imports domain: `table` and `measure` (the injected kit; J3, D5: was "`table` alone", stale
  since the IMPORTS line above) (the traits it implements, their types, and `WorkerShare`, the
  table's word for the count the share divides by). removed it, as IMPORTS above says Not `language`: the language
  fills through the
  table listing's `TableFill`. Not `relations` and not `tree` (Made): the tree is `domain/tree`'s, and
  relations was imported only for the tree's words. Outside crates:
  `rustc-hash` (the index's map, as today); nothing else.
- **No layout word in a signature.** None: the concrete types are opaque, every field private; no slice of words,
  `Vec<Vec<_>>`, `Rc` or pool appears.
- **How often it is crossed.** `Stores::new` once per run, `Stores::worker` once per job; `prepare` once per step per
  worker; `write`, `finish`, `release`, `distinct`, `gather`, `append`, `column` once per step's table `column_into`
  dropped, mechanisms.md M6
  (per set; `column` once per column); `matching` once per probe key, as `native_probe` is today; `read` may be
  called per cell and builds nothing (a `Copy` pointer, spike F8); `cell` and `ColumnRead::at` **per cell**, as today's
  `Fact::cell` and `Column::at` are; `TableFill::column` (and `take`, decision 4 (i)) once per filled column. Every
  caller is generic over the store's type (`S: Tables`), so each per-cell call is a static,
  inlinable call across the crate under the release profile (`lto = "fat"`, `codegen-units = 1`), never `dyn`. The
  spike measures exactly this cost; D1 is the fix if it is too high. The language's fill sink is the one place the
  plan allows `dyn` (`TableFill`), crossed once per column of a fill (its `row` was dropped after the contract review,
  so no `dyn` call per row).
- **Generics, not `dyn`.** No `dyn` in the listing. Not `Send`: by design (a table is released on its worker, a store
  restores its share on its thread); a caller that bounds `S: Send` cannot hold it (lint and project).
- **Review criteria.** 1 (a pool or layout change touches this crate only: today it touches `finish.rs`, `recycle.rs`
  and 35 files reading `.cols`); 2 (one table type, one reader for computed and filled tables, one fill sink instead
  of `FilledColumns` beside `Table`); 3 (opaque types, private fields); 6 (one definition of a table and of a column's
  index); 19 (no trait of its own; 10 caller-named items).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

**1. Is the tree of a file the store's?**
Example: `NodeTable` lives in the language contract (`node_table/types.rs:31`), but the executor reads its raw columns
(`FileVersion { kind: &[u16], start, end, parent, field }`, file_version.rs:13-17) and builds indexes over them
(`by_start`, `by_end`, `by_line`). The first pick here was A (the tree moves into the store as `FileTree`), once its
words had a domain home; the system review gave them one (the table listing's tree half) and the owner then split
that half out ("just make the split now").
**Made (owner: make it now): neither the store nor the language: the tree is `domain/tree`**, which holds the
contract, the words and the one concrete tree (`FileTree`, `FileTreeWriter`, `KindSet`). Why: the tree has one layout,
no pool and no second adapter, so nothing about it is a store choice; in domain, the walkers, the screen, operators and
execute reach it without importing an outbound crate. What we get: this listing loses its tree section (52 lines); the
language no longer imports the store; the store no longer imports relations; opening a tree is
`ryo_tree::FileTree::writer` (decision 4 (c) closed); the start/end probes live in `FileTree` (decision 4 (j) taken).

**2. `MemoryPort` is not the store's.**
Example: `pub trait MemoryPort: Send + Sync {`  `@2a207464c:crates/ryo/crates/core/src/outbound/memory/interface.rs:7`
answers "how much memory may the run use" and "how much does the process hold"; at the tip its only caller is the
SDK's `query run` (rows.rs:33), checking the process before and after a request. The pool's limit is a constant
(`POOL_CELLS`) shared among workers, not read from it.
Why: the plan's first draft and the plan list it as store code; the architecture review (B10) and the workshop log (row
11, `CRATES-AND-CONTRACTS.md` line 34) place it in the lint use case.
What we get: the store owns one thing; the memory probe stays a port of the crate that enforces the process budget.
**My pick:** `MemoryPort` goes to inbound/lint as its own outbound port (with its sysinfo adapter); the lint listing
already carries it (the contract review section C, lint api.txt:29). Nothing of it in this listing.
   Accepted (owner: accept all picks for now): `lint` measures process memory (`MemoryPort`), not the store.

**3. Where the pools live, what `release` means, and the spill adapter.**
Example: the tip keeps them thread-local (`static POOL`, finish.rs:159) and returns columns on `Drop for Table`;
main kept them in the worker's buffers (`FileBuffers.pool: KeptPool<Table>`) and gave them back explicitly, and had a
second store adapter that spilled to a directory (`facts::factory::spill`, chosen by the SDK's `Spill::Kept(path)`).
Why: thread-local pools are the measured policy (row 37) and need no handle in any call; pools inside the `Store`
value are explicit but make every table either carry a handle back (a pointer per table) or be released by hand.
What we get with thread-local inside the store: no change to the measured code; the `Store` value is the share
(today's `PoolBudget`); callers may call `release` or drop, and the contract test pins both. A later move to pools in
the value lands inside this crate only, since callers already go through `release`.
"a later move lands inside this crate only" holds only if each table and writer carries a handle to its
pool, because `Tables::Writer` has no lifetime and cannot borrow the `Store`; the move would add a pointer per table.
**My pick, made (owner: make it now):** thread-local inside the store; `Store` made on the job's thread by
`Stores::worker(WorkerShare)`; main's `KeptRoom` and `Poolable` are not carried: build 139's size-class pool
replaced them and calls neither (finish.rs:192-207, :258-275). No spill adapter is built (no bar asks for it; the tip
holds carried rows in memory); the port contract test takes the adapter as a parameter (`check(adapter)`, as
main's), so a second adapter needs no new test.

**4. What the table listing carries for the store to keep its gains** (lines on the table sheet; none is in this
listing).
Each line and the code it keeps: (a) **D1** column cursor: `fact_view::Column::at` (fact_view.rs:30) is today's cursor.
(b) **D2** prepared shape: finish.rs:142 "never copied per table", with the room hint the tip passes to
`with_rows(.., n)` and the pooled/plain choice (`retained`), so `write(&Prepared, RowCount)`. (c) **open and close a
tree**: the tree is domain/tree's and
opens with the inherent `ryo_tree::FileTree::writer`, so `Tables` carries no tree line. (d) **a sendable packed table**
(`type Packed: Send + Sync`, `pack`, a reader over it): row 18's packed blocks and project's shared populations
(`WorkerBlock = ColumnBlock<Arc<[Words]>>`, population.rs:169), since a `WorkerTable` never leaves its worker.
(e) **`Tables::Table: Clone` as a shared handle**: callers hold `Rc<Table>` today and the store recycles that allocation
(`recycle::rc`, recycle.rs:104). (f) **the width of `RowNumber`**: the store's row lists and indexes are `u32`
(`Index.rows: Vec<u32>`), so `RowNumber(pub u32)`. (g) **a per-worker maker**: the table's `StoreFactory`
(`worker(&self, WorkerShare) -> Self::Store`), which `Stores` implements and the edge injects at `new` (main's
`FactsPort::worker`, interface.rs:18, as a generic). (h) **`TableFill::column` taking the column by value**: today's
`FilledColumn(pub Vec<CellWord>)` is lent without a copy (row 25). (i)
**`TableFill::take(&mut self) -> Vec<CellWord>`**,
the next column of this shape's spare, cleared, room kept: the tip's `Packet::spare` per relation (packet.rs:157, :231);
without it (h) trades the copy for an allocation per filled column per file. (j) **`TreeRead::starting_at` /
`ending_at(&self, Offset) -> &[Position]`**: the tip's `FileVersion.by_start`/`by_end` probes (`native_probe`,
finish.rs:1060), built once per file version, on `ryo_tree::TreeRead`; the probe by line stays execute's.
Why: each is a live property of the tip, or of main's designed port, that the table contract must express.
What we get: the store's gains keep their mechanism behind the port. Every item (a)-(j) has its line or its reason.

**5. Who translates a language's words into the run's.**
Example: a filled column holds the file's words, and the reader translates them on read
(`Words(&'a [CellWord], &'a [u32], &'a rustc_hash::FxHashMap<u32,u32>, u32),`
`@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:25`), with a cache once a column is read often
(`cached`, fact_view.rs:133); node words drop a file part (`value as u32`, fact_view.rs:36).
**Made:** the store keeps build 139's translation (owner: "take what we already learned and just put it into a sensible
architecture"; mechanisms.md M13): a lent Symbol column is translated into the run's numbers once per column through the
word cache (`fact_view.rs`; the maps made at `packet.rs:85-86`, `:104-120`, `:277`; perf row 39), and the language
keeps its `FileWords`. The map reaches the store through `filled` (decision 8), so the store imports neither `symbols`
nor `scheduler`.

**6. The store and the scheduler's `WorkerCount`.**
Example: the share the pool divides by is the workers active in a job (perf row 54). **Settled:** `Stores::worker` takes
the table's `WorkerShare` (it implements `ryo_table::StoreFactory`), so the store imports `table` and `measure` only
and no
same-layer import is needed.

**7. Every table line rests on the speed measurement.** Measured at the gate: **instructions in this crate no more than
+0.2% on fastapi and dagster against build 139** (variant C ran: -0.068% / -0.294%, inside its noise bound), with `pack`
(build 139's `World::carry`), `renumber` and `answers` inside the same image (mechanisms.md M3, M4); no `lend`, and no
`column_into` (M6 removed: the keyed antijoin's keys are read by cursor).

**8. How a file's word map reaches the store's translation** (checklist F1, K2).
Example: decision 5 keeps build 139's translation here: a lent Symbol column is read through the word cache once
per column, `Words(&'a [CellWord], &'a [u32], &'a rustc_hash::FxHashMap<u32,u32>, u32),`
`@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:25` (the cells; the file's words as run words, base
then own, snapshot per relation bound; the run's reserved words; the absent word), the snapshot made by the packet at
bind, after the fill (`reader_run/packet.rs:104-120`, `:277`). No listing
line hands
those maps to the store: `TableFill` has `take` and `column`, `Tables::write` a shape and a room. The symbols listing
says the
column's caller translates; the language listing and this sheet say the store does.
Why: without a way in, `tests/translation.rs` and perf row 39 (django 16.29 -> 13.93 CPU-s) have nothing to hold, and a
builder
would invent the call.
What we get with the pick: build 139's mechanism moved whole: the cache and its one-pass translation stay behind the
cursor
(`WorkerColumn::at`), nothing is copied out, execute makes the map where the packet makes it today.
**My pick:** the store translates; execute hands it the file's map once per file through one table-listing call, e.g.
`Tables::write_filled(&mut self, &Self::Prepared, ryo_table::RowCount, &ryo_table::WordMap) -> Self::Writer`, with
`WordMap` an
opaque table value made by execute from the file's `Dictionary` and the worker's. Needs table, execute and symbols
(the contract review).
   Accepted (owner: "sure whatever those look fine"), and made concrete by table decision 10: the store translates, as
   `fact_view` does today. Execute builds the run's `ryo_table::WordMap` (base words and `ReservedWords`, as
   packet.rs:104-120 and reader.rs:30-49), clones it per file, adds own words as the fills add them, and hands it when
   each fill ends through `Tables::filled(&mut self, Self::Filler, &WordMap) -> Result<Self::Table, TableError>`; the
   store reads it with `WordMap::run_word`. Answer rows are typed by execute and decoded by lint (store decision 9).

9. **Who types and decodes answer rows.** Example: `typed` (answer.rs:293-340) reads the run's paths, texts and absent
   word; `decode` (answer.rs:142-164) reads the answer words. Why: the store may not import what they read. What we get:
   execute types each kept row (`typed`, `Layout`, its `AnswerWords`) and writes it once through `write_answers`; lint
   decodes through the `AnswerWords` each `RuleAnswer::Rows` carries. **Pick:** made.

10. **What `pack` is handed.** Example: `World::carry` (frontier.rs:304-405) packs each column in one pass with the
   file, the read columns and the symbol map. Why: the moved loop reads them per cell. What we get: the store runs the
   per-column loop (frontier.rs:324-406) handed the file, the read columns and project's `CarryNumbers`; no second pass
   and no copy. **Pick:** made.

11. **The pool contract.** Example: `PoolBudget::for_workers` sets the share and restores it on drop
   (finish.rs:172-184); `with_rows` takes a list and its columns in one borrow (:231-235); `release` gives them back in
   one (:263-274). Why: a second pool must see the share. What we get: `ColumnPool { Share, share, list, take, give }`
   with build 139's calls, borrows, keeps and allocations; hit or miss is not reported. **Pick:** made.

12. **Where the pool bound sits.** Example: `impl Drop for Table` releases into the pool (finish.rs:209-215). Why: a
   `Drop` impl's bounds must be the struct's (rustc E0367). What we get: `P: ColumnPool` on `Store`, `WorkerTable` and
   `WorkerReader`; PATTERN.md 6.7's rule against struct bounds is for services, and these are values. **Pick:** made.

13. **How a packed table's shape crosses.** Example: `CarriedSchemas` interns each block's names and kinds by content
   (population.rs:579-626) because they sit behind `Rc`. Why: the table's `Shape` is shared behind `Arc` and is `Send +
   Sync` (table decision 8). What we get: `PackedTable` holds the step's `Shape`; nothing to intern; shapes are compared
   by content. **Pick:** made.

14. **How a population is read.** Example: the kernels read each piece in hand through `find`, `contains_keys`,
   `neighbors` and `probe` (population.rs:490-567); a block keeps its postings, made on the first probe
   (population.rs:164, :306-314), and the closed path keeps one block per packed block per shard (`local_blocks`,
   closed_workers.rs:268, :286); `make_` reads `full()` (finish.rs:1724-1727); the select kernel reads
   `matching_rows` only for a column that names its file and otherwise indexes `full()` (select_kernel.rs:918-944).
   Why: build 139's piece-in-hand read, moved as it is (ledger L5, L36). What we get: `pieces` and `reach` hand the
   key's file's pieces (the key not the absent word) or every piece; each piece reads through the store's piece block,
   whose postings are made once and shared by every population on the store; `contains_keys` stops at the first hit
   through `find`; `cell`, `column` and `at` read `full()`, made once; `matching` is `matching_rows` when `reach` is
   `FilePieces`, else `full()`'s kept index, which `rows_of` borrows. **Pick:** made.

15. **Who refuses.** Example: a fill of the wrong column count or of unequal lengths is refused (packet.rs:234-240); a
   carried input whose schema differs from the step's is refused (session.rs:77-80); pieces of two shapes or an
   address-space overflow are refused (population.rs:398-403). Why: build 139 refuses there; a population's rows are
   numbered in u32 already (`matching_rows`, population.rs:454), so the bound is the named `RowNumber`'s. What we get:
   `filled` and `population(&PreparedShape, ..)` refuse with `TableError` (`ShapesDiffer` against the step's shape,
   `TooManyRows`). **Pick:** made.

16. **Which columns a writer fills.** Example: `with_rows` takes the shape's columns at once (finish.rs:227-237);
   `copy` takes the source's and `push_const_col` one more per constant (finish.rs:239-256, :2074-2083); span-between
   and replace push a column they built (finish.rs:2263, :2299); a half-built table goes back to the pool when dropped
   (finish.rs:209-215). Why: one `write` serves both, so the pages must say which columns a fill writes. What we get:
   `write` takes the list and the shape's columns in one `list` and one `take`; `row`, `gather` and `append` fill the
   first columns; `TableFill::take` hands out the next taken column and `TableWrite::column(Vec)` moves a whole column
   in, its displaced column given back with the table; `WorkerWriter<P: ColumnPool, I>` gives its columns back when
   dropped unfinished. The same pops as build 139 and no added allocation. **Pick:** made (a reading of the code).

17. **Build 139's stored block form.** Example: `Words::Stored`, `StoredWords`, `StoredValues`, `BlockBytes`,
   `FixedColumn` (population.rs:47-102, :199-203, :239-284) are made only by check_session/stored_block.rs:199, which
   application/project/moves.tsv:82 leaves behind. Why: nothing in the new tree makes a stored block, and the form holds
   a `dyn` and unwraps. What we get: `Words` keeps Constant, Sequence, Byte, Short, Int and Full. **Pick:** made (a
   reading of the code).

18. **A packed table's and answer rows' keyed reads.** Example: build 139 probed only worker-side blocks, through a
   `RefCell` (population.rs:164). Why: `PackedTable` and `AnswerRows` are `Send + Sync` and implement `TableRead`, so
   `rows_of`, `matching` and `find` need a body. What we get: a column's index is built on the first ask into a
   `OnceLock` per column with its own `IndexSpare`; kernels read a population's pieces through `WorkerReader`, not
   these. **Pick:** made (structure).

## 11. Not checked

- The spike: not run (the table spike absent). Every `impl ryo_table::*` line is UNPROVEN; whether per-cell
  `cell` through the reader costs more than +0.2% instructions is exactly its question.
- Whether pools inside the `Store` value (decision 3's alternative) cost anything against the thread-local pools: not
  measured.
- The row-count hint: taken (`write(&PreparedShape, RowCount)`, ); the five `retained` sites outside the
  store (frontier, contribution, demand, subject_scope, packet) now take pooled columns: not measured. mechanisms.md
  M47 keeps them unpooled through `write_retained`.
- `TableFill::take` (decision 4 (i)) and the spare per `PreparedShape`: drafted from `Packet::spare`, not measured; the
  python `fillers` bench's `growth-percent` is the measure once its lock exists.
- Lint's opener calling `Stores::worker` with the job's active count: lint's listing still has `Fn() -> S` and
  `S: Send`; the conflict is named in the adversarial review, not resolved on lint's sheet. resolved by lint's listing
  has no `Fn() -> S` and no `S: Send` (`grep`), the edge hands `Stores` (the table's `StoreFactory`, store
  api.txt:51-53) to each service at `new`, and execute opens each worker's store with its share,
  `ScanWorkers::open(.., WorkerShare)` (execute api.txt:49, :116), build 139's `PoolBudget::for_workers(shards.len())`
  per shard (mechanisms.md M22).
- `matching` versus the tip's index callers: I counted 18 lines naming `Index::build`, `table_index` or
  `fact_list` but did not read each to see how many key on one column (which `matching` serves) and how many on
  several (operators' scratch). read: of the 17 call lines (outside the definitions), 14 key on one column:
  `fact_list(i, c)` 9 (`@2a207464c:crates/ryo/crates/executor/src/finish.rs:1091`, :3543, :3561, :3568,
  `finish/cold_pred.rs:324`, `finish/view_entry.rs:72`, `finish/view_probe.rs:191`, and inside it :1026, :1028),
  `Index::build` over one fact column 2 (:1064, :1074), `table_index(.., &[col])` 1 (:4037), `index_of`'s one-column
  arm (:3931): `matching` serves them; 3 key on several columns, the select kernel's equijoin over `tab_cols` with
  `key_of` (`finish.rs:2860`, `finish/select_kernel.rs:943`, `index_of` :3933): operators' scratch.
- The tree's open items (the `node_table` functions, main's `Elements`) are `domain/tree`'s (its section
  11); every one of the 42 functions has a fate there.
- The 160 public items at the tip are a count over the line ranges chosen in section 3 (`finish.rs:100-292` and
  `:3784-3990`, `population.rs:36-370`, `fact_view.rs:1-175`, `file_version.rs:1-129`); a different cut gives a
  different number. Struct fields were not counted.
- The python `fillers` bench's other users of `NodeTable` (`ryo_python::fixtures`) and the go provider bench were not
  read. read at 2a207464c: the fillers bench makes a `NodeTable::default()` per walk and reads `element_count`
  (`languages/python/benchmarks/provider/performance/fillers/bench.rs:54-152`); `ryo_python::fixtures` builds one in
  `projects.rs:182` (`notes_of`), `syntax_files.rs` (`node_count`, `parent_of`, `subtree_end_of`) and `table_laws.rs`
  (`node_count` and the node laws): each is `ryo_tree::FileTree` and `TreeRead` after the split (mechanisms.md M43),
  none a store call; the go provider bench names no `NodeTable`.
- Whether `retained` (unpooled columns) is used only for tables that outlive the file: inferred from the 7 call
  sites' files, not read. read: six outlive the file (the frontier carry
  `@2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:129`, `Population::full` and `probe`
  `finish/population.rs:418`, :561, contribution's gather `finish/session/contribution.rs:368`, demand's edges
  `finish/session/demand.rs:527`, subject scope's restrict on the carried rows `finish/subject_scope.rs:170`), and one
  is per file: the packet's transposed fill handed to the run (`reader_run/packet.rs:572`). All seven keep build 139's
  plain columns through `write_retained` (mechanisms.md M47).
- Main's allocation tests outside operators and language (core, `execution_runtime`, the nine languages): counted, not
  read; whether any of them judged the pool. read: `core/tests/allocation.rs` (big blocks bounded by workers and rules;
  inbound/lint/tests.tsv:117-118), `execution_runtime/tests/allocation/main.rs` (a stored population read copies no
  words; it had no row, now restated in tests.tsv against `Population`), and the nine languages' `tests/allocation.rs`
  (a read allocates as the parser does; languages/tests.tsv); none names a pool (`grep -ci 'pool|recycl'`: 0 in each,
  f4ae3bd802), so none judged it.
- No build was run; no `tm check` on a skeleton of this listing. `check-quotes.py`, `check-graph.py` and
  `check-types.py` were run over the folder for this revision; `check-types.py` now skips `# NO LONGER PUBLIC`
  sections, so the tip's `finish::Table` and `PoolBudget` listed there by both this sheet and the table sheet are no
  longer reported. The pool items (`POOL_CELLS`, `CLASSES`, `take_col`, `PoolBudget`) are this crate's to retire.
- Main's facts port: its 9 contract rows were read by name only, its adapters' bodies and the `ColumnsMut` /
  `ColumnsView` it hands out were not read; how the spill adapter decides what to spill was not read; whether
  anything at the tip replaced its `keep`/`finished` other than `World` and `population.rs` was not checked. read
  at f4ae3bd802: the facts port has eight calls (`worker`, `finish`, `columns_mut`, `rows`, `keep`, `release`, `finished`,
  `kept`/`sources`, `execution_runtime/src/outbound/facts/interface.rs:18-88`; ledger rows 12, 34, 74 give its traits'
  fates); the spill adapter writes what a worker keeps for the cross-file finish to an unlinked `.ryo_spill` file,
  flushing at 1 MiB, and reads a bucket back when asked (`adapters/spill/adapter.rs`, `constants.rs`). At build 139
  nothing else replaced `keep`/`finished`: `World::carry`, `transfer`/`receive` and `population.rs` are the whole
  mechanism (mechanisms.md M3-M5), and there is no spill (`git grep -i spill` over `crates/ryo/crates`: one doc word in
  the SDK).
- Main's facts bench was read for its doc and its one `#[divan::bench]`; its figures were not looked up.
- Build 133 was not read for this crate (nothing of the store existed there that is on neither side, as far as the
  inputs say). read: build 133 carries build 139's store code: `finish/population.rs` (710 lines), `fact_view.rs` (214)
  and `recycle.rs` (133) have the same lengths at f0219b3b3 and 2a207464c and differ by two lines (a refusal's type);
  `finish.rs` is 4,468 against 4,388. So nothing of the store is at 133 alone.

## Reconciled with the other crates

What the other crates' sheets need from this one, as it stands in api.txt:

- `renumber` takes `ryo_table::FileRenumbering`, `WordRenumbering` (item 1). moves.tsv claims answer.rs 101-105
  (`answer_rows/value.rs`; 1-58 and 268-340 are execute's, 107-198 and 232-260 lint's) and population.rs 374-571
  (`population/value.rs`), 572-673
  (`carried_block/value.rs`); execute's, symbols' and project's rows cite them (item 3). tests.tsv runs the table's
  `store_factory/fixtures/contract.rs` cases over `Stores` (table's item 1). perf-gains.tsv row 9 names
  `StoreFactory::worker(WorkerShare)`. Section 5's `lend` lines are the record (M4). DECIDED (owner: "sure whatever
  those look fine"; was WAITING) 13.8 (the word map).

## Profiling

The spec is spec.md section 9; PATTERN.md section 9. Takes the measuring adapter: `Stores::new` (api.txt).
Points: one `StorePoint` enum on the listing with `From<StorePoint> for PointName`:

- `store.factory.worker` (`FactoryWorker`)
- `store.tables.prepare` (`TablesPrepare`)
- `store.tables.write` (`TablesWrite`)
- `store.tables.write_retained` (`TablesWriteRetained`)
- `store.tables.write_filled` (`TablesWriteFilled`)
- `store.tables.distinct` (`TablesDistinct`)
- `store.tables.release` (`TablesRelease`)
- `store.tables.pack` (`TablesPack`)
- `store.tables.renumber` (`TablesRenumber`)
- `store.tables.population` (`TablesPopulation`)
- `store.tables.answers` (`TablesAnswers`)
- `store.reader.translate` (`ReaderTranslate`)
- `store.reader.index` (`ReaderIndex`)
- `store.population.postings` (`PopulationPostings`)
- `store.population.full` (`PopulationFull`)
- `store.writer.column` (`WriterColumn`)
- `store.writer.gather` (`WriterGather`)
- `store.writer.append` (`WriterAppend`)
- `store.writer.finish` (`WriterFinish`)
- `store.fill.take` (`FillTake`)
- `store.fill.column` (`FillColumn`)
- `store.pool.take` (`PoolTake`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- `WordMap::run_word` (a filled Symbol cell's word): none: per-cell
- `Tables::read` (`WorkerReader`, a pointer copy): none: per-cell
- `WorkerReader::cell`: none: per-cell
- `WorkerColumn::at`: none: per-cell
- `WorkerReader::kind`, `WorkerReader::rows`: none: per-cell
- `WorkerReader::column` (the cursor, matched once per column): none: per-cell
- `WorkerReader::matching`, `rows_of`, `find` (`Index::get`, `ColumnBlock::find`): none: per-row
- `WorkerWriter::row` (`Table::push_row`): none: per-row

Swappable parts injected through `new`: swap the store as a whole (columnar, packed, another pool policy).

The column pool is injected through `new`: `Stores::new(P, I)` with `P: ColumnPool` (`share`, `list`, `take`, `give`;
`src/domain/column_pool/`), build 139's thread-local size-class pool `ColumnPoolService` its one implementation, moved
as it is; `ColumnPoolService` itself carries no point: the store measures its `take` at `store.pool.take` (per table's
columns taken) and its `give` inside `store.tables.release`. N52 (PATTERN.md section 9 rule 5 names a pool)
