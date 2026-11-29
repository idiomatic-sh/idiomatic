PROCEED
BEADS: ryo-fmx3.1.13.23.4.121 ryo-fmx3.1.13.23.4.122 ryo-fmx3.1.13.23.4.124

# Scope: table spike C2, one measurement that settles unknowns 1, 2 and 4 (variant C re-measured, pack/lend on the hand-over, answers as store tables)

This is a throwaway measurement on the local branch `claude/spike-table-port` (head `98fd2fdee9`). It runs in a new worktree at
`/workspaces/ryo-spike-table` and is never pushed or merged. Its product is `domain/table/spike-c2.md`, which records one RESULT per unknown,
each recomputed by the acceptance from traces and gate files. Nobody rules on it. The code is deleted with the branch.

Inputs read: `briefs/table-spike-c2-scope.md`; `domain/table/{spike.md, spike-c.md, scope-table-spike-c.md, scope-review-table-spike-c.json,
api.txt}`; `build/ports/stage2/gate-repair.md` (the sections "gate-nocopy scripts" through "arms alternated A B B A A B"); `contracts/gate-nocopy.md`;
`build/ports/gate-paths.conf`; `outbound/store/{sheet.md, brief.md}`; `application/project/{sheet.md, brief.md, summary.md}`;
`application/execute/sheet.md` (decision 5, sections 5n/5s, row 18); `inbound/lint/sheet.md` (row 18); `DECISIONS.md` items 5 and execute 5;
`perf-gains.tsv` row 18; `engine/STATE.md:6215-6225`; `/workspaces/idiomatic-internal/.claude/agents/review-criteria.md`; and the scripts
`one-engine/scripts/{price-line-run.py, price.py, price-root-split.py, price-callgraph.py, price-malloc-calls.py, build.sh}` and `ports/images.sh`.
Code was read only, with `git -C /workspaces/idiomatic-public-benchmark show|grep|diff`, at `2a207464c` (build 139), `d98af47df8` (C) and
`98fd2fdee9` (C plus counters). `check_session/` and `finish/population.rs` are byte-identical between 2a207464c and d98af47df8 (`git diff --quiet`).
Nothing named in the brief was missing.

**Four facts this scope found, each of which changes the procedure:**
1. **Variant C's traces cannot be reused.** Every trace made before the gate repair has no `cpus` file, so `price-callgraph.py same_cpus`
   refuses it (gate-repair.md, "runs pinned to one CPU set": "every trace made before this change (spc139*, nc117f*) can no longer be compared").
   The `$T` images were removed (`ls /workspaces/idiomatic-target/ryo-spike-table`: no such folder). So C is rebuilt and measured again.
2. **Under the repaired procedure, two runs of build 139 still differ.** With A B B A A B order, the medians of build 139 against itself differ by 0.036% and its
   six passes span 0.076% (`nc117ab`, gate-repair.md:438-453). Without the alternation they differed by 0.096% (`nc117m3`). Variant C's
   old NOISE rule (0.05% between two single counts) would fail again on chance alone. **This scope uses the gate's own rule, not a NOISE bound.** The median of three
   pinned passes per arm in A B B A A B order, with the total and every crate of at least 1% (std judged only inside the total) at most +0.2%
   (gate-nocopy.md G1). Validity is mechanical: CPU set, pass count, order, distinct pids, and verified findings. The acceptance then decides RESULT and no ruling is needed.
3. **Row 18's 58,324,039 bytes was not measured on dagster, and not on build 139.** It is the Tastemaker full session at `a28abaab1`:
   "FULL SESSION ... PEAK 1,845.1 -> 1,510.0 MiB ... Retained answer rows 329,091,157 -> 58,324,039 bytes (579,815 rows ...)"
   (`engine/STATE.md:6219-6221`). That run used 46,831 requests on the tm image. The brief, `DECISIONS.md:22`, `:174`, the execute sheet (:828) and the lint sheet (:441)
   all say "on dagster", and that is wrong. No counter for it exists at 2a207464c (`git grep` for retained/answer-bytes counters in
   executor and sdk: none). So the bar "answer bytes <= build 139's" is measured **paired**: build 139 plus a counter, against the spike plus
   the same counter definition, on dagster and fastapi. 58,324,039 appears only as a citation (decision 1).
4. **With today's store, `lend(&Packed) -> Self::Table` can only copy.** The spike's `Store::Table` is the tip's owned `Table`
   (`cols: Vec<Vec<u64>>`), which C's routed kernels name concretely. api.txt says `lend` "reads in place where the layout allows ... which is the
   store's choice and variant C's measurement". The tip's in-place read of carried blocks is `Population` over `Piece`s (population.rs:341-560).
   The spike therefore prices the **copy** form of `lend`, at the one place a receiving worker must re-own a packed table: the coordinator's re-numbering
   (`World::receive_blocks`, frontier.rs:531-555). The in-place reads go through the store's packed piece, as today. In-place `lend` returning
   `Self::Table` is NOT TESTED [lend_in_place] (decision 2).

---

## 1. Should it happen

**What it gets the goal.** Every contract sheet is drafted against the table contract. Three of its lines are not yet backed by a measurement:
- **U1 (bead .121):** C passed only by the PM's ruling (spike-c.md, "PM ruling (18:48 UTC 28 Nov)": "RESULT: PASS by the PM's ruling, not by the
  acceptance script").
- **U2 (bead .122):** `Tables::Packed`/`pack`/`lend` are "UNPROVEN until variant C prices `lend`" (api.txt, the `Packed` line). C never crossed
  them (spike-c.md, "What was not exercised": "`TablePort::Packed` with pack and lend ... not priced by C").
- **U3 (bead .124):** execute decision 5 ("store tables", made 28 Nov) is "Measured at the gate: row 18 ... retained answer bytes no worse than build 139",
  and nothing has measured it.

The owner said on 29 Nov: "we can't have guesses the plan needs be bulletproof up front". This spike turns all three lines into measured RESULTs before the build starts.

**Step or detour.** It is a step. It prices the exact lines the rebuild implements (api.txt `Packed`, `pack`, `lend`, `TableFill`; execute
`RuleAnswer::Rows { table }`). The branch is a throwaway, so nothing lands (criterion 10). The cost is about 600 changed lines on top of C (a guess). The wall time is about
5.5 hours, most of it Callgrind. `price-line-run.py` serialises every pass under one lock (`price-line-request.lock`), and one dagster pass took 19 minutes
on 28 Nov (scope-table-spike-c.md:36). Two pairs of 3+3 passes on dagster take about 228 minutes, and the same on fastapi about 42 minutes. There is no smaller version
that answers U1 and U2: each needs its own pinned pair, because the repaired gate refuses mixed or unpinned traces.

**Planned and in-flight work.** The trunk stays frozen at build 139 (memory: active agreement) and is only read. The contract sheets (epic
.23.4) wait on these three beads. No other bead touches `claude/spike-table-port`. The gate scripts (bead .108/.117) are used exactly as
they are, and none is edited.

---

## 2. The design

### 2.0 Behaviour (BDD), drafted first

This is a refactor on a throwaway branch. No user-visible behaviour is added, changed or removed. Each scenario maps to a tool that already exists, and no
runner, feature file, test or Tastemaker asset is added.

```gherkin
# unchanged behaviour (refactor). Proved by price.py gate: findings byte-equal
Scenario: findings are unchanged for every image the spike builds
  Given img-c, img-p, img-a, img-cnt and img-139cnt, each built by one-engine/scripts/build.sh from its commit
  When price.py gate runs django, pandas, fastapi, dagster and cases with ONE_PATH_IMAGES set to that image
  Then every workload is "equal" with return code 0
  And django, pandas and fastapi are also archived_equal

# new measurement (U1, bead .121). Proved by price-line-run.py cg and price-root-split.py PRICE_BY_CRATE=1
Scenario: variant C costs at most +0.2% instructions under the repaired gate
  Given build 139's kept vec and img-c, each run three times pinned to CPUs 4-9 in the order A B B A A B
  When the medians of the passes are compared on fastapi and on dagster
  Then the total and every crate of at least 1% of build 139's total (std only inside the total) is at most +0.200%
  Or RESULT U1 is FAIL

# new measurement (U2, bead .122). Same tools, plus price.py pairs for peak
Scenario: the cross-file hand-over through pack and lend costs at most +0.2% instructions and +0.5% peak
  Given img-p: variant C with every carried table packed by Tables::pack and re-owned at the coordinator by Tables::lend
  When it is counted as in U1, and run five times paired with build 139 under taskset 4-9 for peak
  Then instructions pass as in U1, the median peak is at most +0.500% of build 139's on fastapi and on dagster,
  And on dagster the count build crossed pack and lend more than zero times
  Or RESULT U2 is FAIL

# new measurement (U3, bead .124). Proved by the counter builds' ANSWER_BYTES line and price.py pairs
Scenario: answers held as packed store tables retain no more bytes than build 139's answer rows
  Given img-139cnt (build 139 plus the answer counter) and img-cnt (img-a plus the same counter definition)
  When each runs fastapi and dagster through price.py gate
  Then both count the same retained rows, the spike's bytes are at most build 139's on each bench,
  And img-a's median peak over five pinned paired runs is at most +0.500% of build 139's on each bench,
  And on dagster the count build made more than zero answer tables
  Or RESULT U3 is FAIL

# validity, the reason no ruling is needed. Held by the acceptance
Scenario: the measurement is mechanical
  Then every Callgrind pass records CPUs 4,5,6,7,8,9, its place in A B B A A B, a pid distinct from the other five passes and verified findings
  And the six programs measured (build 139, img-c, img-p, img-a, img-cnt, img-139cnt) have six different sha256 values

# held by the acceptance
Scenario: the branch is thrown away
  Then claude/spike-table-port has no remote branch and no upstream
```

### 2.1 Concepts and placement

The executor is a flat proof-of-concept crate with no nu-hex layers (PLAN 10.5). Placement is by file role, as in C. Every spike file goes with the
branch. The target placement is cited from the sheets so that the spike moves code toward it: the packed form goes to `outbound/store`
(`packed_table`), the hand-over to `application/cross_file` (`carry`), and answers to `application/execute` (`RuleAnswer::Rows`).

| Concept | At C (d98af47df8, = tip here) | In C2 | Why |
|---|---|---|---|
| the sendable packed table | four types: `Block = ColumnBlock<Vec<Words>>` (population.rs:167), `WorkerBlock = ColumnBlock<Arc<[Words]>>` (:169), `SharedBlock<'a>` (:172-195), `CarriedBlock` (:572-580), with `CarriedSchemas` (:582-616), `LocalSchemas` (:197) | **one** type, `PackedTable` (population.rs, store code), a cheap `Clone` handle on `Arc<Packed>`; `Send + Sync + 'static`; it is `TablePort::Packed` | api.txt `Packed`: "the one sendable form of a table"; one definition (criterion 6) |
| packing | `Words::pack` called from frontier.rs:337 and :396 (carry) and population.rs:656 (`CarriedBlock::receive`) | `<Store as TablePort>::pack` only; `Words::pack` called from table_store.rs and population.rs alone | api.txt `pack`; packing is the store's (store brief: "copy cells outside the packing; re-encode a word" is forbidden to others) |
| a carried piece's file | `ColumnBlock::home` | `population::Piece { home: u32, table: PackedTable }`; the hand-over knows the file, the table does not | the contract's `pack(&Table)` has no file; which file a piece came from is the hand-over's fact |
| per-column lookup postings | `RefCell<FxHashMap<usize, Posting>>` per block (population.rs:164), rebuilt per job through `SharedBlock::local` (per job, :181-195) | `OnceLock<Box<[OnceLock<Posting>]>>` inside `Packed`, built once on first `find` and shared by every job | `Sync` is required of `Packed`; store sheet: "one index per column for `matching`, built on first use through `&self` and kept" |
| translating words (file, node, symbol) | inside `World::carry` (frontier.rs:340-395), and again in `CarriedBlock::receive` (population.rs:629-675) | the caller (frontier.rs) translates into a store writer through `TableFill` (`take`, `column`), then calls `pack`; at the coordinator it calls `lend` (copy), translates and packs again | translation is project's (project sheet 5a.3, `carry/`: "pack each kept table, translate its symbol cells"); the store never re-encodes a word |
| filling a column | not in C (`TableFill` is "not on the branch", spike-c.md) | `TableFill { take, column }` on the store's `Writer`, as api.txt | api.txt: "an owned list of cells crosses only on the fill path" |
| a file's retained answer | `Reported { rows: Box<[Row]> }`, `Row { layout: Arc<Layout>, words: Box<[u64]>, place }` (answer.rs:101-106, answer/report.rs:6-9) | `Reported { tables: Box<[AnswerTable]> }`, `AnswerTable { layout, table: PackedTable }`: one packed table per run of rows that share a layout, with the place as two `Num` columns | execute decision 5 and row 18: "one typed table per rule per file ... The place is two columns of that table"; execute 5s: "Lint packs each `RuleAnswer::Rows` table with `Tables::pack` before it leaves the job" |
| reading an answer | `Receipt.rows: Vec<&'a Row>` borrowed (batch.rs:909-926) | `Receipt.rows: Vec<Row>` decoded by `Reported::rows()` at `append` | the spike's stand-in for lint's decode (NOT TESTED [decode_in_job]) |

**Every existing copy, swept, with its disposition.** The builder's sweep starts here. Line numbers are at d98af47df8 unless marked.

| Concept | Copy | Disposition |
|---|---|---|
| packed table | `ColumnBlock`/`Block`/`WorkerBlock` (population.rs:158-171) and their `impl Block` (:205-285), `impl<C> ColumnBlock<C>::find` (:287-339) | **routed**: one `PackedTable`; `find` moves onto it unchanged except the postings cell |
| | `SharedBlock<'a>` + `local` (:172-195), `LocalSchemas` (:197) | **deleted**: a `Piece` clone is the shared handle |
| | `CarriedBlock` + `receive` (:572-580, :628-675), `CarriedSchemas` (:582-616), `Block::carry` (:617-626) | **deleted**: `Transfer` moves `Piece`s; the re-numbering is frontier.rs's `lend`, translate and `pack` |
| | `enum Piece { File(Rc<Block>), Worker(Rc<WorkerBlock>) }` (:341-372) | **routed**: `struct Piece { home, table }`, one kind |
| | `Population::add`/`add_worker`/`add_piece<C>` (:387-407) | **routed**: one `add(&Piece)` |
| | the test module `carried_schemas_tests` (:678-710) | **deleted** with `CarriedSchemas`. The store sheet already carries the case for the packed form (outbound/store/sheet.md:397). spike-c2.md names it under "What was not exercised" |
| packing | `Words::pack` at frontier.rs:337, :396 | **routed** through `store.pack(&table)` |
| | `Words::pack` at population.rs:656 | **deleted** with `CarriedBlock::receive` |
| | `Words::pack` in `Words`' own definition (population.rs:104) | stays: the store's private packing, called by `pack` |
| translation | `World::carry` (frontier.rs:304-406) | **routed**: same per-column rules, written into a store writer by `TableFill` |
| | `CarriedBlock::receive`'s `remap` (population.rs:636-655) | **routed** to frontier.rs `receive_blocks`, the same `remap`, written by `TableFill` after `lend` |
| | `StoredValues::translate` (population.rs:85-101) | unchanged: the cache's restore, NOT TESTED [stored_frontier] |
| empty carried table | `World::empty_block` (frontier.rs:281-286), `Rc<Block>` per schema | **routed**: `store.pack(t)` of the 0-row table, cached per schema as `Piece` |
| frontier filter | the raw table built at frontier.rs:122-134 (`Table::retained` + `.cols` writes) | unchanged: NOT TESTED [frontier_filter] |
| cache encode/restore | `stored_block.rs:41` `encode(&Block, ..)`, `:139` `restore(..) -> Option<Rc<Block>>`, `:199` `Block::stored`; `replay/stored.rs:130` | **retyped** to `Piece`/`PackedTable::stored`; compiled and never run (NOT TESTED [stored_frontier]) |
| answer rows | `Reported.rows` and its readers: check_session.rs (6 `.rows` lines), hosted.rs (2), replay.rs (3), replay/batch.rs (5), closed_workers.rs (1), readers.rs (1), replay/stored.rs (12), stored/request_answers.rs (1), report_slots.rs (1) (`git grep -c '\.rows\b'`, not all are `Reported`) | **routed**: the field is gone. Each reader calls `rows()` (decoded) or `row_count()`, and the compiler finds every site |
| | `Reported::new` producers: check_session.rs:1168, :1581, :1598; batch.rs:844; closed_workers.rs:120, :300; stored.rs:100; request_answers.rs:454 | **routed**: `Reported::new(rows, ..)` keeps its signature and packs. The two cache producers (stored.rs:100, request_answers.rs:454) are never run (NOT TESTED [stored_answers]) |
| | `RestoredRows` (answer.rs:108-135), `PackedRow` (stored/request_answers.rs:403) | unchanged: the cache's row forms (NOT TESTED [stored_answers]) |
| | the SDK's readers of `Receipt.rows` (crates/ryo/crates/sdk/src) | **follow** `Vec<&Row>` -> `Vec<Row>` where the compiler requires it, and nothing else |

### 2.2 Structure (spike branch only; the executor is flat with no nu-hex layer; marks are against C at d98af47df8)

```
crates/ryo/crates/executor/src/
├── finish/
│   ├── table_port.rs             ~ contract (P): + type Packed: TableRead + Send + Sync + 'static; + pack; + lend;
│   │                               Writer: TableWrite<Table = Self::Table> + TableFill; + trait TableFill { take, column }
│   ├── table_store.rs            ~ store (P): impl pack/lend; impl TableRead for PackedTable; PackedColumn (Copy cursor);
│   │                               impl TableFill for Writer; private thread-local shape caches (pack side, lend side); fill spare
│   │                               (K): + CROSSED counters for the new methods
│   ├── population.rs             ~ store, packed form (P): + PackedTable, + struct Piece { home, table }; - ColumnBlock, - Block,
│   │                               - WorkerBlock, - SharedBlock, - LocalSchemas, - CarriedBlock, - CarriedSchemas, - enum Piece,
│   │                               - carried_schemas_tests; Population::add(&Piece) only
│   ├── answer.rs                 ~ (A): the thread-local Prepared per answer layout
│   └── answer/report.rs          ~ (A): Reported { tables: Box<[AnswerTable]>, issues }; - rows field; + rows(), + row_count()
│                                   (K): + answer_tables / answer_rows counters
├── check_session/
│   ├── frontier.rs               ~ hand-over (P): carry -> TableFill + pack; empty_block -> pack; Part = (usize, Piece);
│   │                               Transfer without schemas; receive_blocks -> lend + TableFill + pack; SharedFrontier owns Pieces
│   ├── stored_block.rs           ~ (P): retyped to Piece / PackedTable (cache path, not run)
│   ├── report_slots.rs           ~ (A): row_count() for the empty test; (K, T): + answer_bytes counter and its statics
│   └── replay/{batch.rs, closed_workers.rs, stored.rs, readers.rs, replay.rs, stored/request_answers.rs, ...}
│                                 ~ (P) closed_workers.rs: joined without local blocks; stored.rs: Option<Piece>
│                                   (A) Receipt.rows owned; readers call rows()/row_count()
crates/ryo/crates/sdk/src/resources/linter/lint/session/
├── entry.rs                      ~ (K, T): one counter call per batch before the first Batch::answer
└── measure.rs                    ~ (K, T): prints ANSWER_BYTES (K, T) and TABLE_PORT_CROSSED (K) as its last lines
```
Evidence repository: `+ build/ports/stage2/contracts/domain/table/spike-c2.md`. The tools write, as always, `build/one-engine/runs/price-line/sc2-{c,p}/`,
`build/one-engine/runs/sc2-{c,p,a,cnt,139cnt}-<workload>-gate.json` and `build/one-engine/runs/sc2-{c,p,a}-<bench>-<repeat>[-base].json`.

The commits on the branch, in order: **RV** (revert 98fd2fdee9, so that `git diff d98af47df8 RV` is empty), **P** (U2), **A** (U3, on P), **K** (counters on A),
**T** (the tree of 2a207464c plus the answer counter, the counter-only build of build 139). HEAD is T. T is a commit on the same branch whose tree is
2a207464c's, except for the three counter files (`git diff 2a207464c T` touches only report_slots.rs, entry.rs, measure.rs). It is made with
`git restore --source=2a207464cebad3f30235abc5c9276de4bc6a1e9e --staged --worktree -- crates` followed by the counter edits. One branch serves every arm, and there is no second branch.

### 2.3 Interfaces and contracts

**`finish/table_port.rs` after P (THROWAWAY).** C's lines are unchanged, including `column_into`, which C kept and api.txt has since removed (NOCOPY).
The P lines are api.txt's `Packed`, `pack`, `lend`, `TableFill` and the `Writer` bound, verbatim in meaning:

```rust
pub trait TablePort {
    type Table: Clone;                                                                // C, unchanged
    type Reader<'t>: TableRead + Copy where Self: 't;                                 // C, unchanged
    type Prepared;                                                                    // C, unchanged
    type Writer: TableWrite<Table = Self::Table> + TableFill;                         // P: + TableFill (api.txt Tables::Writer)
    type Packed: TableRead + Send + Sync + 'static;                                   // P: new (api.txt, SYS 28 Nov)
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;                           // C
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;    // C
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;      // C
    fn distinct(&mut self, table: Self::Table) -> Self::Table;                        // C
    fn release(&mut self, table: Self::Table);                                        // C
    fn pack(&mut self, table: &Self::Table) -> Self::Packed;                          // P: new; once per table that leaves its worker
    fn lend(&mut self, packed: &Self::Packed) -> Self::Table;                         // P: new; here always one copy per column (fact 4)
}
pub trait TableFill {                                                                 // P: new (api.txt), object safe
    fn take(&mut self) -> Vec<CellWord>;      // the writer's next column's spare, cleared, its room kept
    fn column(&mut self, cells: Vec<CellWord>);  // that column, handed back filled; every filled column has the same length
}
// TableRead, ColumnRead, TableWrite, Shape, ColumnName, RowNumber: C's, unchanged.
```

**`finish/population.rs` after P (the store's packed form; every field private):**
```rust
#[derive(Clone)] pub struct PackedTable(Arc<Packed>);                // Send + Sync + 'static; Clone is one Arc increment
struct Packed { shape: Arc<PackedShape>, rows: usize, columns: Box<[Words]>,
                postings: OnceLock<Box<[OnceLock<Posting>]>> }       // private; the postings box is made on first find
struct PackedShape { names: Box<[String]>, tys: Box<[Ty]> }          // private
#[derive(Clone)] pub struct Piece { pub home: u32, pub table: PackedTable }   // the carried unit: a file and its packed table
impl PackedTable {                                                   // store-internal: population.rs, table_store.rs, stored_block.rs only
    pub(crate) fn words(&self) -> &[Words];
    pub(crate) fn find(&self, col: usize, key: u64, hit: impl FnMut(usize) -> bool) -> bool;   // ColumnBlock::find, postings by OnceLock
    pub(crate) fn id(&self) -> usize;                                // Arc::as_ptr, for sharing one piece across slots
    pub(crate) fn stored(names: &Names, tys: &Tys, n: usize, columns: Vec<Result<StoredWords, u64>>) -> Self;  // cache restore
    pub(crate) fn append_fixed(&self, column: usize, out: &mut Vec<u8>) -> Option<FixedColumn>;           // cache encode
}
impl Population { pub fn add(&mut self, piece: &Piece) -> R<()>; /* the rest unchanged; pieces: Vec<Piece> */ }
// Words, StoredWords, StoredValues, Posting, FixedColumn, Population's other methods: unchanged.
```

**`finish/table_store.rs` after P:**
```rust
impl TablePort for Store { type Packed = PackedTable; /* C's associated types */ .. }
impl TableRead for PackedTable { type Column<'c> = PackedColumn<'c>; .. }    // kind from shape.tys; rows; cell/column via Words::at
#[derive(Clone, Copy)] pub struct PackedColumn<'c>(&'c Words);
impl ColumnRead for PackedColumn<'_> { fn at(&self, row: RowNumber) -> CellWord; }   // CellWord(self.0.at(row.0 as usize))
impl TableFill for Writer { .. }
pub(crate) fn names_of(table: &PackedTable) -> (Names, Tys);                  // the receiving thread's Rc schema, one per shape
// private: thread_local! PACK_SHAPES: (Names ptr, Tys ptr) -> (Names, Tys, Arc<PackedShape>), with the Rcs held so a pointer is never reused;
//          thread_local! LENT_SHAPES: Arc<PackedShape> ptr -> (Arc<PackedShape>, Names, Tys), with the Arc held;
//          thread_local! FILL_SPARE: Vec<CellWord>, the fill path's one spare per thread
```
Pinned bodies, so that two builders write the same code:
- `pack(&mut self, t)`: `PackedTable(Arc::new(Packed { shape: PACK_SHAPES(t.names, t.tys), rows: t.n, columns: t.cols.iter().map(|c|
  Words::pack(Cow::Borrowed(c))).collect(), postings: OnceLock::new() }))`. This is exactly the tip's packing of an untranslated column.
- `lend(&mut self, p)`: `let (names, tys) = names_of(p); let mut t = Table::with_rows(names, tys, p.rows);` then for each column c,
  `p.columns[c].append(p.rows, &mut t.cols[c])` (as `Population::full` does per piece, population.rs:419-422), then `t.n = p.rows`. This is one copy per column.
- `Writer` under `TableFill`: `take()` returns `FILL_SPARE` cleared, with its capacity at least the writer's room. `column(v)` extends
  `table.cols[next]` by `v.iter().map(|w| w.0)`, puts `v` back as the spare, then `next += 1`, `table.n = v.len()`. This in-store copy per filled column
  exists only because the tip's columns are `u64` and `CellWord` is not `repr(transparent)`. A store whose columns are `CellWord` adopts `v` instead. The cost
  is counted conservatively and named NOT TESTED [fill_layout].
- `PackedTable::find`: `ColumnBlock::find` (population.rs:288-339) verbatim, except that `postings.get_or_init(|| (0..k).map(|_| OnceLock::new()).collect())[col]
  .get_or_init(|| <the tip's Ordered/Sorted rule>)`.

**`check_session/frontier.rs` after P:**
```rust
pub type Part = (usize, Piece);                                                       // was (usize, Rc<Block>)
pub struct World { /* as at the tip */ pub empty_blocks: HashMap<(usize, usize), Piece>,
                   pub carry_shapes: HashMap<(usize, usize), (Names, Tys, Prepared)> }   // + carry_shapes: one Prepared per carried schema
impl World {
    pub fn carry(&mut self, source: &Run, home: u32, t: &Table, needed: &[bool], syms: &mut FxHashMap<u32, u32>,
                 reader: Option<usize>, words: &HashMap<u32, u32>) -> Result<Piece>;  // was -> Result<Rc<Block>>
    pub fn empty_block(&mut self, t: &Table) -> Piece;
    pub fn receive_blocks(&mut self, part: Transfer, files: &[u32], symbols: &[u32]);     // lend, translate, pack
}
pub struct Transfer { pub slots: Vec<(usize, Vec<(usize, usize)>)>, pub blocks: Vec<Piece>, pub paths: Vec<String>,
                      pub words: Vec<Vec<u8>>, pub prefix: usize, pub boundaries: Vec<(usize, usize, usize)>,
                      pub unavailable: HashMap<usize, BTreeSet<(String, u32)>> }      // - schemas
pub struct SharedFrontier { pub slots: HashMap<usize, Vec<(usize, usize)>>, pub blocks: Vec<Piece> }   // the lifetime is gone
impl SharedFrontier { pub fn new(world: &World, pairs: impl Iterator<Item = usize>) -> Self;
                      pub fn joined(&self, slots: &[usize], cut: &[usize]) -> Result<Inputs>; }      // - local, - schemas
```
Pinned body of `carry` (the same rules as frontier.rs:323-395, written through the port):
```text
origin = self.file(..)                                     (unchanged)
if t.n == 0: return Ok(self.empty_block(t))                (unchanged)
let (_, _, prepared) = carry_shapes[(ptr t.names, ptr t.tys)] or insert (t.names.clone(), t.tys.clone(), store.prepare(&shape_of(&t.names, &t.tys)))
let rd = store.read(t); let mut w = store.write(prepared, RowCount(t.n))
for each column c:  let mut v = w.take();
   needed[c] == Some(false)                       -> v.resize(t.n, CellWord(NULL))
   Ty::File and every cell == home                 -> v.resize(t.n, CellWord(origin))      (the tip's all() scan kept)
   not File/Node/Sym                               -> let cur = rd.column(ColumnNumber(c)); v.extend((0..t.n).map(|r| cur.at(RowNumber(r as u32))))
   File/Node/Sym                                   -> the tip's loop (:350-393), pushing CellWord(..) into v in place of dst
   w.column(v)
let table = w.finish(); let packed = store.pack(&table); store.release(table); Ok(Piece { home: origin, table: packed })
```
`receive_blocks`: for each `Piece` of the part, `let t = store.lend(&piece.table)`. The table is then refilled the same way: columns not of kind File, Node or Sym by
cursor, translated columns by the tip's `remap` (population.rs:636-655), and a `Constant` source becomes a constant fill. Then `pack`, and `release` of both tables, with
`home` re-numbered as at population.rs:667-671. One private helper in frontier.rs builds the writer for `carry` and `receive_blocks`, so the
fill loop exists once. `World::transfer` dedups pieces by `PackedTable::id()`. `Rc::try_unwrap(..).expect("worker owns all frontier blocks")` and
`carry(&mut schemas)` are deleted.

**`finish/answer/report.rs` after A:**
```rust
#[derive(Clone)] pub struct AnswerTable { layout: Arc<Layout>, table: PackedTable }    // private fields; columns: the layout's words, place.0, place.1
#[derive(Clone, Default)] pub struct Reported { tables: Box<[AnswerTable]>, pub issues: Option<Box<ReportIssues>> }   // - pub rows
impl Reported {
    pub fn new(rows: Vec<Row>, unknowns: Vec<(String, String)>, rejected_syntax: Vec<String>) -> Self;   // signature unchanged; packs
    pub fn rows(&self) -> Vec<Row>;      // decodes every table in order: Row { layout, words: columns 0..k, place: (col k, col k+1) }
    pub fn row_count(&self) -> usize;    // the tip's rows.len()
}
impl From<Vec<Row>> for Reported;        // packs, as new
// replay/batch.rs
pub struct Receipt<'a> { pub rejected_syntax: Vec<&'a String>, pub rows: Vec<finish::answer::Row>,
                         pub unknowns: Vec<&'a (String, String)>, pub unread: Vec<&'a (String, String)> }   // rows owned
```
Pinned packing in `Reported::new`: walk the rows and cut them into runs of consecutive rows whose layouts are `Arc::ptr_eq`, so row order is preserved. For each run,
take the layout's `Prepared` from a thread-local in answer.rs (`Arc<Layout>` pointer -> `(Arc<Layout>, Prepared)`, with the Arc held). The shape is
`layout.names + ["place_start", "place_end"]` and `layout.types + [Ty::Num, Ty::Num]`. Then `store.write(&prepared, RowCount(run.len()))`, and
`TableFill` for every column: word column c from `row.words[c]`, then the two place columns. Then `finish`, `pack` and `release`. A row whose `words.len()` differs
from `layout.types.len()` is a forced change: **stop** and report it.

**Counters (K on A, and T on 2a207464c), never in a measured instruction count:**
```rust
// report_slots.rs (K and T): one definition of "retained answer bytes"
pub static ANSWER_COUNT: [AtomicU64; 5];   // batches, answers, rows, bytes, tables (T leaves tables at 0 and does not print it)
pub fn answer_bytes(answers: &ReportSlots, work: &[Work]);   // adds one batch: every Ok payload of answers.payloads and every Work::Project(Ok)
```
- T (build 139's rows): bytes = Σ over those answers of `rows.len() * size_of::<Row>() + Σ_row 8 * row.words.len()`.
- K (the spike's tables): bytes = Σ over those answers of `tables.len() * size_of::<AnswerTable>() + Σ_table heap(table)`, where
  `heap = 2 * size_of::<usize>() + size_of::<Packed>() + k * size_of::<Words>() + Σ_c payload(c)`. Here `payload` is `Byte` n, `Short` 2n, `Int` 4n,
  `Full` 8n, `Constant`/`Sequence`/`Stored` 0, plus the postings box and the `Sorted` posting boxes when they were built.
- Both exclude the same things: `Reported` itself, `issues`, the shared `Layout` and its dictionary (T), and the shared `PackedShape` (K).
  rows = Σ the tip's `rows.len()` (T) or `row_count()` (K), which is equal when the findings are equal. answers = the number of those answers.
- entry.rs calls `answer_bytes(&self.state.answers, &self.batch.work)` once per batch, before the first `Batch::answer(` that batch reaches
  (entry.rs:736 and :766 at 2a207464c), guarded by a per-batch flag. measure.rs's `print_measurement` prints
  `ANSWER_BYTES batches=<n> answers=<n> rows=<n> bytes=<n>` (K appends ` tables=<n>`) as its second-to-last line. K's last line is
  `TABLE_PORT_CROSSED pack=<n> lend=<n> fill_take=<n> fill_column=<n> packed_rows=<n> lent_rows=<n> postings_built=<n> stored_pack=<n> answer_tables=<n> answer_rows=<n>`.
  Both lines are printed last so that `price.py`'s truncated `diagnostics` (the first 4,000 and the last 2,000 characters) keeps them.

**Never public and never added:** anything that hands out `&[u64]`, `&[Words]` or `Vec<Words>` outside the store files (population.rs,
table_store.rs, and the cache's stored_block.rs, which encodes them as today); a `dyn` port; an `Rc` or `RefCell` inside `Packed` (the compiler refuses it through the
`Send + Sync` bound); a second packed type; a switch, an environment variable or a second hand-over path.

### 2.4 Logical flow and primitives (in the eventual crates' terms)

1. **A file's carried table** (inbound: lint's per-file job, worker thread). `World::carry` is the `carry/` domain service of `cross_file` (project sheet 5u)
   and is called once per kept table per file:
   1. It asks the port for the carried schema's `Prepared` (port `TablePort::prepare`, cached per schema in `World`, a reused value).
   2. It opens a writer (`write(&prepared, RowCount(n))`), fills each column through `TableFill` (`take`/`column`) with translated or copied words,
      and calls `finish` (port `TableWrite` + `TableFill`; adapter `Store`).
   3. It packs (`TablePort::pack`; value `PackedTable`, the store's `packed_table`) and releases the written table (`release`). The `Piece { home, table }`
      goes into the worker's frontier (collection `World.frontiers`).
2. **The hand-over between workers.** `World::transfer` (application service, worker thread) moves the `Piece`s. They are `Send`, so there is no conversion.
   `jobs::run` returns them (worker.rs:190), and the coordinator's `World::receive` (worker.rs:236) joins them in path order (frontier.rs:498-529, unchanged).
3. **Re-numbering on the coordinator.** `receive_blocks` (the `carry/` service's `join`) calls `lend` once per received piece (port `TablePort::lend`, here
   a copy), refills it with the coordinator's file and symbol numbers through `TableFill`, then calls `pack` and `release`.
4. **Cross-file jobs.** `SharedFrontier::new`/`joined` (closed_workers.rs:244-286) give each job `Population`s over shared `Piece`s. They are read in place
   (`Population::find`/`probe`/`full`, the store's code over `Words`) with postings built once per packed table (`OnceLock`).
5. **A file's answer.** `Reported::new` (execute's `RuleAnswer::Rows`) packs each run of rows into an `AnswerTable` (`write` + `TableFill` + `pack`),
   once per rule per file and per layout. `ReportSlots` retains them (collection), and delivery decodes them per request (`Reported::rows`, the stand-in for lint's
   decode).

### 2.5 The one path, and what it must not do

- The hand-over is edited in place. No switch, no environment variable, and no second packed type: the six old types are deleted (2.1). After P, packing
  happens only in `pack`, and re-owning happens only in `lend` (criterion 2).
- The answer form is edited in place: the `rows` field is gone, and `Reported::new` keeps one constructor.
- It **must not** translate inside the store, add a parameter to `pack` (a column mask or a file), lend in place by a side door, keep `CarriedBlock` beside
  `PackedTable`, cache decoded rows inside `Reported`, or re-open the contract. If the compiler forces anything beyond 2.3, **stop**, write the exact line and the reason
  in spike-c2.md under "Forced changes", and ask the PM for a re-scope.

### 2.6 Isolation test and census

- **Replacing the packed form** (for example in-place `lend`, or another encoding): before, population.rs, frontier.rs (two `Words::pack` calls and the
  `Block::new` construction) and stored_block.rs; after, population.rs and table_store.rs (stored_block.rs keeps only the cache's encode/restore). The replace list
  shortens by frontier.rs.
- **Adding the next consumer of packed tables** (answers are the example, in A): report.rs alone calls `write`/`TableFill`/`pack`. Before, a new consumer
  built its own `Words` and `Block`.
- **Census rows on this branch** (informational; no census ratchet runs on a throwaway branch): `Words::pack(` call sites outside the store files fall from 2
  (frontier.rs:337, :396) to 0. Packed-table types fall from 6 (`ColumnBlock`, `SharedBlock`, `WorkerBlock`, `CarriedBlock`, `CarriedSchemas`, `LocalSchemas`) to 1.
  `.cols` in frontier.rs falls from 4 to at most 3, because carry reads by cursor and the filter keeps its raw writes. spike-c2.md reports `git grep -c '\.cols\b'` at C and at A.
  No row rises.

### 2.7 Measurement: tools, rules and validity

The tools are the repaired gate's, unchanged in role. **Nothing is edited.**
- `one-engine/scripts/build.sh REV OUTDIR vec` (under `codex/lane.sh build`). It builds through `ports/images.sh`, which proves the sources are REV before
  and after cargo, and writes `OUTDIR/{vec, revision, SHA256SUMS, BUILT-FROM, SOURCE}`. OUTDIR must be new and under `TARGET_ROOT`.
- `one-engine/scripts/price-line-run.py REV IMAGES cg fastapi dagster`. It pins itself to `PRICE_CPUS` (4-9) and writes `cpus` for each pass. It makes `PRICE_PASSES` (3)
  passes per arm in the order A B B A A B, writing `order`. The base arm is build 139's kept images (default `REFERENCE_IMAGES`). It uses one fixed request folder under a lock.
- `PRICE_BY_CRATE=1 MECH_PROJECT=<bench> python3 one-engine/scripts/price-root-split.py <tag>`. It takes the medians per crate and of the total, and refuses
  mixed CPU sets or a pass count other than 3. It exits 1 past +0.2% on a crate of at least 1% (not std) or on the total. **Tags are at most 9 characters**
  (`rev = sys.argv[1][:9]`): `sc2-c`, `sc2-p`.
- `one-engine/scripts/price-malloc-calls.py <tag> <bench>` (G3). It is informational here and not part of any RESULT, because the brief fixes the bars.
- `one-engine/scripts/price.py gate <tag> <workloads>` (findings) and `price.py pairs <tag> fastapi dagster` (5 repeats alternating old/new, peak
  `ru_maxrss` each, `affinity` recorded). Both run under `taskset -c 4-9`, so that build 139 sizes its plan work alike in both arms (gate-repair.md: 6 against
  10 CPUs is +14%).

**RESULT rules (the acceptance's own arithmetic).**
- **U1** PASS iff, on fastapi and dagster, `sc2-c`'s median total is at most +0.200% over build 139's, `price-root-split.py` exits 0, and img-c's five
  gates are equal.
- **U2** PASS iff the same holds for `sc2-p`, the median `peak_mib` of img-p over 5 paired repeats is at most +0.500% over build 139's on each bench,
  K's dagster `pack` and `lend` are above 0, and img-p's five gates are equal.
- **U3** PASS iff K's `bytes` is at most T's on each bench with equal `rows` and `answers`, img-a's median peak is at most +0.500% on each bench,
  K's dagster `answer_tables` is above 0, and img-a's five gates are equal.

**Validity** is mechanical and asserted, never ruled. Every Callgrind pass must have `cpus` = `4,5,6,7,8,9`, `order` at its A B B A A B place, `cg.verified`,
fastapi with no `cg.unequal-findings`, dagster with `cg.unequal-findings` byte-equal to `runs/dagster-ruff-adjudicated.findings.jsonl` (build 139 equals the
adjudicated reference, not the archive), the right program on its `cmd:` line, and six distinct `pid:` values per tag and bench (scope review note 1 of C). Every peak record must have
`affinity` [4..9] and be `equal`. The six programs must be distinct. Both counter images must keep every finding equal, or the counts are invalid and the
acceptance fails. SPREAD lines (max−min over min of each arm's three passes) are printed so that a reader sees the noise. They are not a bar, because the gate has none.
The control rebuild of C (CALIBRATION) is dropped, because the gate compares against build 139's kept images.

### 2.8 Cases and the planted-bug table

Planted bugs are computed, or held by the compiler and greps, and not built (spike mode, as in C).

| Behaviour | Planted bug | What catches it |
|---|---|---|
| the packed form is sendable | an `Rc` or `RefCell` left in `Packed` (the tip's `postings: RefCell<..>`, `names: Names`) | the compiler: `type Packed: TableRead + Send + Sync + 'static` (E0277) |
| one packed type | `CarriedBlock` or `WorkerBlock` kept beside `PackedTable` | grep: the six old type names absent at P |
| packing only through the port | carry calling `Words::pack` directly | grep: no `Words::pack(` outside population.rs/table_store.rs; K's `pack` > 0 |
| re-owning only through the port | `receive_blocks` remapping `Words` in place as before | grep: `.lend(` in frontier.rs; K's `lend` > 0 on dagster |
| translation outside the store | `pack` given a translation or mask parameter | the acceptance: `fn pack(&mut self, table: &Self::Table) -> Self::Packed;` exactly |
| postings shared, not per job | `SharedBlock::local`-style per-job copies kept | grep: `LocalSchemas` absent; K's `postings_built` is reported |
| answers are tables | the `rows` field kept beside `tables` | grep: `pub rows: Box<[Row]>` absent and `tables: Box<[AnswerTable]>` present at A; K's `answer_rows` = ANSWER_BYTES `rows` |
| row order kept | runs re-ordered by layout | price.py gate byte-equal on five workloads |
| place kept | the two place columns dropped | the same gates (places order findings) |
| counters do not move findings | a counter that changes behaviour | sc2-cnt and sc2-139cnt gates asserted equal |
| the measured program is the commit | a stale or copied image | six distinct sha256 values and `revision` = the commit |
| a pass is a real run | a copied trace counted as two passes | distinct `pid:` lines |
| one CPU set, A B B A A B | an unpinned or mis-ordered pass | `cpus` and `order` asserts; price-root-split refuses mixed sets |
| peak runs pinned | pairs run on 10 CPUs | `affinity` asserts |
| one byte definition | T counting capacity and K counting length | reviewer (both definitions are pinned in 2.3); `rows`/`answers` equality |
| not observable at the seam | in-place `lend` returning `Self::Table` | NOT TESTED [lend_in_place]: the spike's Table is owned (fact 4) |
| not observable at the seam | lend once per cross-file job | NOT TESTED [lend_per_job]: the jobs read `Piece`s in place (2.4.4) |

### 2.9 Enforcement

| Boundary | What holds it |
|---|---|
| `Packed` is sendable and stateless across threads | the compiler (the associated-type bound) |
| routed code reaches packed tables through the port | the compiler (private fields; `pub(crate)` inherent reads used only by store files and the cache), then the acceptance greps |
| no `dyn`, no second packed type, no stray `Words::pack`, no hidden path | the acceptance greps |
| each commit touches only its files | the acceptance's per-commit file allow-lists |
| no `unsafe` added | the acceptance: the executor's `unsafe {` count at A stays C's 2 (`rows_of`, table_store.rs:85, and the tip's mmap, stored/shards.rs:320) |
| `pub(crate)` packed reads are used only by store files | reviewer only (a throwaway; a `pub(crate)` method cannot name its callers cheaply) |

No Tastemaker asset is needed: the executor is outside the rules on this branch and nothing lands (criterion 9). `tm check` on a scratch skeleton does not
apply: no port, use case or relation is added to a product crate. The lines priced are api.txt's, which are already checked there.

### 2.10 Smallest version

About 300 changed lines in P (population.rs about 150, frontier.rs about 100, table_store.rs/table_port.rs about 60, the others about 20), about 150 in A
(report.rs, answer.rs and the readers), and about 80 in K and T together. These are guesses. The branch adds no script, test, bench, crate or dependency (criteria 18, 19).

---

## 3. The build plan

**Fixed values** (each command is self-contained):
```
B=/workspaces/ryo-poc-evidence/next/build   W=/workspaces/ryo-spike-table   T=/workspaces/idiomatic-target/ryo-spike-table
L=/workspaces/ryo-reference-images/2a207464c   (build 139's vec, sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d)
PACK: TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff
```
**Commands:**
- **BUILD ARM REV** (ARM `c|p|a|cnt|139cnt`, REV the full 40-hex id): `bash $B/ports/wait-timing-window.sh spike-table && IMAGES_TARGET=$T/target
  bash $B/codex/lane.sh build bash $B/one-engine/scripts/build.sh REV $T/img-ARM vec`
- **COUNT TAG ARM REV** (TAG `sc2-c|sc2-p`): `bash $B/ports/wait-timing-window.sh spike-table && env <PACK> PRICE_COMPARE_TAG=TAG
  PRICE_ALLOW_UNEQUAL=1 nice -n 10 python3 -B $B/one-engine/scripts/price-line-run.py REV $T/img-ARM cg fastapi dagster`
  (`-B` and not `-IB`, as in C: under `-I`, `import price` fails.)
- **GATE ARM**: `bash $B/ports/wait-timing-window.sh spike-table && flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env <PACK>
  ONE_PATH_IMAGES=$T/img-ARM taskset -c 4-9 python3 -IB $B/one-engine/scripts/price.py gate sc2-ARM django pandas fastapi dagster cases`
- **PEAK ARM** (after GATE ARM): `bash $B/ports/wait-timing-window.sh spike-table && env <PACK> ONE_PATH_IMAGES=$T/img-ARM taskset -c 4-9
  python3 -IB $B/one-engine/scripts/price.py pairs sc2-ARM fastapi dagster`
- **SPLIT TAG BENCH**: `PRICE_BY_CRATE=1 MECH_PROJECT=BENCH OUT_NAME=CRATE-SPLIT-BENCH.md python3 -B $B/one-engine/scripts/price-root-split.py TAG`;
  **MALLOC TAG BENCH**: `python3 -B $B/one-engine/scripts/price-malloc-calls.py TAG BENCH`

**Order, proofs and times** (times are guesses unless cited):
0. `df -h /workspaces` (474 GB free when scoped; stop below 50 GB). `git -C /workspaces/idiomatic-public-benchmark worktree add /workspaces/ryo-spike-table
   claude/spike-table-port` (no worktree holds the branch today). Check the inputs as C did: the four `g59latest63-<c>.root` files point under `$B/corpora/`, the three
   restored checkouts have an empty porcelain, and `runs/fmx77-restore-{django,pandas,fastapi}-gate.json` say equal and archived_equal.
1. **Commit RV**: `git revert --no-edit 98fd2fdee9`. Proof: `git diff d98af47df8 HEAD` is empty. Then start at once: BUILD `c d98af47df8637031d793c7ef54a67c4df391d2fa`, then
   GATE c, then COUNT `sc2-c c d98af47df8637031d793c7ef54a67c4df391d2fa` (about 135 minutes, serialized; it runs while steps 2-4 are coded).
2. **Commit P** (2.3, U2), exactly as pinned. Proof: the package-scoped compile check of the executor, then BUILD p, GATE p.
   Then COUNT `sc2-p p <P>` (it queues behind sc2-c under the request lock; about 135 minutes).
3. **Commit A** (U3). Proof: compile, BUILD a, GATE a.
4. **Commit K** (counters on A) and **commit T** (2.2's restore of 2a207464c's tree plus T's counter). Proof: BUILD cnt and BUILD 139cnt, then GATE cnt and
   GATE 139cnt. Each `diagnostics` ends with the ANSWER_BYTES line (and TABLE_PORT_CROSSED for cnt). T is made only after BUILD a has printed
   IMAGES-DONE, so that no build reads a moving tree (as C's S6). Each build extracts `git archive REV` into a new folder anyway.
5. PEAK c, PEAK p, PEAK a (about 10 minutes each: ten dagster runs of about 26 CPU-seconds each, spc-c's gate measured 25.6, plus ten fastapi runs of about 4).
6. After both COUNTs: SPLIT and MALLOC for each tag and bench, and MECH (informational: P against C, pass 1 entry traces, exclusive Ir in groups
   `handover` = `frontier::|World::|transfer|receive_blocks`, `packed` = `population::|PackedTable|Words::`, `store` = `table_store::|TablePort>::|TableRead>::|TableFill>::|TableWrite>::`,
   `alloc` = `_rjem_|\bje_`, `paths` = `std::path::|path::Components`, as shares of C's total).
7. **Write spike-c2.md** and run the acceptance from `$W`. Report `df -h /workspaces`. Leave `$T`, which the acceptance reads. The PM removes `$T`, the worktree and
   the branch by exact path after acceptance. The builder deletes nothing.

**Proofs only the integrator can run:** none. The builder runs every proof.

**Expected against actual** (spike-c2.md fills the actual column; every expected figure is a guess unless cited):

| # | What | Expected |
|---|---|---|
| H1 | U1 C against build 139, median total | fastapi −0.10 to +0.02%, dagster −0.35 to −0.20% (spike-c.md: −0.068% and −0.294% single counts; noise 0.036% between medians, nc117ab); crates PASS |
| H2 | U2 P against build 139, median total | fastapi −0.05 to +0.10%; dagster −0.30 to −0.05% (C's gain, plus one extra pass over untranslated carried cells and the fill copy, less the per-job postings no longer rebuilt) |
| H3 | U2 P peak against build 139 | within ±0.3% (the same `Words` carried; one lent table alive at a time at the coordinator) |
| H4 | U3 answer bytes, K against T | **likely above** build 139's. A row costs `size_of::<Row>()` (8 + 16 + 8 = 32) plus 8 per word. An answer table costs a fixed part of roughly 16 + 72 + 32·(k+2) bytes (about 280 at k = 4) plus 1 to 8 bytes per cell. The break-even is about 5 rows per (rule, file, layout). The counter prints answers, rows and tables, so the fixed part per table is computable |
| H5 | U3 img-a peak against build 139 | within ±0.5% unless answer bytes are a large share of dagster's 1,590 MiB peak (spc-c gate) |
| H6 | crossings on dagster | pack ≈ carried tables + received tables + answer tables; lend = received pieces; postings_built at most the tip's per-job count |

**spike-c2.md, the required lines**, all before the first `## ` heading:
```
NOT TESTED variant_c_17: the 17 ids of spike-c.md, places unchanged (native_get .. distinct_interp)
NOT TESTED lend_in_place: Tables::lend returning Self::Table in place; the spike's Store::Table is the tip's owned Table, so lend copies (frontier.rs receive_blocks)
NOT TESTED lend_per_job: lend once per cross-file job per packed input; jobs read Pieces in place through Population (closed_workers.rs:244-286)
NOT TESTED stored_frontier: stored_block.rs encode/restore and replay/stored.rs:130 retyped to Piece, never run (no store on the gate)
NOT TESTED stored_answers: Reported::new from the cache (replay/stored.rs:100, stored/request_answers.rs:454), never run
NOT TESTED frontier_filter: frontier.rs:122-134 raw filtered table, still written through .cols
NOT TESTED decode_in_job: answers decoded at delivery per request (Reported::rows), not once inside the job as lint's sheet places it
NOT TESTED fill_layout: TableFill copies a CellWord column into the tip's u64 column inside the store (CellWord is not repr(transparent))
RESULT U1: PASS|FAIL
RESULT U2: PASS|FAIL
RESULT U3: PASS|FAIL
BRANCH: claude/spike-table-port
CPUS 4,5,6,7,8,9
BASE: /workspaces/ryo-reference-images/2a207464c/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
SPIKE-C: /workspaces/idiomatic-target/ryo-spike-table/img-c/vec sha256 <64 hex> rev d98af47df8637031d793c7ef54a67c4df391d2fa
SPIKE-P: /workspaces/idiomatic-target/ryo-spike-table/img-p/vec sha256 <64 hex> rev <P, 40 hex>
SPIKE-A: /workspaces/idiomatic-target/ryo-spike-table/img-a/vec sha256 <64 hex> rev <A, 40 hex>
COUNTER: /workspaces/idiomatic-target/ryo-spike-table/img-cnt/vec sha256 <64 hex> rev <K, 40 hex>
COUNTER-139: /workspaces/idiomatic-target/ryo-spike-table/img-139cnt/vec sha256 <64 hex> rev <T = HEAD, 40 hex>
INPUTS <fastapi|django|pandas|dagster> root=<path>                                   (4 lines)
PASSES <sc2-c|sc2-p> <fastapi|dagster> old=<n>,<n>,<n> entry=<n>,<n>,<n>              (4; pass 1, 2, 3 in order)
COUNT <C|P> <fastapi|dagster> b139=<median> spike=<median> delta=<+|-x.xxx>% crates=PASS|FAIL   (4)
SPREAD <C|P> <fastapi|dagster> b139=<x.xxx>% spike=<x.xxx>%                           (4)
PEAK <C|P|A> <fastapi|dagster> b139=<x.xxx> spike=<x.xxx> delta=<+|-x.xxx>%            (6; MiB, medians of 5)
ANSWER_BYTES <fastapi|dagster> b139=<n> spike=<n> rows=<n> answers=<n> tables=<n>     (2)
CROSSED <fastapi|dagster> <K's TABLE_PORT_CROSSED fields, verbatim>                   (2)
```
`delta` is (spike − b139) / b139 × 100 to three decimals. The prose sections have these exact headings: `## Expected against actual` (H1-H6 with the actual column),
`## Where the instructions and bytes went` (SPLIT's CRATE lines for each tag and bench, the MALLOC lines, MECH, and bytes per answer table and per row),
`## What was not exercised`, `## Findings for the sheets` (table: `Packed`, `pack`, `lend`, `TableFill`; store: the packed form and postings;
project: carry/join; execute: decision 5 and row 18, with the per-table overhead), `## Forced changes`, `## Not checked`.

**What does not apply, because nothing lands** (as in C): red-then-green tests, the executor's unit tests, Tastemaker assets and `tm check`, the api.txt
listing match, semver, docs (criteria 12-16), CI, PR, merge, push, census ratchets, and the TypeScript, Rust and Tastemaker images. The bars and benches are the ones
the decisions name.

**Criteria met (by number).** 1: the packed form is replaced in two store files, and a new consumer is added in one. 2: one packed type, one packing call, edited in place.
3: the port's associated types, private fields, `pub(crate)` store reads, no `dyn`. 4: measured at the seam, and the rows that cannot be observed are named (2.8). 6: six types become
one, two `Words::pack` callers become zero, and the fill loop exists once. 7: five workloads byte-equal for five images. 8: every RESULT is recomputed from its traces and records. 9: the compiler first,
then greps, and no new asset. 10: an approved throwaway. 11: the hot hand-over is the measured path. 17: pinned, alternated medians and distinct pids. 18: the existing
gate scripts. 19: about 530 lines and no tool. 20: packed words are seen only by store files. 21: one packed form serves three consumers (hand-over, re-numbering, answers).
5 and 12-16: n/a (flat throwaway, nothing ships).

ACCEPTANCE:
set -euo pipefail
S=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain/table/spike-c2.md
R=/workspaces/ryo-poc-evidence/next/build
BASE=2a207464cebad3f30235abc5c9276de4bc6a1e9e
C=d98af47df8637031d793c7ef54a67c4df391d2fa
CC=98fd2fdee96fd9734a6dac8b3a2f2613535d7d0e
X=crates/ryo/crates/executor/src
F=$X/finish
CS=$X/check_session
SDK=crates/ryo/crates/sdk/src
EN=$SDK/resources/linter/lint/session/entry.rs
M=$SDK/resources/linter/lint/session/measure.rs
test -f "$S"
test "$(git rev-parse --abbrev-ref HEAD)" = claude/spike-table-port
test -z "$(git branch -r --contains HEAD)"
test -z "$(git config --get branch.claude/spike-table-port.remote || true)"
rev_of() { sed -n "s/^$1: .* rev \([0-9a-f]\{40\}\)\$/\1/p" "$S"; }
P=$(rev_of SPIKE-P); A=$(rev_of SPIKE-A); K=$(rev_of COUNTER); T=$(rev_of COUNTER-139)
test -n "$P"; test -n "$A"; test -n "$K"; test -n "$T"
test "$(rev_of SPIKE-C)" = "$C"
test "$T" = "$(git rev-parse HEAD)"
test "$(git rev-parse "$T^")" = "$K"; test "$(git rev-parse "$K^")" = "$A"; test "$(git rev-parse "$A^")" = "$P"
RV=$(git rev-parse "$P^"); test "$(git rev-parse "$RV^")" = "$CC"
test -z "$(git diff "$C" "$RV")"
# each commit touches only its files
test -z "$(git diff --name-only "$RV" "$P" -- . ":!$F/table_port.rs" ":!$F/table_store.rs" ":!$F/population.rs" ":!$CS/frontier.rs" ":!$CS/replay/closed_workers.rs" ":!$CS/replay/stored.rs" ":!$CS/stored_block.rs")"
test -z "$(git diff --name-only "$P" "$A" -- . ":!$X" ":!$SDK")"
test -z "$(git diff "$P" "$A" -- "$F/table_port.rs" "$F/table_store.rs" "$F/population.rs" "$CS/frontier.rs")"
test -z "$(git diff --name-only "$A" "$K" -- . ":!$F/table_store.rs" ":!$F/population.rs" ":!$F/answer/report.rs" ":!$CS/report_slots.rs" ":!$EN" ":!$M")"
test -z "$(git diff --name-only "$BASE" "$T" -- . ":!$CS/report_slots.rs" ":!$EN" ":!$M")"
# no counters in the measured programs; counters in the counter programs
test -z "$(git grep -n -E 'CROSSED|ANSWER_BYTES|ANSWER_COUNT|fn answer_bytes' "$A" -- "$X" "$SDK" || true)"
git grep -q -F 'pub fn answer_bytes' "$K" -- "$CS/report_slots.rs"
git grep -q -F 'pub fn answer_bytes' "$T" -- "$CS/report_slots.rs"
git grep -q -F 'TABLE_PORT_CROSSED' "$K" -- "$M"
git grep -q -F 'ANSWER_BYTES' "$T" -- "$M"
# one packed type, packed only by the port, re-owned only by the port, no dyn, no unsafe added
test -z "$(git grep -n -E '\b(ColumnBlock|WorkerBlock|SharedBlock|LocalSchemas|CarriedBlock|CarriedSchemas)\b|pub type Block\b|population::Block\b|enum Piece\b' "$A" -- "$X" || true)"
test -z "$(git grep -n -F 'Words::pack(' "$A" -- "$X" ":!$F/population.rs" ":!$F/table_store.rs" || true)"
git grep -q -E '\.pack\(' "$P" -- "$CS/frontier.rs"
git grep -q -E '\.lend\(' "$P" -- "$CS/frontier.rs"
git grep -q -E 'pub struct PackedTable\b' "$P" -- "$F/population.rs"
test -z "$(git grep -n -E 'dyn +(Table(Port|Read|Write|Fill)|ColumnRead)' "$A" -- "$X" || true)"
test "$(git grep -h -c -F 'unsafe {' "$A" -- "$X" | awk '{s+=$1} END {print s+0}')" = 2
# answers are tables
git grep -q -E 'tables: Box<\[AnswerTable\]>' "$A" -- "$F/answer/report.rs"
test -z "$(git grep -n -E 'pub rows: Box<\[Row\]>' "$A" -- "$F/answer/report.rs" || true)"
git grep -q -E '\.pack\(' "$A" -- "$F/answer/report.rs"
python3 - "$S" "$R" "$P" "$A" "$K" "$T" <<'PY'
import hashlib, json, os, re, statistics, subprocess, sys
from pathlib import Path
S, R = Path(sys.argv[1]), Path(sys.argv[2])
P_REV, A_REV, K_REV, T_REV = sys.argv[3:7]
C_REV = "d98af47df8637031d793c7ef54a67c4df391d2fa"
E, I, PL, SCR = R / "one-engine/runs", R / "redo-int/runs", R / "one-engine/runs/price-line", R / "one-engine/scripts"
L, T = "/workspaces/ryo-reference-images/2a207464c", "/workspaces/idiomatic-target/ryo-spike-table"
CPUS, BENCHES = "4,5,6,7,8,9", ("fastapi", "dagster")
t = S.read_text()
top = t.split("\n## ", 1)[0]
def one(pat):
    m = re.findall(pat, top, re.M)
    assert len(m) == 1, ("expected exactly one line before the first heading", pat, len(m))
    return m[0]
for h in ("Expected against actual", "Where the instructions and bytes went", "What was not exercised", "Findings for the sheets", "Forced changes", "Not checked"):
    assert f"\n## {h}\n" in t, ("missing section", h)
for i in ("variant_c_17", "lend_in_place", "lend_per_job", "stored_frontier", "stored_answers", "frontier_filter", "decode_in_job", "fill_layout"):
    one(rf'^NOT TESTED {i}: \S.*$')
one(r'^BRANCH: (claude/spike-table-port)$')
assert one(r'^CPUS (\S+)$') == CPUS
# the contract measured: api.txt's Packed, pack, lend, TableFill and the Writer bound, whitespace normalised
port = " ".join(subprocess.run(["git", "show", f"{P_REV}:crates/ryo/crates/executor/src/finish/table_port.rs"], check=True, capture_output=True, text=True).stdout.split())
for need in ("type Writer: TableWrite<Table = Self::Table> + TableFill;", "type Packed: TableRead + Send + Sync + 'static;",
             "fn pack(&mut self, table: &Self::Table) -> Self::Packed;", "fn lend(&mut self, packed: &Self::Packed) -> Self::Table;",
             "pub trait TableFill", "fn take(&mut self) -> Vec<CellWord>;", "fn column(&mut self, cells: Vec<CellWord>);",
             "type Reader<'t>: TableRead + Copy where Self: 't;", "fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;"):
    assert need in port, ("table_port.rs lacks", need)
# the programs: six distinct, each its commit
def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()
b139 = one(rf'^BASE: {L}/vec sha256 ([0-9a-f]{{64}})$')
assert b139 == "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d" == sha(f"{L}/vec")
shas = {b139}
for key, d, rev in (("SPIKE-C", "img-c", C_REV), ("SPIKE-P", "img-p", P_REV), ("SPIKE-A", "img-a", A_REV), ("COUNTER", "img-cnt", K_REV), ("COUNTER-139", "img-139cnt", T_REV)):
    s, r = one(rf'^{key}: {T}/{d}/vec sha256 ([0-9a-f]{{64}}) rev ([0-9a-f]{{40}})$')
    assert r == rev and sha(f"{T}/{d}/vec") == s and Path(T, d, "revision").read_text().strip() == rev, (key, "sha256 or revision differs")
    shas.add(s)
assert len(shas) == 6, "six different programs"
# the inputs, as variant C
for c in ("fastapi", "django", "pandas", "dagster"):
    root = one(rf'^INPUTS {c} root=(\S+)$')
    assert (I / f"g59latest63-{c}.root").read_text().strip() == root and root.startswith(f"{R}/corpora/"), (c, "input root")
    if c != "dagster":
        assert subprocess.run(["git", "-C", root, "status", "--porcelain"], check=True, capture_output=True, text=True).stdout == "", (c, "checkout not pristine")
        g = json.loads((E / f"fmx77-restore-{c}-gate.json").read_text())
        assert g["equal"] is True and g["archived_equal"] is True, (c, "build 139 not equal to the archived reference")
# findings on the gates
def gates(tag):
    for w in ("django", "pandas", "fastapi", "dagster", "cases"):
        g = json.loads((E / f"{tag}-{w}-gate.json").read_text())
        if not (g["equal"] is True and g["returncode"] == 0):
            return False
        if w in ("django", "pandas", "fastapi") and g["archived_equal"] is not True:
            return False
    return True
for tag in ("sc2-cnt", "sc2-139cnt"):
    assert gates(tag), (tag, "a counter build changed findings: its counts are invalid")
# Callgrind: three pinned passes per arm, A B B A A B, distinct pids, verified findings, the right program
adjudicated = (E / "dagster-ruff-adjudicated.findings.jsonl").read_bytes()
PLACE = {("old", 1): 1, ("entry", 1): 2, ("entry", 2): 3, ("old", 2): 4, ("old", 3): 5, ("entry", 3): 6}
def arm(tag, bench, name, images):
    totals, pids = [], []
    for n in (1, 2, 3):
        d = PL / tag / bench / name if n == 1 else PL / tag / bench / name / f"pass-{n}"
        assert (d / "cg.verified").exists(), (d, "not verified")
        assert (d / "cpus").read_text().strip() == CPUS, (d, "cpu set")
        assert (d / "order").read_text().strip() == f"{PLACE[(name, n)]} of 6: {name} pass {n}", (d, "order")
        with (d / "trace.cg").open(errors="replace") as fh:
            head = fh.read(8192).splitlines()
        assert f"{images}/vec " in next(l for l in head if l.startswith("cmd:")), (d, "program")
        if bench == "fastapi":
            assert not (d / "cg.unequal-findings").exists(), (d, "fastapi findings differ from the archive")
        else:
            assert (d / "cg.unequal-findings").read_bytes() == adjudicated, (d, "dagster findings differ from the adjudicated reference")
        totals.append(int(next(l for l in head if l.startswith("summary:")).split()[1]))
        pids.append(next(l for l in head if l.startswith("pid:")))
    return totals, pids
def pct(a, b):
    return (b - a) / a * 100
def same(stated, value):
    assert abs(float(stated) - round(value, 3)) < 0.0015, (stated, value)
counted = {}
for name, tag, img in (("C", "sc2-c", "img-c"), ("P", "sc2-p", "img-p")):
    for bench in BENCHES:
        old, po = arm(tag, bench, "old", L)
        new, pe = arm(tag, bench, "entry", f"{T}/{img}")
        assert len(set(po + pe)) == 6, (tag, bench, "six passes need six pids")
        assert [int(x) for x in one(rf'^PASSES {tag} {bench} old=(\d+),(\d+),(\d+) entry=(\d+),(\d+),(\d+)$')] == old + new, (tag, bench, "PASSES")
        mo, me = statistics.median(old), statistics.median(new)
        b, s, d, cr = one(rf'^COUNT {name} {bench} b139=(\d+) spike=(\d+) delta=([+-]\d+\.\d{{3}})% crates=(PASS|FAIL)$')
        assert (int(b), int(s)) == (mo, me), (tag, bench, "medians", mo, me)
        same(d, pct(mo, me))
        env = dict(os.environ, PRICE_BY_CRATE="1", MECH_PROJECT=bench, OUT_NAME=f"CRATE-SPLIT-{bench}.md")
        split = subprocess.run(["python3", "-B", str(SCR / "price-root-split.py"), tag], env=env, capture_output=True, text=True)
        assert split.returncode in (0, 1), (tag, bench, "price-root-split refused or failed", split.stdout[-1500:], split.stderr[-1500:])
        m = re.search(r'^TOTAL b139=(\d+) new=(\d+) ', split.stdout, re.M)
        assert m and (int(m[1]), int(m[2])) == (mo, me), (tag, bench, "split totals differ from the medians")
        assert cr == ("PASS" if split.returncode == 0 else "FAIL"), (tag, bench, "crates verdict")
        sb, ss = one(rf'^SPREAD {name} {bench} b139=(\d+\.\d{{3}})% spike=(\d+\.\d{{3}})%$')
        same(sb, (max(old) - min(old)) / min(old) * 100)
        same(ss, (max(new) - min(new)) / min(new) * 100)
        counted[(name, bench)] = float(d) <= 0.200 and split.returncode == 0
# peak: five paired repeats per arm, pinned, findings equal
peaked = {}
for name, tag in (("C", "sc2-c"), ("P", "sc2-p"), ("A", "sc2-a")):
    for bench in BENCHES:
        new, old = [], []
        for rep in range(5):
            for suffix, into in (("", new), ("-base", old)):
                g = json.loads((E / f"{tag}-{bench}-{rep}{suffix}.json").read_text())
                assert g["equal"] is True and g["returncode"] == 0 and g["affinity"] == list(range(4, 10)), (tag, bench, rep, suffix)
                into.append(g["peak_mib"])
        mo, mn = statistics.median(old), statistics.median(new)
        b, s, d = one(rf'^PEAK {name} {bench} b139=(\d+\.\d{{3}}) spike=(\d+\.\d{{3}}) delta=([+-]\d+\.\d{{3}})%$')
        assert abs(float(b) - mo) < 0.0006 and abs(float(s) - mn) < 0.0006, (tag, bench, "peak medians", mo, mn)
        same(d, pct(mo, mn))
        peaked[(name, bench)] = float(d) <= 0.500
# retained answer bytes and crossings, from the counter builds' own prints
def printed(tag, bench, key):
    g = json.loads((E / f"{tag}-{bench}-gate.json").read_text())
    lines = [l for l in g["diagnostics"].splitlines() if l.startswith(key + " ")]
    assert len(lines) == 1, (tag, bench, key, len(lines))
    return lines[0][len(key) + 1:], {k: int(v) for k, v in (kv.split("=") for kv in lines[0].split()[1:])}
held, crossed = {}, {}
for bench in BENCHES:
    _, k = printed("sc2-cnt", bench, "ANSWER_BYTES")
    _, b = printed("sc2-139cnt", bench, "ANSWER_BYTES")
    sb, ss, rows, answers, tables = (int(x) for x in one(rf'^ANSWER_BYTES {bench} b139=(\d+) spike=(\d+) rows=(\d+) answers=(\d+) tables=(\d+)$'))
    assert (sb, ss, tables) == (b["bytes"], k["bytes"], k["tables"]), (bench, "ANSWER_BYTES differs from the counter builds")
    assert rows == k["rows"] == b["rows"] and answers == k["answers"] == b["answers"], (bench, "the two counters saw different answers")
    held[bench] = ss <= sb
    text, c = printed("sc2-cnt", bench, "TABLE_PORT_CROSSED")
    assert one(rf'^CROSSED {bench} (.+)$') == text, (bench, "CROSSED differs from the count build")
    assert c["answer_rows"] == k["rows"], (bench, "answer_rows against ANSWER_BYTES rows")
    crossed[bench] = c
u1 = gates("sc2-c") and all(counted[("C", b)] for b in BENCHES)
u2 = gates("sc2-p") and all(counted[("P", b)] and peaked[("P", b)] for b in BENCHES) and crossed["dagster"]["pack"] > 0 and crossed["dagster"]["lend"] > 0
u3 = gates("sc2-a") and all(held[b] and peaked[("A", b)] for b in BENCHES) and crossed["dagster"]["answer_tables"] > 0
for name, ok in (("U1", u1), ("U2", u2), ("U3", u3)):
    assert one(rf'^RESULT {name}: (PASS|FAIL)$') == ("PASS" if ok else "FAIL"), (name, "RESULT does not follow from the measurements")
print("ACCEPTED", "U1", "PASS" if u1 else "FAIL", "U2", "PASS" if u2 else "FAIL", "U3", "PASS" if u3 else "FAIL")
PY
END ACCEPTANCE

Notes on the acceptance:
- It has no `!`-prefixed lines, because bash ignores errexit for an inverted command (spike-c.md, "Not checked"). Negative checks use `test -z "$(.. || true)"`.
- Its cost is unverified: about 24 trace parses in `price-root-split.py`, at about 10 seconds per trace measured by C's scope review on single passes, plus header reads.
  The estimate is about 5 to 8 minutes, inside 900 seconds. `price-malloc-calls.py` is not re-run, because MALLOC is not a RESULT bar.
- It writes `CRATE-SPLIT-<bench>.md` through `price-root-split.py`'s `OUT_NAME` and nothing else.

---

## Decisions for the PM

1. **Row 18's bar is build 139's own count, measured paired, and not the literal 58,324,039.** That figure is the Tastemaker full session at `a28abaab1`
   (engine/STATE.md:6219-6221), not dagster and not build 139, and no counter exists to reproduce it. **Recommend:** RESULT U3 judges K's bytes against T's
   (build 139 plus the same byte definition) on dagster and fastapi. spike-c2.md cites 58,324,039 only as history. The PM corrects "on dagster" in
   DECISIONS.md (items 5 and execute 5), the execute sheet (:828), the lint sheet (:441) and perf-gains row 18 after the spike, from its numbers.
2. **`lend` is priced in its copy form, and the in-place reads go through the store's packed piece.** The spike's `Store::Table` is the tip's owned table, so
   `lend -> Self::Table` cannot be in place without rewriting every kernel. **Recommend: accept.** If U2 passes, the copy form's price is an upper bound and
   the line holds. If it fails on the coordinator's re-numbering, the finding goes to the store sheet: `WorkerTable` holds packed columns, as its
   `WorkerColumn` over `Words` already plans. Either way it stays NOT TESTED [lend_in_place], and the build's gate prices the store's own choice.
3. **If U3 fails on bytes, stop and report; there is no variant.** This is the expected outcome when most (rule, file) answers hold fewer than about 5 rows (H4).
   **Recommend:** the PM reopens execute decision 5 with the measured bytes per table and per row. The two shapes are one answer table per rule per job, with
   the file as a column, or keeping the tip's packed rows under the store. The spike does not try either.

## Not checked

- That `price-root-split.py PRICE_BY_CRATE=1` accepts a tag whose dagster arms carry `UNEQUAL-ALLOWED` (build 139's dagster equals the adjudicated
  reference, not the archive). Its code checks CPU sets and pass counts only, so this is unverified.
- That `entry.rs:736`/`:766` is the only delivery path the `vec` image takes. The acceptance requires exactly one ANSWER_BYTES line per run, which fails
  loudly if not.
- That every `Row` of one layout has `layout.types.len()` words. The builder stops on a mismatch (2.3).
- That `price.py pairs` holds peak noise under 0.5% on dagster: never measured paired. The five repeats per arm are printed and judged by median.
- Whether the gate runs exercise the cache paths: they are expected to be 0 (`stored_pack` counted).
- The acceptance's run time (above).

## Scope review

Round 1 (ROUND=1). Checked against the brief, spike.md, spike-c.md, scope-table-spike-c.md and both earlier review JSONs, gate-repair.md, gate-nocopy.md, gate-paths.conf, the gate scripts (price-line-run.py, price.py, price-root-split.py, price-callgraph.py, build.sh, images.sh), crate-map-from-moves.tsv, and `claude/spike-table-port` at d98af47df8 / 98fd2fdee9 / 2a207464c (read only).

- S1 PASS: each of U1-U3 is named against an UNPROVEN contract line (api.txt `Packed`, spike-c.md's PM ruling, execute decision 5 and row 18). The cost is given (about 5.5 h, 228 min of dagster Callgrind = 6 x 19 min x 2, matching scope-table-spike-c.md:36), there is no smaller version, and overlap is resolved (the trunk is frozen, the gate scripts are not edited).
- S2 PASS: the Structure tree, the Interfaces block and the Logical flow (with primitives) are present and match the code. The concept table and the copy sweep match population.rs at d98af47df8 (:104, :158-197, :288, :341, :387-415, :572-675) and frontier.rs (:186, :214-258, :304-396, :437-480, :498-536). Every concept has a home on the flat throwaway, and each is cited to its target sheet.
- S3 PASS: the surface is given as signatures and the private items are named. `Store` is C's ZST (table_store.rs:13), so `store.prepare/write/pack` compile in principle, and `CellWord(pub u64)`, `RowNumber(pub u32)` and `Ty::Num` exist. Skipping `tm check` is argued (throwaway, nothing lands), as for C.
- S4 PASS: the six old packed types are deleted, `Words::pack` is routed through `pack`, `receive` through `lend`, and `Reported.rows` is replaced in place. No switch and no second path. The acceptance greps for leftovers.
- S5 PASS: the replace list (population.rs and table_store.rs) shortens today's list by frontier.rs, and the add list is report.rs alone. The census holds at C: 2 `Words::pack` calls outside the store, 4 `.cols` lines in frontier.rs, 2 `unsafe {`.
- S6 FAIL: the acceptance can give a wrong RESULT or force a ruling again. Fixes: (a) `price-root-split.py` defaults to `PRICE_CRATE_BY=files`, which gives each instruction a crate by build-139 file and line (crate-map-from-moves.tsv). P and C shift lines across crate boundaries inside split files: population.rs 36-370 is ryo_store and 374-673 is left behind; frontier.rs 10-185 is ryo_execute and 186-555 is ryo_cross_file; finish.rs is split every few lines, and C adds 2 lines there. table_store.rs and table_port.rs are not in the map at all. So the crate verdict can flip either way. Set `PRICE_CRATE_BY=names` in SPLIT and in the acceptance's `env` (this is line-independent, it is the mode nc117ab's noise was measured in, and it joins the executor's new crates into one group, gate-nocopy.md G1 step 3), or judge U1 and U2 on the total only and print the crates for information. State which in 2.7. (b) The counter grep runs only on `$A`, but `$P` is measured too (COUNT sc2-p, PEAK p). Run the same `test -z "$(git grep ... CROSSED|ANSWER_BYTES|ANSWER_COUNT|fn answer_bytes ...)"` on `$P`. (c) `peaked` and `counted` use the stated, rounded delta, and `same()` allows 0.0015 of slack, so a true +0.5014% peak passes as "+0.500". Judge from the computed value instead: `pct(mo, mn) <= 0.500` and `pct(mo, me) <= 0.200`. (d) `order` is written from the planned order, and a resumed run skips verified passes, so the file labels the order and does not prove it. Assert that the six `cg.verified` mtimes of each tag and bench strictly increase in PLACE order.
- S7 PASS: the compiler holds first (the `Send + Sync + 'static` bound, private fields), then the acceptance greps and per-commit allow-lists. The one reviewer-only boundary is argued. No Tastemaker asset is needed.
- S8 PASS: the criteria are met or argued by number, and 5 and 12-16 are n/a for a flat throwaway.
- S9 PASS: the commands exist as written. build.sh resolves the REV in GATE_REPO, which is a worktree of the same repository (d98af47df8 resolves there). The base is 2a207464c, and no file outside `crates` differs. price-line-run writes `cpus` = `4,5,6,7,8,9` and `order` = `<n> of 6: <arm> pass <p>` in A B B A A B, matching PLACE. The trace header holds `pid:`, `cmd:` and `summary:` (nc117ab). price.py writes `equal`, `archived_equal`, `affinity` and `peak_mib` to the named files, and pairs needs the gate first. `available_parallelism` under taskset 4-9 gives 6 workers, so `receive_blocks` runs on the gate. The compile notes are below.
- S10 PASS: spot-checked engine/STATE.md:6219-6221 (58,324,039 is the a28abaab1 full session, not dagster), gate-repair.md:435-452 (nc117ab 0.036% / 0.076%) and population.rs@d98af47df8:164/:572/:656. All hold. Also checked: api.txt:62 says "UNPROVEN until variant C prices `lend`", and dagster's adjudicated reference differs from the archive.

Notes for the builder (fix in the first commit, not failures):
1. `TableWrite::column(&[CellWord])` and `TableFill::column(Vec<CellWord>)` are both in scope on `Writer`, so `w.column(v)` is E0034. Call `TableFill::column(&mut w, v)`. This is call syntax, not a forced change. The same clash is in api.txt:82/:87, which is a finding for the sheets.
2. `ColumnNumber` is `ColumnIndex(pub u32)`, so write `ColumnNumber(c as u32)`.
3. `World::empty_block` starts at frontier.rs:284, not :281. `SharedFrontier::joined` (:240) also takes `local_blocks` (closed_workers.rs:269, :286), and both go.
4. price-line-run takes the request lock per pass, not per run. A COUNT sc2-p started during sc2-c interleaves with it pass by pass and does not queue behind it. The counts are unaffected and fix (d) still holds, but correct the text.
5. The GATE and PEAK records do not name the image they ran. Put each exact command line in spike-c2.md and list "ONE_PATH_IMAGES not provable from the records" under Not checked.
6. The ≤900 s budget is unverified: no dagster trace is on disk, and files mode parses each trace twice. Names mode parses once. Time one dagster SPLIT in step 6 and record it.
7. `Reported::skipped` (batch.rs:352 at 2a207464c) is one more producer. The compiler finds it.

VERDICT: FAIL

## Narrowed 29 Nov (owner: move, don't redesign)

Owner, 29 Nov: "i thought the entire point of this was to take what we already learned and just put it into a sensible architecture
that would allow us to continue iteating on perf". The mechanism audit (`contracts/mechanisms.md`, bead ryo-fmx3.1.13.23.4.136) reverts
the two redesigns this spike was to price, so the reviewer and the builder read this section first; where it and the sections above
differ, this section holds.

**What remains: U1 only (bead .121), certainly.** Variant C re-counted under the repaired gate: build 139's kept `vec` against img-c
(`d98af47df8`), three pinned passes per arm on CPUs 4-9 in the order A B B A A B, on fastapi and dagster, by the RESULT rule for U1 above
(median total at most +0.200%, `price-root-split.py` exits 0, img-c's five gates equal). Variant C is still the table contract's routing
after the audit (mechanisms.md M25, KEEP), and C already carries the one change the audit puts back: `column_into` at the keyed
antijoin (mechanisms.md M6; C's `owned_column_into` 119,471 on dagster, spike-c.md:38). So img-c is measured as built: no commit P, A, K or T.

**What is dropped, and why nothing is left to measure.**
- **U2 (bead .122), pack and lend on the hand-over: dropped.** Mechanisms M3 and M4 revert the hand-over to build 139's: `Tables::pack` is
  `World::carry` (once per file per crossing, in the worker), `lend` leaves the listing, and the coordinator's one re-numbering per block is
  `Tables::renumber`, build 139's `CarriedBlock::receive`. That is build 139's code moved behind the trait, not a new mechanism, so there is
  no `lend` to price and no img-p. Whether the move itself costs anything is the rebuild gate's G1-G3 (gate-nocopy.md), as for every other
  moved crate.
- **U3 (bead .124), answers as store tables: dropped.** Mechanism M1 reverts execute decision 5 to "packed answer rows as today, owned by
  store": `Tables::Answers` is build 139's `Reported.rows` (`Row { layout, words, place }`, finish/answer.rs:100-105). The retained answer
  bytes are build 139's by construction, so there is no img-a, img-cnt or img-139cnt and no paired ANSWER_BYTES counter. Row 18 holds at the
  rebuild gate's G2 (peak) with the rest.
- Section 2.3 (commit P), 2.4 and 2.5 (commits A, K, T), the PEAK runs of step 5 for p and a, the MECH groups `handover` and `packed` of
  step 6, the U2 and U3 scenarios and RESULT rules, and the six-sha256 validity line (now two programs: build 139 and img-c) are not run.

**The narrowed procedure.** Steps 0 and 1 as written (worktree, commit RV, BUILD c, GATE c, COUNT `sc2-c`), then step 6 for `sc2-c` only
(SPLIT and MALLOC per bench; MECH not needed), then step 7 with one RESULT line, U1. Time: COUNT `sc2-c` about 135 minutes serialized
(step 1's own estimate), SPLIT and MALLOC about 10 minutes; about 2.5 hours in all, against 5.5.

**Beads.** .121 stays open for U1. .122 and .124 have nothing left to measure after the audit; the PM closes them with this section as
the reason (not closed here). The later perf iterations the audit names (answers as store tables, `lend`, a frozen dictionary shared by
workers, binding once at load) are measured then, each against the rebuilt tree.
