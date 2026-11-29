# outbound/store
STATUS: drafted (28 Nov 2026; reviewed, not agreed). Every line that names a table type is UNPROVEN until
`domain/table/spike.md` records a pass; variant B failed (+0.494% dagster against +0.200%) and variant C has not run.
Adversarial review (28 Nov): the store's impl restated against the table listing as revised after the spike (prepare, read on the table, write with room, distinct, a shared `Clone` table, `Copy` readers with the cache and index moved into the table), the pool's share taken per job from its active workers, the not-`Send` store's conflict with lint and project named, the fill's lost spare and the tree's precondition recorded (adversarial-review.md; changed lines say "ADV").
System review (28 Nov): decision 1's precondition is met (the tree's 11 words moved to the table listing's tree half, so the store imports no language type and the tree lines are unconditional), decision 4 (d) packed `Send` table, (i) `take` and (j) start/end probes are taken as the table listing's S1-S3, and `FileTree` is declared Send + Sync (section 5s; system-review.md).
Made 28 Nov (owner: make it now; decision 1, table decision 7, system review O1; bead ryo-fmx3.1.13.23.4.105): the tree is `domain/tree`, and the concrete tree (`FileTree`, `FileTreeWriter`, `KindSet`) is that crate's, not this one's. The store owns tables only; its tree section, its tree proofs and row 33 moved to `domain/tree/sheet.md`. IMPORTS: table, scheduler (relations was imported only for the tree's words).
Revised after review.md (28 Nov): the false "held by Asymptote" claim replaced by the lock to add (B9), the fill sink crosses once per column (the table listing dropped `TableFill::row`), `KindSet` and the structured tree writer added with the tree (B1), the stale `Tree` note and check notes fixed, and the outbound-to-outbound import of `scheduler` recorded for the owner as decision 6 (B10).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`. `X` below is `crates/ryo/crates/executor/src` at TIP.
Bead: ryo-fmx3.1.13.23.4.14.

## 1. Owns
The run's tables in memory. [changed: REVIEW 29 Nov: H1: was "The tables during a run: how their cells are laid out in
memory, and where that memory comes from and goes back to"]
(One thing: the layout of a table's cells and the pool its columns come from are one concern here, because the pool is a
pool of columns and only the layout knows what a column is. It does not own what a table means (domain/table), what is kept between runs (outbound/cache), or
how much memory the process may use (decision 2).)

## 2. On main (f4ae3bd802)
**There is no crate called store on main.** The owner decided on 27 Nov that "THE STORE provides the tables during a
run" (`build/ports/stage2/CRATES-AND-CONTRACTS.md` line 109). On main the concept is spread over five places, and one
of them is a designed store port:
- **The facts port**, `execution_runtime/src/outbound/facts` (2,908 lines with tests, 7 `#[test]`; 23 public items):
  each worker's own handle for the rows of the file it reads, and the cross-file finish where the workers' kept words
  meet. Two adapters (memory, and spill to a directory), one contract fixture every adapter runs, one divan bench.
  ```
  pub trait FactsPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:12
      fn worker(&self) -> Result<Box<dyn FactsWorker>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:18
  pub trait FactsWorker: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:34
      fn columns_mut(&mut self) -> Result<ColumnsMut<'_>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:41
      fn rows(&self, relation: Relation) -> Result<ColumnsView<'_>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:49
      fn keep(&self, bucket: Bucket, words: WordsToKeep<'_>) -> Result<(), FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:56
      fn release(&mut self) -> Result<(), FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:63
      fn finished(self: Box<Self>) -> Result<Box<dyn FactsFinish>, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:70
  pub trait FactsFinish: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:74
      fn kept(&self, bucket: Bucket) -> Result<super::types::KeptBucket, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:80
      fn sources(&self, bucket: Bucket) -> Result<super::types::KeptSources, FactsError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:88
  pub fn check(adapter: &dyn FactsPort) {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:336
  ```
  Its own doc says what the owner asked for: "a port is called once for a file, never for a row" (interface.rs:35-36).
  Its words are row-shaped and layout (`ColumnsMut`, `ColumnsView`), the thing the owner said "blew up the contracts".
  Composed by the SDK, which let the caller choose where it spills:
  `        Spill::Kept(path) => Arc::new(facts::factory::spill(path.clone())),`
  `@f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:112`. Callers: files naming it in core
  23, `execution_runtime` 28, `execution` 9, the command line 11, the SDK 2 (`git grep -l`).
- **The row table** `values::domain::rows::Table { kinds, cells: Vec<Value>, count }`: the table sheet's (section 2
  there); not repeated here.
- **The pool of tables and buffers**, inside operators: `operators/src/domain/kept_room` (521 lines with tests, 222
  without; 3 `#[test]` over 11 case rows; 0 public items, 19 `pub(crate)` items, 2 of them traits). Its two
  crate-internal contracts:
  ```
  pub(crate) trait KeptRoom {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:14
  pub(crate) trait Poolable: Default {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:79
  impl Poolable for Table {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:89
  pub(crate) struct KeptPool<T> {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types/kept_pool/value.rs:7
  pub(crate) const KEPT_ROOM: usize = 1 << 12;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:7
  pub(crate) const POOL_INDEXES: usize = 64;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:12
  pub(crate) const POOL_TABLES: usize = 256;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:15
  pub(crate) const POOL_TABLE_KINDS: usize = 64;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/constants.rs:18
  ```
  Implemented by `Vec`, `hashbrown::HashTable`, `VecDeque` (KeptRoom) and the row `Table` (Poolable). Held by the
  worker's buffers: `    pub(crate) pool: KeptPool<ryo_values::domain::rows::types::Table>,`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:45`, and the index
  pools `pub(crate) struct IndexPools {`
  `@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/shared_index/value.rs:15`. Callers: 20 files
  of operators name `kept_room`, `KeptPool`, `Poolable` or `KeptRoom` (by `git grep -l`); no other crate.
- **The tree of one file**: `language/src/domain/elements` (1,088 lines with tests, 2 `#[test]`):
  `pub struct Elements {`  `@f4ae3bd802:crates/ryo/crates/language/src/domain/elements/types.rs:114` ("its syntax tree
  in pre-order, column by column, 28 bytes for each element"). Decision 1: the tree is `domain/tree`'s (Made 28 Nov).
- **A memory probe** `MemoryPort` (core, 412 lines with tests, 5 `#[test]`), which the plan's Appendix A 3.12 and
  section 8.2 list as store code: `pub trait MemoryPort: Send + Sync {`
  `@f4ae3bd802:crates/ryo/crates/core/src/outbound/memory/interface.rs:7`, two methods (`budget`, `resident_bytes`).
  On main it is called by core's file analysis, cross-file phase and storing services and composed by the command
  line: `    let memory: Arc<dyn MemoryPort> = Arc::new(memory::factory::sysinfo(budget));`
  `@f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:62`. It measures the process, not a table
  (decision 2).

Proof on main: the facts contract fixture's 9 case rows, run against both adapters (plus 3 adapter tests and 2 on its
fake), for example
```
        name: CaseName("appended_rows_are_read_back"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:294
        name: CaseName("the_next_file_replaces_the_rows_of_the_one_before"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:300
        name: CaseName("releasing_before_appending_keeps_nothing"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:312
        name: CaseName("words_wait_in_a_bucket_until_the_finish"),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:306
```
the facts bench, "the memory adapter and the spill adapter ... back to back ... so the fastest is chosen by
measurement" (`execution_runtime/benches/performance/facts/bench.rs:3-4`, `fn read_keep_and_finish` at :58); the 11
pool rows, for example
```
        name: CaseName("a_buffer_within_the_cap_keeps_its_room_emptied"),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/service_test.rs:27
        name: CaseName("a_dropped_table_is_kept_emptied_for_the_next_node"),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types/kept_pool/value_test.rs:39
```
and two allocation tests, each alone in its process with `dhat`:
```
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
| the tree and its writer (Made 28 Nov: `domain/tree`'s) | `crates/ryo/crates/language/src/domain/node_table/{types,service,constants}.rs` (1,977 lines) | 54 |
| a language's fill sink | `crates/ryo/crates/language/src/domain/facts/types.rs:265-277` | 2 |

The contract actually called is no contract: public fields and free functions.
```
pub struct Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:148
    pub cols: Vec<Vec<u64>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:151
    static POOL: RefCell<([Vec<Vec<u64>>; CLASSES], usize)> = const { RefCell::new(([const { Vec::new() }; CLASSES], 0)) };  @2a207464c:crates/ryo/crates/executor/src/finish.rs:159
pub const POOL_CELLS: usize = 1 << 22;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:163
    static POOL_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(POOL_CELLS) };  @2a207464c:crates/ryo/crates/executor/src/finish.rs:167
pub struct PoolBudget(usize);  @2a207464c:crates/ryo/crates/executor/src/finish.rs:172
    pub fn for_workers(workers: usize) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:175
impl Drop for PoolBudget {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:180
pub const CLASSES: usize = 20;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:186
pub fn take_col(p: &mut ([Vec<Vec<u64>>; CLASSES], usize), n: usize) -> Vec<u64> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:192
impl Drop for Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:209
    pub fn retained(names: Names, tys: Tys, rows: usize) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:218
        let cols = (0..names.len()).map(|_| Vec::with_capacity(rows)).collect();  @2a207464c:crates/ryo/crates/executor/src/finish.rs:219
    pub fn with_rows(names: impl Into<Names>, tys: impl Into<Tys>, n: usize) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:227
    pub fn copy(&self) -> Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:239
    pub fn release(&mut self) {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:258
                if cap == 0 || cap > POOL_CELLS / 16 || *cells + cap > POOL_LIMIT.with(std::cell::Cell::get) {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:267
pub struct Index {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3787
pub const IX_CELLS: usize = 1 << 20;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3801
    pub fn build_column(n: usize, column: fact_view::Column<'_>) -> Index {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3847
pub fn table_index(f: &mut File<'_>, tn: usize, t: &Table, cols: &[usize]) -> Rc<Index> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3936
pub const KEEP: usize = 1 << 14;  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:12
pub const ROW_CELLS: usize = 1 << 20;  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:22
pub fn rows_with(fill: impl FnOnce(&mut Vec<u32>)) -> Rc<Vec<u32>> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:26
pub fn take_cols(k: usize) -> Vec<Vec<u64>> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:76
pub fn rc(t: Table) -> Rc<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:104
pub fn recycle(mut r: Rc<Table>) {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:123
/// All representations decode to the exact canonical u64, including public nulls.  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:38
pub enum Words {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:40
pub type BlockBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:52
    pub fn pack(v: std::borrow::Cow<'_, [u64]>) -> Self {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:104
pub struct ColumnBlock<C> {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:158
pub type WorkerBlock = ColumnBlock<Arc<[Words]>>;  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:169
pub enum Column<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:21
    Words(&'a [CellWord], &'a [u32], &'a rustc_hash::FxHashMap<u32,u32>, u32),  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:25
    pub fn cell(self, column: usize, row: usize) -> u64 {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:82
pub fn cached<'a>(cache: &'a ColumnCache, column: usize, lent: Column<'a>) -> Column<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:133
pub enum Fact<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:150
pub struct FileVersion<'a> {  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:6
    pub kind: &'a [u16],  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:13
    pub by_start: RefCell<Option<Index>>,  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:20
pub struct NodeTable(pub(crate) NodeTableEngine);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:31
pub struct NodeTableBuilder<'a>(pub(crate) BuilderState<'a>);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:287
pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43
pub fn finished<'b>(builder: &'b mut NodeTableBuilder<'_>) -> &'b NodeTable {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:862
pub struct FilledColumns(pub Vec<FilledColumn>);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:265
pub struct FilledColumn(pub Vec<CellWord>);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:277
```
The worker's share is set inside the executor's file job:
`            let _budget = finish::PoolBudget::for_workers(shards.len());`
`@2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194`. A table's columns go back to the pool
**of the thread that drops it** (`Drop for Table`), so a table is released on the worker that made it. Two kinds of
allocation exist: `with`/`with_rows` take pooled columns by size class; `retained` allocates columns that are not
taken from the pool (used for tables that outlive the file: 7 call sites in `check_session/frontier.rs`,
`finish/population.rs`, `finish/session/{contribution,demand}.rs`, `finish/subject_scope.rs`, `reader_run/packet.rs`).

Callers: the computed table's `.cols` on 206 lines in 35 files of the executor (table sheet, re-counted there);
`recycle::` in 9 executor files; `PoolBudget` in 1 (`worker.rs`); `NodeTable`/`NodeTableBuilder` in 23 files of the
language crate, 14 of the executor, 9 of relations, 4 of the SDK and 100 across the nine languages (python 24, json
12, markdown 12, css 11, html 11, go 8, toml 8, typescript 8, rust 6). The only live memory-probe caller is the SDK:
`    let port = ryo_core::outbound::memory::factory::sysinfo(budgeted(memory));`
`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:33`.

Proof at the tip: **no test of the pool** (none in `finish.rs:100-292`, none in `recycle.rs`; no `tests/allocation.rs`
anywhere in the Ryo crates at the tip). What exists: the two `fact_view` tests (the table sheet's), the tree's one
`#[test]` over 11 case rows,
```
        name: CaseName("nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order"),  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:91
fn succeeds() {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:331
```
(the table sheet says the tree has "tests nowhere"; it has these, in `service_test.rs`), and one tree-index test,
`    fn parent_probe_includes_each_attached_root_and_concrete_child() {`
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
"never run on the benches" evidence the owner ruled out on 27 Nov; main's two crate-internal pool contracts (`KeptRoom`, `Poolable`) and their 11
case rows; every allocation test (main had them in operators, core, language, `execution_runtime` and the nine
languages; the tip has none), so perf row 37 has no gate at the tip. The tip's pool replaced main's with a better
measured policy (size classes, a total-cell budget per worker) but with no test of its own.

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)
`api.txt` beside this sheet: **9 types and 1 factory a caller names** (`Stores`, `Stores::new`, `Store`,
`PreparedShape`, `WorkerTable`, `WorkerReader`, `WorkerColumn`, `WorkerWriter`, `PackedTable`, `AnswerRows`), plus the
`impl` lines and the method lines of the table listing's traits implemented (96 public lines: 30 USE CASES (`StorePoint`), 65 PORTS (with `write_filled`), 1 FACTORIES [changed: RECHECK 29 Nov: A1, A7, J3: was "65 public lines: 64 PORTS, 1 FACTORIES", before PROFILING's 30 lines and the missing `write_filled`]; earlier 65 public lines: 64 PORTS, 1 FACTORIES;
93 before the tree's lines moved to `domain/tree`, Made 28 Nov). [changed: REVIEW 29 Nov: J3: was "8 types and 2 inherent
functions ... 48 lines": `AnswerRows` (M1), `renumber`, `population`, `answers`, `write_retained` (M4, M5, M47) came since,
and `Stores::worker` is the `StoreFactory` impl's] On main: 23 public
(the facts port) plus 19 crate-internal (`kept_room`). On the tip: 160, of which the tree's 54 are `domain/tree`'s.

**The claim it starts from.** Appendix A 3.12 (`PLAN.md:1349-1359`): `impl Tables for Store`, TreeRead/TreeWrite
for its node table, and `pub fn store(budget: MemoryBudget, workers: WorkerCount) -> Store`, "one per worker".
Checked against the code and corrected in five places (the fifth, Made 28 Nov: the node table is `domain/tree`'s, not the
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
- `Stores::new()` and `Stores::worker(WorkerCount)` (ADV 28 Nov): main's `FactsPort` and `FactsPort::worker` without
  `Box<dyn>` and without an error (a memory store cannot fail to open), joined with the tip's `PoolBudget::for_workers`:
  the `Store` a job gets sets that thread's share of the pool (`POOL_CELLS / active`), and dropping it restores the
  share as `Drop for PoolBudget` does. The count is the workers active in this job, not the run's: the tip shards each
  request over
  `    let mut shards = vec![Vec::new(); count.min(jobs.len())];  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:127`
  and divides by `shards.len()`; a count fixed once per run (the first draft's `Stores::new(WorkerCount)`) gave a
  one-file request on ten cores a tenth of the pool. Two stores opened on one thread (a rayon thread that waits may run
  another job) nest LIFO as `PoolBudget` does. The pools stay **thread-local inside the store**
  (decision 3, Made 28 Nov): that is the measured policy, kept unchanged, and the only place that knows it. A generic caller
  (lint, which hands each job's store to execute's `open`) holds an opener `Fn(WorkerCount) -> S` (the SDK sheet's
  form), or `worker` on a trait: decision 4 (g). **Not `Send`, on purpose:** a `Store` moved to another thread would
  restore the wrong thread's share and fill the wrong pool, so lint's `S: Tables + Send` and project's coordinator
  slice `&mut [S]` refuse this store as drafted (adversarial-review.md S4; Needs other sheets there).
- Main's `FactsWorker` maps onto `Store` as `Tables`: `columns_mut` -> `write` (and `TableFill`), `rows(relation)`
  -> `read` of the filled table, `release` -> `release`. Its `keep`, `finished` and `FactsFinish::{kept, sources}`
  (words that outlive the worker, met after the files) are the packed sendable table of decision 4 (d), which the
  project sheet asks for too (its R3 and decision 2).
- `impl Tables for Store` (ADV 28 Nov: restated against the table listing as revised after the spike):
  `prepare(&Shape) -> PreparedShape` once per step per worker (D2); `write(&PreparedShape, RowCount)` folds the tip's
  three constructors and takes the columns there, from the pool by size class, with the room the caller passes (the
  tip's `with_rows(.., n)`; 0 is the tip's `with`). Plain, unpooled columns (the tip's `retained`) are used only
  inside the store's own packing: of its 7 call sites, two are the store's population reads (`population.rs:418`,
  `:561`) and five make tables that leave the file, which leave through the packed table of decision 4 (d); those
  five pooled under the draft are NOT MEASURED (section 11). [changed: MOVE 29 Nov (mechanisms.md M47): not pooled: the seven sites call `write_retained`, build 139's `retained`; and of the seven, six make tables that outlive the file and one, the packet's transposed fill (`reader_run/packet.rs:572`), is per file] `read(&self, &'t WorkerTable)` borrows the table only, so
  a reader stays alive across `write` (spike F3). `distinct` is the tip's `finish::distinct` and ksel_one's inline
  sort, run over the columns with the worker's scratch (the spike's dedup by `cell` cost +0.17 B on dagster).
  `release` is `Table::release` + `recycle::recycle`; dropping a `WorkerTable` without `release` still returns its
  columns (the tip's `Drop for Table`), so a caller that forgets costs nothing but the answer allocation's reuse.
- `WorkerTable`: the tip's `Table` with every field private, behind one shared handle: `Clone` shares, never copies
  cells (the table listing's `Table: Clone`; the tip's callers hold `Rc<Table>` and the store recycles that
  allocation, `recycle::rc`). Not `Send`. Its inner holds what today sits beside a table in the file: the lent column
  cache (a lent column read about as often as it has rows is translated once, `fact_view.rs:133`; today per relation
  slot, `packet.rs:80`) and one index per column for `matching`, built on first use through `&self` and kept for the
  table's life (the tip's `Index::build_column` / `File::fact_list`, per (relation, column) in the file; perf row 22
  "columns and indexes set up once per file version", kept if execute holds one filled table per relation per file
  version and every program reads that one). `matching` is the call that makes the index the store's: today the index
  is reached as `Rc<Index>` with public fields on 18 lines naming `Index::build`, `table_index` or `fact_list` (two
  of them the definitions). It copies the rows out, as today:
  `                    out.extend_from_slice(rows);  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1092`.
- `WorkerReader<'t>` (ADV 28 Nov): **one reader for a computed table and for a filled one**, as the tip's `Fact`
  already is (`Owned` | `Lent`), and `Copy` as `Fact` is: one pointer to the table's inner, holding no cache, index or
  shape (a `Copy` type cannot own a `OnceCell`; the spike's `OnceCell<Shape>` reader cost about 28 Ir each time one was
  built per cell, F8). `kind(c)` replaces `shape()` (a filled table has kinds, no names, F1). `column(c)` gives a
  `WorkerColumn` (D1, the tip's `fact_view::Column`, `Copy`), the read counted once per call as the tip's `get` +
  `cached` do; `cell` keeps the tip's `Columns::cell` translation point unchanged (spike A moved it: +2.4 B dagster).
- `WorkerWriter`: `TableWrite` for computed tables, and **`TableFill` for a language's fill**. That replaces the
  language's `FilledColumns(pub Vec<FilledColumn>)`: `FactSource::fill(.., out: &mut FilledColumns)` becomes a fill
  into the store's writer (the language listing holds it as `&mut dyn TableFill`, crossed once per column: `TableFill`
  has only `column` since review.md), and `finish()` gives a
  `WorkerTable` that `read` lends in place. This is how perf row 25 ("provider columns lent without a copy") is kept:
  the filled columns are the store's own from the start, so there is nothing to borrow. ADV 28 Nov: the table listing
  now hands the column over by value (`TableFill::column(Vec<CellWord>)`, decision 4 (h) taken), which removes the
  copy but not the allocation: the tip fills into columns kept per relation across a worker's files,
  `    pub spare: RefCell<FxHashMap<usize, FilledColumns>>,  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:157`
  taken and cleared before each fill,
  `        let mut columns = self.spare.borrow_mut().remove(&slot).unwrap_or_default();  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:231`
  and written row by row,
  `            column.0.push(CellWord(number.0));  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:286`.
  By value alone, the language allocates every column of every file anew. Decision 4 (i) adds `TableFill::take`: the
  next column of this shape's spare, cleared, room kept, filled by the language (row by row, as today) and handed back
  by `column`: two `dyn` calls per column, none per row, no copy, no steady-state allocation. The spare is kept per
  `PreparedShape`, outside the size-class pool (the tip's spare has no 1/16 cap).
- The tree (decision 1): Made 28 Nov (owner: make it now), `FileTree`, `FileTreeWriter` and `KindSet` are
  `domain/tree`'s, with their quotes and the start/end probes (`domain/tree/sheet.md` 5c). Nothing of the tree is here.

**The relations sheet's question (typed cells).** Five crates encode a typed cell through `to_bits` / `from_bits`
(`pub fn to_bits(value: Value) -> Bits {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:253`,
`pub fn from_bits(kind: CellKind, bits: Bits) -> Value {`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:267`; callers in language, python, rust,
typescript and values), and the table listing makes `Value` non-public. **The store offers no typed cell.** It takes
and gives `CellWord`s; a column's `CellKind` is in the `Shape`. How a node, a file, a span, a number or a flag is
written as a word is the same for every layout (a row store and a column store write the same word), so it is
logical, not layout. Made 28 Nov (owner: make it now; table decision 4, relations decision 2): the typed cells stay on
the relations listing, final. The store's one promise about words is the tip's: it never re-encodes; a
packed column decodes to the exact word written (`population.rs:38`, quoted in section 3). Likewise
`ryo_relations::Words(pub Vec<u64>)` ("values written as numbers so they can leave a file", which the relations
sheet proposes for this crate) has no caller at the tip (`git grep` finds only its definition); its live concept is
the store's packed form, which stays private (decision 4 (d)). No public line here.

**What the store does not take, and where it goes** (each named in api.txt's `# NO LONGER PUBLIC`): the row-number
lists' pool (`rows_with`, `recycle_rows`, `no_rows`): kernel scratch, operators' `FileBuffers`; a join's hash over
several columns (`Index::build` with `key_of`, `table_index(.., cols: &[usize])`): operators' scratch until
`matching` takes several columns; `inline_key` (a grouping key): operators; `FileBufs` and the thread-local
`SPARE_BUFS` (per-file maps kept for the next file): operators' `FileBuffers`, which the operators sheet already
gives the worker's store (`FileBuffers::new(store)`); which files contribute to a `Population` and when it is released:
project (its packed pieces, `CarriedBlock`, `CarriedSchemas` and the read over many pieces as one are the store's,
behind decision 4 (d), as the project sheet's R3 asks); the version's source bytes, file number and text caches in
`FileVersion`: execute.

**The two changes the spike forced** (`domain/table/scope-table-spike.md` 2.3, spike.md "Forced changes"), now taken
by the table listing (ADV 28 Nov: the store's lines are no longer conditional):
- **D1, a column cursor** (`ColumnRead::at(row)`, `TableRead::column(c)`): the store's cursor is the tip's
  `fact_view::Column<'a>` (`Owned | Numbers | Nodes | Words`), whose representation is matched once per column and
  then read per row; for a packed column it is `population::Words::at`. Lines: `WorkerColumn<'c>` (`Copy`), its `at`,
  and `WorkerReader::column`. Nothing is handed out but the cursor.
- **D2, a shape prepared once per step** (`Tables::Prepared`, `prepare`, `write(&Self::Prepared, RowCount)`): the
  store's prepared shape is the tip's `(Names, Tys)` pair, `Rc`-shared with the step's schema: "`never copied per table`"
  (`/// 7: a table's column names and types, shared with its step's schema (never copied per table).`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:142`). Line: `PreparedShape`. It also holds the fill's spare
  columns for its shape (decision 4 (i)). Being `Rc`, it is per worker; the parked many-workers prototype (row 13)
  would share it across workers (`Arc`, no per-cell cost): decided with row 13.

### 5s. System review (SYS 28 Nov)
- **The tree (S2).** Made 28 Nov: `domain/tree`'s, with the 11 words S2 moved and `FileTree: Send + Sync`.
- **`take` (decision 4 (i) taken, S1).** One spare list per `PreparedShape`, kept across a worker's files, as
  `Packet::spare`. An undemanded column is never taken and stays empty (row 3).
- **`PackedTable`, `pack`, `renumber` (decision 4 (d) taken, S3; RECONCILE 29 Nov, table's REVIEW 29 Nov item 1: `lend` is gone, M4; the coordinator re-numbers a block once with `renumber`; what follows about `lend` is the record).** The carrier of row 18. `lend` reads shared blocks in
  place; its price is variant C's to measure (open). Project's `Handover` holds `PackedTable`s and each cross-file job
  opens its own `Store` (`run` takes the opener, not `&mut [S]`), so no `Store` ever leaves its thread (scheduler A2).

### 5o. Owner 28 Nov: no Option
The listing's two `Option<` returns were tree reads; they moved with the tree to `domain/tree` (its sheet 5e). The
store listing has no `Option` in a public line.

### 5u. Domain pattern (DOMAIN 28 Nov, bead ryo-fmx3.1.13.23.4.107 phase C)
- **Renames followed** (domain-interfaces.md section 0): the store implements `ryo_table::Tables` (was `TablePort`); every call,
  associated type and bound is unchanged, and `Tables::Writer` now names `+ TableFill`, which `WorkerWriter` already implements
  (`take`, `column`). The impl line carries `[changed: DOMAIN 28 Nov ..]`; the rest of the page says `Tables`.
- **V66** (tm-violations.md, resolved by domain-interfaces.md section 9): `ryo_table::Tables` is a domain contract, not a port, so
  the store is not an adapter: it implements it as a concept of its own domain, names kept.
- **nu-hex 0.4.0** (PM 28 Nov, tm-entries.md 5b): `src/domain/tables/` is the implementing side of table's contract concept. It
  has no `interface.rs` of its own (its interface is `ryo_table::Tables`, so `nu-hex-store` lists it in `implements` as `{ concept = "tables", crate = "ryo_table", interface = "Tables" }`, nu-hex 0.4.0's table form; STUB 28 Nov, bead .110: settled, and the impl with its four associated types `Table = WorkerTable`, `Reader<'t> = WorkerReader<'t>`, `Prepared = PreparedShape`, `Writer = WorkerWriter` type-checks in the stub workspace): `service.rs`
  holds `impl ryo_table::Tables for Store` and the handle impls (`TableRead`, `ColumnRead`, `TableWrite`, `TableFill` for the
  worker values); values `tables/{stores,store,prepared_shape,worker_table,worker_reader,worker_column,worker_writer,packed_table}.rs` [changed: REVIEW 29 Nov: D2, D3, D4: the whole file list is section 5t, which supersedes this sentence: `answer_rows`, `population`, `carried_block`, `packed_words`, `column_index` and `column_pool` are values of their own, each file under 400 lines; main's two traits are concepts of their own, `kept_room/` and `poolable/`] [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M1, M4, M5): plus `answer_rows` (build 139's `Reported.rows`, `Row`, `Layout`, `Words`); `packed_table` also holds `Population` and `CarriedBlock` (finish/population.rs 374-673)]
  + `tables/<name>/value.rs` + `value_test.rs` (V87: the inherent calls `Stores::new`, `Stores::worker`, `Store::drop` sit in their
  values); `tables/constants.rs` (`POOL_CELLS`, ..); the crate-internal room `tables/kept_room/value.rs` (`KeptRoom`, the size-class
  pool) [changed: REVIEW 29 Nov: D3: the pool is `tables/column_pool/value.rs` (`ColumnPool`), the traits `kept_room/interface.rs` and `poolable/interface.rs`, section 5t]. `src/lib.rs`: `pub mod domain;` and the flat re-exports of the nine types [changed: REVIEW 29 Nov: J3: was "eight"; `AnswerRows` added by MOVE 29 Nov M1]. Five tests: callers = every `S: Tables`
  (operators, execute, project, lint); crossed per step and per table, per cell only through the `Copy` handles, statically;
  fixture = the table contract's reference store, which `fixtures/contract.rs` runs beside this one; second backend = the packed
  read-only form (`PackedTable`); no `Option`, no bare primitive.

### 5t. Files (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.153; checklist D2, D3, D4)
Placed by `nu-hex-store` (`idiomatic.arch/nu-hex` 0.4.0, `concept-implements = [{ concept = "tables", crate = "ryo_table",
interface = "Tables" }]`). One concept implementing table's contract (`tables/`: no `interface.rs`, its interface is
`ryo_table::Tables`; `service.rs` holds every `impl ryo_table::*`), main's two crate-internal traits as two concepts of their
own (`kept_room/`, `poolable/`: decision 3 keeps them), and one value directory per struct, each `value.rs` one struct with its
inherent methods and private parts, every file under the 400-line rule (`idiomatic.arch/file-length`). Sizes are the source
ranges of `moves.tsv` at their revision. Every path is under `crates/ryo/crates/outbound/idiomatic-sh-ryo-store/`.

**Files (REVIEW 29 Nov).**
```
crates/ryo/crates/outbound/idiomatic-sh-ryo-store/src/
├── lib.rs                       # pub mod domain; #[cfg(test)] mod cases; the flat pub use of the nine public types
├── cases.rs                     # the case-table harness, #[cfg(test)] only (copied per crate, as on main)
├── domain.rs                    # pub mod tables; mod kept_room; mod poolable;
└── domain/
    ├── tables.rs                # mod service; mod constants; pub mod stores; pub mod store; pub mod prepared_shape; pub mod worker_table; pub mod worker_reader; pub mod worker_column; pub mod worker_writer; pub mod packed_table; pub mod answer_rows; mod column_index; mod column_pool; mod packed_words; mod population; mod carried_block; #[cfg(test)] mod service_test; #[cfg(test)] mod fixtures;
    ├── tables/
    │   ├── types.rs             # pub enum StorePoint and its From<StorePoint> for PointName, the one place a point name is written [changed: RECHECK 29 Nov: D2, N50: api.txt places `StorePoint` at domain::tables::types; the list had no types.rs; `tables.rs` gains `pub mod types;`]
    │   ├── service.rs           # impl ryo_table::Tables for Store; impl ryo_table::StoreFactory for Stores; TableRead for WorkerReader, PackedTable, AnswerRows; ColumnRead for WorkerColumn; TableWrite and TableFill for WorkerWriter (finish.rs 217-291, 3720-3756: about 110 lines)
    │   ├── service_test.rs      # ryo_table's contract cases over Stores; the packed block rows of main's compact codec
    │   ├── constants.rs         # POOL_CELLS, CLASSES, KEEP, IX_CELLS as typed counts
    │   ├── fixtures.rs          # #[cfg(test)] pub(crate) mod contract;
    │   ├── fixtures/
    │   │   └── contract.rs      # the store's port contract check(stores): main's facts cases restated over Tables and PackedTable
    │   ├── stores.rs            # pub mod value; #[cfg(test)] mod value_test;
    │   ├── stores/
    │   │   ├── value.rs         # pub struct Stores: new, Clone; Send + Sync assertions
    │   │   └── value_test.rs    # a store takes its share of the pool
    │   ├── store.rs             # pub mod value; #[cfg(test)] mod value_test;
    │   ├── store/
    │   │   ├── value.rs         # pub struct Store: the share set on its thread, restored on drop (PoolBudget), not Send
    │   │   └── value_test.rs    # main's memory adapter rows
    │   ├── prepared_shape.rs    # pub mod value;
    │   ├── prepared_shape/
    │   │   └── value.rs         # pub struct PreparedShape: the step's names and kinds, Rc-shared; the fill's spare columns
    │   ├── worker_table.rs      # pub mod value;
    │   ├── worker_table/
    │   │   └── value.rs         # pub struct WorkerTable: the shared handle, fields private, Drop returns columns; compile_fail doctest
    │   ├── column_index.rs      # mod value; #[cfg(test)] mod value_test;
    │   ├── column_index/
    │   │   ├── value.rs         # struct ColumnIndex: one column's rows by key, built on the first matching, kept in the table (finish.rs 3787-3912, 3958-3989)
    │   │   └── value_test.rs    # an index is built once per column and kept for the table's life
    │   ├── worker_reader.rs     # pub mod value; #[cfg(test)] mod value_test;
    │   ├── worker_reader/
    │   │   ├── value.rs         # pub struct WorkerReader: Copy, one pointer; the lent column cache and its one-pass translation (fact_view.rs 1-175)
    │   │   └── value_test.rs    # lent and owned columns answer alike; reserved cells; a reader and a column are Copy
    │   ├── worker_column.rs     # pub mod value;
    │   ├── worker_column/
    │   │   └── value.rs         # pub struct WorkerColumn: Copy, the representation matched once per column
    │   ├── worker_writer.rs     # pub mod value; #[cfg(test)] mod value_test;
    │   ├── worker_writer/
    │   │   ├── value.rs         # pub struct WorkerWriter: the computed table's writer and the language's fill sink
    │   │   └── value_test.rs    # the spare survives a failed fill and is reused
    │   ├── packed_words.rs      # mod value; #[cfg(test)] mod value_test;
    │   ├── packed_words/
    │   │   ├── value.rs         # enum Words and its stored forms: one packed column, by width (population.rs 36-152)
    │   │   └── value_test.rs    # every packed form reads back the word written
    │   ├── packed_table.rs      # pub mod value;
    │   ├── packed_table/
    │   │   └── value.rs         # pub struct PackedTable: the packed block, its shared and worker forms, pack (population.rs 153-370; World::carry)
    │   ├── population.rs        # mod value;
    │   ├── population/
    │   │   └── value.rs         # struct Population: the packed pieces read as one table, its whole form lazy (population.rs 374-571)
    │   ├── carried_block.rs     # mod value; #[cfg(test)] mod value_test;
    │   ├── carried_block/
    │   │   ├── value.rs         # struct CarriedBlock, CarriedSchemas: a block's trip to the coordinator, renumber (population.rs 572-673)
    │   │   └── value_test.rs    # a declaration is told by its content, not by the room it was in (population.rs 674-710)
    │   ├── answer_rows.rs       # pub mod value; #[cfg(test)] mod value_test;
    │   ├── answer_rows/
    │   │   ├── value.rs         # pub struct AnswerRows: Reported.rows, Row, Layout, Words behind its lock, typed (answer.rs: about 260 lines)
    │   │   └── value_test.rs    # a located table's answer rows read back its cells and places
    │   (column_pool/ left tables/: a concept of its own, below) [changed: RECHECK-SHARED 29 Nov: N52]
    ├── column_pool.rs           # mod interface; mod service; #[cfg(test)] mod service_test;  [changed: RECHECK-SHARED 29 Nov: N52: the injected pool]
    ├── column_pool/
    │   ├── interface.rs         # pub trait ColumnPool: Clone + Send + Sync { take, give }
    │   ├── service.rs           # pub struct ColumnPoolService (zero-sized; its state thread-local as today): the size-class pool, the column-list pool, rc and recycle (finish.rs 155-215, recycle.rs 1-21 and 76-133)
    │   └── service_test.rs      # main's 7 pool rows over the size classes
    ├── kept_room.rs             # mod interface; mod service; #[cfg(test)] mod service_test;
    ├── kept_room/
    │   ├── interface.rs         # pub(crate) trait KeptRoom: kept (main's types.rs:14)
    │   ├── service.rs           # impl KeptRoom for the index's kept buffers (Vec, hash table, queue), the tip's caps
    │   └── service_test.rs      # main's 4 room rows
    ├── poolable.rs              # mod interface; mod service; mod types;
    └── poolable/
        ├── interface.rs         # pub(crate) trait Poolable: Default: fits, held, emptied (main's types.rs:79)
        ├── service.rs           # impl Poolable for a pooled column: within POOL_CELLS / 16 and the worker's share
        └── types.rs             # RoomFit, RoomHeld, PoolSize, and the test-only Room (main's types.rs)
```
**Outside the source tree.** `Cargo.toml`; `tests/{allocations,crossings,translation}.rs` (one `#[test]` each, alone in its process);
`tests/points.rs` (`store_enters_every_point`) [changed: RECHECK 29 Nov: D2: tests.tsv:36's file was not listed];
`benches/performance.rs` and `benches/performance/store/bench.rs`. No `errors.rs` (no failure of its own, api.txt), one
`types.rs` only, `tables/types.rs` for `StorePoint` (every other public type is a value) [changed: RECHECK 29 Nov: D2: was "no `types.rs`"], no `use_case.rs` (no use case), no `adapters/` (V66: the store implements a domain
contract in its own concept).

### 5j. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes. PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file (C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `[changed: DI 28 Nov: ..]` with its old text.

- `impl ryo_table::StoreFactory for Stores` (`type Store = Store`): `worker(&self, ryo_table::WorkerShare) -> Store`
  replaces the inherent `worker(&self, ryo_scheduler::WorkerCount)`; the share is still the job's active workers (store adv
  S3, perf row 54), now in the table's word.
- `impl Clone for Stores`: two services hold the factory (execute's scan and project's cross-file); a clone shares the
  one run budget and its pools, never a second budget.
- The imports are `table` alone (section 9): the scheduler was imported for `WorkerCount` alone (decision 6 is no longer asked).

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 59 before, 59 after (0 USE CASES, 59 PORTS, 0 FACTORIES). [changed: REVIEW 29 Nov: A1, A6: now 65 (0 USE CASES, 64 PORTS, 1 FACTORIES): `Stores::new` moved to FACTORIES, as this note always said; the MOVE and PICKS lines of 29 Nov added six] 0 lines are listed private, each with its reason. PORTS: everything public is the domain contract the store implements (`ryo_table::Tables`, `TableRead`, `TableWrite`, `TableFill`, `ColumnRead`, `StoreFactory`), with the types an implementation names. FACTORIES: `Stores::new`, which the edge calls once and injects. Nothing goes private.

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| 4 room rows (`KeptRoom`) | `@f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/service_test.rs:27` and siblings | **restated** against the store's crate-internal `KeptRoom` (the tip's caps: a column past `POOL_CELLS / 16` or past the worker's share is dropped) |
| 7 pool rows (`KeptPool`, `Poolable`) | `@f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types/kept_pool/value_test.rs:39` and siblings | **restated** over the size-class pool: a released table's columns are taken by the next table of the same class; a column too big, or past the share, is freed; the pool keeps no more than its total |
| allocation: no growth with rows or the graph | `@f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19` | **restated** as the store's port contract test (`fixtures/contract.rs`, alone in its process with `dhat`): a steady file loop of `write`/`gather`/`release` allocates nothing after the first file. It is the gate of perf row 37; the operators sheet restates its own over `FileBuffers<S>` |
| the tree's 11 case rows, its index test, main's reading-allocation test | `node_table/service_test.rs:91`, `file_version.rs:132` (tip), `language/tests/allocation.rs:16` (main) | Made 28 Nov: `domain/tree`'s (its section 6) |
| a lent and an owned column answer the same cells | `X/finish/fact_view.rs:193` | the table sheet's contract case; the store runs it (filled `WorkerTable` against a computed one) |
| reserved cells are not file dictionary offsets | `X/finish/fact_view.rs:181` | the store's **only if** the translation of a language's words stays in the reader (decision 5); otherwise it goes with the words |
| the per-worker share (`Stores::worker`) | none on either side | **MISSING** (ADV 28 Nov): stores opened with two active workers each keep at most `total / 2`, with one active the whole; two stores nested on one thread restore LIFO; dropping a store restores the share |
| a fill reuses its shape's spare (`TableFill::take`) | tip `packet.rs:651` (`assert!(packet.spare.borrow().contains_key(&id))`) | **restated** if decision 4 (i) is taken: a second file's fill of the same relation allocates no column (ADV 28 Nov) |
| a reader is `Copy` and built per cell for free | none | **MISSING** (ADV 28 Nov): a compile-time `Copy` assertion (a `const` fn bound, no new crate) on `WorkerReader` and `WorkerColumn`, and the dhat allocation test reading a filled table by `cell` allocates nothing |
| facts contract: rows read back, the next file replaces the last, releasing keeps nothing | `@f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/fixtures/contract.rs:294`, `:300`, `:312` | **restated** in the store's port contract test (`fixtures/contract.rs`, run by every store adapter, as main's `check(adapter)` was): a filled table reads back what was written; a released table's rows are gone; a new file's table does not see the last file's |
| facts contract: kept words wait in a bucket, proofs follow bytes across workers, packed words come back as kept, a worker finished alone holds what it kept, sources (6 rows) | `contract.rs:276`-`:324` (main) | **restated** against the packed sendable table of decision 4 (d) if it is taken; the frontier-proof half is the cache's and project's |
| facts adapters (memory 1, spill 2) and the fake (2) | main `facts/adapters/*/adapter_test.rs`, `fixtures/fake_test.rs` | memory: carried as the store's own test; spill and fake: with a spill adapter, if one is built (decision 3) |
| packing round trip | none on either side | **MISSING**: every packed form (`Constant`, `Sequence`, `Byte`, `Short`, `Int`, `Full`, `Stored`) reads back the exact word written, nulls included |
| a carried shape is told by its content | tip `X/finish/population.rs:681` (`a_declaration_is_told_by_its_content_not_by_the_room_it_was_in`) | **carried** with the packed form (decision 4 (d)), as the project sheet proposes |
| `Stores` is `Send + Sync`; `Store`, `WorkerTable`, readers and writers are not `Send` | none | **MISSING**: a `compile_fail` doctest (precedent: `NodeTable`'s `compile_fail,E0603` at node_table/types.rs:16) |
| the layout cannot be reached | none | **MISSING**: a `compile_fail` doctest on a private field of `WorkerTable` |

**Hot data stays in the store (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116; PATTERN.md section 8).** `column_into` left the table
contract (table api.txt). The lent column's one-pass translation (`extend_into`, `translated`, `ColumnCache`) is the store's own
code, read through `WorkerColumn::at`. The store proves the rule two ways:
- **The table's NOCOPY contract cases** (table sheet 6e), run over `Stores` in `tests/allocations.rs`. That binary declares the
  table fixtures' `CountingAllocator` and holds one `#[test]`. It covers the cases where a read allocates nothing, a clone
  shares, a fill reuses its spare, and set calls allocate per set.
  `tests/translation.rs` and `tests/crossings.rs` are binaries of their own, one `#[test]` each, so no test counts another's allocations.
- **The `crossings` feature.** It is off by default and never in a release build (tm-entries.md 6c `test-only-features`; the [changed: PROFILING 29 Nov: settlement 5: the store's `crossings` feature is dropped; its crossing test counts through `RecordingCounts::enters` over the store's own points (`Stores::new(RecordingKit)`), no feature]
  gate's symbol check, gate-nocopy.md G4). It is declared as `crossings = ["idiomatic-sh-ryo-table/fixtures"]`, and with it
  `Store`, `WorkerReader`, `WorkerColumn` and `WorkerWriter` count every crossing into the table fixtures' `Crossings`, the
  table spike C's counter set (spike-c.md), held per worker in the store. No public item is added, so this listing is
  unchanged. The store's own `tests/crossings.rs` reads the counts. No other crate enables it: execute and project count over
  the fixture store (their sections 6n), and the gate measures the composition (gate-nocopy.md).

| Case | What it asserts | Fate |
|---|---|---|
| `store_runs_the_nocopy_contract_cases` | the six cases of table 6e over `Stores` and a filled and a computed `WorkerTable` | **new** |
| `crossings_on_the_real_store_match_the_fixture` | the same scripted sequence as table 6e `crossings_count_each_call_once`, on `Store` with `crossings`: equal counts | **new** |
| `a_lent_column_is_translated_once_inside_the_store` | `column` then `at` on every row of a lent column, twice: the translation runs at most once per column, and the reads allocate nothing after it | **new** (gain 39's mechanism, now behind the cursor) |

Tests a work order copies into `tests.tsv`:
```
-	-	store_runs_the_nocopy_contract_cases	crates/outbound/idiomatic-sh-ryo-store/tests/allocations.rs	new
-	-	crossings_on_the_real_store_match_the_fixture	crates/outbound/idiomatic-sh-ryo-store/tests/crossings.rs	new
-	-	a_lent_column_is_translated_once_inside_the_store	crates/outbound/idiomatic-sh-ryo-store/tests/translation.rs	new
```

## 7. Perf gains it carries
Every row of `perf-gains.tsv` whose crate column names `outbound/store`: rows 9, 13, 18, 22, 23, 25, 32, 37, 54 (all live but
13, parked), and row 39, which mechanisms.md M13 gives the store; row 33, the tree writer, is `domain/tree`'s since 28 Nov.
[changed: REVIEW 29 Nov: F1: was "5 rows, all live": rows 9, 23, 32 name the store in perf-gains.tsv and had no row here; row 39 is the store's by M13]

| Row | Gain (measured, from the tsv) | What of it is here | What in the draft keeps it |
|---|---|---|---|
| 9 | keep switch, parked parse cache and retention eviction removed: ryo check engine CPU 19.00 -> 16.61 s, peak 1,747.6 -> 1,478.5 MiB | the memory budget entering only at the worker's store, never as a driver flag | `StoreFactory::worker(WorkerShare)` on `Stores` (the share per job, as `PoolBudget::for_workers`); no keep switch on any line. [changed: REVIEW 29 Nov: F1: row added] |
| 18 | typed admission and packed answer rows: peak 1,845.1 -> 1,510.0 MiB, retained answer rows 329,091,157 -> 58,324,039 bytes | the packing: `population::Words::pack` (constant, sequence, byte, short, int widths), the blocks that carry a file's tables out, and the packed answer rows | `Tables::pack` (build 139's `World::carry`, M3) into `PackedTable`, `renumber` (M4), and `Tables::answers` into `AnswerRows` (build 139's `Reported.rows`, M1); each private inside, read in place through `TableRead`. [changed: REVIEW 29 Nov: F1: was "it needs a public way in: decision 4 (d)", now taken] The admission and answer-layout half is execute's |
| 22 | columns and indexes set up once per file version: set-ups 557,238 -> 24,973 (-5.645 CPU-s) | one column's index, kept with the table; the tree's raw columns and indexes (`FileVersion`) | ADV 28 Nov: `matching` builds a column's index once and keeps it in the table's shared inner (a `Copy` reader holds none); the tree's start and end probes live inside `ryo_tree::FileTree` (one per file version, read by every program; decision 4 (j) taken); the line probe stays with execute's file version. Holds only if execute keeps one filled table per relation per file version and shares it by `Clone` (execute sheet). The symbol-test half is operators' and symbols' |
| 23 | shared project populations: 132.153 -> 120.127 CPU-s, peak 9,487.7 -> 1,874.2 MiB | the packed pieces read as one table with no copy, the whole form made only when an operator needs it | `Tables::population(&[&PackedTable]) -> WorkerTable` over build 139's `Population` (M5), a piece shared, never copied. [changed: REVIEW 29 Nov: F1: row added] The subject restriction is project's, plan's and operators' |
| 25 | provider columns borrowed: start-up django 166.1 -> 77.6 ms; fastapi 0.97 -> 0.86 CPU-s | the filled columns read in place | the language fills the store's `WorkerWriter` (`TableFill`); `finish()` gives a `WorkerTable` read by `WorkerReader` with no copy. ADV 28 Nov: no copy since the column is handed by value; no allocation per column per file only with decision 4 (i) (`take` from the shape's spare, the tip's `Packet::spare`). The typed-plan binding half is programs' |
| 32 | row-id lists borrow the provider's index: cold-list django 2.144 -> 0.961 s | one column's index kept with the table, its rows handed out by key | `TableRead::matching` on `WorkerReader`, the index (`ColumnIndex`) built once per column on first ask and kept in the table's shared inner. [changed: REVIEW 29 Nov: F1: row added] The filter compilation half is operators' and programs' |
| 37 | pools for columns, tables and per-file buffers: jemalloc -14 to -17%, second-half allocations -67 to -73% | the column pool by size class, its 32 MB total and 1/16 cap, the column-list and answer pools, the index buffers, the fill's spare columns | `release` (and drop) return to the worker's pools; `Store` is per worker and its tables are not `Send`, so a table goes back to the worker that made it; the pool's policy is private (decision 3). ADV 28 Nov: `write` takes the columns with the caller's room (the spike's guessed room cost +0.16 B on dagster); the shared `Clone` table keeps `recycle::rc`'s pool; the fill's spare needs decision 4 (i). The allocator stays the binaries' choice (`#[global_allocator]` in the command line, the benchmark crate, Tastemaker's command line and the lint images); per-file buffers are operators' `FileBuffers` |
| 54 | per-worker budget `PoolBudget::for_workers`: ten workers, peak down 7 to 10% (fastapi 997 -> 933 MiB, dagster 3,140 -> 2,829; SYS 28 Nov: the one-worker 1,257.5 -> 480.1 MiB is row 7's) | the share of the pool per active worker | `StoreFactory::worker(WorkerShare)` on `Stores`, given by execute's `ScanWorkers::open` in each job the workers active in it (`count.min(jobs.len())`, as the tip's `shards.len()`; mechanisms.md M22). [changed: REVIEW 29 Nov: F1, J3: was "`Stores::worker(WorkerCount)`, given by lint"; DI 28 Nov] The first draft's once-per-run count lost the larger share of small requests |
| 39 | text cells to symbol ids through a word cache: django 16.29 -> 13.93 CPU-s, `native_get` 229.2 M -> 12.5 M calls | the lent column's one-pass translation through the word cache (mechanisms.md M13, decision 5's MOVE line) | `WorkerColumn::at` over the translated column, the cache in the filled table's inner (`fact_view.rs`). **Open:** no listing line hands the file's word map to the store (decision 8). [changed: REVIEW 29 Nov: F1: row added] |

Room it must keep for gains not yet had: the many-workers prototype (row 13, parked) froze plan, constants and symbol
tables once; nothing of the store was shared there (pools stay per worker), so the draft needs nothing more for it.

**Which past changes would have landed inside this crate alone under the draft.** `712f78c3bd` and `7ba74b8bb1`
(size classes; the pool's room): pool policy only, inside the store. `e0d0dbb81b` (lists, answers, indexes reused):
the table and index parts inside the store; the per-file buffers part in operators. `2bb45169ab` (budget per worker):
inside the store once lint already passes the job's active `WorkerCount` (today it also touched `worker.rs`). The packing of
`a28abaab18`: inside the store. **Would still cross:** `9ab067a702` (row 25) needs the language's
fill and the programs' binding; row 22's symbol half is operators' and symbols'; row 39's word translation crosses
store, symbols and execute until decision 8 gives the map one way in (decision 5's MOVE line keeps the translation here). [changed: REVIEW 29 Nov: H2: decision 5 no longer removes it]

## 8. Benchmarks that cover it
| Benchmark | What it calls in this crate's code today | After the draft |
|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` (`executor/benches/lint_image`) and `tm`: the Python Ruff, TypeScript Oxlint and Rust Clippy runs and the Tastemaker check, with their case suites and parity | everything here runs on every file (pools, tables, readers, the tree); they name nothing of it: they call the SDK (`idiomatic-sh-ryo-sdk`, feature `bench-hooks`) | unchanged in what they measure; the SDK composes the store (`Stores::new` once; each worker's store through execute's `ScanWorkers::open`, `StoreFactory::worker`) [changed: REVIEW 29 Nov: G1: was "`Stores::worker()` through lint and execute"]. They are the measure of "not lost": peak memory (rows 18, 37, 54) and CPU (rows 22, 25, 33, 37) against the kept build-139 images |
| the `benchmark` crate (`tools/benchmark` after the move) and `benchmark-collector` | no store name (`git grep` for `finish::Table`, `PoolBudget`, `recycle::`, `NodeTable`, `node_table::` finds none) | unchanged |
| python `fillers` (`crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs`; per relation `ns-per-element`, `growth-percent`; **no Asymptote lock holds them** and no build target compiles the bench at the tip, benchmarks sheet G11; the lock to add: register it as a `[[bench]]` of the python crate and seed its measures in the `bench` operation's lock, `crates/ryo/.asymptote/operations/`, as benchmarks decision 5 asks before the build) | `NodeTable::default()`, `FilledColumns::default()`, `node_table::element_count` through the SDK's `ryo::languages` re-export (bench.rs:13, :54, :57, :79) | `ryo_tree::FileTree::default()`, a `TableFill` of ryo_table's fixture `CountingStore` (the contract's own fixture store, not a concrete store) as the fill sink and `TreeRead::element_count` (languages/moves.tsv:322): the same measure, and no store: a library crate names no concrete store, not even as a dev-dependency (PATTERN.md section 7) [changed: REVIEW 29 Nov: C6, G1, I1: was the store's writer through `Stores::new().worker(WorkerCount(1))` as a dev-dependency "or the SDK re-exports it", an open choice against PATTERN.md 7] | [changed: VERIFY 29 Nov: no-cell-copies has no fixture or test exemption (owner: "No, no exception"): was a collecting `TableFill`, a fixture holding the filled columns' cells]
| operators `kernels`, `graphs` (main only; to be restored by the operators sheet) | build row tables directly (`ryo_values::domain::rows::types::Table`) | name no store: they build their inputs through the table's reference store (`ryo_table` `fixtures`), as main's built plain row tables; the real layout is timed by the store's own bench (below) and the lint images [changed: REVIEW 29 Nov: C6: was `ryo_store::Store` as a dev-dependency of operators, which PATTERN.md section 7 forbids] |
| the facts bench (main only: `execution_runtime/benches/performance/facts/bench.rs`, `read_keep_and_finish`, 113 lines) | main's store adapters back to back (memory, spill in a directory, spill in the temporary one): two workers fill a few files, keep words, finish | gone at the tip (`861c7de10e`). **Restored** as the store's bench: two workers fill, read, release and pack a few files' tables through `Stores`/`Store`; with a spill adapter (decision 3) it again chooses the fastest by measurement. It times the store alone, which nothing at the tip does |

Stderr keys and tracing events (checklist G2): the store's code at build 139 writes none (`eprintln`, `tracing::` and the log
macros: 0 in `finish.rs`, `finish/recycle.rs`, `finish/population.rs`, `finish/fact_view.rs`, `finish/answer.rs`); the gate reads
this crate only through G1's per-crate split, which places instructions by source file through the work orders' map
(`checks/crate-map-from-moves.py`), so nothing here must be kept. [changed: REVIEW 29 Nov: G2: stated]

## 9. Checks
IMPORTS: table, measure
[changed: PROFILING 29 Nov: IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments` (profiling-beads/; PATTERN.md section 9)]
CROSSED: per cell
(DI 28 Nov, bead .114: `scheduler` goes: `Stores::worker` takes the table's `WorkerShare` (it implements `ryo_table::StoreFactory`), so decision 6 (the same-layer import) is no longer asked. No `symbols`: decision 5, Made 28 Nov.)
- **Directions.** outbound imports domain: `table` and `measure` (the injected kit; RECHECK 29 Nov: J3, D5: was "`table` alone", stale since the IMPORTS line above) (the traits it implements, their types, and `WorkerShare`, the
  table's word for the count the share divides by). [changed: REVIEW 29 Nov: D5, J3: was "and `scheduler` (`WorkerCount` ..)"; DI 28 Nov removed it, as IMPORTS above says] Not `language`: the language fills through the
  table listing's `TableFill`. Not `relations` and not `tree` (Made 28 Nov): the tree is `domain/tree`'s, and
  relations was imported only for the tree's words. Outside crates:
  `rustc-hash` (the index's map, as today); nothing else.
- **No layout word in a signature.** None: the concrete types are opaque, every field private; no slice of words,
  `Vec<Vec<_>>`, `Rc` or pool appears.
- **How often it is crossed.** `Stores::new` once per run, `Stores::worker` once per job; `prepare` once per step per
  worker; `write`, `finish`, `release`, `distinct`, `gather`, `append`, `column` once per step's table [changed: REMOVED 29 Nov: `column_into` dropped, mechanisms.md M6]
  (per set; `column` once per column); `matching` once per probe key, as `native_probe` is today; `read` may be
  called per cell and builds nothing (a `Copy` pointer, spike F8); `cell` and `ColumnRead::at` **per cell**, as today's `Fact::cell` and `Column::at` are; `TableFill::column` (and `take`, decision 4 (i)) once per filled column. Every
  caller is generic over the store's type (`S: Tables`), so each per-cell call is a static,
  inlinable call across the crate under the release profile (`lto = "fat"`, `codegen-units = 1`), never `dyn`. The
  spike measures exactly this cost; D1 is the fix if it is too high. The language's fill sink is the one place the
  plan allows `dyn` (`TableFill`), crossed once per column of a fill (its `row` was dropped after review.md, so no
  `dyn` call per row).
- **Generics, not `dyn`.** No `dyn` in the listing. Not `Send`: by design (a table is released on its worker, a store
  restores its share on its thread); a caller that bounds `S: Send` cannot hold it (ADV 28 Nov, lint and project).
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
**Made 28 Nov (owner: make it now): neither the store nor the language: the tree is `domain/tree`**, which holds the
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
Why: Appendix A 3.12 and plan 8.2 list it as store code; the architecture review (B10) and the workshop log (row 11,
`CRATES-AND-CONTRACTS.md` line 34) place it in the lint use case.
What we get: the store owns one thing; the memory probe stays a port of the crate that enforces the process budget.
**My pick:** `MemoryPort` goes to inbound/lint as its own outbound port (with its sysinfo adapter); the lint listing
already carries it (review.md section C, lint api.txt:29). Nothing of it in this listing.
   Accepted 29 Nov (owner: accept all picks for now): `lint` measures process memory (`MemoryPort`), not the store.

**3. Where the pools live, what `release` means, and the spill adapter.**
Example: the tip keeps them thread-local (`static POOL`, finish.rs:159) and returns columns on `Drop for Table`;
main kept them in the worker's buffers (`FileBuffers.pool: KeptPool<Table>`) and gave them back explicitly, and had a
second store adapter that spilled to a directory (`facts::factory::spill`, chosen by the SDK's `Spill::Kept(path)`).
Why: thread-local pools are the measured policy (row 37) and need no handle in any call; pools inside the `Store`
value are explicit but make every table either carry a handle back (a pointer per table) or be released by hand.
What we get with thread-local inside the store: no change to the measured code; the `Store` value is the share
(today's `PoolBudget`); callers may call `release` or drop, and the contract test pins both. A later move to pools in
the value lands inside this crate only, since callers already go through `release`.
ADV 28 Nov: "a later move lands inside this crate only" holds only if each table and writer carries a handle to its
pool, because `Tables::Writer` has no lifetime and cannot borrow the `Store`; the move would add a pointer per table.
**My pick, made 28 Nov (owner: make it now):** thread-local inside the store; `Store` made on the job's thread by
`Stores::worker(active)`; main's `KeptRoom` and `Poolable` kept as the store's crate-internal contracts, restated over the
size classes. No spill adapter is built (no bar asks for it; the tip holds carried rows in memory); the port contract
test takes the adapter as a parameter (`check(adapter)`, as main's), so a second adapter needs no new test.

**4. What the table listing must add for the store to keep its gains** (lines for the table sheet; none is in this
listing).
Example and line for each: (a) **D1** column cursor, if the spike asks: `fact_view::Column::at` (fact_view.rs:30)
is today's cursor. (b) **D2** prepared shape, always: finish.rs:142 "never copied per table", and the room hint the
tip passes to `with_rows(.., n)` and the pooled/plain choice (`retained`) belong on it. (c) **open and close a
tree** on `Tables` (`type Tree: TreeRead`, `type TreeWriter<'t>: TreeWrite`, `fn tree(&mut self, kinds: Count)`,
`finished`): today's `builder`/`finished`; without them a generic caller cannot make a tree. (d) **a sendable packed
table** (`type Packed: Send + Sync`, `fn pack(&mut self, Self::Table) -> Self::Packed`, and a reader over it):
row 18's packed blocks and project's shared populations (`WorkerBlock = ColumnBlock<Arc<[Words]>>`, population.rs:169)
need it, since a `WorkerTable` never leaves its worker. (e) **`Tables::Table: Clone` as a shared handle**: callers
hold `Rc<Table>` today and the store recycles that allocation (`recycle::rc`, recycle.rs:104); with the bound, the
sharing and its recycling stay in the store. (f) **the width of `RowNumber`**: the store's row lists and indexes
are `u32` (`Index.rows: Vec<u32>`); the table listing's `RowNumber(pub usize)` doubles them (spike finding F2).
(g) **a per-worker maker** (`trait` with `type Store: Tables; fn worker(&self) -> Self::Store`, `Send + Sync`):
main's `FactsPort::worker` (interface.rs:18) as a generic, so lint hands each worker a store without naming this
crate. (h) **`TableFill::column` taking the column by value**: today's `FilledColumn(pub Vec<CellWord>)` is lent
without a copy (row 25); with `&[CellWord]` the store copies every filled column once.
(i) ADV 28 Nov: **`TableFill::take(&mut self) -> Vec<CellWord>`**, the next column of this shape's spare, cleared,
room kept: the tip's `Packet::spare` per relation (packet.rs:157, :231); without it (h) trades the copy for an
allocation per filled column per file. (j) ADV 28 Nov: **`TreeRead::starting_at` / `ending_at(&self, Offset) ->
&[Position]`**: the tip's `FileVersion.by_start`/`by_end` probes (`native_probe`, finish.rs:1060), built once per file
version; without them each caller rebuilds them (row 22). The probe by line stays execute's.
Why: each is a live property of the tip, or of main's designed port, that the drafted `Tables` cannot express.
What we get: the six store gains keep their mechanism behind the port.
ADV 28 Nov, state of each: (a), (b), (e), (f) and (h) are taken by the table listing after its adversarial review
(`ColumnRead`, `Prepared` with `write(&Prepared, RowCount)`, `Table: Clone`, `RowNumber(pub u32)`, `column(Vec<CellWord>)`);
(d), (i) and (j) were taken by the system review (S1-S3).
**Made 28 Nov (owner: make it now):** (c) closed by the split: the tree is `domain/tree`'s and opens with the inherent
`ryo_tree::FileTree::writer`, so `Tables` carries no tree line; (j) lives on `ryo_tree::TreeRead`; (g) is the opener
closure lint and project already take (`St: Fn(ryo_scheduler::WorkerCount) -> S + Sync`, project api.txt `run`), so no
per-worker trait is added to the table listing. Every item (a)-(j) now has its line or its reason.

**5. Who translates a language's words into the run's.**
Example: a filled column holds the file's words, and the reader translates them on every read
(`    Words(&'a [CellWord], &'a [u32], &'a rustc_hash::FxHashMap<u32,u32>, u32),`
`@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:25`), with a cache once a column is read often
(`cached`, fact_view.rs:133); node words drop a file part (`value as u32`, fact_view.rs:36).
Why: if the translation stays, `read` needs a translation handed in (no slot for it in `Tables::read`) and the
store imports `symbols`; the symbols sheet's decision 3 (a language interns into a layer of the run's dictionary)
removes it.
What we get with symbols decision 3: a filled table is a plain `WorkerTable`, read with no translation and no cache;
`IMPORTS` stays `table, scheduler`.
**Made 28 Nov (owner: make it now):** the symbols sheet's decision 3 (one dictionary, a language interns into the
worker's layer) is taken there, so the store drops the translation and never imports `symbols`. Measured at the gate:
symbols decision 3's bar (CPU on Python, TypeScript, Rust and Tastemaker no worse than build 139 beyond each cell's noise floor (gate-outcome.md; the Tastemaker check floor only: it measures the old SDK while Tastemaker stays pinned)).
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M13): the store keeps build 139's translation: a lent Symbol column is translated into the run's numbers once per column through the word cache (`fact_view.rs`; `packet.rs:376-392`; perf row 39), and the language keeps its `FileWords`. The pick above is withdrawn.]

**6. Same-layer import: the store imports the scheduler's `WorkerCount`** (review.md B10).
Example: `Stores::worker(&self, ryo_scheduler::WorkerCount)` (ADV 28 Nov: the job's active workers); `pub struct WorkerCount(pub u32);`
(`core/src/outbound/scheduler/types.rs:14` at the tip) is the scheduler's word for the count the pool's share divides
by (perf row 54). Why: PLAN section 4 lets outbound import only domain; Appendix A 2 and `check-graph.py` let outbound
import outbound. The alternative, a store-owned count, defines the concept twice; a bare `u32` loses the type. What we
get if ratified: one word for the count, given once by the edge; the edge is acyclic (the scheduler imports no Ryo
crate). **Review's recommendation, which this draft follows:** the owner ratifies "same-layer imports allowed when
acyclic" and PLAN 4 says so; otherwise `WorkerCount` moves down to a domain crate both can import, and this edge goes.
7. Every table line rests on the speed measurement. Measured at the gate: **instructions in this crate no more than +0.2% on fastapi and dagster against build 139** (variant C ran: -0.068% / -0.294%, marked invalid by its noise bound), with `pack`/`lend` inside the same image. [changed: CONSIST 28 Nov: numbered here so every decision has one number, DECISIONS.md]
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): with `pack` (build 139's `World::carry`), `renumber`, `answers` and `column_into` inside the same image; no `lend`. The pick above is withdrawn.] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): no `column_into` in the image; the keyed antijoin's keys are read by cursor]

**8. How a file's word map reaches the store's translation** (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.153; checklist F1, K2).
Example: decision 5's MOVE line keeps build 139's translation here: a lent Symbol column is read through the word cache once
per column, `    Words(&'a [CellWord], &'a [u32], &'a rustc_hash::FxHashMap<u32,u32>, u32),`
`@2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:25` (the cells, the base words' run ids, the file's own words'
run ids, the base count), the run ids made once per file by the packet (`reader_run/packet.rs:104-120`). No listing line hands
those maps to the store: `TableFill` has `take` and `column`, `Tables::write` a shape and a room. The symbols listing says the
column's caller translates; the language listing and this sheet say the store does.
Why: without a way in, `tests/translation.rs` and perf row 39 (django 16.29 -> 13.93 CPU-s) have nothing to hold, and a builder
would invent the call.
What we get with the pick: build 139's mechanism moved whole: the cache and its one-pass translation stay behind the cursor
(`WorkerColumn::at`), nothing is copied out, execute makes the map where the packet makes it today.
**My pick:** the store translates; execute hands it the file's map once per file through one table-listing call, e.g.
`Tables::write_filled(&mut self, &Self::Prepared, ryo_table::RowCount, &ryo_table::WordMap) -> Self::Writer`, with `WordMap` an
opaque table value made by execute from the file's `Dictionary` and the worker's. Needs table, execute and symbols (review.md).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the store translates, as `fact_view` does today: execute builds the file's `ryo_table::WordMap` from the file's `Dictionary` and the worker's (`Dictionary::base`, `FrozenDictionary::same`, as packet.rs:104-120) and hands it once per file through the table listing's one call `Tables::write_filled(&mut self, &Self::Prepared, RowCount, &WordMap) -> Self::Writer` (through `FileBuffers::write_filled`); answers' Symbol cells are then the run's words, decoded through `ScanScratch::symbols`.

## 11. Not checked
- The spike: not run (`domain/table/spike.md` absent). Every `impl ryo_table::*` line is UNPROVEN; whether per-cell
  `cell` through the reader costs more than +0.2% instructions is exactly its question.
- Whether pools inside the `Store` value (decision 3's alternative) cost anything against the thread-local pools: not
  measured.
- The row-count hint: taken (`write(&PreparedShape, RowCount)`, ADV 28 Nov); the five `retained` sites outside the
  store (frontier, contribution, demand, subject_scope, packet) now take pooled columns: not measured. MOOT 29 Nov: mechanisms.md M47 keeps them unpooled through `write_retained`. [changed: MOOT 29 Nov]
- `TableFill::take` (decision 4 (i)) and the spare per `PreparedShape`: drafted from `Packet::spare`, not measured; the
  python `fillers` bench's `growth-percent` is the measure once its lock exists.
- Lint's opener calling `Stores::worker` with the job's active count: lint's listing still has `Fn() -> S` and
  `S: Send`; the conflict is named in adversarial-review.md, not resolved on lint's sheet. FACT 29 Nov: resolved by DI 28 Nov (bead .114): lint's listing has no `Fn() -> S` and no `S: Send` (`grep`), the edge hands `Stores` (the table's `StoreFactory`, store api.txt:51-53) to each service at `new`, and execute opens each worker's store with its share, `ScanWorkers::open(.., WorkerShare)` (execute api.txt:49, :116), build 139's `PoolBudget::for_workers(shards.len())` per shard (mechanisms.md M22). [changed: FACT 29 Nov: was "not resolved"]
- `matching` versus the tip's index callers: I counted 18 lines naming `Index::build`, `table_index` or
  `fact_list` but did not read each to see how many key on one column (which `matching` serves) and how many on
  several (operators' scratch). FACT 29 Nov: read: of the 17 call lines (outside the definitions), 14 key on one column: `fact_list(i, c)` 9 (`@2a207464c:crates/ryo/crates/executor/src/finish.rs:1091`, :3543, :3561, :3568, `finish/cold_pred.rs:324`, `finish/view_entry.rs:72`, `finish/view_probe.rs:191`, and inside it :1026, :1028), `Index::build` over one fact column 2 (:1064, :1074), `table_index(.., &[col])` 1 (:4037), `index_of`'s one-column arm (:3931): `matching` serves them; 3 key on several columns, the select kernel's equijoin over `tab_cols` with `key_of` (`finish.rs:2860`, `finish/select_kernel.rs:943`, `index_of` :3933): operators' scratch. [changed: FACT 29 Nov: was "did not read each"]
- The tree's open items (the `node_table` functions, main's `Elements`) are `domain/tree`'s since 28 Nov (its section
  11); every one of the 42 functions has a fate there.
- The 160 public items at the tip are a count over the line ranges chosen in section 3 (`finish.rs:100-292` and
  `:3784-3990`, `population.rs:36-370`, `fact_view.rs:1-175`, `file_version.rs:1-129`); a different cut gives a
  different number. Struct fields were not counted.
- The python `fillers` bench's other users of `NodeTable` (`ryo_python::fixtures`) and the go provider bench were not
  read. FACT 29 Nov: read at 2a207464c: the fillers bench makes a `NodeTable::default()` per walk and reads `element_count` (`languages/python/benchmarks/provider/performance/fillers/bench.rs:54-152`); `ryo_python::fixtures` builds one in `projects.rs:182` (`notes_of`), `syntax_files.rs` (`node_count`, `parent_of`, `subtree_end_of`) and `table_laws.rs` (`node_count` and the node laws): each is `ryo_tree::FileTree` and `TreeRead` after the split (mechanisms.md M43), none a store call; the go provider bench names no `NodeTable`. [changed: FACT 29 Nov: was "not read"]
- Whether `retained` (unpooled columns) is used only for tables that outlive the file: inferred from the 7 call
  sites' files, not read. FACT 29 Nov: read: six outlive the file (the frontier carry `@2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:129`, `Population::full` and `probe` `finish/population.rs:418`, :561, contribution's gather `finish/session/contribution.rs:368`, demand's edges `finish/session/demand.rs:527`, subject scope's restrict on the carried rows `finish/subject_scope.rs:170`), and one is per file: the packet's transposed fill handed to the run (`reader_run/packet.rs:572`). All seven keep build 139's plain columns through `write_retained` (mechanisms.md M47). [changed: FACT 29 Nov: was "inferred"]
- Main's allocation tests outside operators and language (core, `execution_runtime`, the nine languages): counted, not
  read; whether any of them judged the pool. FACT 29 Nov: read: `core/tests/allocation.rs` (big blocks bounded by workers and rules; inbound/lint/tests.tsv:117-118), `execution_runtime/tests/allocation/main.rs` (a stored population read copies no words; it had no row, now restated in tests.tsv against `Population`), and the nine languages' `tests/allocation.rs` (a read allocates as the parser does; languages/tests.tsv); none names a pool (`grep -ci 'pool|recycl'`: 0 in each, f4ae3bd802), so none judged it. [changed: FACT 29 Nov: was "counted, not read"]
- No build was run; no `tm check` on a skeleton of this listing. `check-quotes.py`, `check-graph.py` and
  `check-types.py` were run over the folder for this revision; `check-types.py` now skips `# NO LONGER PUBLIC`
  sections, so the tip's `finish::Table` and `PoolBudget` listed there by both this sheet and the table sheet are no
  longer reported. The pool items (`POOL_CELLS`, `CLASSES`, `take_col`, `PoolBudget`) are this crate's to retire.
- Main's facts port: its 9 contract rows were read by name only, its adapters' bodies and the `ColumnsMut` /
  `ColumnsView` it hands out were not read; how the spill adapter decides what to spill was not read; whether
  anything at the tip replaced its `keep`/`finished` other than `World` and `population.rs` was not checked. FACT 29 Nov: read at f4ae3bd802: the facts port has eight calls (`worker`, `finish`, `columns_mut`, `rows`, `keep`, `release`, `finished`, `kept`/`sources`, `execution_runtime/src/outbound/facts/interface.rs:18-88`; ledger rows 12, 34, 74 give its traits' fates); the spill adapter writes what a worker keeps for the cross-file finish to an unlinked `.ryo_spill` file, flushing at 1 MiB, and reads a bucket back when asked (`adapters/spill/adapter.rs`, `constants.rs`). At build 139 nothing else replaced `keep`/`finished`: `World::carry`, `transfer`/`receive` and `population.rs` are the whole mechanism (mechanisms.md M3-M5), and there is no spill (`git grep -i spill` over `crates/ryo/crates`: one doc word in the SDK). [changed: FACT 29 Nov: was "not read", "not checked"]
- Main's facts bench was read for its doc and its one `#[divan::bench]`; its figures were not looked up.
- Build 133 was not read for this crate (nothing of the store existed there that is on neither side, as far as the
  inputs say). FACT 29 Nov: read: build 133 carries build 139's store code: `finish/population.rs` (710 lines), `fact_view.rs` (214) and `recycle.rs` (133) have the same lengths at f0219b3b3 and 2a207464c and differ by two lines (a refusal's type); `finish.rs` is 4,468 against 4,388. So nothing of the store is at 133 alone. [changed: FACT 29 Nov: was "not read"]

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- `renumber` takes `ryo_table::FileRenumbering`, `WordRenumbering` (item 1). moves.tsv claims answer.rs 1-58, 101-198, 232-260, 268-341 (`answer_rows/value.rs`) and population.rs 374-571 (`population/value.rs`), 572-673 (`carried_block/value.rs`); execute's, symbols' and project's rows cite them (item 3). tests.tsv runs the table's `store_factory/fixtures/contract.rs` cases over `Stores` (table's item 1). perf-gains.tsv row 9 names `StoreFactory::worker(WorkerShare)`. Section 5's `lend` lines are the record (M4). DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) 13.8 (the word map).

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.13; locked spec profiling-beads/13-store.md; PATTERN.md section 9)

Takes the kit: `Stores::new` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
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
- the answer words behind their lock (`answer::Words`): none: per-row
- `Tables::read` (`WorkerReader`, a pointer copy): none: per-cell
- `WorkerReader::cell`: none: per-cell
- `WorkerColumn::at`: none: per-cell
- `WorkerReader::kind`, `WorkerReader::rows`: none: per-cell
- `WorkerReader::column` (the cursor, matched once per column): none: per-cell
- `WorkerReader::matching` (`Index::get`): none: per-row
- `WorkerWriter::row` (`Table::push_row`): none: per-row

Swappable parts injected through `new`: swap the store as a whole (columnar, packed, another pool policy).

The column pool is injected through `new`: `Stores::new(P, I)` with `P: ColumnPool` (`take`, `give`; `src/domain/column_pool/`), build 139's thread-local size-class pool `ColumnPoolService` its one implementation, moved as it is; `ColumnPoolService` itself carries no point (per column taken or given back; enclosed by `store.tables.write` and `store.tables.release`). [changed: RECHECK-SHARED 29 Nov: N52 (PATTERN.md section 9 rule 5 names a pool); was "not injected on its own" (profiling-beads/13-store.md:46, superseded)]
