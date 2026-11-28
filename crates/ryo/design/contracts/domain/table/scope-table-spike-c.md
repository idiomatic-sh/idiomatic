PROCEED
BEADS: ryo-fmx3.1.13.23.4.78

# Scope: the table spike, variant C (the revised contract on the three hot paths, measured)

A throwaway measurement on the existing local branch `claude/spike-table-port` (head `787ebee244`, worktree
`/workspaces/ryo-spike-table`, never pushed or merged), under the owner's approval of the table spike ("table spike is
fine", bead notes 28 Nov). It changes `table_port.rs` and `table_store.rs` to the revised listing (`domain/table/api.txt`,
the lines tagged ADV) and routes the same three hot paths through it. Its product is `domain/table/spike-c.md`: a number,
the mechanism split, the crossing counts and the lines it proves or refutes. The code is deleted with the branch.

Inputs read: `briefs/table-spike-c-scope.md`; `domain/table/sheet.md` (sections 5a-5c) and `api.txt` as revised;
`adversarial-review.md` (its "What the third spike variant (C) must prove" list is the acceptance); `spike.md` (A and B,
F1-F9); `scope-table-spike.md`, its two in-file reviews and `scope-review-table-spike.json`; `briefs/COMMON.md` item 5;
`review-criteria.md`. Code read only with `git -C /workspaces/idiomatic-public-benchmark show|grep|diff` at `2a207464c`
(the tip), `03bc6b2660` (B) and `787ebee244` (B plus counters). None was missing.

Measured by this scope (read-only, on the first spike's kept traces): the mechanism split of B against its control with the
exact grouping rule this scope's acceptance uses (section 2.8). It reproduces every NOT TESTED share of spike.md to the
instruction (native_get 6,528,723; view_probe 192,549,061; union 133,817,726), so the parser is the same one spike.md used.
Every `@rev:path:line` quote (13) and 16 further line references were re-checked with `git show | sed -n` or `git grep -n`: 0 wrong.

---

## 1. Should it happen

**What it gets the goal.** Every contract sheet is drafted against the table contract, and api.txt:8 marks the whole
listing UNPROVEN until a spike records a pass. Variant B failed (+0.465% fastapi, +0.494% dagster against build 139;
spike.md:1, :30-31). The adversarial review traced B's excess to three uses of the contract, changed the contract
(A2-A5, N1) and wrote what C must prove (adversarial-review.md:81-102). C is the only step that turns those revised lines
from UNPROVEN into measured; the rip-and-replace build (PLAN) cannot start its sheets on a table contract that is known to
cost +0.5%.

**Step or detour.** A step. The branch is an owner-approved throwaway (criterion 10 met by design: nothing lands; the
product is lines on the sheet). Cost: about 250 changed lines on top of B (guess) and about 75 minutes of wall time, most
of it Callgrind on dagster (19 min a count, measured: spk139a dagster 16:03-16:22 on 28 Nov).

**Planned and in-flight work.** No other bead touches these files; the trunk stays frozen at build 139 and is only read.
The inputs problem that blocked fastapi, django and pandas in round 1 is closed: `g59latest63-{fastapi,django,pandas}.root`
point at `build/corpora/<c>/root/...`, the three checkouts are pristine (`git status --porcelain` empty, checked now), and
build 139 equals the archived references on all three (`runs/fmx77-restore-{django,pandas,fastapi}-gate.json`:
`equal: true, archived_equal: true`, 17:35 UTC 28 Nov).

**What B's traces already say about C (measured now, dagster / fastapi, exclusive Ir against B's control, share of the
control's total; grouping rule of 2.8):**

| Group | B against control | Reading |
|---|---|---|
| cell (`view_cols::cell`) | +0.567% / +0.173% | F8, the reader per cell: C's `Copy` reader removes it |
| dedup (`ksel_one` and every `::distinct`) | -0.000% / -0.026% | B's "+0.17 B" (spike.md:122) was a shift from `ksel_one` into its sort closure, not a cost; moving the loop into the store is a design fix that must not cost, not a gain |
| writer (`with_rows`, `empty_rows`, `take_col`, every `::gather`) | +0.103% / +0.085% | the guessed room (F9): C's `write(.., RowCount)` removes it |
| alloc (jemalloc) | +0.045% / +0.083% | follows the writer's room (`take_col` misses) |
| callers (the routed functions) | +0.020% / +0.036% | small |
| paths (`std::path`) | -0.016% / +0.106% | **unexplained**; fastapi only; noise between two counts of build 139 was +0.012% |
| fact_view | +0.009% / +0.003% | D1 holds |

So C should land near the control on dagster (adversarial range -0.25% to +0.05%) and near +0.1% on fastapi if the
unexplained `std::path` residual stays: under the bar, with little margin. That residual is a named watch item (MECH
`paths`), not a design input.

---

## 2. The design

### 2.0 Behaviour (BDD), drafted first

A pure refactor on a throwaway branch: no user-visible behaviour is added, changed or removed. Each scenario maps to a
tool that already exists; no runner, feature file, test or Tastemaker asset is added.

```gherkin
# changed: none (refactor). Proved by the existing gate: price.py gate, findings byte-equal
Scenario: findings are unchanged on the five Python workloads
  Given variant C's vec and its count build, each built by images.sh from its commit
  When price.py gate runs django, pandas, fastapi, dagster and cases with ONE_PATH_IMAGES set to it
  Then each prints "<workload> gate True <cpu> <peak_mib>"
  And django, pandas and fastapi are also equal to the archived references (archived_equal true)

# new measurement, not behaviour. Proved by price-line-run.py cg (Callgrind)
Scenario: the revised contract costs at most +0.2% instructions
  Given build 139's vec (/workspaces/ryo-reference-images/2a207464c, sha256 e7917459...) and the control rebuilt from 2a207464c
  When C's vec runs fastapi and dagster under Callgrind
  Then C is at most +0.200% against build 139 and at most +0.200% against the control on both, or RESULT is FAIL

# measurement validity (the round-1 lesson: dagster counted twice). Proved by the same tool
Scenario: the measurement is calibrated
  Given build 139 counted twice on fastapi and twice on dagster
  Then each pair differs by at most 0.05%
  And the control differs from build 139 by at most 0.05% on fastapi, and on dagster by at most 0.05% (OK) or 0.10% (DRIFT)

# the review's item 3. Proved by callgrind_annotate on the control and C traces
Scenario: each removed cost is gone by mechanism
  Then cell, dedup, writer, callers, fact_view, alloc and paths each move at most 0.05% of the control's total, routed at most 0.10%
  And any group outside its bound carries a TEACHES line

# the review's item 4. Proved by the count build's TABLE_PORT_CROSSED
Scenario: the crossings move as the design says
  Then on dagster distinct is crossed, owned_cell is about 0, fact_cell is B's 30,296,803 within 1%, and write + distinct is B's 755,324 within 1%

# the review's item 5. Held by the compiler and the acceptance greps
Scenario: readers and cursors are Copy and borrow only the table
  Then table_port.rs has "Reader<'t>: TableRead + Copy" and "ColumnRead: Copy", and the caller files add no bare "{" block

# held by the acceptance script
Scenario: the branch is thrown away
  Then claude/spike-table-port has no remote branch and no upstream, and main does not contain it
```

### 2.1 Concepts and placement

The executor is a flat proof-of-concept crate with no nu-hex layers (PLAN 10.5); placement is by file role in `finish/`,
as in round 1, and both spike files go with the branch. Base: B (`03bc6b2660`) plus exactly the revised lines A2-A5 and
N1 (adversarial-review.md:82-87). Not changed from B: the knock's cursor per call for multi-key keys, the keyed read's
`column_into` copy, `prepare` building fresh `Names`/`Tys`, `FactRead::from(fact)` named directly (F5, N7).

| Concept | In B (03bc6b2660) | In C | Why |
|---|---|---|---|
| the table contract | `table_port.rs`, api.txt as of round 1 plus D1/D2 | `table_port.rs`, the revised listing (2.3) | the one file a kernel may name |
| a reader's per-table state | `OwnedRead`/`FactRead` hold `shape: OnceCell<Shape>` (`shape: OnceCell<Shape>,  @03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:22`) | none: `#[derive(Clone, Copy)]` readers over `&Table` / `Fact<'a>`; `kind(column)` answers from `Table.tys` / `Fact::ty` (`pub fn ty(self, column: usize) -> Ty {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:166`) | A2: `Copy` makes state and drop glue a compile error (E0204) |
| rows as a set | ksel_one's sort compares rows through `rd.cell(..)` (B select_kernel.rs:1185) | `TablePort::distinct`, the tip's loop moved verbatim into `table_store.rs` with per-worker scratch | A3: one call per set; a dedup change lands in the store alone |
| a writer's room | guessed at the first gather (`w.table.get_or_insert_with(\|\| Table::with_rows(names.clone(), tys.clone(), rows))  @03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:195`; pipes escaped for the table) | `write(&Prepared, RowCount)` takes the columns with the caller's room | A4: each site passes what the tip passes |
| a reader's borrow | of the store (`read(&'t self, ..)`), hence the F3 blocks | of the table only (`read(&self, &'t Table) -> Reader<'t>`) | A5 |
| a row's number | `RowIndex as RowNumber` (usize) widened per gather by `row_numbers` (`pub fn row_numbers<T>(rows: &[u32], f: impl FnOnce(&[RowNumber]) -> T) -> T {  @03bc6b2660:crates/ryo/crates/executor/src/finish/table_store.rs:83`) | `RowNumber(pub u32)`, `#[repr(transparent)]`; a `&[u32]` list is viewed as `&[RowNumber]` with no copy (`rows_of`, decision 1) | N1 |
| the shared table handle | `Rc<Table>` held by callers | unchanged: `type Table: Clone` is on the trait, `Store::Table` is the tip's `Table` (a deep `Clone`), callers keep `Rc` | NOT TESTED [shared_handle] (adversarial-review.md:86) |

**Every existing copy, swept, with its disposition** (round 1's sweep, scope-table-spike.md 2.1, stands for the reads;
the rows below are the concepts C changes). The builder's sweep starts here.

| Concept | Copy | Disposition |
|---|---|---|
| rows as a set | ksel_one's dedup, select_kernel.rs:1138-1172 at 2a207464c (`idx.sort_unstable_by(\|a, b\| {  @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:1147`; pipes escaped for the table), and B's by-`cell` rewrite of it | **routed**: moved verbatim into `<Store as TablePort>::distinct`; ksel_one keeps only the decision `set && n >= 2` (when a step is a set is the operators' decision, sheet 5a) |
| | `pub fn distinct(t: Table) -> Table {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3720`, called at finish.rs:2058 and :3002 (the interpreter's union and select) | **NOT TESTED [distinct_interp]**: not on the three paths. Its share is 0 by symbol (inlined into its callers; a lower bound). After C the tip still has two loops for this concept (Store::distinct, finish::distinct), as it had two before (ksel_one's, finish::distinct): no new copy |
| | main's `pub fn kept_once(table: &mut Table) {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/distinct_rows/service.rs:20` | not on this branch; owned by the table sheet's decision 6 |
| dedup scratch | `pub seen: FxHashSet<u64>,  @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:307`, its trim at :334-336, and ksel_one's `seen`/`idx`/`kept` parameters fed `&mut b.seen, &mut b.left, &mut b.right` at :784 | **routed**: `Bufs::seen` and its trim are deleted; one thread-local scratch in the store holds `seen`, `idx`, `kept` with the same 1<<16 trim; `b.left`/`b.right` stay (kernel 2 uses them, :719, :837-838) |
| a writer's room | ksel_one `self.empty(run, node)` then `col.reserve(n)` (select_kernel.rs:1110, :1114 at the tip) | **routed**: `write(&kp.shape, RowCount(0))`, `gather` reserves its rows |
| | antijoin `let mut out = Table::with_rows(l.names.clone(), l.tys.clone(), keep.len());  @2a207464c:crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:223` | **routed**: `write(&pr.shape, RowCount(keep.len()))` |
| | the antijoin's prepared empty table (`Table::with(..)` at the tip; `store.write(&shape).finish()` in B) | **routed**: `write(&shape, RowCount(0)).finish()` |
| | ksel_one's second table for the dedup, `self.empty(run, node)` (room 0) | **routed**: inside `distinct`, `Table::with_rows(t.names.clone(), t.tys.clone(), 0)` |
| | B's `table_of` (B table_store.rs:193-196) | **deleted** |
| | the tree-view fallback in ksel_one; the raw writes of finish.rs:1835, :1902, :2975, contribution.rs:371, select_kernel.rs:1091, view_pair.rs:95 | unchanged: NOT TESTED [tree], [raw_writes] |
| a reader's state | B's two `OnceCell<Shape>` fields; `FactRead::shape`'s panic (table_store.rs:163 at B) | **deleted**; `shape_of` stays (used by `prepare` callers only) |
| a column's kind | `Fact::ty` (fact_view.rs:166), `Table.tys` (finish.rs:150) | read behind `kind`; no routed caller asks (B called `shape` 0 times) |
| a row's number | B's `row_numbers` and its thread-local; the `RowIndex as RowNumber` re-export | **deleted**; `RowNumber(pub u32)` defined in `table_port.rs`. `ryo_values`' `RowIndex(pub usize)` (values/src/domain/rows/types.rs:4; used at table_words/types.rs:68) is untouched: not executor code, and the final crate's sheet merges the two |
| a reader's borrow | B's three blocks (antijoin keyed read, around `knock`, ksel_one's dedup; the comment `// finding F3: ...  @03bc6b2660:crates/ryo/crates/executor/src/finish/select_kernel.rs:1180`) | **deleted** (the acceptance finds 3 bare `{` lines in B's diff and requires 0 in C's) |
| the shared handle | `return l.clone();  @2a207464c:crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:217`, `pub fn rc(t: Table) -> Rc<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish/recycle.rs:104`, select_kernel.rs:785 | **NOT TESTED [shared_handle]**: callers keep `Rc<Table>` |

### 2.2 Structure (spike branch only; executor flat, no nu-hex layer; marks against B at 787ebee244)

```
crates/ryo/crates/executor/src/
├── finish.rs                     (unchanged since B: `pub mod table_port;` `pub mod table_store;`)
└── finish/
    ├── table_port.rs             ~ contract: Table: Clone, Reader: TableRead + Copy, Prepared, read(&self, &'t Table),
    │                               write(&Prepared, RowCount), distinct; TableRead::kind for shape; ColumnRead: Copy;
    │                               RowNumber(pub u32) defined here
    ├── table_store.rs            ~ store: Copy readers (no OnceCell), Writer { table } taken at write, distinct (the tip's
    │                               ksel_one loop, thread-local scratch), rows_of (decision 1); - row_numbers, - table_of
    ├── select_kernel.rs          ~ ksel_one: write(.., RowCount(0)); dedup = store.distinct(out); - ALL_COLS;
    │                               - Bufs::seen and its trim; ksel_one loses seen/idx/kept; call at :784 follows
    ├── antijoin_kernel.rs        ~ prep: write(.., RowCount(0)); gather: write(.., RowCount(keep.len())) and rows_of;
    │                               - the two F3 blocks; RowNumber(i as u32)
    ├── view_cols.rs              ~ RowNumber(row) at the three routed sites
    ├── fact_view.rs                unchanged (reused)
    └── symbol_predicate.rs         unchanged
crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs   - in the revert commit, + again in the count commit
```
Evidence repository: `+ build/ports/stage2/contracts/domain/table/spike-c.md`; the tools write, as always,
`build/one-engine/runs/price-line/spc*/` and `build/one-engine/runs/spc-*-gate.json`.

### 2.3 Interfaces and contracts

**`finish/table_port.rs`, whole file (THROWAWAY).** These are api.txt:16-46 as revised; the tree traits, `TableFill`,
`column_number`, `NameText` and `TableError` are left out (not on the three paths; not among A2-A5/N1).

```rust
pub use crate::languages::{CellKind, CellWord};                                      // unchanged from B
pub use ryo_values::domain::plan_parts::types::ColumnIndex as ColumnNumber;          // unchanged from B
pub use ryo_values::domain::rows::types::RowCount;                                   // RowIndex no longer re-exported

/// A row's number: the tip's u32 row lists, so a selection list is a [RowNumber] and no gather widens it (N1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct RowNumber(pub u32);                                                       // @new (api.txt:95)
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ColumnName(pub Box<str>);                                                 // unchanged
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shape { pub columns: Vec<(ColumnName, CellKind)> }                        // unchanged

pub trait TablePort {
    type Table: Clone;                                                               // ADV A6 (bound only; see shared_handle)
    type Reader<'t>: TableRead + Copy where Self: 't;                                // ADV A2
    type Prepared;                                                                   // ADV (B's D2, renamed)
    type Writer: TableWrite<Table = Self::Table>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;   // ADV A5
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;     // ADV A4
    fn distinct(&mut self, table: Self::Table) -> Self::Table;                       // ADV A3
    fn release(&mut self, table: Self::Table);
}
pub trait TableRead {
    type Column<'c>: ColumnRead where Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Column<'_>;
    fn kind(&self, column: ColumnNumber) -> CellKind;                                // ADV A2: replaces shape()
    fn rows(&self) -> RowCount;
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    fn column_into(&self, column: ColumnNumber, into: &mut Vec<CellWord>);
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
}
pub trait ColumnRead: Copy { fn at(&self, row: RowNumber) -> CellWord; }              // ADV A2
pub trait TableWrite {                                                               // unchanged; gather/append append rows (F4)
    type Table;
    fn row(&mut self, cells: &[CellWord]);
    fn column(&mut self, cells: &[CellWord]);
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    fn append(&mut self, from: &impl TableRead);
    fn finish(self) -> Self::Table;
}
```

**`finish/table_store.rs` (the implementation).** Every field private; no inherent method except `From`; code outside
reaches a table only through the traits (or `rows_of`, a free function over `&[u32]`).

```rust
pub struct Store;                                                      // ZST, as in B
#[derive(Clone, Copy)] pub struct OwnedRead<'t> { table: &'t Table }
#[derive(Clone, Copy)] pub struct FactRead<'a> { fact: Fact<'a> }
pub struct Prepared { names: Names, tys: Tys }                         // as in B
#[derive(Clone, Copy)] pub struct OwnedColumn<'c>(&'c [u64]);          // as in B, now Copy
pub struct Writer { table: Table }                                     // columns taken at write
impl<'a> From<Fact<'a>> for FactRead<'a>;
pub fn shape_of(names: &[String], tys: &[Ty]) -> Shape;                // as in B
fn kind_of(ty: Ty) -> CellKind;                                        // as in B
pub fn rows_of(rows: &[u32]) -> &[RowNumber];                          // decision 1: one `unsafe {` slice view, #[expect(unsafe_code, reason = ..)], SAFETY comment
struct Dedup { seen: FxHashSet<u64>, idx: Vec<u32>, kept: Vec<u32> }   // private; thread_local! DEDUP
impl TablePort for Store { type Table = Table; type Reader<'t> = OwnedRead<'t>; type Prepared = Prepared; type Writer = Writer; .. }
impl TableRead for OwnedRead<'_> { type Column<'c> = OwnedColumn<'c>; .. }
impl TableRead for FactRead<'_> { type Column<'c> = fact_view::Column<'c>; .. }   // fact_view::Column is already Copy
impl ColumnRead for OwnedColumn<'_>;  impl ColumnRead for fact_view::Column<'_>;
impl TableWrite for Writer { type Table = Table; .. }
```
Pinned bodies, so two builders write the same thing:
- `read(&self, t)` -> `OwnedRead { table: t }`. `write(&mut self, p, room)` ->
  `Writer { table: Table::with_rows(p.names.clone(), p.tys.clone(), room.0) }` (the tip's `empty_rows`,
  `pub fn empty_rows(&mut self, run: &mut Run, node: usize, n: usize) -> R<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1952`).
- `distinct(&mut self, t)`: in `DEDUP.with`, the tip's lines select_kernel.rs:1138-1172 with `out` read as `t` and `n` as
  `t.n`: one column -> `seen` hash; more -> `idx` sort by every column then by index, keep the first of each run, sort
  `kept`. If `kept.len() == t.n` return `t`; else a table `Table::with_rows(t.names.clone(), t.tys.clone(), 0)` with
  each column extended at `kept`, `n = kept.len()`. Then the tip's trim (`give_bufs`, select_kernel.rs:322-336):
  `seen` capacity > 1<<16 -> a new set; `idx`, `kept` capacity > 1<<16 -> new vectors.
- `kind(c)`: owned `kind_of(table.tys[c])`; lent `kind_of(fact.ty(c))`. `rows`, `cell`, `column`, `column_into`: as B,
  with `row.0 as usize`. `matching`: one cursor, `for r in 0..n` (not crossed).
- `Writer::gather`: per output column `j`, `let cur = from.column(columns[j]); col.reserve(rows.len());
  col.extend(rows.iter().map(|r| cur.at(*r).0))`; then `n += rows.len()`. `append`: one cursor per column, never
  `cell`. `row`, `column`: as B. `finish(self)` -> `self.table`. `release`: `drop`.

**Routed signatures** (the calling code stays concrete and makes `let mut store = Store;` once per function):
```rust
// antijoin_kernel.rs (Prep as in B: shape: Prepared, all_cols: Box<[ColumnNumber]>)
pub fn knock<R: TableRead>(pr: &Prep, l: &R, r: &R, w: &mut Work);                                   // body as B, RowNumber(i as u32)
pub fn gather<S: TablePort<Table = Table, Prepared = Prepared>>(store: &mut S, pr: &Prep, l: &Rc<Table>, keep: &[u32]) -> Rc<Table>;
// select_kernel.rs
pub fn ksel_one(&mut self, run: &mut Run, f: &File<'_>, node: usize, kp: &K, srcs: &[Src], sel: &[u32], all_used: bool) -> R<Table>;
// K as in B (shape: Prepared, tab_cols, base_cols, tab_width); Bufs without `seen`
// view_cols.rs: cell, retain_original, gather_ids, keep_where, gather_column: signatures as in B
```
**Never public and never added:** a method or associated type that hands out `&[u64]`, `&[CellWord]`, `&Vec<_>`,
`Vec<Vec<_>>`, `&Table`, a raw pointer or a storage index (as round 1); a reader field; a `{ }` block to end a reader's
borrow. `rows_of` hands out `&[RowNumber]`, which is the contract's own type, over the caller's own list.

### 2.4 Logical flow and primitives (operators' terms for the eventual crates)

1. **Select over a lent fact or a computed table.** `Exec::ksel_run_` (application service, unchanged) filters `sel`
   (`select_kernel::filter` over an owned table and `view_cols::retain_original` over a lent fact read through
   `Copy` cursors; the compiled filter first, NOT TESTED [cold_pred]).
   1. `Exec::ksel_one` (domain service) asks the port for a writer: `store.write(&kp.shape, RowCount(0))` (port
      `TablePort`, adapter `Store`; the step's prepared shape, a reused value made at prep).
   2. `w.gather(&reader, rows_of(sel), cols)` (port `TableWrite`; reader `OwnedRead` or `FactRead`, both `Copy` values;
      cursor `ColumnRead` per column per set; no row list copied).
   3. When the projection drops columns and `n >= 2`: `store.distinct(out)` (port `TablePort`, one call per set; the
      loop and scratch are the adapter's).
2. **Antijoin.** `antijoin_kernel::over` (application service) reads the left through `store.read(l)`.
   1. `knock(pr, &store.read(l), &store.read(&r), w)` (domain service generic over `TableRead`); no block.
   2. `gather(&mut store, pr, l, &w.keep)`: `store.write(&pr.shape, RowCount(keep.len()))`, `gather` at
      `rows_of(keep)`; the empty and all-kept answers stay the `Rc` the callers hold (NOT TESTED [shared_handle]).
3. **The per-cell read** `view_cols::cell` (domain service): `FactRead::from(t).cell(RowNumber(row), ..)`, a `Copy`
   value built per cell, the same call as the tip's `t.cell(col, row)` (`Fact::cell`, fact_view.rs:160).

### 2.5 The one path, and the one thing it must not do

- The routed functions are edited in place: no switch, no environment variable, no second `ksel_one`, `knock`, `gather`
  or dedup loop. The tip's `VEC_OLD_ANTIJOIN`/`VEC_OLD_SELECT` arms stay untouched (criterion 2), as in round 1.
- `Bufs::seen` is deleted with its trim: the dedup scratch has one home, the store (criterion 6).
- **It must not** add state to a reader or cursor (the compiler refuses: `Copy`), reach past the port for the dedup, size
  a writer by guess, widen a row list, or re-open the contract. Anything the compiler forces beyond 2.3: **stop**, write
  the exact line and why in spike-c.md under "Forced changes", and ask the PM for a re-scope.

### 2.6 Functions and line ranges that change (against B at 787ebee244 after the revert)

| File | What |
|---|---|
| table_port.rs | whole file (2.3) |
| table_store.rs | readers `Copy` without `OnceCell`; `kind`; `read(&self, ..)`; `write(.., RowCount)`; `Writer { table }`; `distinct` with `DEDUP`; `rows_of`; delete `row_numbers`, `ROWS`, `table_of`, both `shape` bodies |
| select_kernel.rs | imports; delete `ALL_COLS`; `Bufs::seen` (tip :307) and its trim (tip :334-336); call at tip :784; `ksel_one` signature and tail (tip :1106-1173): writer with `RowCount(0)`, `rows_of(sel)`, dedup = `store.distinct(out)`; `filter`'s `RowNumber(*r)` |
| antijoin_kernel.rs | `prep` empty with `RowCount(0)`; `over`: blocks removed, `RowNumber(i as u32)`; `knock`'s closures; `gather` |
| view_cols.rs | `RowNumber(row)` / `RowNumber(*x)` / `RowNumber(x)` in `cell`, `keep_where`, `gather_column` |

### 2.7 Isolation test and census

- **Replacing the implementation behind the seam:** `table_store.rs` only, as in B; a change to the dedup now lands there
  too (in B and at the tip it was `select_kernel.rs`): the aim-3 point of adversarial N6.
- **Adding the next kernel** (say union) behind the port: `union_kernel.rs` only.
- `.cols` outside the store: 188 lines in 34 files in B (`git grep -c '\.cols\b'` at 03bc6b2660: 196 in 35, of which
  table_store.rs 8); C keeps 188 in 34 (expected; spike-c.md reports the figure). Neither list grows; no census row runs
  on a throwaway branch. NOT TESTED ids rise from 15 to 17 by naming two existing unrouted copies, not by adding code.

### 2.8 Measurement: tools, the grouping rule, validity

Tools are round 1's, unchanged in role (scope-table-spike.md 2.8): `price-line-run.py ... cg` (Callgrind, the acceptance
count; run with `python3 -B`, spike.md:84), `price.py gate` (findings), `images.sh REV OUTDIR vec`, `lane.sh build`,
`wait-timing-window.sh`, `callgrind_annotate` (standard). New tags so no `cg.verified` of round 1 is reused: `spc139a`,
`spc139b`, `spc-ctl`, `spc-c`; gates `spc-c`, `spc-cnt`.

**The grouping rule (one definition; the acceptance carries it).** `callgrind_annotate --auto=no --inclusive=no
--threshold=100 TRACE`; every row but `PROGRAM TOTALS`; the function is the text after the source file
(`path:` prefix stripped, `[object]` suffix stripped). The rows sum to the trace's `summary:` exactly (checked on B's
traces). A row counts in the first group its function matches:

| Group | Pattern on the function | Bound (share of the control's total) |
|---|---|---|
| cell | `view_cols::cell\b\|TableRead>::cell\b` | 0.050 |
| dedup | `ksel_one\|::distinct\b` | 0.050 |
| writer | `with_rows\|empty_rows\|take_col\|::gather\b\|TableWrite>::` | 0.050 |
| callers | `retain_original\|keep_where\|gather_column\|gather_ids\|knock\|antijoin_kernel::\|ksel_run_\|select_kernel::filter\b\|table_store::\|TableRead>::\|ColumnRead>::\|TablePort>::` | 0.050 |
| fact_view | `fact_view::` | 0.050 |
| alloc | `_rjem_\|\bje_` | 0.050 |
| paths | `std::path::\|path::Components` | 0.050 |
| routed | cell + dedup + writer + callers | 0.100 |

Including `ksel_one` in dedup and every gather in writer makes each group robust to code moving between a function and
its inlined callee (B's dedup "+0.17 B" was such a move). A group outside its bound is reported with a TEACHES line; it
does not change RESULT (adversarial item 3).

**Validity.** NOISE: build 139 counted twice on fastapi AND dagster, each within 0.05%, else INVALID. CALIBRATION
(control against build 139): fastapi within 0.05% (OK); dagster within 0.05% (OK), or within 0.10% (DRIFT) when its NOISE
holds, which means the rebuilt control is a slightly different program, not noise (round 1: -0.076%, never counted
twice); above that, INVALID. With DRIFT the bar still applies against both build 139 and the control, so it never makes a
pass easier (decision 2). INVALID means no RESULT line; the acceptance fails and the PM decides.

### 2.9 Cases and the planted-bug table

Spike mode: planted bugs are computed or held by the compiler and greps, not built (round 1 decision 3; memory
"prototype before all in").

| Behaviour | Planted bug | What catches it |
|---|---|---|
| readers and cursors hold no state | a `OnceCell<Shape>` (B) or any `Drop` field on `OwnedRead`/`FactRead`/a cursor | the compiler: `Reader<'t>: Copy`, `ColumnRead: Copy` give E0204 (compiled by the adversarial review's scratch file); for `FactRead` (not reached through the port) its `#[derive(Copy)]` and the acceptance's `OnceCell` grep |
| no reader per cell cost | a reader built with work per cell | MECH cell within 0.05% (0.05% of dagster is 80 M Ir, about 2.6 Ir per fact cell at 30.3 M crossings); B's was +0.567% |
| the dedup is one call per set | dedup left in ksel_one by `cell` | grep: `store.distinct(` present, `sort_unstable_by` absent in select_kernel.rs; CROSSCHECK owned_cell about 0 (B 76,843,511) |
| no guessed room | `write` ignoring `room`, or ksel_one passing `n` | greps `RowCount(0)` (select) and `RowCount(keep.len())` (antijoin); MECH writer and alloc |
| the reader borrows only the table | `read(&'t self, ..)` back, needing blocks | the compiler (the code has no blocks and would not compile against a store borrow); grep: no bare `{` added in the three caller files, no `finding F3` |
| no widening of row lists | `row_numbers` back, or `RowNumber(usize)` | greps `row_numbers` absent and `pub struct RowNumber(pub u32);` present |
| the measured program is C | a stale build: img-c is the control's program | the three-sha assertion in the acceptance (scope review S6) |
| static dispatch | `&dyn TableRead` | grep `dyn +Table(Port\|Read\|Write)\|ColumnRead`; the GAT also makes `TableRead` not object-safe |
| findings unchanged | a gather dropping a row; `distinct` keeping too few | price.py gate on five workloads; each counted run's own output (fastapi equal to the archive, dagster to the adjudicated reference) |
| nothing past the seam | `.cols` in antijoin_kernel.rs | grep |
| no hidden second path | `sw!(`, `env::var`, `as *const` in added lines | grep |
| not observable at the seam | which of two equal rows `distinct` keeps (equal rows are the same row) | argued: the code is the tip's verbatim, ties broken by row index |
| not observable at the seam | `Table: Clone` as a shared handle | NOT TESTED [shared_handle]: the store's `Table` deep-clones; no routed generic code clones a `S::Table` (reviewer) |
| not observable at the seam | `kind`, `matching`, `append`, `row`, `TableWrite::column`, `release`, `TableFill`, the tree traits | not crossed by the routed paths (counted: `owned_kind`, `fact_kind` expected 0) |

### 2.10 Enforcement

| Boundary | What holds it |
|---|---|
| readers and cursors are stateless | the compiler (`Copy` bounds, E0204) |
| routed code reaches tables only through the contract | the compiler: generics, private fields, no inherent methods |
| no `dyn`; no slice of storage handed out; no `.cols` in the antijoin; no hidden path | the acceptance greps (round 1's, kept) |
| the C commit is exactly the revised lines and carries no counters | the acceptance: file list against `2a207464c`, `CROSSED` absent at C, the count commit touches only table_store.rs and measure.rs |
| one `unsafe` only, in `rows_of` | the acceptance counts `unsafe {` (1 in table_store.rs, 0 elsewhere); `#[expect(unsafe_code)]` with a reason |
| one store value per function; no clone of a `S::Table` | the reviewer only, as in round 1 (a ZST cannot be made non-constructible cheaply in a throwaway) |

No Tastemaker asset: the executor is outside the rules on this branch and nothing lands (criterion 9).

### 2.11 Smallest version

Edits to two spike files (about 140 lines changed in table_store.rs, 20 in table_port.rs) and three callers (about 80),
one revert commit, one counter commit of about 50 lines; guesses. No new script, test, bench, crate or dependency.

---

## 3. The build plan

**Fixed values** (each command is self-contained; shell state does not carry over):
```
B=/workspaces/ryo-poc-evidence/next/build    W=/workspaces/ryo-spike-table    T=/workspaces/idiomatic-target/ryo-spike-table
L=/workspaces/ryo-reference-images/2a207464c   (build 139's vec, sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d)
PACK: TIP_TREE=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c/crates/ryo/languages/python/benchmarks/linters/ruff
```
**Commands** (round 1's, with C's tags):
- **BUILD ARM REV** (ARM `ctl|c|cnt`; REV the full 40-hex id so `revision` holds it):
  `bash $B/ports/wait-timing-window.sh spike-table && bash -c "cd $W && IMAGES_WAIT_SCRIPT=/bin/true IMAGES_TARGET=$T/target bash $B/codex/lane.sh build bash $W/crates/tastemaker/benchmarks/project/live/images.sh REV $T/out vec" && mkdir -p $T/img-ARM && cp $T/out/vec $T/out/SHA256SUMS $T/out/revision $T/img-ARM/`
- **COUNT TAG IMAGES PROJECT** (untimed, load-independent; cores 4-9, never the timing lanes 1-3):
  `bash $B/ports/wait-timing-window.sh spike-table && env <PACK> PRICE_ARMS=entry PRICE_COMPARE_TAG=TAG PRICE_ALLOW_UNEQUAL=1 nice -n 10 taskset -c 4-9 python3 -B $B/one-engine/scripts/price-line-run.py 2a207464c IMAGES cg PROJECT`
  The total is the `summary:` line of `$B/one-engine/runs/price-line/TAG/PROJECT/entry/trace.cg`. fastapi must leave no
  `cg.unequal-findings` (the inputs are restored); dagster's `cg.unequal-findings` must equal
  `runs/dagster-ruff-adjudicated.findings.jsonl` (build 139 equals the adjudicated reference, not the archive).
- **GATE ARM**: `bash $B/ports/wait-timing-window.sh spike-table && flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env <PACK> ONE_PATH_IMAGES=$T/img-ARM python3 -IB $B/one-engine/scripts/price.py gate spc-ARM django pandas fastapi dagster cases`
  Five lines `<workload> gate True <cpu> <peak_mib>`; django, pandas, fastapi also `archived_equal: true` in their json.

**Order, proofs and times** (times are guesses unless cited; on 28 Nov a dagster count took 19 min, fastapi 3.5 min).

0. **Before anything:** `df -h /workspaces` (478 GB free when scoped; stop below 50 GB). The worktree is on
   `claude/spike-table-port` at `787ebee244`, clean. Inputs (adversarial item 1): print the four
   `$B/redo-int/runs/g59latest63-{fastapi,django,pandas,dagster}.root`; each is under `$B/corpora/`; the three restored
   checkouts give an empty `git status --porcelain`; `runs/fmx77-restore-{django,pandas,fastapi}-gate.json` say
   `equal: true, archived_equal: true`. Any miss: stop and tell the PM.
1. **In the background, at once:** COUNT `spc139a $L fastapi`, `spc139b $L fastapi`, `spc139a $L dagster`,
   `spc139b $L dagster` (parallel; about 20 min); BUILD `ctl 2a207464cebad3f30235abc5c9276de4bc6a1e9e` (`$T` was
   removed after round 1, so the target is cold: 10-20 min).
2. **Commit 1, B's counters off:** `git revert --no-edit 787ebee244`. Proof: `git diff 03bc6b2660 HEAD` is empty.
3. **Commit 2, variant C:** 2.3 and 2.6, exactly. Commit 2 is made only after step 1's ctl BUILD has printed IMAGES-DONE (scope review S6: a commit older than the ctl build's units would let cargo keep the control's program). Proof: it compiles in step 4's build (round 1's package-scoped
   compile check of the executor first is allowed). No Tastemaker asset (commit 0 is empty and skipped).
4. After the control build: BUILD `c <commit 2>` (about 2 min warm; round 1: 1 min 38 s to 2 min 06 s), GATE `c`. Then,
   in parallel: COUNT `spc-ctl $T/img-ctl` and `spc-c $T/img-c`, each on fastapi and dagster (about 20 min).
5. **Validity** (2.8): NOISE on both benches, CALIBRATION on both. INVALID: record it, no RESULT line, stop, report.
6. **Commit 3, the counters on C** (while step 4's counts run): `table_store.rs` gets
   `pub static CROSSED: [AtomicU64; 29]`, one `fetch_add(1, Relaxed)` at the top of each implemented method, and
   `pub fn crossed() -> String` printing, in this order, `read write release prepare distinct distinct_same distinct_rows
   fact_read owned_kind owned_rows owned_cell owned_column_into owned_matching fact_kind fact_rows fact_cell
   fact_column_into fact_matching gather finish row column append gathered_cells copied_cells owned_cursor fact_cursor
   owned_at fact_at` as `name=count`, then the sums `cell rows cursor at` (owned plus lent). `distinct_same` counts a
   table given back unchanged, `distinct_rows` the rows handed in, `fact_read` each `FactRead::from`. measure.rs gets
   787ebee244's one line back (`eprintln!("TABLE_PORT_CROSSED {}", ..crossed())`). BUILD `cnt`, GATE `cnt`; the line is
   at the end of `diagnostics` in `$B/one-engine/runs/spc-cnt-{fastapi,dagster}-gate.json`. Never an instruction count.
7. **Attribution** by the rule of 2.8, the acceptance's own parser being the definition: MECH (8 groups x 2 benches),
   TOTAL, CROSSCHECK (dagster against B's count build, whose inputs are unchanged; fastapi's B crossings ran on the old
   inputs and are reported only), and the 17 NOT TESTED shares from `spc139a` fastapi. On a mismatch the acceptance
   prints the value it computed.
8. **Write spike-c.md**, run the acceptance from `$W`, report `df -h /workspaces`. Leave `$T` (the acceptance checks the
   three images' sha256 and revisions): the PM removes `$T`, the worktree and the branch after acceptance, by exact path.

**Proofs only the integrator can run:** none; every proof is run by the builder.

**Expected against actual** (spike-c.md fills an actual column; B is measured, C expected):

| # | Group or line | B against control (dagster / fastapi) | C expected |
|---|---|---|---|
| H1 | cell | +0.567% / +0.173% | within +-0.05% (the reader is a `Copy` of `Fact`, the tip's call) |
| H2 | dedup | -0.000% / -0.026% | within +-0.05% (the tip's loop verbatim, one thread-local access per call, no schema lookup) |
| H3 | writer | +0.103% / +0.085% | within +-0.05% (the tip's room at each site) |
| H4 | callers | +0.020% / +0.036% | within +-0.05% |
| H5 | fact_view | +0.009% / +0.003% | within +-0.05% (B's gain kept) |
| H6 | alloc | +0.045% / +0.083% | within +-0.05% (follows H3) |
| H7 | paths | -0.016% / +0.106% | unknown: unexplained in B; within +-0.05% or TEACHES |
| H8 | routed | +0.690% / +0.268% | within +-0.10% |
| H9 | total against control | +0.570% / +0.447% | dagster -0.25% to +0.05% (adversarial item 3); fastapi 0 to +0.15% (H7's residual) |
| H10 | crossings (dagster) | owned_cell 76,843,511; fact_cell 30,296,803; write 755,324 | owned_cell about 0; fact_cell within 1%; write + distinct = 755,324 within 1% (B opened a second writer per dedup, C calls `distinct` instead; preps are per worker) |

**spike-c.md: the required lines**, all before the first `## ` heading, the 17 NOT TESTED lines first, one per id:
native_get, cold_pred, cold_word, view_key, view_probe, fact_list, population, fact_meta, lent_constructor, kernel2,
raw_writes, union, interp_select, tree, file_exclusion (the 15 of spike.md:3-17, places unchanged), plus
`shared_handle: antijoin_kernel.rs:217, select_kernel.rs:785, recycle.rs:104 (callers hold Rc<Table>; Store::Table is the tip's deep-Clone Table)`
and `distinct_interp: finish.rs:3720-3760 (finish::distinct), called at finish.rs:2058 and :3002`. Share patterns:
round 1's step 8, plus `file_exclusion`, `recycle::` (shared_handle) and `^ryo_executor::finish::distinct('\d+)?$`
(distinct_interp: 0 by symbol today, inlined; a lower bound); fact_meta, lent_constructor, kernel2, raw_writes,
interp_select and tree are `n/a`.
```
NOT TESTED <id>: <places>; fastapi exclusive Ir <n> (<x.xx>%)|n/a          (17 lines)
RESULT: PASS|FAIL
VARIANT: C
BRANCH: claude/spike-table-port
BASE: /workspaces/ryo-reference-images/2a207464c/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
CONTROL: /workspaces/idiomatic-target/ryo-spike-table/img-ctl/vec sha256 <64 hex> rev 2a207464cebad3f30235abc5c9276de4bc6a1e9e
SPIKE: /workspaces/idiomatic-target/ryo-spike-table/img-c/vec sha256 <64 hex> rev <commit 2, 40 hex>
COUNTER: /workspaces/idiomatic-target/ryo-spike-table/img-cnt/vec sha256 <64 hex> rev <commit 3 = HEAD, 40 hex>
INPUTS fastapi root=<path>      (and django, pandas, dagster: the content of g59latest63-<c>.root)
NOISE fastapi run1=<n> run2=<n> delta=<+|-x.xxx>%
NOISE dagster run1=<n> run2=<n> delta=<+|-x.xxx>%
CALIBRATION fastapi base=<n> control=<n> delta=<+|-x.xxx>% OK
CALIBRATION dagster base=<n> control=<n> delta=<+|-x.xxx>% OK|DRIFT
COUNT C fastapi base=<n> control=<n> spike=<n> vs_base=<+|-x.xxx>% vs_control=<+|-x.xxx>%
COUNT C dagster base=<n> control=<n> spike=<n> vs_base=<+|-x.xxx>% vs_control=<+|-x.xxx>%
MECH <fastapi|dagster> <cell|dedup|writer|callers|fact_view|alloc|paths|routed> control=<n> spike=<n> delta=<+|-x.xxx>% bound=<0.050|0.100> IN|OUT   (16 lines)
TOTAL dagster vs_control=<+|-x.xxx>% expected=-0.250..+0.050 IN|OUT
CROSSED fastapi <the count build's TABLE_PORT_CROSSED, verbatim>
CROSSED dagster <the same>
CROSSCHECK dagster owned_cell c=<n> expect=0 tol=768435 IN|OUT
CROSSCHECK dagster fact_cell c=<n> expect=30296803 tol=302968 IN|OUT
CROSSCHECK dagster write_plus_distinct c=<n> expect=755324 tol=7553 IN|OUT
TEACHES <bench> <group, name or "total">: <what it teaches>      (one per OUT, written before anything else is changed)
```
`delta` is (later - earlier) / earlier x 100 to three decimals; MECH's delta is (spike - control) / control total.
RESULT is PASS only if all four `vs_base` and `vs_control` figures are at most +0.200. Prose sections, headings exact:
`## Expected against actual` (H1-H10 with the actual column), `## Where the instructions went` (the MECH table and the
largest ungrouped differences), `## What was not exercised` (methods; `TableFill`; the NOT TESTED copies are the top
lines), `## Findings for the table sheet` (for each of A2, A3, A4, A5, N1: proven or not, by which line; F5 still open;
the `rows_of` stand-in; the dedup reattribution of section 1), `## Forced changes` (if any), `## Not checked`.

**What does not apply, because nothing lands** (as round 1): tests red then green (no test survives the branch;
findings identity and the counts are the proof); the executor's unit tests; Tastemaker assets and `tm check`; api.txt
listing match, semver, docs, READMEs (criteria 12-16); review rounds beyond one scope review; CI, PR, merge, push; census
ratchets; the TypeScript, Rust and Tastemaker images (round 1 decision 2 stands: the bar and both benches are Python).

**Criteria met (by number).** 1: the store is replaced in one file, a kernel added in one, a dedup change lands in one.
2: in place, no switch, no second dedup loop added. 3: `Copy`-bounded associated types, private fields, generics, no
`dyn`. 4: the contract is measured at the seam; unobservable rows argued (2.9). 6: one dedup scratch (`Bufs::seen`
gone), types re-exported, one shape conversion. 7: five workloads byte-equal, three of them to the archive. 8: every
change has a measured proof. 9: compiler, then greps; no Tastemaker asset. 10: approved throwaway. 11: the per-cell
question is the spike. 17: noise on both benches, calibration, deterministic counts. 18: Callgrind,
`callgrind_annotate`, the existing scripts. 19: about 250 lines, no new tool. 20: only the store sees `.cols` on the
routed paths. 21: three kernels, one store. 5, 12-16: n/a (flat throwaway; nothing ships).

ACCEPTANCE:
set -euo pipefail
S=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain/table/spike-c.md
R=/workspaces/ryo-poc-evidence/next/build
BASE=2a207464cebad3f30235abc5c9276de4bc6a1e9e
BHEAD=787ebee244b2529b08270c6188b55794ccdf09ab
X=crates/ryo/crates/executor/src
F=$X/finish
test -f "$S"
test "$(git rev-parse --abbrev-ref HEAD)" = claude/spike-table-port
git merge-base --is-ancestor "$BHEAD" HEAD
test "$(git rev-list --count "$BHEAD"..HEAD)" -ge 3
test -z "$(git branch -r --contains HEAD)"
test -z "$(git config --get branch.claude/spike-table-port.remote || true)"
if git rev-parse -q --verify refs/remotes/origin/main >/dev/null; then ! git merge-base --is-ancestor HEAD refs/remotes/origin/main; fi
C=$(sed -n 's/^SPIKE: .* rev \([0-9a-f]\{40\}\)$/\1/p' "$S")
K=$(sed -n 's/^COUNTER: .* rev \([0-9a-f]\{40\}\)$/\1/p' "$S")
test -n "$C"; test -n "$K"
test "$K" = "$(git rev-parse HEAD)"; test "$(git rev-parse HEAD^)" = "$C"
git merge-base --is-ancestor "$BHEAD" "$C"
! git grep -q -E 'CROSSED|fn crossed' "$C" -- "$F/table_store.rs"
git grep -q -F 'pub fn crossed' "$K" -- "$F/table_store.rs"
ALLOW=(":!$F.rs" ":!$F/table_port.rs" ":!$F/table_store.rs" ":!$F/view_cols.rs" ":!$F/select_kernel.rs" ":!$F/antijoin_kernel.rs")
M=crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs
test -z "$(git diff --name-only "$BASE" "$C" -- . "${ALLOW[@]}")"
test -z "$(git diff --name-only "$BASE" "$K" -- . "${ALLOW[@]}" ":!$M")"
test -z "$(git diff --name-only "$C" "$K" -- . ":!$F/table_store.rs" ":!$M")"
! git grep -q -E 'dyn +(Table(Port|Read|Write)|ColumnRead)' "$C" -- "$X"
! git grep -q -E -- '-> *&('"'"'[a-z_]+ +)?(\[|Vec)|Vec<Vec|\bcols\b|\braw\b' "$C" -- "$F/table_port.rs"
test -z "$(git grep -n -E '\.cols\b' "$C" -- "$F/antijoin_kernel.rs" || true)"
test -z "$(git diff "$BASE" "$C" -- "$X" | grep -E '^\+.*(sw!\(|env::var|as \*const)' || true)"
! git grep -q -E 'finding F3|row_numbers|OnceCell|ALL_COLS|table_of|sort_unstable_by' "$C" -- "$F/select_kernel.rs" "$F/antijoin_kernel.rs" "$F/view_cols.rs"
! git grep -q -E 'OnceCell|row_numbers|table_of|fn shape\(' "$C" -- "$F/table_store.rs" "$F/table_port.rs"
test "$(git grep -c -F 'unsafe {' "$C" -- "$F/table_store.rs" | sed 's/.*://')" = 1
test -z "$(git grep -n -E '\bunsafe\b' "$C" -- "$F/select_kernel.rs" "$F/antijoin_kernel.rs" "$F/view_cols.rs" "$F/table_port.rs" || true)"
test -z "$(git diff "$BASE" "$C" -- "$F/select_kernel.rs" "$F/antijoin_kernel.rs" "$F/view_cols.rs" | grep -E '^\+\s*\{\s*$' || true)"
git grep -q -F 'store.distinct(' "$C" -- "$F/select_kernel.rs"
git grep -q -F 'RowCount(0)' "$C" -- "$F/select_kernel.rs"
git grep -q -F 'RowCount(keep.len())' "$C" -- "$F/antijoin_kernel.rs"
python3 - "$S" "$R" "$C" <<'PY'
import hashlib, json, re, subprocess, sys
from pathlib import Path
S, R, C = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
E, I, P = R / "one-engine/runs", R / "redo-int/runs", R / "one-engine/runs/price-line"
L, T = "/workspaces/ryo-reference-images/2a207464c", "/workspaces/idiomatic-target/ryo-spike-table"
t = S.read_text()
top = t.split("\n## ", 1)[0]
lines = top.splitlines()
def one(pat):
    m = re.findall(pat, top, re.M)
    assert len(m) == 1, ("expected exactly one line before the first heading", pat, len(m))
    return m[0]
for h in ("Expected against actual", "Where the instructions went", "What was not exercised", "Findings for the table sheet", "Not checked"):
    assert f"\n## {h}\n" in t, ("missing section", h)
# the measured contract is the revised listing (A2-A5, N1), whitespace normalised
port = " ".join(subprocess.run(["git", "show", f"{C}:crates/ryo/crates/executor/src/finish/table_port.rs"], check=True, capture_output=True, text=True).stdout.split())
for need in ("type Table: Clone;", "type Reader<'t>: TableRead + Copy where Self: 't;", "type Prepared;",
             "fn prepare(&mut self, shape: &Shape) -> Self::Prepared;",
             "fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;",
             "fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;",
             "fn distinct(&mut self, table: Self::Table) -> Self::Table;", "fn release(&mut self, table: Self::Table);",
             "fn kind(&self, column: ColumnNumber) -> CellKind;", "pub trait ColumnRead: Copy",
             "#[repr(transparent)]", "pub struct RowNumber(pub u32);"):
    assert need in port, ("table_port.rs lacks", need)
for gone in ("fn shape(", "type Shape", "RowIndex"):
    assert gone not in port, ("table_port.rs still has", gone)
# one parse of callgrind_annotate: exclusive Ir per function (the text after the source file), every row but the total
ROW = re.compile(r'^\s*([\d,]+) \(\s*[\d.]+%\)\s+(.*)$')
FILE = re.compile(r'^([^:\s]+):(?!:)(.*)$')
def functions(trace):
    out = subprocess.run(["callgrind_annotate", "--auto=no", "--inclusive=no", "--threshold=100", str(trace)], check=True, capture_output=True, text=True).stdout
    rows = []
    for l in out.splitlines():
        m = ROW.match(l)
        if not m or m[2].strip() == "PROGRAM TOTALS":
            continue
        rest = re.sub(r'\s\[[^\]]*\]$', '', m[2].strip())
        f = FILE.match(rest)
        rows.append((int(m[1].replace(",", "")), f[2] if f else rest))
    return rows
def total(trace):
    with open(trace, errors="replace") as fh:
        return int(next(l for l in fh if l.startswith("summary:")).split()[1])
def trace(tag, bench):
    return P / tag / bench / "entry" / "trace.cg"
# NOT TESTED: 17 lines first, each share recomputed on build 139's fastapi trace
ids = {"native_get": r'native_get', "cold_pred": r'cold_pred::', "cold_word": r'cold_word::', "view_key": r'view_key::',
       "view_probe": r'view_probe::', "fact_list": r'fact_list|build_column', "population": r'population::', "fact_meta": None,
       "lent_constructor": None, "kernel2": None, "raw_writes": None, "union": r'union_kernel::', "interp_select": None,
       "tree": None, "file_exclusion": r'file_exclusion', "shared_handle": r'recycle::',
       "distinct_interp": r"^ryo_executor::finish::distinct('\d+)?$"}
first_result = next(i for i, l in enumerate(lines) if l.startswith("RESULT: "))
rows139, total139 = functions(trace("spc139a", "fastapi")), total(trace("spc139a", "fastapi"))
for i, pat in ids.items():
    got = [(n, l) for n, l in enumerate(lines) if l.startswith(f"NOT TESTED {i}: ")]
    assert len(got) == 1 and got[0][0] < first_result, ("NOT TESTED line missing, repeated or after RESULT", i)
    m = re.match(rf'^NOT TESTED {i}: .+; fastapi exclusive Ir (?:(\d+) \((\d+\.\d\d)%\)|(n/a))$', got[0][1])
    assert m, ("NOT TESTED format", i)
    if pat is None:
        assert m[3] == "n/a", (i, "no separable function: n/a")
    else:
        n = sum(v for v, fn in rows139 if re.search(pat, fn))
        assert m[1] is not None and int(m[1]) == n and m[2] == f"{n / total139 * 100:.2f}", (i, "share is", n, f"{n / total139 * 100:.2f}")
assert len(re.findall(r'^NOT TESTED ', t, re.M)) == len(ids), "unexpected NOT TESTED lines"
# the programs
result = one(r'^RESULT: (PASS|FAIL)$')
one(r'^VARIANT: (C)$')
one(r'^BRANCH: (claude/spike-table-port)$')
def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()
assert one(rf'^BASE: {L}/vec sha256 ([0-9a-f]{{64}})$') == "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d" == sha(f"{L}/vec")
csha = one(rf'^CONTROL: {T}/img-ctl/vec sha256 ([0-9a-f]{{64}}) rev 2a207464cebad3f30235abc5c9276de4bc6a1e9e$')
ssha, srev = one(rf'^SPIKE: {T}/img-c/vec sha256 ([0-9a-f]{{64}}) rev ([0-9a-f]{{40}})$')
ksha, krev = one(rf'^COUNTER: {T}/img-cnt/vec sha256 ([0-9a-f]{{64}}) rev ([0-9a-f]{{40}})$')
assert srev == C
for d, s, rev in (("img-ctl", csha, "2a207464cebad3f30235abc5c9276de4bc6a1e9e"), ("img-c", ssha, C), ("img-cnt", ksha, krev)):
    assert sha(f"{T}/{d}/vec") == s and Path(T, d, "revision").read_text().strip() == rev, (d, "sha256 or revision differs")
assert len({csha, ssha, ksha}) == 3, "img-ctl, img-c and img-cnt must be three different programs"  # scope review S6 (PM, 28 Nov)
# the inputs: repointed at build/corpora, the restored checkouts pristine, build 139 equal to the archived references
for c in ("fastapi", "django", "pandas", "dagster"):
    root = one(rf'^INPUTS {c} root=(\S+)$')
    assert (I / f"g59latest63-{c}.root").read_text().strip() == root and root.startswith(f"{R}/corpora/"), (c, "input root")
    if c != "dagster":
        assert subprocess.run(["git", "-C", root, "status", "--porcelain"], check=True, capture_output=True, text=True).stdout == "", (c, "checkout not pristine")
        g = json.loads((E / f"fmx77-restore-{c}-gate.json").read_text())
        assert g["equal"] is True and g["archived_equal"] is True, (c, "build 139 not equal to the archived reference")
# the counts
adjudicated = (E / "dagster-ruff-adjudicated.findings.jsonl").read_bytes()
def ir(tag, bench, images):
    d = P / tag / bench / "entry"
    assert (d / "cg.verified").exists(), d
    with (d / "trace.cg").open(errors="replace") as fh:
        head = fh.read(8192).splitlines()
    assert f"{images}/vec " in next(l for l in head if l.startswith("cmd:")), (tag, bench, "program")
    if bench == "fastapi":
        assert not (d / "cg.unequal-findings").exists(), (tag, "fastapi findings differ from the archived reference")
    else:
        assert (d / "cg.unequal-findings").read_bytes() == adjudicated, (tag, "dagster findings differ from the adjudicated reference")
    return int(next(l for l in head if l.startswith("summary:")).split()[1])
def same(stated, a, b):
    assert abs(round((b - a) / a * 100, 3) - float(stated)) < 0.0015, (stated, a, b)
deltas = {}
for bench in ("fastapi", "dagster"):
    r1, r2, d = one(rf'^NOISE {bench} run1=(\d+) run2=(\d+) delta=([+-]\d+\.\d{{3}})%$')
    assert int(r1) == ir("spc139a", bench, L) and int(r2) == ir("spc139b", bench, L)
    same(d, int(r1), int(r2))
    assert abs(float(d)) <= 0.05, (bench, "NOISE above 0.05%: INVALID")
    base, ctl, spk = int(r1), ir("spc-ctl", bench, T + "/img-ctl"), ir("spc-c", bench, T + "/img-c")
    b, c, d, v = one(rf'^CALIBRATION {bench} base=(\d+) control=(\d+) delta=([+-]\d+\.\d{{3}})% (OK|DRIFT)$')
    assert (int(b), int(c)) == (base, ctl)
    same(d, base, ctl)
    if abs(float(d)) <= 0.05:
        assert v == "OK", (bench, "calibration verdict")
    else:
        assert bench == "dagster" and abs(float(d)) <= 0.10 and v == "DRIFT", (bench, "CALIBRATION outside its bound: INVALID")
    b, c, s, vb, vc = one(rf'^COUNT C {bench} base=(\d+) control=(\d+) spike=(\d+) vs_base=([+-]\d+\.\d{{3}})% vs_control=([+-]\d+\.\d{{3}})%$')
    assert (int(b), int(c), int(s)) == (base, ctl, spk)
    same(vb, base, spk)
    same(vc, ctl, spk)
    deltas[bench] = (float(vb), float(vc))
passed = all(vb <= 0.200 and vc <= 0.200 for vb, vc in deltas.values())
assert (result == "PASS") == passed, ("RESULT does not follow from the counts", result, deltas)
# by mechanism, exclusive Ir against the control, as a share of the control's total
GROUPS = [("cell", r'view_cols::cell\b|TableRead>::cell\b'), ("dedup", r'ksel_one|::distinct\b'),
          ("writer", r'with_rows|empty_rows|take_col|::gather\b|TableWrite>::'),
          ("callers", r'retain_original|keep_where|gather_column|gather_ids|knock|antijoin_kernel::|ksel_run_|select_kernel::filter\b|table_store::|TableRead>::|ColumnRead>::|TablePort>::'),
          ("fact_view", r'fact_view::'), ("alloc", r'_rjem_|\bje_'), ("paths", r'std::path::|path::Components')]
BOUND = dict.fromkeys([g for g, _ in GROUPS], 0.050) | {"routed": 0.100}
def groups(rows):
    s = dict.fromkeys(BOUND, 0)
    for n, fn in rows:
        g = next((g for g, p in GROUPS if re.search(p, fn)), None)
        if g:
            s[g] += n
    s["routed"] = s["cell"] + s["dedup"] + s["writer"] + s["callers"]
    return s
outs = []
for bench in ("fastapi", "dagster"):
    tc, ts = trace("spc-ctl", bench), trace("spc-c", bench)
    tot, gc, gs = total(tc), groups(functions(tc)), groups(functions(ts))
    for g in BOUND:
        c, s, d, b, v = one(rf'^MECH {bench} {g} control=(\d+) spike=(\d+) delta=([+-]\d+\.\d{{3}})% bound=(\d\.\d{{3}}) (IN|OUT)$')
        dd = round((gs[g] - gc[g]) / tot * 100, 3)
        assert (int(c), int(s)) == (gc[g], gs[g]) and abs(float(d) - dd) < 0.0015 and float(b) == BOUND[g], (bench, g, gc[g], gs[g], dd)
        assert v == ("IN" if abs(dd) <= BOUND[g] else "OUT"), (bench, g, "verdict")
        if v == "OUT":
            outs.append(f"{bench} {g}")
d, v = one(r'^TOTAL dagster vs_control=([+-]\d+\.\d{3})% expected=-0\.250\.\.\+0\.050 (IN|OUT)$')
assert float(d) == deltas["dagster"][1] and v == ("IN" if -0.250 <= float(d) <= 0.050 else "OUT"), "TOTAL"
if v == "OUT":
    outs.append("dagster total")
# crossings, from the count build's own print
for bench in ("fastapi", "dagster"):
    line = one(rf'^CROSSED {bench} (\S+=\d+(?: \S+=\d+)*)$')
    g = json.loads((E / f"spc-cnt-{bench}-gate.json").read_text())
    assert any(l == "TABLE_PORT_CROSSED " + line for l in g["diagnostics"].splitlines()), (bench, "CROSSED differs from the count build")
cr = {k: int(v) for k, v in (kv.split("=") for kv in one(r'^CROSSED dagster (.+)$').split())}
assert cr["distinct"] > 0, "distinct never crossed: the dedup is not behind the port"
for name, (val, exp, tol) in {"owned_cell": (cr["owned_cell"], 0, 768435), "fact_cell": (cr["fact_cell"], 30296803, 302968),
                              "write_plus_distinct": (cr["write"] + cr["distinct"], 755324, 7553)}.items():
    c, e, tl, v = one(rf'^CROSSCHECK dagster {name} c=(\d+) expect=(\d+) tol=(\d+) (IN|OUT)$')
    assert (int(c), int(e), int(tl)) == (val, exp, tol) and v == ("IN" if abs(val - exp) <= tol else "OUT"), (name, val)
    if v == "OUT":
        outs.append(f"dagster {name}")
for o in outs:
    one(rf'^TEACHES {re.escape(o)}: \S.*$')
# findings: five workloads byte-equal for the measured program and the count build
for arm in ("c", "cnt"):
    for w in ("django", "pandas", "fastapi", "dagster", "cases"):
        g = json.loads((E / f"spc-{arm}-{w}-gate.json").read_text())
        assert g["equal"] is True and g["returncode"] == 0, (arm, w, "findings not equal")
        if w != "dagster" and w != "cases":
            assert g["archived_equal"] is True, (arm, w, "not equal to the archived reference")
print("ACCEPTED", result, deltas, "OUT:", outs)
PY
END ACCEPTANCE

---

## Decisions for the PM

1. **`RowNumber(u32)` with no copy: one `unsafe` slice view.** The contract's `gather(.., rows: &[RowNumber], ..)` meets
   callers whose lists are `Vec<u32>`: ksel_one's `sel` is `Bufs::sel`, written by `filter`, `view_cols::retain` and the
   compiled filter (NOT TESTED [cold_pred]); the antijoin's `keep` also comes from `file_exclusion`
   (`gather: impl FnOnce(&[u32]) -> Rc<Table>,` in view_input.rs). The recommended form, in table_store.rs:
   `pub fn rows_of(rows: &[u32]) -> &[RowNumber] { unsafe { std::slice::from_raw_parts(rows.as_ptr().cast::<RowNumber>(), rows.len()) } }`
   under `#[repr(transparent)]`, `#[expect(unsafe_code, reason = "...")]` (the executor sets `unsafe_code = "warn"`) and
   a SAFETY comment. It costs what callers holding `Vec<RowNumber>` would cost (nothing), which is what api.txt:95
   intends. The alternative, re-typing those lists, edits cold_test, cold_pred and view_input, copies the spike does not
   route. **Recommend: the `unsafe` view**; the sheet records "selection lists become `Vec<RowNumber>` in operators".
2. **Dagster calibration.** Round 1's -0.076% would make a strict 0.05% rule INVALID before anything is measured, and
   dagster was never counted twice. **Recommend:** NOISE within 0.05% on both benches is required; CALIBRATION within
   0.05% on fastapi; on dagster within 0.05% (OK) or 0.10% (DRIFT: a rebuilt program, not noise), with the bar applied
   against both build 139 and the control, so DRIFT never eases a pass.
3. **If C fails.** **Recommend: stop and report; no automatic variant D.** With A2-A5 inside their bounds, the
   adversarial review names the next lever in the callers (operators: one cursor per call site for `view_cols::cell`,
   multi-key `knock` cursors once per set): a caller change for the operators sheet, not a contract change.

## Not checked

- That C compiles on this branch: the revised signatures were compiled by the adversarial review against a mock store
  and the spike's callers (adversarial-review.md:5-7), not against this `table_store.rs`.
- Why B's fastapi trace spends +0.106% more in `std::path` than its control (both rebuilt the same way; build 139's two
  fastapi counts differed by 0.012%). It may recur in C; MECH `paths` reports it.
- Whether dagster's calibration gap recurs, or is noise: step 1's two dagster counts answer it.
- Whether the count build's crossings are identical across worker schedules (preps are per worker): the 1% tolerances
  cover it; unverified.
- The dagster checkout is not a pristine git tree (`git status --porcelain` prints 54,991 lines; it was never
  restored); build 139's dagster findings equal the adjudicated reference, which is the check the acceptance uses.
- `finish::distinct`'s share: 0 by symbol on B's fastapi trace (inlined into its callers), a lower bound.
- The `.cols` census at C (expected 188 in 34 outside the store; spike-c.md reports it).

## Scope review

Round 1 (bead ryo-fmx3.1.13.23.4.78). Checked against `briefs/table-spike-c-scope.md`, sheet.md, api.txt,
adversarial-review.md "What the third spike variant (C) must prove", spike.md, scope-table-spike.md and its review JSON,
and the branch `claude/spike-table-port` at 787ebee244 (read only). Recomputed with the acceptance's own parser on the
first spike's kept traces: B against its control, dagster / fastapi, cell +0.567/+0.173, dedup -0.000/-0.026, writer
+0.103/+0.085, callers +0.020/+0.036, fact_view +0.009/+0.003, alloc +0.045/+0.083, paths -0.016/+0.106, routed
+0.690/+0.268, total +0.570/+0.447. All match section 1 and H1-H9 exactly. Rows sum to `summary:`, and `summary:`
falls in the first 8192 bytes. About 10 s per pair of traces, so the 600 s limit holds.

- S1 PASS: The gain is named against api.txt:8 (the listing is UNPROVEN) and the adversarial list. B's +0.465%/+0.494% are cited (spike.md:1). The cost is about 75 min. The inputs blocker is closed and verified: the four `.root` and `.files` under `build/corpora`, the three checkouts with porcelain 0, and fmx77-restore-{django,pandas,fastapi} with equal and archived_equal true.
- S2 PASS: The Structure tree, Interfaces block and Logical flow (with primitives) are present and match the code at 2a207464c, 03bc6b2660 and 787ebee244. The copy sweep covers every concept C changes. B names RowNumber, row_numbers and the port only in the five files listed.
- S3 PASS: The public surface is given as signatures. Fields are private, Store is a ZST, and `rows_of` is the only free function. The design compiles in principle against this table_store.rs and its callers. `Fact` and `fact_view::Column` are already `#[derive(Clone, Copy)]` (fact_view.rs:20, :149). `Table` derives Clone (finish.rs:147). `RowCount(pub usize)`. The executor sets `unsafe_code = "warn"` and `unfulfilled_lint_expectations = "deny"`, so `#[expect(unsafe_code)]` is fulfilled. A GAT reader from `read(&self, &'t Table)` does not hold the store, so the three F3 blocks can go. `Table::with(..)` is `with_rows(..,0)` (finish.rs:223-224) and `Exec::empty` is `with_rows(schema names, tys, 0)` (finish.rs:1947-1955), so the pinned bodies match the tip. `tm check` does not apply; the scope says why.
- S4 PASS: It states what moves, what is deleted and what stays. `finish::distinct` stays as a copy that already exists (NOT TESTED [distinct_interp]), not a second path added.
- S5 PASS: The replace list is table_store.rs only and the add list is union_kernel.rs only. The census was re-verified: 196 `.cols` lines in 35 files at 03bc6b2660, 8 of them in table_store.rs.
- S6 FAIL: The acceptance can PASS a wrong result when img-c is the control's program. images.sh extracts `git archive REV` (each file's mtime is the commit time) into the shared `$T/out/src` and `$T/target`. Step 1 starts the cold ctl build "at once" while steps 2-3 make commit 2. If commit 2's time is earlier than the start of the ctl build's workspace units, cargo's mtime freshness check keeps them, and BUILD c copies the control's vec with `revision` = C. The acceptance never compares the three sha256 values. So COUNT C equals the control, every MECH line is IN, CROSSED (from the later cnt build) is right, and RESULT is PASS. Fix, in three places: (1) In the acceptance's python, after the sha/revision loop, add `assert len({csha, ssha, ksha}) == 3, "img-ctl, img-c and img-cnt must be three different programs"`. (2) In section 3, step 3, add "commit 2 is made only after step 1's ctl BUILD has printed IMAGES-DONE". (3) In 2.9, add the row "the measured program is not C (a stale build) | the three-sha assertion".
- S7 PASS: The cheapest holds come first: the compiler (`Copy`, E0204, generics, private fields), then the acceptance greps. The two reviewer-only boundaries are argued. No Tastemaker asset.
- S8 PASS: The criteria are met or argued by number.
- S9 PASS: The commands exist as cited. price-line-run.py writes `cg.unequal-findings` (the raw findings) only when the run differs from its oracle. That oracle is the g59latest63 archive, so fastapi is "no file" and dagster's file is byte-compared to the adjudicated findings. price.py gate writes `runs/<tag>-<w>-gate.json` with equal, archived_equal, returncode and diagnostics. The greps do not fail falsely on the tip: `sort_unstable_by` appears only at select_kernel.rs:1147, there is no `unsafe` in the caller files, and `git grep -E -- PAT REV -- PATH` works. Hard rules hold: commits only on the local spike branch, no push (the acceptance checks remote and upstream), no deletes by the builder (the PM deletes by exact path), and writes only to evidence, runs and `$T`.
- S10 PASS: Spot-checked and holding: `empty_rows` at finish.rs:1952, `rc` at recycle.rs:104, `return l.clone();` at antijoin_kernel.rs:217, table_store.rs@03bc6b2660:22/:83/:195, select_kernel.rs@03bc6b2660:1180/:1185, select_kernel.rs@2a207464c:1110/:1114/:1138/:1147/:1172, finish.rs:2058/:3002/:3720, spike.md CROSSED dagster (write 755,324, owned_cell 76,843,511, fact_cell 30,296,803), and no spk139b dagster trace. The mechanism table was reproduced exactly.

Notes for the builder (they do not change the verdict):
1. NOISE does not prove two runs: a copied spc139a trace passes as spc139b. Add `assert` that the `pid:` lines of the two build 139 traces differ, for each bench.
2. The gate JSONs record no image. django, pandas and cases equality for img-c and img-cnt rests on running GATE with `ONE_PATH_IMAGES=$T/img-ARM` exactly as written. fastapi and dagster are bound through the Callgrind `cmd:` line.
3. 2.8's claim that the groups are robust to inlining does not hold across groups. The tip's ksel_one gather loop counts in `dedup`; C's `<Writer as TableWrite>::gather` counts in `writer` unless it is inlined. If dedup and writer move by opposite amounts, attribute that to inlining and read `routed`.
4. The acceptance checks `.root` only. All four `.files` point under `build/corpora` today (checked).
5. With `Bufs::seen` gone, `use rustc_hash::FxHashSet;` in select_kernel.rs is unused (a warning): delete it.
6. The bare-`{` grep fails falsely if a caller function gains a `where` clause. Keep bounds inline, as B does.

VERDICT: FAIL

## Scope review (round 2)

Round 2 (bead ryo-fmx3.1.13.23.4.78). Re-graded S6 and checked that the PM's three edits broke nothing else. The
acceptance between `ACCEPTANCE:` and `END ACCEPTANCE` passes `bash -n`, and its embedded python (174 lines) byte-compiles.
Neither was run. `csha`, `ssha` and `ksha` are bound before the new assertion (lines 623-625). `IMAGES-DONE` is echoed
by images.sh at 2a207464c and 787ebee244 (line 44), so step 3's wait can be followed. Rows other than S6 carry forward
from round 1 unchanged; the edits touch only S6's content.

- S1 PASS: carried from round 1 (gain against api.txt:8 and the adversarial list, cost about 75 min, inputs verified).
- S2 PASS: carried from round 1 (Structure, Interfaces and Logical flow present and match the cited code; copy sweep complete).
- S3 PASS: carried from round 1 (surface as signatures, private fields, Copy readers, pinned bodies match the tip).
- S4 PASS: carried from round 1 (moves, deletes and stays stated; `finish::distinct` is an existing copy, not a new path).
- S5 PASS: carried from round 1 (replace list table_store.rs, add list union_kernel.rs; census re-verified).
- S6 PASS: The stale-build false PASS is closed in all three places. (1) The acceptance asserts `len({csha, ssha, ksha}) == 3` right after the sha/revision loop, so a control vec copied as img-c fails. (2) Section 3 step 3 makes commit 2 only after the ctl BUILD prints IMAGES-DONE, so the archived sources are newer than the ctl units and cargo rebuilds. (3) 2.9 has the row "the measured program is C | a stale build | the three-sha assertion". The other mutation rows and the BDD block are unchanged from round 1.
- S7 PASS: carried from round 1 (compiler first, then acceptance greps; reviewer-only boundaries argued; no Tastemaker asset).
- S8 PASS: carried from round 1 (criteria met or argued by number).
- S9 PASS: carried from round 1. The edits keep the acceptance parseable (bash -n and python compile both clean). Step 3's wait adds no conflict, because step 4 already followed the control build.
- S10 PASS: carried from round 1 (spot-checks hold).

Notes for the builder: round 1's notes 1-6 still apply.

VERDICT: PASS
