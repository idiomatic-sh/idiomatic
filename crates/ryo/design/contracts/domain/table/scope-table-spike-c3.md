PROCEED
BEADS: ryo-fmx3.1.13.23.4.168

# Scope: table spike C3, the C2 arms re-run on the fixed table contract (C3-U1, C3-K2), plus C3-KIT (union, antijoin and select through an injected generic kernel collection, the kit entered and left at each kernel run, kit = AllOff)

This is a throwaway measurement on the local branch `claude/spike-table-c3` (at 2a207464c, worktree `/workspaces/ryo-spike-c3`). It is never pushed or
merged. Its product is `domain/table/spike-c3.md`: three RESULT lines, U1, K2 and KIT, which the acceptance recomputes from traces, gate files and heap
windows. Nobody rules on them. The code is deleted with the branch. The owner approved the run on 29 Nov ("Yeah do them").

Inputs read: the PM's launch message; `domain/table/{spike-c2.md, spike-c2-diagnosis.md, scope-table-spike-c2.md, api.txt, summary.md}`;
`domain/operators/{api.txt (lines 375-380, 455-513), sheet.md (PROFILING 29 Nov, landing-gate lines), brief.md (item 5)}`; `domain/measure/api.txt`
(lines 1-130); `gate-outcome.md` ("The rule", commands, the floors); `build/ports/gate-paths.conf`; the scripts `gate-window.py`, `gate-compare.py`,
`gate_rule.py`, `tip-pack.sh`, `build.sh`, `price-line-run.py` (locks), `wait-timing-window.sh`; `/workspaces/ryo-hooks/.claude/hooks/guard_shell.py`
(the cargo forms a builder may run); `/workspaces/idiomatic-internal/.claude/agents/review-criteria.md`. Code was read only, at 2a207464c (build 139),
d98af47df8 (C) and 2592428c08 (C2's K2).

**Facts the procedure rests on** (verified now unless marked):
1. **C3 starts from build 139, not from C2's branch.** `claude/spike-table-c3` is at 2a207464c. d98af47df8's tree is 2a207464c plus C's six files
   (`git diff --stat 2a207464c d98af47df8`: finish.rs, antijoin_kernel.rs, select_kernel.rs, table_port.rs, table_store.rs, view_cols.rs; 528+/122-).
   C2's K2 diff is `git diff c4c7d08a80 2592428c08` (4 files, 63+/21-), and c4c7d08a80's tree is C's. C2's images are gone
   (`/workspaces/idiomatic-target/ryo-spike-table` does not exist), so every arm is built again.
2. **The cause C3 removes** (spike-c2-diagnosis.md h4, h5, h8): each step prep built a `Shape` from names (`shape_of`, table_store.rs:65 at 2592428c08),
   `Store::prepare` turned every name back into a `String` through `fmt` and made two new `Rc`s (:146-149), the select prep held `tab_cols`, `base_cols`
   and `tab_width` beside `items` (select_kernel.rs:237-240), kernel 2 prepared an empty shape it never writes with (:453), and the antijoin prep held
   `all_cols` (antijoin_kernel.rs:25). That cost 2.40 M of fastapi's +2.34 M `core`, 4.85 M of its +5.16 M `alloc`, +165 k mallocs, and about 8 MB at
   dagster's peak.
3. **Build 139 shares the schema.** `Exec::schema` returns `R<Rc<Schema>>` (finish.rs:1348), `Schema { names: Names, tys: Tys }` (:1153), and the
   antijoin's empty table is `Table::with(sc.names.clone(), sc.tys.clone())` (antijoin_kernel.rs:66 at 2a207464c). So the spike's shared `Shape` is the
   step's `Rc<Schema>` itself: one reference count per prepare, the api.txt fix (table api.txt:67, :106, :107: "the columns sit behind one `Rc`").
4. **Peak is judged on the gate's floors, not on RSS.** gate-outcome.md "The rule": the judged peak is the heap observer's exact requested-heap high water,
   `heap1` and `heap10`, `median(new) <= median(b139) x (1 + NF)`, NF from the nf139 window. `gate-compare.py floors` prints, now: fastapi heap1 NF
   **0.00%**, heap10 **0.52%**; dagster heap1 **0.00%**, heap10 **0.19%**. nf139's six passes give heap1 251,689,449 B (fastapi) and 439,652,169 B
   (dagster) in every pass: the one-worker heap is exact to the byte, so heap1 fails on one added live byte at the high water.
5. **The gate's heap tool needs all four programs.** `gate-window.py` hashes `tm`, `vec`, `vec_ts` and `vec_rust` of each arm against its SHA256SUMS
   (gate-window.py:67-72), so every C3 image is built with `build.sh REV OUTDIR` and no program list (four programs; recent builds took 5-5.5 min for `tm`
   and 2.4-3.3 min for the three `vec`s, `/workspaces/idiomatic-target/{s2,sc}-images-new.log`). `GATE_WINDOW_ONLY` and `GATE_WINDOW_PARTS` narrow a
   window to fastapi and dagster, heap only (gate-window.py:23, :61-62). The ten-worker heap runs on `GATE_TEN_CPUS=0-9`, the one-worker on `GATE_ONE_CPU=4`
   (gate-paths.conf:30-31).
6. **Kernel preps live in an `Rc`** (`select_preps: Vec<Option<Rc<select_kernel::Prep>>>`, finish.rs:1230; antijoin :1232), so a prep's heap block is
   16 + `size_of::<Prep>()` bytes, rounded up to jemalloc's size class (16-byte steps to 128, 32-byte steps to 256). select's `Prep` is 160 B at build 139
   (diagnosis h8, exact): block 176, class 192, so a C3 select prep of at most 176 B stays in build 139's class. The antijoin `Prep` at build 139 is
   88 B by field count (two `usize`, three boxed slices, `Option<usize>`, one `Rc`; unverified until step 0 measures it): block 104, class 112, so at
   most 96 B stays in the class.
7. **The third kernel is union.** `Exec::body` dispatches union and antijoin before anything else and select after the counted check
   (finish.rs:1978-1999 at 2a207464c); operators' sheet names exactly these three as "dispatched before" `Exec::step` (sheet.md PROFILING 29 Nov,
   "Swappable parts"). The other 31 operators are `Exec::step`'s text match (:2041) and stay there.
8. **Fat LTO, one codegen unit** (`[profile.release]` lto = "fat", codegen-units = 1, Cargo.toml:294-296; the images build `--profile bench`, which
   inherits release, images.sh:40-43). A kit in the executor crate therefore inlines as `ryo_measure`'s would across crates in the product.
9. **Builder cargo forms** (guard_shell.py:404-442): `cargo check -p <crate> --target-dir /workspaces/idiomatic-check-target/<worktree>` is allowed in
   this worktree; images are built by `lane.sh build` (as in C2).

---

## 1. Should it happen

**What it gets the goal.**
- **U1 and K2:** C2 failed both by the acceptance (spike-c2.md:6-7): fastapi `core`/`alloc` OVER and peak. The diagnosis traced both to one per-prep
  copy that the contract's `prepare(&Shape)` forced, and the table listing has since been changed to the fix (api.txt:67, :106, :107; operators brief
  item 5). The fixed contract has never been measured. Every rebuilt crate that prepares a step depends on it (table, store, operators, execute).
- **KIT:** operators' landing gate requires the `Kernels::kernel` call that replaces `Exec::step`, with `operators.kernel.<word>` entered and left per
  step, at +0.2% or less with AllOff (operators sheet.md, "Landing-gate lines"; api.txt:377-378, :496-500; measure api.txt:23-46, :87). That costs
  something per kernel run and has never been priced. It is the first measurement of the profiling design (owner, 29 Nov: profiling is first-class).

**Step or detour.** A step: it measures the contract lines the rebuild implements, on the tip's own kernels. Nothing lands (criterion 10). Cost: about
90 changed lines for the fix, the 63 of K2 re-applied, about 170 new for KIT (estimates), and about 9.5 hours wall, almost all of it three serialized
Callgrind pairs (2.7). No smaller version gives each RESULT its own pinned pair and heap window against build 139.

**Planned and in-flight work.** The trunk stays frozen at build 139 and is only read. The table and operators sheets are being edited by another
session (`git status` in the evidence repository shows both modified); this spike reads them and writes only `spike-c3.md`. Its findings go to the PM
for those sheets. No gate script is edited.

---

## 2. The design

### 2.0 Behaviour (BDD), drafted first

A refactor on a throwaway branch: no user-visible behaviour changes. Each scenario maps to a tool that already exists; none is added.

```gherkin
# unchanged behaviour (refactor). Proved by price.py gate (five workloads byte-equal) and by every gate-window heap run's `answers`
Scenario: findings are unchanged for all three measured images
  Given img-u1, img-k2 and img-kit, each built by one-engine/scripts/build.sh from its commit
  When price.py gate runs django, pandas, fastapi, dagster and cases with ONE_PATH_IMAGES set to that image
  Then every workload is equal with return code 0, and django, pandas and fastapi are also archived_equal

# new measurement (U1, bead .168). Proved by price-line-run.py cg, price-root-split.py (names) and gate-window.py heap + gate_rule.verdict
Scenario: the fixed contract on C's paths costs no more than build 139
  Given build 139's kept images and img-u1 (C, with the prep fix)
  When three Callgrind passes per arm run pinned to CPUs 4-9 in the order A B B A A B on fastapi and dagster
  And a gate window, heap only, measures heap1 and heap10 on fastapi and dagster, three passes per arm
  Then the median total is at most +0.200% (unrounded) and price-root-split.py exits 0 on both benches
  And every heap cell's verdict on the nf139 floors is AT or BETTER
  Or RESULT U1 is FAIL

# new measurement (K2 on the fix)
Scenario: the store's lent key list on the fixed contract
  Given img-k2: img-u1 plus C2's K2 (column_into gone; the store builds, sorts, deduplicates and lends the probe's keys)
  When it is measured exactly as U1
  Then the same bars hold
  Or RESULT K2 is FAIL

# new measurement (KIT)
Scenario: three kernels through the injected generic collection, the kit entered and left per kernel run
  Given img-kit: img-k2 with union, antijoin and select dispatched through Kernels::kernel on KernelsService<AllOff>
  When it is measured exactly as U1
  Then the same bars hold
  Or RESULT KIT is FAIL

# validity, the reason no ruling is needed. Held by the acceptance
Scenario: the measurement is mechanical
  Then every Callgrind pass records CPUs 4,5,6,7,8,9, its A B B A A B place, a distinct pid and verified findings
  And each window record has the CPU sets harness 4-9, one 4, ten 0-9, parts heap, benches fastapi and dagster, and every answer equal
  And build 139 and the three images are four different programs, each its commit, none carrying a counter

Scenario: the branch is thrown away
  Then claude/spike-table-c3 has no remote branch and no upstream
```

### 2.1 Concepts and placement

The executor is a flat proof-of-concept crate, so placement is by file, as in C and C2. The targets are table's `Tables`/`Shape` (api.txt:62-109),
operators' `Kernels<S>`/`KernelsService<I>`/`KernelRun` (api.txt:377-380, :496-500) and measure's `Instruments`/`Kit`/`AllOff` (api.txt:23-46, :86-87).

| Concept | At C2 (2592428c08) | In C3 | Why |
|---|---|---|---|
| a step's shape | `Shape { pub columns: Vec<(ColumnName, CellKind)> }` (table_port.rs:19-22), built per prep from names by `shape_of` (table_store.rs:65) | `#[derive(Clone)] pub struct Shape { schema: Rc<Schema> }`, `From<Rc<Schema>>`, `pub(super) fn schema(&self) -> &Schema`; `shape_of` and `ColumnName` deleted | table api.txt:106-107 (SPIKE 29 Nov): the columns behind one `Rc`, the step's schema is the shape; fact 3 |
| the prepared shape | `Prepared { names: Names, tys: Tys }`, two new `Rc`s and a `String` per column (table_store.rs:30-33, :146-149) | `Prepared { shape: Shape }`; `prepare` is `Prepared { shape: shape.clone() }`; `write` takes `names`/`tys` clones from the shared schema (build 139's `Exec::empty_rows`, finish.rs:1952-1955) | table api.txt:67: "keeps a clone of the step's `Shape` (a reference count) and copies no column name" |
| select's column lists | `tab_cols`, `base_cols` boxed per prep beside `items` (select_kernel.rs:237-239) | none in the prep; kernel 1 fills the worker's pooled `Bufs::cols: Vec<ColumnNumber>` from `items` at each run (the view path through `v.map`, as build 139 reads it at run time, select_kernel.rs:1120-1123 at 2a207464c) | operators brief item 5: no parallel list beside `items`; a list per prep is a heap block live at heap1's high water (fact 4, 6) |
| a non-writing kernel's shape | kernel 2 prepares `Shape { columns: Vec::new() }` (select_kernel.rs:453) | `K::shape: Option<Prepared>`, `None` for kernel 2 | operators brief item 5: "a kernel that never writes holds no `Prepared`" |
| the antijoin's output columns | `all_cols: Box<[ColumnNumber]>` per prep (antijoin_kernel.rs:25, :61) | none in the prep; `over` borrows `every_column(width)`, a prefix of one static `[ColumnNumber; 1024]` in table_store.rs, `width` from `ex.schema(run, pr.left)` | the left's columns are 0..width (build 139's gather loops `l.cols`, antijoin_kernel.rs:224 at 2a207464c); a static prefix is no heap and no copy; the prep stays in build 139's size class (fact 6) |
| the keyed antijoin's keys | C2's K2 | unchanged K2 (`TablePort::keys`, `LentKeys`, `KEY_POOL`, `words_of`, `#[repr(transparent)]`) | scope-table-spike-c2.md 2.3, as measured; only the import line differs (`every_column` replaces `shape_of`) |
| the kernel collection | none: `Exec::body` calls `union_kernel::whole`, `antijoin_kernel::whole`, `self.select_entry` (finish.rs:1981-1982, :1996) | `finish/kernels.rs`: `trait Kernels`, `KernelsService<I>`, `KernelOp`, `KernelRun`; `Exec` holds `kernels: KernelsService<AllOff>`, handed in by `Exec::new(plan, kernels)` at its 7 call sites | operators api.txt:377-380, :496-500 (a kernel per step through a collection taken at `new`, generic over the kit); fact 7 |
| the kit | none | `finish/kit.rs`: `PointName`, `RowsIn`, `RowsOut`, `trait Tool`, `trait Instruments`, `Off`, `Kit<C, A, N, T, I, S, H, W, Q>`, `KitStart<..>`, `type AllOff` | measure api.txt:23-46, :86-87: nine slots, `enter` in tool order with the clock last, `leave` in reverse, every slot Off |

**Every existing copy, swept, with its disposition:**

| Concept | Copy | Disposition |
|---|---|---|
| a shape built from names | `shape_of` (table_store.rs:65 at C), its callers antijoin_kernel.rs:63, select_kernel.rs:447 | **deleted**; callers pass `Shape::from(<the step's Rc<Schema>>)` |
| | `Store::prepare`'s `to_string` and two `Rc::new` (:146-149) | **replaced** by the clone |
| | `Exec::empty`/`empty_rows`/`empty_rc` (finish.rs:1940-1955) | not routed: build 139's own empty tables, already shared; unchanged |
| | `Lazy { names: sc.names.clone(), tys: sc.tys.clone() }` (finish.rs:1968) | not this concept (a closure's view, no table write); unchanged |
| a prep's column lists | `tab_cols`, `base_cols` (select), `all_cols` (antijoin) | **deleted** (per-run pooled fill; static prefix) |
| | `join_cols: (Vec<usize>, Vec<usize>)` in `Bufs` (select_kernel.rs:313) and its local `tab_cols` (:878-959) | not this concept: kernel 2's join columns, pooled per worker since build 139; unchanged |
| | antijoin `lk`, `rk: Box<[usize]>` | the items themselves, held once; read as `ColumnNumber(lk[k] as u32)` at the call (C's form); unchanged |
| a kernel dispatch | `body`'s three calls (finish.rs:1981-1982, :1996) | **routed** through `Kernels::kernel` (KIT) |
| | `Exec::step`'s 31 arms (finish.rs:2041-) | not routed: "one more kernel" is the PM's bound; listed as NOT TESTED `kernels_rest` |
| | `VEC_OLD_UNION`/`VEC_OLD_ANTIJOIN`/`VEC_OLD_SELECT` switches | unchanged (build 139's; the target drops them, operators brief item 8) |
| a timing point | `step_clock()` around `lazy` (finish.rs:1962-1970), `Stats` | not this concept: build 139's clocks, unchanged; the kit adds no clock |

### 2.2 Structure (spike branch only; the executor is flat, no nu-hex layer; marks are against 2a207464c, commit in brackets)

```
crates/ryo/crates/executor/src/
├── finish.rs                      ~ [C] C's 2 lines; [KIT] + pub mod kernels; + pub mod kit; Exec + kernels: KernelsService<AllOff>;
│                                    Exec::new(plan, kernels); body: let k = self.kernels.clone(); three k.kernel(KernelOp::.., ..) calls
├── finish/
│   ├── table_port.rs              + [C] the contract; [FIX] Shape = { schema: Rc<Schema> }, From<Rc<Schema>>, pub(super) schema();
│   │                                - ColumnName; [K2] - TableRead::column_into, + TablePort::Keys<'s>, + TablePort::keys
│   ├── table_store.rs             + [C] the store; [FIX] Prepared { shape: Shape }, prepare clones, write from the shared schema, - shape_of,
│   │                                + EVERY: [ColumnNumber; 1024], + every_column; [K2] + LentKeys, KEY_POOL, keys, words_of; - column_into x2
│   ├── antijoin_kernel.rs         ~ [C]; [FIX] - all_cols, prepare(&Shape::from(sc)), over computes columns, gather(.., columns),
│   │                                + size assert <= 96; [K2] keyed read: 2 lines + import
│   ├── select_kernel.rs           ~ [C]; [FIX] K: - tab_cols, - base_cols, shape: Option<Prepared>; Bufs + cols; ksel_one(.., cols);
│   │                                + size assert <= 176
│   ├── view_cols.rs               ~ [C] only
│   ├── kernels.rs                 + [KIT] Kernels, KernelsService<I>, KernelOp, KernelRun, From<KernelOp> for PointName, ZST assert
│   ├── kit.rs                     + [KIT] PointName, RowsIn, RowsOut, Tool, Instruments, Off, Kit<9 slots>, KitStart, AllOff
│   └── session.rs                 ~ [KIT] one Exec::new call
├── check_session.rs               ~ [KIT] two Exec::new calls (:673, :990)
└── check_session/
    ├── frontier.rs                ~ [KIT] one Exec::new call (:294)
    └── replay/
        ├── batch.rs               ~ [KIT] two Exec::new calls (:172, :783)
        └── closed_workers.rs      ~ [KIT] one Exec::new call (:273)
crates/ryo/crates/language/src/domain/facts/
└── types.rs                       ~ [K2] + #[repr(transparent)] on CellWord
```
Commits, in order, each on the last: **C** (`git diff 2a207464c d98af47df8 | git apply`, then commit; proof `git diff d98af47df8 HEAD` is empty), **FIX**
(img-u1 is built from it), **K2** (img-k2), **KIT** (img-kit, HEAD). Evidence repository: `+ domain/table/spike-c3.md`. The tools write
`one-engine/runs/price-line/sc3-{u1,k2,kit}/`, `one-engine/runs/sc3-{u1,k2,kit}-<w>-gate.json` and `tm-int/runs/gate/sc3h-{u1,k2,kit}[-r2]/`.

### 2.3 Interfaces and contracts

```rust
// finish/table_port.rs at FIX (C's listing otherwise unchanged; K2 then applies C2's 2.3 to it)
use super::Schema;
use std::rc::Rc;
/// A step's columns: the step's own schema, shared; a clone is a reference count (table api.txt:106-107).
#[derive(Clone)]
pub struct Shape { schema: Rc<Schema> }                       // private field
impl From<Rc<Schema>> for Shape { fn from(schema: Rc<Schema>) -> Self; }
impl Shape { pub(super) fn schema(&self) -> &Schema; }        // the store's read; no other caller
// - pub struct ColumnName(pub Box<str>);                      deleted (no shape is built from names)
pub trait TablePort { /* C's, unchanged: */ fn prepare(&mut self, shape: &Shape) -> Self::Prepared; /* .. */ }

// finish/table_store.rs at FIX
pub struct Prepared { shape: Shape }                          // private field; one Rc, no names copied
// prepare: `Prepared { shape: shape.clone() }`
// write:   `let s = shape.shape.schema(); Writer { table: Table::with_rows(s.names.clone(), s.tys.clone(), room.0) }`
static EVERY: [ColumnNumber; 1024];                           // private; ColumnNumber(0) ..= ColumnNumber(1023), built by a const loop
/// The first `width` column numbers, borrowed: a gather of every column builds no list.
pub fn every_column(width: usize) -> &'static [ColumnNumber]; // `&EVERY[..width]`
// - pub fn shape_of(names: &[String], tys: &[Ty]) -> Shape;   deleted

// finish/antijoin_kernel.rs at FIX: build 139's fields, plus C's one shape
pub struct Prep { left, right, lk, rk, rfile, view_key, empty /* build 139's */, pub shape: Prepared }   // - all_cols
const _: () = assert!(std::mem::size_of::<Prep>() <= 96, "the antijoin prep stays in build 139's jemalloc class (Rc block <= 112)");
pub fn gather<S: TablePort<Table = Table, Prepared = Prepared>>(store: &mut S, pr: &Prep, l: &Rc<Table>, keep: &[u32], columns: &[ColumnNumber]) -> Rc<Table>;
// over(): first line `let columns = every_column(ex.schema(run, pr.left)?.names.len());`, passed to its four gather calls
// imports at FIX: `use super::table_store::{Prepared, Store, every_column, rows_of};` (C's line with `shape_of` replaced; K2's pin
// in the acceptance depends on this exact text) and `Shape` added to the table_port import; prep(): `let shape = store.prepare(&Shape::from(sc));`

// finish/select_kernel.rs at FIX
pub struct K { /* build 139's fields */ pub shape: Option<Prepared>, pub tab_width: usize }  // - tab_cols, - base_cols
const _: () = assert!(std::mem::size_of::<Prep>() <= 176, "the select prep stays in build 139's jemalloc class (Rc block <= 192)");
pub struct Bufs { /* C's fields */ pub cols: Vec<ColumnNumber> }   // cleared at each use; dropped in give_bufs above 1 << 16, as `sel`
pub fn ksel_one(&mut self, run: &mut Run, f: &File<'_>, node: usize, kp: &K, srcs: &[Src], sel: &[u32], all_used: bool,
                cols: &mut Vec<ColumnNumber>) -> R<Table>;   // the call site passes `&mut b.cols`

// finish/kit.rs at KIT (measure api.txt's shape, with one slot trait for the nine tools; no #[inline])
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub struct PointName(pub &'static str);
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct RowsIn(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct RowsOut(pub u64);
pub trait Tool: Clone + Send + Sync { type Start; fn enter(&self, point: PointName) -> Self::Start; fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut); }
pub trait Instruments: Clone + Send + Sync { type Start; fn enter(&self, point: PointName) -> Self::Start; fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut); }
#[derive(Clone, Copy, Debug, Default)] pub struct Off;          // impl Tool: Start = (), both bodies empty
#[derive(Clone, Copy, Debug, Default)] pub struct Kit<C, A, N, T, I, S, H, W, Q> { clock: C, allocations: A, counts: N, trace: T,
    instructions: I, samples: S, heap: H, hardware: W, run_counters: Q }                     // private fields
pub struct KitStart<C: Tool, A: Tool, N: Tool, T: Tool, I: Tool, S: Tool, H: Tool, W: Tool, Q: Tool>(C::Start, A::Start, N::Start,
    T::Start, I::Start, S::Start, H::Start, W::Start, Q::Start);                               // private fields
impl<C: Tool, A: Tool, N: Tool, T: Tool, I: Tool, S: Tool, H: Tool, W: Tool, Q: Tool> Instruments for Kit<C, A, N, T, I, S, H, W, Q>;
    // enter: hardware, samples, instructions, heap, trace, counts, allocations, run_counters, then clock last; leave in reverse
pub type AllOff = Kit<Off, Off, Off, Off, Off, Off, Off, Off, Off>;

// finish/kernels.rs at KIT
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum KernelOp { Union, Antijoin, Select }
impl From<KernelOp> for PointName;      // "operators.kernel.union" | "operators.kernel.antijoin" | "operators.kernel.select"
pub struct KernelRun<'r, 'f, 'p> { pub ex: &'r mut Exec<'p>, pub f: &'r mut File<'f>, pub run: &'r mut Run, pub p: &'r mut dyn Provider, pub node: usize }
pub trait Kernels: Clone { fn kernel(&self, op: KernelOp, run: &mut KernelRun<'_, '_, '_>) -> R<Rc<Table>>; }
#[derive(Clone, Copy, Debug)] pub struct KernelsService<I> { kit: I }                       // private field
impl<I: Instruments> KernelsService<I> { pub fn new(kit: I) -> Self; }
impl<I: Instruments> Kernels for KernelsService<I>;
const _: () = assert!(std::mem::size_of::<KernelsService<AllOff>>() == 0);
// kernel(): `let start = self.kit.enter(PointName::from(op));`
//           `let out = match op { Union => union_kernel::whole(run.ex, run.f, run.run, run.p, run.node),
//                                 Antijoin => antijoin_kernel::whole(..same..), Select => run.ex.select_entry(run.f, run.run, run.p, run.node) };`
//           `let rows = match &out { Ok(t) => Store.read(&**t).rows().0 as u64, Err(_) => 0 };`
//           `self.kit.leave(start, RowsIn(0), RowsOut(rows)); out`

// finish.rs at KIT
pub struct Exec<'p> { /* build 139's fields */ pub kernels: KernelsService<AllOff> }    // zero-sized
impl<'p> Exec<'p> { pub fn new(plan: &'p Plan, kernels: KernelsService<AllOff>) -> Self; }
// each of the 7 callers: `Exec::new(<plan>, KernelsService::new(AllOff::default()))`
```
**Never added:** a `dyn Kernels`, `dyn Instruments` or `dyn Tool`; a kit built inside `Exec::new` or a kernel; a point inside a per-row loop; a second
dispatch path for the three kernels; a column list in any prep; a `Shape` built from names; a `String` or `Rc::new` in `prepare`.

**Why the field is concrete.** `Exec` is named 69 times in the executor, 18 of them `impl` blocks (`grep -rnE 'Exec<'`, `'impl(<[^>]*>)? *Exec<'`); making it
generic over `K: Kernels` changes them all for no difference in the binary. Under monomorphisation the generic `KernelsService<I>` with `I = AllOff` compiles to the same code as the target's
`K: Kernels<S>` resolved at the edge (fact 8). The collection is still injected (handed to `Exec::new`), and the trait call is still static.

### 2.4 Logical flow and primitives

1. `Exec::body` (the run's driver; operators' `RunService` in the target) reaches a union, antijoin or select step. At KIT it clones its zero-sized
   collection and builds a `KernelRun` (a value of handles) on the stack.
2. `KernelsService::kernel` (the collection, a use case of operators') enters the kit (`AllOff`: nine `Off` slots, a port with no adapter behind it)
   at `operators.kernel.<word>`.
3. It calls the kernel (an application service in the flat executor; an operator item in the target), unchanged from C/K2.
4. A writing kernel uses its prep's `Prepared` (a value: the step's shared `Shape`, made once per step at prep by `TablePort::prepare`, adapter
   `Store`) to open a writer, and gathers through a column list it borrows (`Bufs::cols`, a pooled collection, or `every_column`, a static prefix).
5. The keyed antijoin takes the store's lent keys (K2, unchanged).
6. The collection leaves the kit with `RowsIn(0)` and the output's `rows()`, and returns the shared table.

### 2.5 The one path

- `shape_of`, `ColumnName`, `tab_cols`, `base_cols` and `all_cols` are deleted; no second way to make a `Prepared` remains (criteria 2, 6).
- At KIT the three kernels are reached only through `Kernels::kernel`; `body` keeps no direct call (the acceptance greps for one).
- The builder **must not**: hold a column list in a prep under another name; copy names in `prepare`; prepare a shape for kernel 2; read a table's
  `names` or `cols` outside table_store.rs to get a width; add `#[inline]` to the kit (the target's `ryo_measure` promises none); change any kernel
  body beyond 2.3. If the compiler forces anything beyond 2.3 (a size assert failing included), **stop**, record the exact line and the reason under
  "Forced changes", and ask the PM for a re-scope.

### 2.6 Isolation test and census

- **Replacing the store behind the seam:** `prepare` shrinks to a clone and `write` reads the shared schema; a new store implements the same methods
  as at C2 (equal length). `shape_of` leaves the store's file.
- **Adding the next kernel to the collection** (another operator through `Kernels`): `kernels.rs` (one `KernelOp` variant, one match arm, one point
  name) and its dispatch line in `finish.rs`. Before KIT the same change was one line in `body`, so the add list grows by one file; that is the
  collection the target has (operators api.txt:496-500), and this spike prices it.
- **Swapping the kit:** one type argument at the 7 `Exec::new` sites (the target: one at the edge).
- **Census** (informational; nothing ratchets on a throwaway branch): `shape_of` 3 lines to 0; per-prep column lists 3 to 0; `column_into` 4 to 0 (K2);
  `unsafe {` in the executor 2 (C, FIX) then 3 (K2, KIT; the PM accepted `words_of` in C2's decision 1); direct kernel calls in `body` 3 to 0 (KIT).

### 2.7 Measurement: tools, rules and validity

The tools are the gate's, and none is edited:
- **Builds:** `build.sh REV OUTDIR` (all four programs, fact 5), which proves the sources are REV before and after cargo.
- **Callgrind:** `price-line-run.py REV IMAGES cg fastapi dagster`, pinned to 4-9, 3 passes per arm in A B B A A B order against build 139's kept images.
  It takes the request lock per pass, so the three COUNTs interleave pass by pass; each tag keeps its own order, and the mtime check holds per tag.
- **Findings:** `price.py gate` under `taskset -c 4-9`, five workloads.
- **Peak:** `gate-window.py sc3h-<arm>` narrowed by `GATE_WINDOW_ONLY="fastapi dagster" GATE_WINDOW_PARTS=heap`, arms `b139` (build 139's images)
  and `new` (the arm's image), three passes each in A B B A A B order, every run's answer checked, judged by `gate_rule.verdict` on the nf139 floors
  (fact 4). `gate-compare.py` is not used to judge, because it requires every cell of the bar table; the acceptance calls `gate_rule` itself on the four
  heap cells. gate-window.py's docstring says a narrowed window is "a probe; never a gate": this is a probe judged on the gate's floors, which is what
  the PM asked for.
- **Crate verdict:** names mode with the crate map frozen, as C2 (scope-table-spike-c2.md 2.7): `crate-map-from-moves.tsv` copied to
  `one-engine/runs/price-line/sc3-crate-map.tsv` before the first SPLIT, its sha256 in spike-c3.md.

**RESULT rules** (all arithmetic on unrounded values; printed figures are checked against them and never decide). For arm A in {U1, K2, KIT}, PASS iff on
fastapi and on dagster: `pct(median old, median entry) <= 0.200` for tag `sc3-<a>`; `price-root-split.py` (names) exits 0; the image's five gates are
equal; and the four heap cells of the judged window `sc3h-<a>` (or `sc3h-<a>-r2`) each have verdict AT or BETTER. A NO-VERDICT (build 139's window
spread over twice its nf139 spread) re-runs the window once under `-r2`; a second NO-VERDICT is a FAIL. MALLOC (`price-malloc-calls.py`), KIT against
K2 and K2 against U1 (differences of entry medians on the same CPU set), and peak RSS are printed for information only.

**Validity**, asserted by the acceptance, never ruled:
- every Callgrind pass: `cpus` = `4,5,6,7,8,9`, its PLACE in `order`, `cg.verified`, the image on `cmd:`; six distinct pids and strictly rising
  `cg.verified` mtimes per tag and bench; each image's `revision` older than its tag's first pass;
- fastapi has no `cg.unequal-findings`; every dagster pass's is byte-equal to `runs/dagster-ruff-adjudicated.findings.jsonl`;
- every window record: CPU sets `{harness 4-9, one 4, ten 0-9}`, `parts == ["heap"]`, `only == ["fastapi", "dagster"]`, no error, every answer equal,
  `images`/`revision` the arm's, the new arm's `vec` sha256 the image's;
- four distinct program sha256s (build 139, img-u1, img-k2, img-kit), each `revision` its commit; no counter in any measured tree;
- the GATE and HEAP command lines printed in spike-c3.md and asserted to name their image and revision, because the gate records do not.

**The acceptance's time budget.** 6 names-mode SPLITs at about 4 s each (spike-c2.md:110: 4.0 s dagster, 3.8 s fastapi), 3 window loads and about
40 small JSON reads: about 40 s against 900 s.

### 2.8 Cases and the planted-bug table

Spike mode: planted bugs are computed, or held by the compiler and greps.

| Behaviour | Planted bug | What catches it |
|---|---|---|
| the shape is shared | `prepare` copying names (`to_string`) or building `Rc::new` lists | grep at U1: no `to_string()` in the four files; `Prepared { shape: shape.clone() }` present |
| no shape built from names | `shape_of` kept or reintroduced | grep: no `shape_of` at U1; `ColumnName` gone |
| no parallel column list in a prep | `tab_cols`/`base_cols`/`all_cols` kept, or a `Box<[ColumnNumber]>` field under a new name | greps (`kp.tab_cols`, `pub tab_cols`, `all_cols`, `Box<[ColumnNumber]>`); the size asserts (a new 16-byte field breaks <= 176 / <= 96 at compile time) |
| a prep stays in build 139's heap class | a field added to `K` or the antijoin `Prep` | the compiler (the two `const` asserts); PREP-SIZE lines for b139 and c3 checked against the bounds |
| kernel 2 holds no `Prepared` | `shape: Prepared` with an empty shape for kernel 2 | grep: `pub shape: Option<Prepared>,` |
| the gather list is pooled | a `Vec<ColumnNumber>` collected per run | grep: `pub cols: Vec<ColumnNumber>,` in `Bufs`; reviewers for the call (the acceptance does not parse the body) |
| K2 as C2 measured it | a K2 that copies keys in the kernel or drops sort/dedup | C2's checks, re-based on U1: the kernel diff is exactly three added lines; `list.sort_unstable();`, `list.dedup();`; `from_raw_parts` 1 to 2; `unsafe {` 3 |
| the three kernels go through the collection | `body` still calling a kernel directly | grep: three `k.kernel(KernelOp::` calls; no `return union_kernel::whole(self` / `antijoin_kernel::whole(self` / `self.select_entry(f, run, p, node)` in finish.rs |
| the kit is entered and left once per kernel run | a missing `leave`, or a point per row | grep: exactly one `self.kit.enter(` and one `self.kit.leave(` in kernels.rs |
| the collection is injected | a kit built inside `Exec::new` | grep: `KernelsService::new(AllOff::default())` exactly 7 times (the 7 callers) |
| AllOff costs no space | a slot holding state | the compiler (`size_of::<KernelsService<AllOff>>() == 0`) |
| static dispatch | a `dyn` collection or kit | grep: no `dyn Kernels`/`dyn Instruments`/`dyn Tool` |
| findings unchanged | any of the above changing behaviour | five gates byte-equal per image; every window answer equal |
| a heap verdict on a rounding edge | a printed `+0.000%` hiding one byte | verdict from `gate_rule.verdict` on raw bytes; HEAP lines checked against it |
| the program is its commit | a stale or copied image | four sha256s, `revision` = commit, image older than its first pass, window `sha256.vec` = image |
| a pass is a real run, in order | a copied trace, or a resumed run out of order | distinct pids; rising `cg.verified` mtimes in PLACE order |
| not observable at the seam | which image a GATE record ran | the command lines recorded and asserted; "not provable from the record" under Not checked |

### 2.9 Enforcement

| Boundary | What holds it |
|---|---|
| no shape from names; no column list in a prep; preps within build 139's class | the compiler: `shape_of`/`ColumnName` deleted, private `Shape`/`Prepared` fields, the two `const` size asserts; then the acceptance greps |
| kernel 2 holds no `Prepared` | the type (`Option<Prepared>`), then a grep |
| the kit is zero-sized and static | the compiler (`const` assert, generic `I: Instruments`), then the `dyn` grep |
| the three kernels go through one collection | the acceptance greps (a throwaway; the target holds it with operators' `static-domain-interfaces` and the profiling checks, `checks/profiling.py`) |
| measured trees carry no counter; each commit touches only its files | the acceptance (greps, per-commit file allow-lists) |

No Tastemaker asset is needed (nothing lands). `tm check` does not apply: no port or use case is added to a real crate.

### 2.10 Smallest version

FIX changes four files: about 25 lines in select_kernel.rs, 15 in antijoin_kernel.rs, 20 in table_store.rs, 12 in table_port.rs. K2 is C2's 63+/21-.
KIT adds kernels.rs (about 60 lines) and kit.rs (about 90), and changes finish.rs (about 12) and the 7 call sites. No new script, test or dependency
(criteria 18, 19).

---

## 3. The build plan

**Boundaries.** The builder may touch only: the worktree `/workspaces/ryo-spike-c3` (the files of 2.2, in the commits of 2.2), the image folders
`$T/img-{u1,k2,kit}` and `$T/target`, the command files `$T/command-*.txt`, the tools' own outputs (2.2), and `domain/table/spike-c3.md`. It may not
edit any sheet (findings go into spike-c3.md), any gate script or `gate-paths.conf`, build 139's images, the nf139 records, or any other worktree; it
may not push, open a PR, delete anything (the PM removes `$T`, the worktree and the branch by exact path), or run cargo outside the guard's forms.

**Fixed values:**
```
B=/workspaces/ryo-poc-evidence/next/build   W=/workspaces/ryo-spike-c3   T=/workspaces/idiomatic-target/ryo-spike-c3
REF=/workspaces/ryo-reference-images/2a207464c   REFREV=2a207464cebad3f30235abc5c9276de4bc6a1e9e
PACK: TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff
MAP:  PRICE_CRATE_MAP=$B/one-engine/runs/price-line/sc3-crate-map.tsv
```
**Commands** (ARM `u1|k2|kit`; REV the full id of FIX, K2 or KIT). Each GATE and HEAP line is written to `$T/command-<gate|heap>-<arm>.txt` exactly as
run (paths expanded) and run with `bash <file>` (C2's lesson: zsh did not word-split the recorded line, spike-c2.md:160-161):
- **SIZE** (step 0 and step 2): a scratch edit, never committed, adding `const _: [(); 0] = [(); std::mem::size_of::<Prep>()];` to antijoin_kernel.rs and
  select_kernel.rs, then `cargo check -p idiomatic-sh-ryo-executor --offline --target-dir /workspaces/idiomatic-check-target/ryo-spike-c3`; each E0308
  ("found one with a size of N") gives N; then `git checkout -- <the two files>`.
- **BUILD**: `bash $B/ports/wait-timing-window.sh spike-c3 && IMAGES_TARGET=$T/target bash $B/codex/lane.sh build bash $B/one-engine/scripts/build.sh REV $T/img-ARM`
- **GATE**: `bash $B/ports/wait-timing-window.sh spike-c3 && flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env <PACK> ONE_PATH_IMAGES=$T/img-ARM taskset -c 4-9 python3 -IB $B/one-engine/scripts/price.py gate sc3-ARM django pandas fastapi dagster cases`
- **COUNT**: `bash $B/ports/wait-timing-window.sh spike-c3 && env <PACK> PRICE_COMPARE_TAG=sc3-ARM PRICE_ALLOW_UNEQUAL=1 nice -n 10 python3 -B $B/one-engine/scripts/price-line-run.py REV $T/img-ARM cg fastapi dagster`
- **HEAP** (after all three COUNTs): `bash $B/ports/wait-timing-window.sh spike-c3 && flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock env GATE_WINDOW_ONLY="fastapi dagster" GATE_WINDOW_PARTS=heap taskset -c 4-9 python3 -IB $B/tm-int/scripts/gate-window.py sc3h-ARM b139=$REF@$REFREV new=$T/img-ARM@REV`
  (a NO-VERDICT on any of the four cells: once more as `sc3h-ARM-r2`)
- **SPLIT**: `env <MAP> PRICE_BY_CRATE=1 PRICE_CRATE_BY=names MECH_PROJECT=BENCH OUT_NAME=CRATE-SPLIT-BENCH.md python3 -B $B/one-engine/scripts/price-root-split.py sc3-ARM`
- **MALLOC** (informational): `python3 -B $B/one-engine/scripts/price-malloc-calls.py sc3-ARM BENCH`

**Order, proofs and times:**
0. `df -h /workspaces` (446 GB free when scoped; stop below 50 GB). Check the inputs as C2 did: the four `g59latest63-<c>.root` files, the three restored
   checkouts with an empty porcelain, `runs/fmx77-restore-{django,pandas,fastapi}-gate.json` equal and archived_equal, and
   `python3 -IB $B/tm-int/scripts/gate-compare.py floors` printing the four heap floors of fact 4. SIZE at 2a207464c: record `PREP-SIZE b139 select <N>`
   and `PREP-SIZE b139 antijoin <N>`. If either exceeds its bound (176, 96), stop: fact 6 is wrong and the asserts need a re-scope.
1. **Commit C.** Proof: `git diff d98af47df8 HEAD` is empty.
2. **Commit FIX** (2.3). Proof: the package check of SIZE passes without the scratch edit (asserts hold); then SIZE gives `PREP-SIZE c3 ..`. BUILD u1,
   GATE u1, start COUNT u1 (about 135 min: 6 x 19 min dagster, 6 x 3.5 min fastapi, scope-table-spike-c.md:36).
3. **Commit K2:** `git diff c4c7d08a80 2592428c08 | git apply -3`; the one expected conflict is antijoin_kernel.rs's table_store import, resolved to
   `use super::table_store::{Prepared, Store, every_column, rows_of, words_of};`. Proof: the package check passes; the K2 checks of the acceptance pass
   on this commit. BUILD k2 (after BUILD u1 prints IMAGES-DONE), GATE k2, COUNT k2.
4. **Commit KIT** (2.3). Proof: the package check passes; the KIT greps pass. BUILD kit, GATE kit, COUNT kit.
5. After all three COUNTs: HEAP u1, k2, kit in turn (about 10-15 min each, unverified: two benches, heap only, six arm-passes). Then copy the map (2.7),
   SPLIT and MALLOC per tag and bench.
6. **Write spike-c3.md**, run the acceptance from `$W`, report `df -h /workspaces`. Leave `$T`.

Total, serialized: three COUNTs about 6.75 h (they interleave under the request lock, so they run back to back in effect), builds about 30 min,
gates about 30 min, heap windows about 45 min, SPLITs 5 min: about 8.5-9.5 hours. **Proofs only the integrator can run:** none.

**Expected against actual** (guesses unless cited):

| # | What | Expected |
|---|---|---|
| H1 | U1 against build 139, median total | fastapi about -0.30% (C2's C -0.159% plus the diagnosis's 0.15% per-prep cost, inference); dagster -0.25 to -0.40% |
| H2 | U1 crates (names) | PASS on both: fastapi `core` and `alloc` back inside +0.2% (2.40 M of `core`'s +2.34 M and 4.85 M of `alloc`'s +5.16 M were the preps) |
| H3 | U1 heap10 | AT on both (inside 0.52% / 0.19%) |
| H4 | U1 heap1 (floor 0 bytes) | uncertain. The preps add no block and stay in their classes, but C's store keeps its own dedup scratch (`DEDUP.idx`, `DEDUP.kept`, up to 64 k entries each, where build 139 reused `Bufs.left`/`right`), which can be live at the high water: up to about 512 KB, +0.12% of dagster's 439.7 MB. A FAIL by less than that is likely this, not the preps (inference) |
| H5 | K2 against build 139 | as H1, about 0.1 points lower on dagster (C2: K2 -0.1035% against C) |
| H6 | K2 heap1 | as H4, plus `KEY_POOL`'s retained spares (up to 64 k x 8 B each) |
| H7 | KIT against K2 (entry medians) | +0.00 to +0.05%: `AllOff`, the `KernelRun` and the match inline into `body` under fat LTO; the `rows()` read and the clone are dead code |
| H8 | KIT heap | as K2 (the collection is zero-sized) |

**spike-c3.md, the required lines**, before the first `## ` heading (the title line first, as spike-c2.md:1):
```
NOT TESTED variant_c_17: the 17 ids of spike-c.md, places unchanged (native_get .. distinct_interp)
NOT TESTED probe_keys_type: Exec::probe and its 7 callees keep keys: &[u64] (mechanisms.md M7); the store's lent &[CellWord] reaches them through words_of
NOT TESTED knock_set: knock's right-key hash set is unchanged
NOT TESTED shape_layout: the spike's Shape is one Rc over the step's Schema (names, tys); the target's is Rc<[ShapeColumn]>; one reference count per prepare either way
NOT TESTED items_type: select's items stay (usize, usize); kernel 1's gather list is filled from them per run into the pooled Bufs::cols
NOT TESTED kit_slots: the nine tool traits are one Tool trait in the spike, every slot Off; measure's getters are not built
NOT TESTED rows_in: the kernel point leaves with RowsIn(0)
NOT TESTED kernels_rest: only union, antijoin and select go through the collection; Exec::step's other arms do not
RESULT U1: PASS|FAIL
RESULT K2: PASS|FAIL
RESULT KIT: PASS|FAIL
BRANCH: claude/spike-table-c3
CPUS 4,5,6,7,8,9
BASE: /workspaces/ryo-reference-images/2a207464c/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
SPIKE-U1: /workspaces/idiomatic-target/ryo-spike-c3/img-u1/vec sha256 <64 hex> rev <FIX, 40 hex>
SPIKE-K2: /workspaces/idiomatic-target/ryo-spike-c3/img-k2/vec sha256 <64 hex> rev <K2, 40 hex>
SPIKE-KIT: /workspaces/idiomatic-target/ryo-spike-c3/img-kit/vec sha256 <64 hex> rev <KIT = HEAD, 40 hex>
CRATE_MAP /workspaces/ryo-poc-evidence/next/build/one-engine/runs/price-line/sc3-crate-map.tsv sha256 <64 hex>
INPUTS <fastapi|django|pandas|dagster> root=<path>                                                    (4)
PREP-SIZE <b139|c3> <select|antijoin> <bytes>                                                        (4)
PASSES <sc3-u1|sc3-k2|sc3-kit> <fastapi|dagster> old=<n>,<n>,<n> entry=<n>,<n>,<n>                    (6)
COUNT <U1|K2|KIT> <fastapi|dagster> b139=<median> spike=<median> delta=<+|-x.xxx>% crates=PASS|FAIL     (6)
SPREAD <U1|K2|KIT> <fastapi|dagster> b139=<x.xxx>% spike=<x.xxx>%                                     (6)
HEAPTAG <U1|K2|KIT>: <sc3h-<arm> or sc3h-<arm>-r2>                                                    (3)
HEAP <U1|K2|KIT> <fastapi|dagster> <heap1|heap10> b139=<bytes> spike=<bytes> delta=<+|-x.xxx>% nf=<x.xxx>% verdict=<AT|BETTER|FAIL|NO-VERDICT|NO-FLOOR>   (12)
COMMAND GATE <u1|k2|kit>: <the exact command line run>                                                (3)
COMMAND HEAP <u1|k2|kit>: <the exact command line run>                                                (3)
```
The prose sections have these exact headings: `## Result`; `## Expected against actual` (H1-H8); `## Where the instructions went` (SPLIT's CRATE lines,
MALLOC, KIT against K2, K2 against U1, the timed SPLIT); `## What was not exercised`; `## Findings for the sheets` (table: `prepare` and `Shape`
measured; the static every-column prefix, or a `gather` of all columns, for api.txt; operators: the preps, the collection's cost, the kit's cost;
measure: AllOff's cost); `## Forced changes`; `## Not checked` (including "ONE_PATH_IMAGES of a GATE record is not provable from the record").

**What does not apply, because nothing lands:** red-then-green tests, unit tests, Tastemaker assets and `tm check`, the api.txt listing match, semver,
docs (criteria 12-16), CI, PR, push, census ratchets.

**Criteria met (by number).** 1: the store's `prepare` shrinks and the kernels change alone. 2: one shape, one key list, one dispatch path. 3: `Copy`
cursors, no `dyn`, a zero-sized static kit. 4: priced at the seam. 6: one way to prepare. 7: five workloads byte-equal per image, every heap run
answer-checked. 8: every RESULT recomputed. 9: the compiler first (deleted items, private fields, three `const` asserts), then greps. 10: an approved
throwaway. 17: pinned, alternated medians; pids and mtimes; heap on the gate's floors. 18: the gate's scripts. 19: about 300 lines. 20: no cells leave
the store. 21: argued in 2.1's sweep (the other probe-key lists stay as C2 left them, spike-c2.md "What was not exercised"). 5 and 11-16: n/a (flat
throwaway).

ACCEPTANCE:
set -euo pipefail
S=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain/table/spike-c3.md
R=/workspaces/ryo-poc-evidence/next/build
C=d98af47df8637031d793c7ef54a67c4df391d2fa
K2C2=2592428c08d8e0149e5bbb7d9c8be5458ab8d37f
BASE=2a207464cebad3f30235abc5c9276de4bc6a1e9e
X=crates/ryo/crates/executor/src
F=$X/finish
LT=crates/ryo/crates/language/src/domain/facts/types.rs
test -f "$S"
test "$(git rev-parse --abbrev-ref HEAD)" = claude/spike-table-c3
test -z "$(git branch -r --contains HEAD)"
test -z "$(git config --get branch.claude/spike-table-c3.remote || true)"
rev() { sed -n "s/^SPIKE-$1: .* rev \([0-9a-f]\{40\}\)\$/\1/p" "$S"; }
U1=$(rev U1); K2=$(rev K2); KIT=$(rev KIT)
test -n "$U1" && test -n "$K2" && test -n "$KIT"
test "$KIT" = "$(git rev-parse HEAD)"
test "$(git rev-parse "$KIT^")" = "$K2"
test "$(git rev-parse "$K2^")" = "$U1"
CC=$(git rev-parse "$U1^")
test "$(git rev-parse "$CC^")" = "$BASE"
test -z "$(git diff "$C" "$CC")"
# per-commit file allow-lists
test -z "$(git diff --name-only "$CC" "$U1" -- . ":!$F/table_port.rs" ":!$F/table_store.rs" ":!$F/antijoin_kernel.rs" ":!$F/select_kernel.rs")"
test -z "$(git diff --name-only "$U1" "$K2" -- . ":!$F/table_port.rs" ":!$F/table_store.rs" ":!$F/antijoin_kernel.rs" ":!$LT")"
test -z "$(git diff --name-only "$K2" "$KIT" -- . ":!$X/finish.rs" ":!$F/kernels.rs" ":!$F/kit.rs" ":!$X/check_session.rs" ":!$X/check_session/frontier.rs" ":!$X/check_session/replay/batch.rs" ":!$X/check_session/replay/closed_workers.rs" ":!$F/session.rs")"
# U1 (the fix): one shared shape, kept by prepare; no shape built from names; no parallel column lists; kernel 2 holds no Prepared
test -z "$(git grep -n -E 'shape_of|to_string\(\)|ColumnName|kp\.tab_cols|kp\.base_cols|pub tab_cols|pub base_cols|all_cols|Box<\[ColumnNumber\]>' "$U1" -- "$F/table_port.rs" "$F/table_store.rs" "$F/antijoin_kernel.rs" "$F/select_kernel.rs" || true)"
git grep -q -E 'pub struct Shape \{ *schema: Rc<Schema>,? *\}|pub struct Shape \{$' "$U1" -- "$F/table_port.rs"
git grep -q -F 'impl From<Rc<Schema>> for Shape' "$U1" -- "$F/table_port.rs"
git grep -q -F 'Prepared { shape: shape.clone() }' "$U1" -- "$F/table_store.rs"
git grep -q -F 'pub shape: Option<Prepared>,' "$U1" -- "$F/select_kernel.rs"
git grep -q -F 'pub cols: Vec<ColumnNumber>,' "$U1" -- "$F/select_kernel.rs"
git grep -q -F 'const _: () = assert!(std::mem::size_of::<Prep>() <= 176' "$U1" -- "$F/select_kernel.rs"
git grep -q -F 'const _: () = assert!(std::mem::size_of::<Prep>() <= 96' "$U1" -- "$F/antijoin_kernel.rs"
git grep -q -F 'pub fn every_column(width: usize) -> &'"'"'static [ColumnNumber]' "$U1" -- "$F/table_store.rs"
test "$(git grep -h -c -F 'unsafe {' "$U1" -- "$X" | awk '{s+=$1} END {print s+0}')" = 2
# K2 on the fix: column_into gone; the store builds and lends the one key list; the kernel builds no list of cells
test -z "$(git grep -n -F 'column_into' "$K2" -- "$X" || true)"
test "$(git diff -U0 "$U1" "$K2" -- "$F/antijoin_kernel.rs" | grep -E '^\+[^+]' | sed -E 's/^\+[[:space:]]*//' | sort)" = "$(printf '%s\n' 'ex.probe(f, run, p, pr.right, pr.rk[0], words_of(&keys))?' 'let keys = store.keys(l, ColumnNumber(pr.lk[0] as u32));' 'use super::table_store::{Prepared, Store, every_column, rows_of, words_of};' | sort)"
test -z "$(git grep -n -E 'Vec<CellWord>|Vec<u64>|sort_unstable|\.dedup\(|distinct\(' "$K2" -- "$F/antijoin_kernel.rs" || true)"
git grep -q -F 'list.sort_unstable();' "$K2" -- "$F/table_store.rs"
git grep -q -F 'list.dedup();' "$K2" -- "$F/table_store.rs"
test "$(git grep -h -c -F 'from_raw_parts' "$U1" -- "$F/table_store.rs")" = 1
test "$(git grep -h -c -F 'from_raw_parts' "$K2" -- "$F/table_store.rs")" = 2
test "$(git diff -U0 "$U1" "$K2" -- "$LT" | grep -E '^[+-][^+-]' | tr -d ' ')" = "+#[repr(transparent)]"
test "$(git grep -h -c -F 'unsafe {' "$K2" -- "$X" | awk '{s+=$1} END {print s+0}')" = 3
# KIT: union, antijoin and select through the injected generic collection, the kit entered and left at each kernel run
git grep -q -F 'impl<I: Instruments> Kernels for KernelsService<I>' "$KIT" -- "$F/kernels.rs"
git grep -q -F 'pub type AllOff = Kit<Off, Off, Off, Off, Off, Off, Off, Off, Off>;' "$KIT" -- "$F/kit.rs"
git grep -q -F 'const _: () = assert!(std::mem::size_of::<KernelsService<AllOff>>() == 0);' "$KIT" -- "$F/kernels.rs"
test "$(git grep -h -c -F 'self.kit.enter(' "$KIT" -- "$F/kernels.rs")" = 1
test "$(git grep -h -c -F 'self.kit.leave(' "$KIT" -- "$F/kernels.rs")" = 1
test "$(git grep -h -c -E 'k\.kernel\(KernelOp::(Union|Antijoin|Select), ' "$KIT" -- "$X/finish.rs")" = 3
test -z "$(git grep -n -E 'return (union_kernel|antijoin_kernel)::whole\(self|return self\.select_entry\(f, run, p, node\)' "$KIT" -- "$X/finish.rs" || true)"
test "$(git grep -h -c -F 'KernelsService::new(AllOff::default())' "$KIT" -- "$X" | awk '{s+=$1} END {print s+0}')" = 7
test -z "$(git grep -n -E 'dyn +(Kernels|Instruments|Tool)\b' "$KIT" -- "$X" || true)"
test "$(git grep -h -c -F 'unsafe {' "$KIT" -- "$X" | awk '{s+=$1} END {print s+0}')" = 3
# no counter in any measured tree
for REV in "$U1" "$K2" "$KIT"; do
  test -z "$(git grep -n -E 'CROSSED|fn crossed|TABLE_PORT_CROSSED' "$REV" -- "$X" || true)"
done
test -z "$(git grep -n -E 'dyn +(Table(Port|Read|Write)|ColumnRead)' "$KIT" -- "$X" || true)"
python3 - "$S" "$R" "$U1" "$K2" "$KIT" <<'PY'
import hashlib, json, os, re, statistics, subprocess, sys
from pathlib import Path
S, R = Path(sys.argv[1]), Path(sys.argv[2])
REVS = dict(U1=sys.argv[3], K2=sys.argv[4], KIT=sys.argv[5])
E, I, PL, SCR = R / "one-engine/runs", R / "redo-int/runs", R / "one-engine/runs/price-line", R / "one-engine/scripts"
sys.path.insert(0, str(R / "tm-int/scripts"))
import gate_rule as g
L, T = "/workspaces/ryo-reference-images/2a207464c", "/workspaces/idiomatic-target/ryo-spike-c3"
LREV = "2a207464cebad3f30235abc5c9276de4bc6a1e9e"
CPUS, BENCHES, MAP = "4,5,6,7,8,9", ("fastapi", "dagster"), PL / "sc3-crate-map.tsv"
ARMS = (("U1", "u1"), ("K2", "k2"), ("KIT", "kit"))
t = S.read_text()
top = t.split("\n## ", 1)[0]
def one(pat):
    m = re.findall(pat, top, re.M)
    assert len(m) == 1, ("expected exactly one line before the first heading", pat, len(m))
    return m[0]
for h in ("Result", "Expected against actual", "Where the instructions went", "What was not exercised", "Findings for the sheets", "Forced changes", "Not checked"):
    assert f"\n## {h}\n" in t, ("missing section", h)
assert "ONE_PATH_IMAGES" in t.split("\n## Not checked\n", 1)[1], "Not checked must name the unprovable image of GATE records"
for i in ("variant_c_17", "probe_keys_type", "knock_set", "shape_layout", "items_type", "kit_slots", "rows_in", "kernels_rest"):
    one(rf'^NOT TESTED {i}: \S.*$')
one(r'^BRANCH: (claude/spike-table-c3)$')
assert one(r'^CPUS (\S+)$') == CPUS
def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()
b139 = one(rf'^BASE: {L}/vec sha256 ([0-9a-f]{{64}})$')
assert b139 == "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d" == sha(f"{L}/vec")
shas = {b139}
for name, arm in ARMS:
    s, r = one(rf'^SPIKE-{name}: {T}/img-{arm}/vec sha256 ([0-9a-f]{{64}}) rev ([0-9a-f]{{40}})$')
    assert r == REVS[name] and sha(f"{T}/img-{arm}/vec") == s and Path(T, f"img-{arm}", "revision").read_text().strip() == r, (name, "sha256 or revision differs")
    shas.add(s)
assert len(shas) == 4, "build 139 and the three arms must be four different programs"
assert one(rf'^CRATE_MAP {MAP} sha256 ([0-9a-f]{{64}})$') == sha(MAP), "the frozen crate map changed"
assert any(l.startswith("# moves-sha256 ") for l in MAP.read_text().splitlines()[:3]), "the frozen map is not a generated map"
for c in ("fastapi", "django", "pandas", "dagster"):
    root = one(rf'^INPUTS {c} root=(\S+)$')
    assert (I / f"g59latest63-{c}.root").read_text().strip() == root and root.startswith(f"{R}/corpora/"), (c, "input root")
    if c != "dagster":
        assert subprocess.run(["git", "-C", root, "status", "--porcelain"], check=True, capture_output=True, text=True).stdout == "", (c, "checkout not pristine")
        gr = json.loads((E / f"fmx77-restore-{c}-gate.json").read_text())
        assert gr["equal"] is True and gr["archived_equal"] is True, (c, "build 139 not equal to the archived reference")
sizes = {}
for when in ("b139", "c3"):
    for k in ("select", "antijoin"):
        sizes[(when, k)] = int(one(rf'^PREP-SIZE {when} {k} (\d+)$'))
assert sizes[("c3", "select")] <= 176 and sizes[("c3", "antijoin")] <= 96, "a prep left build 139's jemalloc size class"
assert sizes[("b139", "select")] <= 176 and sizes[("b139", "antijoin")] <= 96, "build 139's preps are not in the classes the asserts assume"
for name, arm in ARMS:
    line = one(rf'^COMMAND GATE {arm}: (.+)$')
    for need in (f"ONE_PATH_IMAGES={T}/img-{arm} ", "taskset -c 4-9 ", f"price.py gate sc3-{arm} django pandas fastapi dagster cases"):
        assert need in line, (arm, "GATE command line lacks", need)
    line = one(rf'^COMMAND HEAP {arm}: (.+)$')
    for need in ('GATE_WINDOW_ONLY="fastapi dagster"', 'GATE_WINDOW_PARTS=heap', "flock /workspaces/.quiet.lock", f"gate-window.py sc3h-{arm}", f"b139={L}@{LREV}", f"new={T}/img-{arm}@{REVS[name]}"):
        assert need in line, (arm, "HEAP command line lacks", need)
def gates(tag):
    for w in ("django", "pandas", "fastapi", "dagster", "cases"):
        gr = json.loads((E / f"{tag}-{w}-gate.json").read_text())
        if not (gr["equal"] is True and gr["returncode"] == 0):
            return False
        if w in ("django", "pandas", "fastapi") and gr["archived_equal"] is not True:
            return False
    return True
adjudicated = (E / "dagster-ruff-adjudicated.findings.jsonl").read_bytes()
PLACE = {("old", 1): 1, ("entry", 1): 2, ("entry", 2): 3, ("old", 2): 4, ("old", 3): 5, ("entry", 3): 6}
def passes(tag, bench, side, images):
    totals, pids, stamps = [], [], {}
    for n in (1, 2, 3):
        d = PL / tag / bench / side if n == 1 else PL / tag / bench / side / f"pass-{n}"
        assert (d / "cg.verified").exists(), (d, "not verified")
        assert (d / "cpus").read_text().strip() == CPUS, (d, "cpu set")
        assert (d / "order").read_text().strip() == f"{PLACE[(side, n)]} of 6: {side} pass {n}", (d, "order")
        with (d / "trace.cg").open(errors="replace") as fh:
            head = fh.read(8192).splitlines()
        assert f"{images}/vec " in next(l for l in head if l.startswith("cmd:")), (d, "program")
        if bench == "fastapi":
            assert not (d / "cg.unequal-findings").exists(), (d, "fastapi findings differ from the archive")
        else:
            assert (d / "cg.unequal-findings").read_bytes() == adjudicated, (d, "dagster findings differ from the adjudicated reference")
        totals.append(int(next(l for l in head if l.startswith("summary:")).split()[1]))
        pids.append(next(l for l in head if l.startswith("pid:")))
        stamps[PLACE[(side, n)]] = os.stat(d / "cg.verified").st_mtime_ns
    return totals, pids, stamps
def pct(a, b):
    return (b - a) / a * 100
def printed(stated, value):
    assert abs(float(stated) - round(value, 3)) < 0.0015, (stated, value)
fl = g.floors()
ok = {}
for name, arm in ARMS:
    tag, img = f"sc3-{arm}", f"{T}/img-{arm}"
    built = os.stat(Path(img, "revision")).st_mtime_ns
    verdict = gates(tag)
    for bench in BENCHES:
        old, po, so = passes(tag, bench, "old", L)
        new, pe, se = passes(tag, bench, "entry", img)
        assert len(set(po + pe)) == 6, (tag, bench, "six passes need six pids")
        stamps = so | se
        assert all(stamps[i] < stamps[i + 1] for i in range(1, 6)), (tag, bench, "cg.verified not written in A B B A A B order", stamps)
        assert built < stamps[1], (tag, bench, "the image is newer than the first pass")
        assert [int(x) for x in one(rf'^PASSES {tag} {bench} old=(\d+),(\d+),(\d+) entry=(\d+),(\d+),(\d+)$')] == old + new, (tag, bench, "PASSES")
        mo, me = statistics.median(old), statistics.median(new)
        b, s, d, cr = one(rf'^COUNT {name} {bench} b139=(\d+) spike=(\d+) delta=([+-]\d+\.\d{{3}})% crates=(PASS|FAIL)$')
        assert (int(b), int(s)) == (mo, me), (tag, bench, "medians", mo, me)
        printed(d, pct(mo, me))
        env = dict(os.environ, PRICE_CRATE_MAP=str(MAP), PRICE_BY_CRATE="1", PRICE_CRATE_BY="names", MECH_PROJECT=bench, OUT_NAME=f"CRATE-SPLIT-{bench}.md")
        split = subprocess.run(["python3", "-B", str(SCR / "price-root-split.py"), tag], env=env, capture_output=True, text=True)
        assert split.returncode in (0, 1), (tag, bench, "price-root-split refused or failed", split.stdout[-1500:], split.stderr[-1500:])
        m = re.search(r'^TOTAL b139=(\d+) new=(\d+) ', split.stdout, re.M)
        assert m and (int(m[1]), int(m[2])) == (mo, me), (tag, bench, "split totals differ from the medians")
        assert cr == ("PASS" if split.returncode == 0 else "FAIL"), (tag, bench, "crates verdict")
        sb, ss = one(rf'^SPREAD {name} {bench} b139=(\d+\.\d{{3}})% spike=(\d+\.\d{{3}})%$')
        printed(sb, (max(old) - min(old)) / min(old) * 100)
        printed(ss, (max(new) - min(new)) / min(new) * 100)
        verdict = verdict and pct(mo, me) <= 0.200 and split.returncode == 0
    htag = one(rf'^HEAPTAG {name}: (sc3h-{arm}(?:-r2)?)$')
    arms = g.load(htag, ("b139", "new"))
    assert set(arms) == {"b139", "new"}, (htag, "arms")
    for label, recs in arms.items():
        for rec in recs:
            assert rec["cpus"] == dict(harness=list(range(4, 10)), one=[4], ten=list(range(10))), (htag, label, "cpu sets")
            assert rec["parts"] == ["heap"] and rec["only"] == ["fastapi", "dagster"], (htag, label, "window narrowed otherwise")
            assert not rec["errors"] and rec["answers"] and all(rec["answers"].values()), (htag, label, rec["pass"], "a heap run failed or answered differently")
            want = (L, LREV) if label == "b139" else (img, REVS[name])
            assert (rec["images"], rec["revision"]) == want, (htag, label, "images or revision")
            if label == "new":
                assert rec["sha256"]["vec"] == sha(f"{img}/vec"), (htag, "the window ran another vec")
    for bench in BENCHES:
        for mtr in ("heap1", "heap10"):
            cell = f"{bench}/{mtr}"
            vb, vn = g.values(arms["b139"], cell), g.values(arms["new"], cell)
            assert vb and vn, (htag, cell, "not measured")
            mark, nf, delta = g.verdict(cell, vb, vn, fl.get(cell))
            hb, hs, hd, hn, hv = one(rf'^HEAP {name} {bench} {mtr} b139=(\d+) spike=(\d+) delta=([+-]\d+\.\d{{3}})% nf=(\d+\.\d{{3}})% verdict=(AT|BETTER|FAIL|NO-VERDICT|NO-FLOOR)$')
            assert (int(hb), int(hs)) == (g.median(vb), g.median(vn)), (htag, cell, "heap medians")
            printed(hd, 100 * delta)
            printed(hn, 100 * nf)
            assert hv == mark, (htag, cell, "verdict", mark)
            verdict = verdict and mark in ("AT", "BETTER")
    ok[name] = verdict
for name, _ in ARMS:
    assert one(rf'^RESULT {name}: (PASS|FAIL)$') == ("PASS" if ok[name] else "FAIL"), (name, "RESULT does not follow from the measurements")
print("ACCEPTED", " ".join(f"{n} {'PASS' if ok[n] else 'FAIL'}" for n, _ in ARMS))
PY
END ACCEPTANCE

Notes on the acceptance:
- It has no `!` lines (bash ignores errexit for an inverted command), so negative checks use `test -z "$(.. || true)"`.
- It imports `gate_rule` from `$B/tm-int/scripts` and judges the four heap cells with its `floors()` and `verdict()`, the same functions `gate-compare.py`
  calls. It runs `price-root-split.py` 6 times (names mode), so about 40 s in all; it writes only `CRATE-SPLIT-<bench>.md`.
- The K2 kernel-diff pin is C2's round-4 pin re-based on FIX: the three added lines are the two keyed-read lines and the table_store import, which at
  FIX already names `every_column` in place of `shape_of`.

---

## Decisions for the PM

1. **heap1's floor is zero bytes.** nf139's one-worker high water is identical to the byte in all six passes, so any byte live at the high water fails
   the cell. The fix removes the preps' heap, but C's routing keeps two dedup scratch vectors in the store (build 139 reused the select's `Bufs`), and
   K2 keeps a key pool; either can sit at the high water (H4, H6). **Recommend: judge as specified, no ruling.** A heap1 FAIL is then a measured
   finding against the store's scratch, and the observer's records (`heap` raw rows in the window records) are the input to a diagnosis bead, which
   this bead does not run.
2. **The antijoin's every-column list.** Options: (a) a static prefix `every_column(width)` with the width from the step's schema at each run, no heap
   (this scope); (b) C's per-prep `Box<[ColumnNumber]>` (a heap block per prep at the high water, and the prep leaves build 139's size class);
   (c) a new table call that gathers every column. **Recommend (a)** for the spike, with the finding that table's `gather` needs a stated form for
   "every column" (api.txt:92 takes `&[ColumnNumber]`).
3. **Select's `items` type.** The brief (operators item 5) says preps hold item columns "once, as `ColumnNumber`". Retyping `items` from
   `(usize, usize)` reaches `view_pair::Projection` (view_pair.rs:21, :84) and kernel 2, with no cost difference (a `u32` newtype read per call).
   **Recommend: not in C3**; the spike holds the list once and builds the gather list per run; record the type as a finding for the operators sheet.
4. **KIT's injection form.** A concrete `KernelsService<AllOff>` field handed to `Exec::new` (this scope) against `Exec<'p, K: Kernels>` (69 sites).
   **Recommend the field**: the same machine code (fact 8), a tenth of the diff.

## Risks

- **heap1's zero-byte floor** (decision 1, H4, H6): the likeliest FAIL, and not one the prep fix can remove.
- **A size assert refuses the design.** If build 139's antijoin prep is over 96 B (fact 6 counts fields; step 0 measures), or the fix's `K` exceeds
  176 B, the build stops at step 0 or 2 and the PM re-scopes; nothing is measured on a guess.
- **KIT's cost is real.** One `KernelRun`, one match and one `rows()` read per union, antijoin and select run; if they do not fold away, KIT can
  exceed +0.2% on dagster alone (H7 is a guess). That is the answer the arm exists to give.
- **Wall time.** About 9.5 hours, almost all serialized Callgrind; another heavy run in the INBOX window delays it (every command waits on
  `wait-timing-window.sh`). The trial build (bead .169) takes only the build lock and does not disturb the counts.
- **Disk.** Three four-program images and one target folder: tens of GB (446 GB free; step 0 stops below 50 GB).

## Not checked

- That the three `const` size asserts compile under the crate's lints (`const _: () = assert!(..)` is stable Rust; not compiled here).
- That `ColumnIndex(i as u32)` builds `EVERY` in a const loop (`ColumnIndex` is `#[derive(Clone, Copy, ..)] pub struct ColumnIndex(pub u32)`,
  values/src/domain/plan_parts/types.rs:53-54, so it should; not compiled).
- That no antijoin's left is wider than 1,024 columns (`&EVERY[..width]` panics beyond it; a panic changes findings, so the gates would show it).
- That `git apply -3` of C2's K2 diff on FIX conflicts only in the import line (inference from the diff: K2 touches `over`'s keyed read, which FIX
  does not).
- The heap windows' wall time (two benches, heap only; nf139's full passes took about 9.5 min for every cell of eight benches).
- That `price-root-split.py` (names) accepts tags whose dagster arms carry `UNEQUAL-ALLOWED`: C2 ran it on such tags and it did (spike-c2.md:76-84).
- ONE_PATH_IMAGES of a GATE record is not provable from the record; it rests on the asserted command lines.

## Scope review

Round 1 (ROUND=1). Graded every row (PROCEED). PM decisions of 29 Nov taken as given: heap1 judged as measured, the antijoin's static every-column prefix, retyping select's items out of C3, and the kit as a concrete AllOff field.

- S1 PASS: U1 and K2 are named against C2's acceptance FAIL (spike-c2.md:6-7, checked: RESULT U1/K2 FAIL, fastapi core/alloc OVER) and the diagnosis h8 cause (checked: select Prep 160 B at build 139, 216 B in C2). KIT is named against operators sheet.md:1097, checked: the Kernels::kernel line must be +0.2% or less with AllOff. Cost is stated (about 300 lines, about 9.5 h), and so is why there is no smaller version. On overlap: the sheets are read only, findings go to the PM, and the trunk is only read. The PM decided on 29 Nov to judge heap1 as measured, with no ruling.
- S2 PASS: The tree, the Interfaces block and the Logical flow with primitives are all present, and they match the code. Exec::new has exactly 7 callers at 2a207464c (check_session.rs:673,:990; frontier.rs:294; batch.rs:172,:783; closed_workers.rs:273; session.rs:652). Exec< occurs 69 times, with 18 impl blocks. body dispatches at finish.rs:1981-1982 and :1996. Exec::schema returns R<Rc<Schema>> (:1348), Schema is at :1153, and select_preps/antijoin_preps are Rc (:1230, :1232). shape_of is called at antijoin_kernel.rs:63 and select_kernel.rs:447 at C, and all_cols, tab_cols and base_cols are where 2.1 says. The copy sweep lists each copy with its disposition. The PM decided on 29 Nov: the static every-column prefix for antijoin, and the kit as a concrete AllOff field.
- S3 PASS: The surface is written as signatures. The private items are named (the Shape, Prepared, Kit, KitStart and KernelsService fields, and EVERY). Each pub item has a named consumer (the kernels, the 7 callers, the store). Shape::schema is pub(super) and has one reader. The size bounds work out: build 139's antijoin Prep is 88 B by field count (16+48+16+8), plus C's Prepared, now one Rc, gives 96. The select Prep is 160 plus Option<Prepared> (8, niche) plus tab_width (8), which gives 176. Each stays in its class. dead_code and private_interfaces are deny, and they are met: kind_of and ty_of keep other callers, and Schema is pub. tm check is argued n/a (throwaway, no real port or use case). Option in the pub K field and the bare usize width are notes: throwaway, same size.
- S4 PASS: shape_of, ColumnName, tab_cols, base_cols and all_cols are deleted. The three kernels are reached only through Kernels::kernel (an acceptance grep holds that). There is no second Prepared path and no second dispatch, and 2.3 'Never added' and 2.5 forbid each one by name. Exec::step's 31 arms stay, recorded as NOT TESTED kernels_rest.
- S5 PASS: Replacing the store: prepare shrinks to a clone, so the list is equal in length to C2's. Adding the next kernel is one file longer than today (kernels.rs plus the body line). The scope states this, and it is the approved target shape (operators api.txt:494-502), which this throwaway exists to price. Nothing lands, so no census row rises. The census figures are stated (unsafe { is 2, then 3, PM-accepted in C2).
- S6 PASS: The BDD block maps each scenario to an existing tool (price.py gate, price-line-run, gate-window plus gate_rule.verdict). No runner is added. The planted-bug table covers the shared shape, no shape built from names, no prep column list, the size classes, kernel 2 holding no Prepared, K2's copy and sort/dedup checks (re-based pin, three lines with the every_column import), the collection routing, the single enter/leave, injection (7 sites), the zero size, static dispatch, findings, rounding, image identity and pass order. The pooled gather call is argued as held by reviewers. The acceptance's greps were checked against C's tree: no to_string() or Box<[ColumnNumber]> exists outside the lines FIX removes, unsafe { is 2 at C, and from_raw_parts is 1.
- S7 PASS: Cheapest first. The compiler holds the deleted items, the private fields, the two const size asserts and the ZST assert. The type holds kernel 2 (it has no Prepared). The acceptance greps hold the rest. The routing that the greps alone hold is argued (a throwaway; the target holds it with static-domain-interfaces and checks/profiling.py). No Tastemaker asset is needed.
- S8 PASS: The criteria are met or argued by number (1-4, 6-10, 17-21). 5 and 11-16 are argued n/a (a flat throwaway that lands nothing). 21 is argued in the 2.1 sweep.
- S9 PASS: The cargo forms match guard_shell.py's check form. The images come from build.sh, and gate-window.py hashes all four programs (gate-window.py:67-72, checked). The HEAP arguments match gate-window.py's LABEL=IMAGES@REV. tip-pack.sh resolves spike revs, because GATE_REPO /workspaces/ryo-redo-empty shares the git common dir, and claude/spike-table-c3 is visible there. gate_rule.load needs PRICE_PASSES=3 (gate-paths.conf:24), and the window runs 3. The heap cells are relative (BYTES is only 'store'), so the HEAP delta and nf percentages are correct. The floors print the fact 4 values now. The lints are warn for missing_docs, Debug and unused imports, so the package check is not red. A second git apply -3 conflict is likely (note 2) and has an obvious resolution. Nothing goes red.
- S10 PASS: Three citations spot-checked, and all hold: antijoin_kernel.rs:66@2a207464c (Table::with(sc.names.clone(), sc.tys.clone())), spike-c2-diagnosis.md h8 (select Prep 160 B at build 139, 216 B in C2) and gate-compare.py floors (fastapi heap1 0.00%, heap10 0.52%; dagster heap1 0.00%, heap10 0.19%). Also checked: fact 1's diffs (C 6 files 528+/122-; c4c7d08a80 and d98af47df8 have the same tree, 3f95501c2b; K2 4 files 63+/21-), the 7 Exec::new sites, and sheet.md:1097. Inference is marked (fact 6's 88 B, H1-H8, the git apply conflict).

Notes for the builder (fix in the first commit):
1. H4/H6 leave out a heap1 candidate. FIX adds `Bufs::cols: Vec<ColumnNumber>`, a pooled block per worker that build 139 does not have. It can be live at heap1's zero-byte high water. Add it to H4 beside DEDUP.idx/kept, so that a heap1 FAIL is not put down to the store's scratch alone. Also make sure give_bufs clears it, as 2.3 says.
2. Step 3, git apply -3: a second conflict is likely. After FIX, table_store.rs:7 (`use super::{Names, Table, Ty, Tys, ty_of};`) loses Names, Tys and ty_of, because prepare stops building them (ty_of's only use in the file was :107 at C). C2's K2 hunk @@ -7,6 uses that line as context. State the resolution in step 3: keep FIX's line 7 and add K2's two `use std::marker::PhantomData;` / `use std::ops::Deref;` lines. Say that this is not a 'forced change' stop.
3. 2.3 should say how ksel_one reads `kp.shape` now that it is an Option. Use a let-else that returns an Err, as the function's other refusals do. Otherwise the builder may treat it as a change beyond 2.3 and stop.
4. Antijoin width: 2.3 reads `ex.schema(run, pr.left)?.names.len()` at each run, where C read the node's schema at prep. It is correct only if the left's width is the output's width; the five gates would catch a mismatch. 2.5 forbids reading 'a table's names or cols outside table_store.rs to get a width'. Add that a Schema's names, read through ex.schema, are allowed here.
5. Owner rules on a throwaway. `pub shape: Option<Prepared>` (K) is an Option in a pub field, and `every_column(width: usize)` takes a bare primitive. Both cost nothing to measure (Option<Prepared> is 8 B through Rc's niche). Record under 'Findings for the sheets' that the target expresses 'kernel 2 holds no Prepared' by type, not Option, and passes the width as a named count.
6. KIT's RESULT is against build 139, as sheet.md:1097 states, so it includes FIX's and K2's gains (H1, about -0.3%). Under 'Findings for the sheets', give the kit's own cost as the KIT-K2 entry difference, not as RESULT KIT.
7. 2.6: the add-the-next-kernel list is one file longer than today. Say in the census line that this is accepted because the list is the approved target shape (operators api.txt:494-502) and nothing lands.

VERDICT: PASS
