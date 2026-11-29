PROCEED
BEADS: ryo-fmx3.1.13.23.4.121

# Scope: table spike C2, revised for round 2: variant C re-counted under the repaired gate (U1), plus arm K2 (the store builds and lends the keyed antijoin's key list; no `column_into`)

This is a throwaway measurement on the local branch `claude/spike-table-port` (head `98fd2fdee9`). It runs in a new worktree at
`/workspaces/ryo-spike-table` and is never pushed or merged. Its product is `domain/table/spike-c2.md`: two RESULT lines, U1 and K2, which the
acceptance recomputes from traces and gate files. Nobody rules on them. The code is deleted with the branch.

**Revision for round 2 (PM, 29 Nov).**
- **Narrowed** (owner: "move, don't redesign"; `contracts/mechanisms.md`): U2 (pack/lend) and U3 (answers as tables) are dropped. Beads .122 and .124
  are closed, and no commit P, A, K or T is made.
- **Arm K2 added** (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now", then "no."; mechanisms.md M6,
  REMOVED).
- **Round 1's S6 fixes:**
  - (a) crates judged with `PRICE_CRATE_BY=names` (2.7);
  - (b) the counter grep runs on both measured trees;
  - (c) verdicts come from unrounded percentages;
  - (d) the six `cg.verified` mtimes must rise in PLACE order.
- **Builder notes:**
  - `TableFill` is no longer used, so the E0034 note is moot;
  - GATE/PEAK command lines are recorded and asserted;
  - pass-by-pass interleaving is stated;
  - the time budget was measured (2.7).

**PM decisions (29 Nov, second message), applied:**
1. A key list that operators fill from the cursor is still operators holding a copied list of cells, which the owner ruled out ("no."). So in K2 the **store**
   builds the probe's one sorted, deduplicated key list in its own pooled memory, using build 139's sort and dedup moved into the store. It lends that list as
   `&[CellWord]` through one new store call, `TablePort::keys` (2.3). Operators never own a `Vec` of cells.
2. Peak (+0.5%) is judged for both U1 and K2.
3. The counter build is dropped.

This body supersedes the earlier sections. The "Narrowed 29 Nov" section kept below is history. Where they differ (dedup through `distinct`, a counter build),
the PM's decisions above hold.

Inputs read: the brief `briefs/table-spike-c2-scope.md`; the PM's message of 29 Nov; `contracts/mechanisms.md` (M6, M7, M25); `domain/table/{spike-c.md,
scope-table-spike-c.md, scope-review-table-spike-c2.json, api.txt}`; `stage2/gate-repair.md` (the sections from "gate-nocopy scripts" to "arms alternated");
`contracts/gate-nocopy.md`; `ports/gate-paths.conf`; the scripts `price-line-run.py`, `price.py`, `price-root-split.py`, `price-callgraph.py`,
`price-malloc-calls.py` and `build.sh`; and `/workspaces/idiomatic-internal/.claude/agents/review-criteria.md`. Code was read only, at 2a207464c (build
139), d98af47df8 (C) and 98fd2fdee9 (C plus counters).

**Facts the procedure rests on** (verified now):
1. **C's 28 Nov traces cannot be reused.** They have no `cpus` file, so `price-callgraph.py same_cpus` refuses them. The `$T` images are gone
   (`/workspaces/idiomatic-target/ryo-spike-table` does not exist).
2. **The repaired gate has no NOISE bound, and this scope adds none.** Build 139 against itself, in A B B A A B order, differs by 0.036% between
   medians, and its six passes span 0.076% (`nc117ab`, gate-repair.md:438-453). The old 0.05% NOISE rule would fail on chance. The gate's own rule is used,
   and validity is mechanical (2.7).
3. **K2's starting point.** At C, the keyed antijoin builds its keys in two lists. `store.read(l).column_into(..)` fills a `Vec<CellWord>`, which is sorted,
   deduplicated and then collected into a `Vec<u64>` (antijoin_kernel.rs:144-149 at d98af47df8). Build 139 makes one list,
   `let mut ks: Vec<u64> = l.cols[pr.lk[0]].clone(); ks.sort_unstable(); ks.dedup();` (antijoin_kernel.rs:130-132 at 2a207464c). `column_into` has no
   other caller (`git grep column_into d98af47df8`: antijoin_kernel.rs:145 plus the trait and its two impls). On dagster it was crossed 119,471 times and copied
   2,007,200 cells (spike-c.md:38).
4. **`Exec::probe` takes its keys as `&[u64]`** (finish.rs:1787). The keys travel through `probe_body` into `Population::probe`, `subset`
   (finish.rs:4038, one index lookup per key in key order), `keyed` (keyed.rs:80, which goes on to `keyed_left`, `union_kernel::keyed` and `select_keyed`) and
   `closure_at`. mechanisms.md M7 keeps that keyed pull as build 139 has it. So the probe needs one key list, and per the PM's decision 1 it is the
   store's: pooled, built in the store, and lent. `CellWord` is `#[derive(.., Ord, ..)] pub struct CellWord(pub u64)` (language
   domain/facts/types.rs:288-289), so sorting `CellWord`s gives build 139's `u64` order. It is not `repr(transparent)`, so lending
   `&[CellWord]` to a `&[u64]` parameter needs that attribute and one zero-copy view (2.3, decision 1).
5. **The time budget was measured.** `price-callgraph.py graph()` parses a dagster trace in 0.6 s and a fastapi trace in 0.6 s (`spc139a`, 29 MB and 26 MB,
   timed now). Its total equals the trace's `summary:` exactly (160,411,782,819 for spc139a dagster). Names mode parses each trace once.

---

## 1. Should it happen

**What it gets the goal.**
- **U1:** C passed only on the PM's ruling (spike-c.md, "PM ruling": "RESULT: PASS by the PM's ruling, not by the acceptance script"). The owner's rule
  of 29 Nov ("we can't have guesses the plan needs be bulletproof up front") needs that verdict to come from the script. C is still the table contract's
  routing after the audit (mechanisms.md M25, KEEP).
- **K2:** M6 removes `column_into` from the contract, with no exception in `no-cell-copies`. The replacement, the store lending the probe's key list
  (`TablePort::keys`), has never been priced.
  Every operator sheet that names this read depends on the price.

**Step or detour.** It is a step. It measures the contract lines the rebuild implements (api.txt's `TableRead::column`, `ColumnRead::at`, and
`column_into` NO LONGER PUBLIC) on the tip's own kernel. Nothing lands (criterion 10). The cost is about 50 changed lines for K2 (a guess). The wall time is about 5 hours,
because two Callgrind pairs serialize under the request lock (2.7). No smaller version exists, because each RESULT needs its own pinned pair against build 139.

**Planned and in-flight work.** The trunk stays frozen at build 139 and is only read. No other bead touches the branch. The gate scripts are used as they are.

---

## 2. The design

### 2.0 Behaviour (BDD), drafted first

This is a refactor on a throwaway branch. No user-visible behaviour changes. Each scenario maps to a tool that already exists, and none is added.

```gherkin
# unchanged behaviour (refactor). Proved by price.py gate, findings byte-equal
Scenario: findings are unchanged for both measured images
  Given img-c (d98af47df8) and img-k2 (commit K2), each built by one-engine/scripts/build.sh
  When price.py gate runs django, pandas, fastapi, dagster and cases with ONE_PATH_IMAGES set to that image
  Then every workload is equal with return code 0, and django, pandas and fastapi are also archived_equal

# new measurement (U1, bead .121). Proved by price-line-run.py cg, price-root-split.py and price.py pairs
Scenario: variant C passes the repaired gate without a ruling
  Given build 139's kept vec and img-c, three Callgrind passes each, pinned to CPUs 4-9, in the order A B B A A B
  When the medians are compared on fastapi and dagster, and five pinned paired runs compare peak memory
  Then the median total is at most +0.200% (unrounded), price-root-split.py with PRICE_CRATE_BY=names exits 0,
  And the median peak is at most +0.500% (unrounded)
  Or RESULT U1 is FAIL

# new measurement (K2, mechanisms.md M6 REMOVED)
Scenario: the keyed antijoin reads its keys by cursor at no more than build 139's cost
  Given img-k2: C with column_into removed from the contract, and the store building the probe's one sorted, deduplicated key list
  in its pooled memory and lending it as &[CellWord] (TablePort::keys); the kernel holds no Vec of cells
  When it is measured exactly as in U1
  Then the same bars hold
  Or RESULT K2 is FAIL

# validity, the reason no ruling is needed. Held by the acceptance
Scenario: the measurement is mechanical
  Then every pass records CPUs 4,5,6,7,8,9, its A B B A A B place, a distinct pid and verified findings
  And the six cg.verified files of each tag and bench were written in that order
  And build 139, img-c and img-k2 are three different programs, none carrying a counter

Scenario: the branch is thrown away
  Then claude/spike-table-port has no remote branch and no upstream
```

### 2.1 Concepts and placement

The executor is a flat proof-of-concept crate (PLAN 10.5), so placement is by file, as in C. The target is api.txt's `Tables`, plus one new line, `keys`
(a finding for the table listing). The keyed antijoin moves to operators (mechanisms.md M6/M7).

| Concept | At C (d98af47df8) | In K2 | Why |
|---|---|---|---|
| a column copied out of a table | `TableRead::column_into(&self, ColumnNumber, &mut Vec<CellWord>)` (table_port.rs:60), with impls at table_store.rs:206 (owned) and :244 (lent, `extend_into`) | **deleted** from the trait and both impls | api.txt (NOCOPY): "`column_into` is gone"; M6 REMOVED; the compiler then holds it |
| the keyed antijoin's probe keys | two lists, both owned by the kernel: `column_into` into a `Vec<CellWord>`, sorted and deduplicated, then collected into a `Vec<u64>` (antijoin_kernel.rs:144-149) | **one list, the store's**: `TablePort::keys(&mut self, &Table, ColumnNumber) -> Self::Keys<'_>`, a guard that derefs to `[CellWord]`. The store fills a pooled `Vec<CellWord>` from its own column, sorts and deduplicates it, and lends it. The kernel passes it to `Exec::probe` and drops the guard, which hands the list back to the pool | PM decision 1 (owner: "no."): operators never own a list of cells. Build 139's mechanism (one list, `sort_unstable`, `dedup`, antijoin_kernel.rs:130-132 at 2a207464c) moves into the store unchanged |
| deduplicating the keys | sort plus `dedup` in the kernel | sort plus `dedup` inside `keys` | build 139's dedup, moved into the store. Not `Tables::distinct`: that keeps first occurrences in row order, which would change the probe's key order (`subset` gathers in key order, finish.rs:4047-4051) and build a table rather than a list |
| the key pool | none (build 139 allocates one list per call by `.clone()`) | a thread-local stack of spare `Vec<CellWord>`s in table_store.rs. A nested keyed antijoin inside `probe` takes another spare, so the pool is re-entrant. A spare over 1<<16 capacity is dropped, as C's dedup scratch is | "in its own pooled memory" (PM); the trim rule is C's (table_store.rs `Dedup`) |
| the view for `Exec::probe` | none | `words_of(&[CellWord]) -> &[u64]`, one `unsafe` slice view in table_store.rs, sound because K2 adds `#[repr(transparent)]` to `CellWord` | `Exec::probe` takes `&[u64]` through 7 callees (fact 4), which M7 keeps. The view is C's `rows_of` pattern (decision 1 of variant C), with no copy |

**Every existing copy, swept, with its disposition:**

| Concept | Copy | Disposition |
|---|---|---|
| a column copied out | `column_into` at antijoin_kernel.rs:145 (C), table_port.rs:60, table_store.rs:206, :244 | **deleted** (K2) |
| | `fact_view::Column::extend_into` / `translated` (the lent column's one-pass translation, gain 39) | unchanged: the store's own code behind its cursor (api.txt, the `column_into` line) |
| | build 139's `l.cols[..].clone()` in the antijoin (2a207464c:antijoin_kernel.rs:130) | already replaced in C. K2 moves its clone, sort and dedup into `<Store as TablePort>::keys` |
| | knock's right-key hash set, `w.set.extend((0..rn).map(|j| rrow(j, 0)))` (antijoin_kernel.rs:185) | not this concept: a set of the right side's keys inside knock (build 139's mechanism, C's routing). Unchanged and named in "What was not exercised" |
| | other `.clone()`s of a column, and raw `.cols` reads outside the store | unchanged: C's NOT TESTED copies (spike-c.md, 17 ids) |

### 2.2 Structure (spike branch only; the executor is flat with no nu-hex layer; marks are against C)

```
crates/ryo/crates/executor/src/finish/
├── table_port.rs          ~ contract (K2): - TableRead::column_into; + TablePort::Keys<'s>, + TablePort::keys
├── table_store.rs         ~ store (K2): - column_into for OwnedRead and FactRead; + LentKeys<'s> (Deref, Drop back to the pool),
│                            + KEY_POOL (thread-local), + impl keys, + words_of (one unsafe view)
└── antijoin_kernel.rs     ~ kernel (K2): the keyed read is `let keys = store.keys(l, ..); ex.probe(.., words_of(&keys))`
crates/ryo/crates/language/src/domain/facts/
└── types.rs               ~ (K2): + #[repr(transparent)] on CellWord (one line; layout only, no behaviour)
```
Commits: **RV** (`git revert --no-edit 98fd2fdee9`, so that `git diff d98af47df8 RV` is empty; RV's tree is C's and img-c is built from d98af47df8), then **K2** on RV.
HEAD is K2. Evidence repository: `+ domain/table/spike-c2.md`. The tools write `one-engine/runs/price-line/sc2-{c,k2}/`, `one-engine/runs/sc2-{c,k2}-<w>-gate.json`
and `one-engine/runs/sc2-{c,k2}-<bench>-<repeat>[-base].json`.

### 2.3 Interfaces and contracts

```rust
// finish/table_port.rs at K2: C's listing (scope-table-spike-c.md 2.3), minus column_into, plus keys
pub trait TablePort {
    // C's associated types and methods, unchanged, plus:
    /// A lent, sorted, deduplicated list of one column's cells, in the store's pooled memory; handed back when dropped.
    type Keys<'s>: std::ops::Deref<Target = [CellWord]> where Self: 's;
    /// The distinct cells of `column`, ascending (build 139's `sort_unstable` + `dedup`), built and held by the store.
    fn keys(&mut self, table: &Self::Table, column: ColumnNumber) -> Self::Keys<'_>;
}
pub trait TableRead {
    type Column<'c>: ColumnRead where Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Column<'_>;
    fn kind(&self, column: ColumnNumber) -> CellKind;
    fn rows(&self) -> RowCount;
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
    // - fn column_into(&self, column: ColumnNumber, into: &mut Vec<CellWord>);      deleted (api.txt NOCOPY; M6 REMOVED)
}
// ColumnRead, TableWrite, Shape, RowNumber: C's, unchanged.

// finish/table_store.rs at K2
pub struct LentKeys<'s> { list: Vec<CellWord>, store: PhantomData<&'s mut Store> }   // private fields; not Copy, not Clone
impl Deref for LentKeys<'_> { type Target = [CellWord]; .. }                          // &self.list
impl Drop for LentKeys<'_> { .. }   // list.clear(); back onto KEY_POOL unless its capacity exceeds 1 << 16
impl TablePort for Store { type Keys<'s> = LentKeys<'s>; .. }
thread_local! { static KEY_POOL: RefCell<Vec<Vec<CellWord>>> }                      // private; re-entrant (a stack of spares)
#[expect(unsafe_code, reason = "...")] pub fn words_of(cells: &[CellWord]) -> &[u64]; // zero-copy view for Exec::probe; sound by repr(transparent)

// language/src/domain/facts/types.rs at K2
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]                                                                  // + the one added line
pub struct CellWord(pub u64);
```
The pinned body of `keys`: `let mut list = KEY_POOL.with(|p| p.borrow_mut().pop()).unwrap_or_default();
list.extend(table.cols[column.0 as usize].iter().map(|&w| CellWord(w))); list.sort_unstable(); list.dedup();
LentKeys { list, store: PhantomData }`. This is build 139's clone, sort and dedup over the same `u64`s, in the store, in a pooled list.
The pinned K2 body, replacing antijoin_kernel.rs:144-149 at d98af47df8. `over`'s signature and every other line are unchanged:
```rust
    let r = if ex.keyed_ok(f, run, pr.right, pr.rk[0])? {
        let keys = store.keys(l, ColumnNumber(pr.lk[0] as u32));
        ex.probe(f, run, p, pr.right, pr.rk[0], words_of(&keys))?
    } else { /* unchanged */ };
```
`keys` is dropped at the end of the branch, before `store` is used again (`store.read(&r)` below it).
The kernel's import line changes too (scope review round 3): `use super::table_store::{Prepared, Store, rows_of, shape_of};` (antijoin_kernel.rs:8 at d98af47df8) becomes `use super::table_store::{Prepared, Store, rows_of, shape_of, words_of};`. Those three added lines are the whole kernel diff.
**Never added:** a `Vec` of cells in any operator kernel; a method that hands out storage (`keys` lends the store's own pooled list, never a table column);
a `dyn` port; a second key list; a switch.

### 2.4 Logical flow and primitives

1. `antijoin_kernel::over` (an application service; operators' kernel in the target) finds that the right side is read by key (`keyed_ok`, unchanged).
2. It asks the port for the left key column's distinct cells (`TablePort::keys`, adapter `Store`). The store takes a spare list from its pool (a collection), fills it from its own
   column, then sorts and deduplicates it, which is build 139's primitive moved. It lends the list as a guard (a value).
3. It calls `Exec::probe(.., words_of(&keys))`, the keyed pull, unchanged (M7), through the zero-copy view. The guard is dropped, and the list goes back to the pool.
4. It then goes on to `knock` and `gather`, which are C's.

### 2.5 The one path

- The keyed read is edited in place. `column_into` is deleted, so no second way to copy a column out remains (criteria 2, 6).
- It **must not** build any list of cells in the kernel, take the keys through `distinct`, keep `column_into` under another name, copy at the `words_of`
  view, or touch `Exec::probe`. If the compiler forces
  anything beyond 2.3, **stop**, record the exact line and the reason under "Forced changes", and ask the PM for a re-scope.

### 2.6 Isolation test and census

- **Replacing the store behind the seam:** K2 removes one method that every store had to implement (two impls today), so a new store has a shorter list.
- **Changing how the keys are built** (another dedup, another pool): table_store.rs alone. Before, it was antijoin_kernel.rs. The kernel's one call does not change.
- **Census** (informational; nothing ratchets on a throwaway branch): `column_into` lines in the executor go from 4 (d98af47df8) to 0. Lists of cells owned by the kernel at the keyed read go from two to zero; the store holds one, pooled.
  `.cols` outside the store is unchanged (188 lines in 34 files at C, spike-c.md).

### 2.7 Measurement: tools, rules and validity

The tools are the repaired gate's, and none is edited:
- **Builds:** `build.sh REV OUTDIR vec`, which proves the sources are REV before and after cargo.
- **Callgrind:** `price-line-run.py REV IMAGES cg fastapi dagster`. It pins itself to `PRICE_CPUS` 4-9 and makes 3 passes per arm in A B B A A B order. The base is build 139's
  kept images. It takes the request lock **per pass**, so COUNT `sc2-k2` started while `sc2-c` runs interleaves with it pass by pass. Each tag keeps its own
  order, and the mtime check below holds per tag.
- **Findings and peak:** `price.py gate` and `price.py pairs`, under `taskset -c 4-9`.

**The crate verdict is `PRICE_CRATE_BY=names`.** The default `files` mode gives each instruction a crate by build-139 file and line. C and K2 shift lines inside files
the map splits (finish.rs, and antijoin_kernel.rs by K2's lines), and table_store.rs and table_port.rs are not in the map. So a files-mode verdict could flip on line
shifts alone (round 1, S6 a). Names mode does not depend on lines: it groups libraries through the map, and every executor function stays in `ryo_executor` on both
sides. The map is frozen for the run. The builder copies `CRATE_MAP_FROM_MOVES` (`build/ports/stage2/contracts/checks/crate-map-from-moves.tsv`) to
`one-engine/runs/price-line/sc2-crate-map.tsv` before the first SPLIT. SPLIT and the acceptance both set `PRICE_CRATE_MAP` to that copy, so a later edit to a
`moves.tsv` cannot make the script refuse (price-root-split.py:98-104) or regroup. The copy's sha256 goes in spike-c2.md.

**RESULT rules.** All arithmetic is on unrounded values. The printed three-decimal figures are checked against them, and they never decide anything.
- **U1** is PASS if and only if all of these hold on fastapi and on dagster:
  - `pct(median old, median entry) <= 0.200` for tag `sc2-c`;
  - `price-root-split.py` (names) exits 0;
  - `pct(median base peak, median new peak) <= 0.500` over 5 paired repeats;
  - img-c's five gates are equal.
- **K2:** the same rules for tag `sc2-k2` and img-k2.

Peak is judged as well as instructions, because the build's gate judges both (gate-nocopy.md G2), and K2 removes a list.
MALLOC (G3, `price-malloc-calls.py`) and K2 against C (the difference of the two entry medians, on the same CPU set) are printed for information only.

**Validity** is asserted, never ruled:
- **Every pass:** `cpus` = `4,5,6,7,8,9`; `order` at its A B B A A B place; `cg.verified` present.
- **Findings per pass:** fastapi has no `cg.unequal-findings`; dagster's `cg.unequal-findings` is byte-equal to the adjudicated reference.
- **Program:** the right image on the `cmd:` line.
- **Per tag and bench:** six distinct `pid:` lines, and the six `cg.verified` mtimes strictly increasing in PLACE order. The `order` file labels the planned order, and only
  the mtimes prove it ran that way.
- **Peak runs:** every record has `affinity` [4..9] and `equal` true.
- **Programs:** three distinct sha256 values (build 139, img-c, img-k2), each `revision` equal to its commit, and no counter code in either measured tree.
- **Commands:** the GATE and PEAK command lines are printed in spike-c2.md and asserted to name their image, because the records do not.

**The acceptance's time budget.** Measured now:
- `graph()` takes 0.6 s per trace, and there are 24 traces in names mode (2 tags × 2 benches × 6), so about 15 s.
- About 20 header reads and 40 small JSON reads add little.
- That gives about 1 minute against 900 s (estimate, from the measured parse time).

### 2.8 Cases and the planted-bug table

Spike mode: planted bugs are computed, or held by the compiler and greps.

| Behaviour | Planted bug | What catches it |
|---|---|---|
| no column copied out of a table | `column_into` kept or re-added | the compiler (the trait has no such method), then the grep: no `column_into` in the executor at K2 |
| no list of cells in the kernel | a `Vec<CellWord>` or `Vec<u64>` filled from cursor reads in antijoin_kernel.rs (C's, or the round-2 draft's) | greps at K2: no `Vec<CellWord>`, `Vec<u64>`, `sort_unstable` or `.dedup(` in antijoin_kernel.rs; the K2 diff adds no line there with `.at(`, `.extend(` or `.collect(` |
| the store lends the keys | the kernel calling `distinct`, or reading the column itself | greps: `store.keys(` and `words_of(&keys)` present, no `distinct(` in antijoin_kernel.rs |
| the keys are build 139's | a dedup without the sort (probe order and `subset` order change) | the five gates byte-equal; grep: `sort_unstable` and `dedup` present in table_store.rs's `keys` |
| the view copies nothing | `words_of` collecting into a new Vec | grep: `from_raw_parts` in table_store.rs; the `unsafe {` count rises from C's 2 to exactly 3 |
| the view is sound | `CellWord` without `repr(transparent)` | the K2 diff to types.rs is exactly the one added `#[repr(transparent)]` line |
| the same keys, in the same order | the dedup dropped (duplicate probes) or the sort dropped (probe order, `subset` order) | the five gates, byte-equal |
| the measured programs carry no counter | `CROSSED` left in RV or K2 | grep on both measured trees |
| the program is its commit | a stale or copied image | three distinct sha256 values, `revision` = commit |
| a pass is a real run, run in order | a copied trace, or a resumed run out of order | distinct pids; strictly rising `cg.verified` mtimes in PLACE order |
| one CPU set | an unpinned pass or peak run | `cpus` and `affinity` asserts; price-root-split refuses mixed sets |
| a verdict on a rounding edge | +0.5014% printed as +0.500 | RESULT from unrounded `pct` |
| crate verdict stable | a line shift moving Ir between mapped crates | names mode, map frozen |
| not observable at the seam | which image a GATE or PEAK record ran | the command lines recorded and asserted; "not provable from the records" under Not checked |

### 2.9 Enforcement

| Boundary | What holds it |
|---|---|
| nothing copies a column out of a table | the compiler (the method is deleted from `TableRead`) |
| operators own no list of cells; the store lends the keys | the borrow checker (the guard borrows the store, so it cannot outlive the call), then the acceptance greps (a throwaway; the target holds it with Tastemaker's `no-cell-copies`, tm-entries.md section 6, unchanged) |
| the one `unsafe` view | `#[expect(unsafe_code, reason)]` (the executor sets `unsafe_code = "warn"`, Cargo.toml:54) and the `unsafe {` count |
| measured trees carry no counter; each commit touches only its files | the acceptance (greps, file allow-list) |

The counter build is dropped (PM decision 2). With the method deleted from the trait, a count of `column_into` can only be 0, and the compiler holds it (criterion 9). No Tastemaker asset is needed (nothing lands). `tm check` does not apply, because no port
or use case is added.

### 2.10 Smallest version

Commit K2 changes four files: about 4 lines in antijoin_kernel.rs; about 35 in table_store.rs (`LentKeys`, `KEY_POOL`, `keys`, `words_of`, minus the two `column_into`s);
about 4 in table_port.rs; and 1 in language types.rs. There is no new script, test or dependency (criteria 18, 19).

---

## 3. The build plan

**Fixed values:**
```
B=/workspaces/ryo-poc-evidence/next/build   W=/workspaces/ryo-spike-table   T=/workspaces/idiomatic-target/ryo-spike-table
PACK: TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff
MAP:  PRICE_CRATE_MAP=$B/one-engine/runs/price-line/sc2-crate-map.tsv
```
**Commands** (ARM `c|k2`; REV `d98af47df8637031d793c7ef54a67c4df391d2fa` for c, the full id of K2 for k2):
- **BUILD**: `bash $B/ports/wait-timing-window.sh spike-table && IMAGES_TARGET=$T/target bash $B/codex/lane.sh build bash $B/one-engine/scripts/build.sh REV $T/img-ARM vec`
- **GATE**: `bash $B/ports/wait-timing-window.sh spike-table && flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env <PACK> ONE_PATH_IMAGES=$T/img-ARM taskset -c 4-9 python3 -IB $B/one-engine/scripts/price.py gate sc2-ARM django pandas fastapi dagster cases`
- **PEAK** (after GATE): `bash $B/ports/wait-timing-window.sh spike-table && env <PACK> ONE_PATH_IMAGES=$T/img-ARM taskset -c 4-9 python3 -IB $B/one-engine/scripts/price.py pairs sc2-ARM fastapi dagster`
- **COUNT**: `bash $B/ports/wait-timing-window.sh spike-table && env <PACK> PRICE_COMPARE_TAG=sc2-ARM PRICE_ALLOW_UNEQUAL=1 nice -n 10 python3 -B $B/one-engine/scripts/price-line-run.py REV $T/img-ARM cg fastapi dagster`
  (`-B` and not `-IB`, as in C: under `-I`, `import price` fails.)
- **SPLIT**: `env <MAP> PRICE_BY_CRATE=1 PRICE_CRATE_BY=names MECH_PROJECT=BENCH OUT_NAME=CRATE-SPLIT-BENCH.md python3 -B $B/one-engine/scripts/price-root-split.py sc2-ARM`
- **MALLOC** (informational): `python3 -B $B/one-engine/scripts/price-malloc-calls.py sc2-ARM BENCH`

The GATE and PEAK lines are written into spike-c2.md exactly as run, with `$B`, `$T` and `<PACK>` expanded (`COMMAND` lines).

**Order, proofs and times:**
0. `df -h /workspaces` (474 GB free when scoped; stop below 50 GB). `git -C /workspaces/idiomatic-public-benchmark worktree add /workspaces/ryo-spike-table claude/spike-table-port`.
   Check the inputs as C did: the four `g59latest63-<c>.root` files under `$B/corpora/`, the three restored checkouts with an empty porcelain, and
   `runs/fmx77-restore-{django,pandas,fastapi}-gate.json` equal and archived_equal.
1. **Commit RV.** Proof: `git diff d98af47df8 HEAD` is empty. Then BUILD c, GATE c, and start COUNT c (about 135 minutes: 6 × 19 minutes for dagster, scope-table-spike-c.md:36,
   plus 6 × 3.5 minutes for fastapi).
2. **Commit K2** (2.3), exactly as pinned. Proof: the package-scoped compile check of the executor (`column_into` gone, `keys` used, everything compiles), then BUILD k2 (made after BUILD c has
   printed IMAGES-DONE) and GATE k2. Then COUNT k2 (about 135 minutes, interleaving pass by pass with c).
3. PEAK c and PEAK k2 (about 10 minutes each).
4. After both COUNTs: copy the map (2.7), then SPLIT and MALLOC per tag and bench. Time one dagster SPLIT and record its wall time in spike-c2.md.
5. **Write spike-c2.md**, run the acceptance from `$W`, and report `df -h /workspaces`. Leave `$T`. The PM removes `$T`, the worktree and the branch by exact path. The builder
   deletes nothing.

Total: about 4.5 hours of serialized Callgrind (two pairs), plus about 30 minutes of builds and gates and 20 minutes of peak runs, so about 5.3 hours.
**Proofs only the integrator can run:** none.

**Expected against actual** (expected figures are guesses unless cited):

| # | What | Expected |
|---|---|---|
| H1 | U1 C against build 139, median total | fastapi −0.10 to +0.02%, dagster −0.35 to −0.20% (spike-c.md single counts −0.068% / −0.294%; noise between medians 0.036%, nc117ab) |
| H2 | U1 crates (names) | PASS: the executor group moves by C's total; the others stay within the noise (nc117ab: at most 0.06%) |
| H3 | U1 peak | within ±0.3% (C changes no retained structure) |
| H4 | K2 against build 139 | as H1, ±0.01%. The store's fill (a `map` into `CellWord`, vectorised like a memcpy) replaces `clone`, the sort and dedup are the same, and the pool saves up to 119,471 allocations on dagster |
| H5 | K2 against C | about −0.01% on dagster: one list of 2,007,200 cells and 119,471 allocations fewer (spike-c.md:38); fastapi about 0 (17,380 calls) |
| H6 | K2 peak | as H3 |

**spike-c2.md, the required lines**, before the first `## ` heading:
```
NOT TESTED variant_c_17: the 17 ids of spike-c.md, places unchanged (native_get .. distinct_interp)
NOT TESTED probe_keys_type: Exec::probe and its 7 callees keep keys: &[u64] (mechanisms.md M7); the store's lent &[CellWord] reaches them through words_of (decision 1)
NOT TESTED knock_set: knock's right-key hash set (antijoin_kernel.rs:185) is unchanged
RESULT U1: PASS|FAIL
RESULT K2: PASS|FAIL
BRANCH: claude/spike-table-port
CPUS 4,5,6,7,8,9
BASE: /workspaces/ryo-reference-images/2a207464c/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
SPIKE-C: /workspaces/idiomatic-target/ryo-spike-table/img-c/vec sha256 <64 hex> rev d98af47df8637031d793c7ef54a67c4df391d2fa
SPIKE-K2: /workspaces/idiomatic-target/ryo-spike-table/img-k2/vec sha256 <64 hex> rev <K2 = HEAD, 40 hex>
CRATE_MAP /workspaces/ryo-poc-evidence/next/build/one-engine/runs/price-line/sc2-crate-map.tsv sha256 <64 hex>
INPUTS <fastapi|django|pandas|dagster> root=<path>                                        (4)
PASSES <sc2-c|sc2-k2> <fastapi|dagster> old=<n>,<n>,<n> entry=<n>,<n>,<n>                  (4; passes 1, 2, 3)
COUNT <C|K2> <fastapi|dagster> b139=<median> spike=<median> delta=<+|-x.xxx>% crates=PASS|FAIL   (4)
SPREAD <C|K2> <fastapi|dagster> b139=<x.xxx>% spike=<x.xxx>%                              (4)
PEAK <C|K2> <fastapi|dagster> b139=<x.xxx> spike=<x.xxx> delta=<+|-x.xxx>%                 (4; MiB, medians of 5)
COMMAND GATE <c|k2>: <the exact command line run>                                          (2)
COMMAND PEAK <c|k2>: <the exact command line run>                                          (2)
```
The prose sections have these exact headings:
- `## Expected against actual` (H1-H6);
- `## Where the instructions went` (SPLIT's CRATE lines, MALLOC, K2 against C, the timed SPLIT);
- `## What was not exercised`;
- `## Findings for the sheets` (table: `column_into` gone and `Tables::keys` new, a line for api.txt; store: the key pool; operators: the keyed antijoin holds no list);
- `## Forced changes`;
- `## Not checked` (including "ONE_PATH_IMAGES of a GATE or PEAK record is not provable from the record").

**What does not apply, because nothing lands:** red-then-green tests, unit tests, Tastemaker assets and `tm check`, the api.txt listing match, semver, docs (criteria 12-16),
CI, PR, push, census ratchets, and the TypeScript, Rust and Tastemaker images.

**Criteria met (by number).**
- 1: the store's list of methods shrinks, and the kernel changes alone.
- 2: edited in place, with one key list, the store's.
- 3: `Copy` cursors, no `dyn`.
- 4: priced at the seam.
- 6: one way to read a column.
- 7: five workloads byte-equal for both images.
- 8: both RESULTs are recomputed.
- 9: the compiler first, then greps.
- 10: an approved throwaway.
- 17: pinned, alternated medians; pids and mtimes.
- 18: the gate's scripts.
- 19: about 45 lines.
- 20: no cells leave the store.
- 21: n/a.
- 5 and 11-16: n/a (flat throwaway).

ACCEPTANCE:
set -euo pipefail
S=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain/table/spike-c2.md
R=/workspaces/ryo-poc-evidence/next/build
C=d98af47df8637031d793c7ef54a67c4df391d2fa
CC=98fd2fdee96fd9734a6dac8b3a2f2613535d7d0e
X=crates/ryo/crates/executor/src
F=$X/finish
SDK=crates/ryo/crates/sdk/src
test -f "$S"
test "$(git rev-parse --abbrev-ref HEAD)" = claude/spike-table-port
test -z "$(git branch -r --contains HEAD)"
test -z "$(git config --get branch.claude/spike-table-port.remote || true)"
K2=$(sed -n 's/^SPIKE-K2: .* rev \([0-9a-f]\{40\}\)$/\1/p' "$S")
test -n "$K2"
test "$K2" = "$(git rev-parse HEAD)"
RV=$(git rev-parse "$K2^")
test "$(git rev-parse "$RV^")" = "$CC"
test -z "$(git diff "$C" "$RV")"
LT=crates/ryo/crates/language/src/domain/facts/types.rs
test -z "$(git diff --name-only "$RV" "$K2" -- . ":!$F/table_port.rs" ":!$F/table_store.rs" ":!$F/antijoin_kernel.rs" ":!$LT")"
test "$(git diff -U0 "$RV" "$K2" -- "$LT" | grep -E '^[+-][^+-]' | tr -d ' ')" = "+#[repr(transparent)]"
# no counter in either measured tree (img-c is built from C, whose tree is RV's)
for REV in "$C" "$K2"; do
  test -z "$(git grep -n -E 'CROSSED|fn crossed|TABLE_PORT_CROSSED' "$REV" -- "$X" "$SDK" || true)"
done
# column_into gone; the store builds and lends the one key list; the kernel builds no list of cells
test -z "$(git grep -n -F 'column_into' "$K2" -- "$X" || true)"
git grep -q -F 'store.keys(l, ColumnNumber(pr.lk[0] as u32))' "$K2" -- "$F/antijoin_kernel.rs"
git grep -q -F 'words_of(&keys)' "$K2" -- "$F/antijoin_kernel.rs"
test -z "$(git grep -n -E 'Vec<CellWord>|Vec<u64>|sort_unstable|\.dedup\(|distinct\(' "$K2" -- "$F/antijoin_kernel.rs" || true)"
test -z "$(git diff "$RV" "$K2" -- "$F/antijoin_kernel.rs" | grep -E '^\+' | grep -E '\.at\(|\.extend\(|\.collect' || true)"
# scope review round 2 (S6), PM 29 Nov: pin the kernel diff exactly: only these two added lines, nothing else added
test "$(git diff -U0 "$RV" "$K2" -- "$F/antijoin_kernel.rs" | grep -E '^\+[^+]' | sed -E 's/^\+[[:space:]]*//' | sort)" = "$(printf '%s\n' 'ex.probe(f, run, p, pr.right, pr.rk[0], words_of(&keys))?' 'let keys = store.keys(l, ColumnNumber(pr.lk[0] as u32));' 'use super::table_store::{Prepared, Store, rows_of, shape_of, words_of};' | sort)"
test -z "$(git diff "$RV" "$K2" -- "$F/antijoin_kernel.rs" | grep -E '^\+' | grep -E 'to_vec|to_owned|clone\(|\.push\(|\.cell\(|Vec::' || true)"
git grep -q -E 'fn keys\(&mut self, table: &Self::Table, column: ColumnNumber\) -> Self::Keys<.?_?>' "$K2" -- "$F/table_port.rs"
git grep -q -F 'list.sort_unstable();' "$K2" -- "$F/table_store.rs"
git grep -q -F 'list.dedup();' "$K2" -- "$F/table_store.rs"
test "$(git grep -h -c -F 'from_raw_parts' "$C" -- "$F/table_store.rs")" = 1
test "$(git grep -h -c -F 'from_raw_parts' "$K2" -- "$F/table_store.rs")" = 2
test "$(git grep -h -c -F 'unsafe {' "$K2" -- "$X" | awk '{s+=$1} END {print s+0}')" = 3
test -z "$(git grep -n -E 'dyn +(Table(Port|Read|Write)|ColumnRead)' "$K2" -- "$X" || true)"
python3 - "$S" "$R" "$K2" <<'PY'
import hashlib, json, os, re, statistics, subprocess, sys
from pathlib import Path
S, R, K2 = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
C = "d98af47df8637031d793c7ef54a67c4df391d2fa"
E, I, PL, SCR = R / "one-engine/runs", R / "redo-int/runs", R / "one-engine/runs/price-line", R / "one-engine/scripts"
L, T = "/workspaces/ryo-reference-images/2a207464c", "/workspaces/idiomatic-target/ryo-spike-table"
CPUS, BENCHES, MAP = "4,5,6,7,8,9", ("fastapi", "dagster"), PL / "sc2-crate-map.tsv"
t = S.read_text()
top = t.split("\n## ", 1)[0]
def one(pat):
    m = re.findall(pat, top, re.M)
    assert len(m) == 1, ("expected exactly one line before the first heading", pat, len(m))
    return m[0]
for h in ("Expected against actual", "Where the instructions went", "What was not exercised", "Findings for the sheets", "Forced changes", "Not checked"):
    assert f"\n## {h}\n" in t, ("missing section", h)
assert "ONE_PATH_IMAGES" in t.split("\n## Not checked\n", 1)[1], "Not checked must name the unprovable image of GATE/PEAK records"
for i in ("variant_c_17", "probe_keys_type", "knock_set"):
    one(rf'^NOT TESTED {i}: \S.*$')
one(r'^BRANCH: (claude/spike-table-port)$')
assert one(r'^CPUS (\S+)$') == CPUS
def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()
b139 = one(rf'^BASE: {L}/vec sha256 ([0-9a-f]{{64}})$')
assert b139 == "e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d" == sha(f"{L}/vec")
shas = {b139}
for key, d, rev in (("SPIKE-C", "img-c", C), ("SPIKE-K2", "img-k2", K2)):
    s, r = one(rf'^{key}: {T}/{d}/vec sha256 ([0-9a-f]{{64}}) rev ([0-9a-f]{{40}})$')
    assert r == rev and sha(f"{T}/{d}/vec") == s and Path(T, d, "revision").read_text().strip() == rev, (key, "sha256 or revision differs")
    shas.add(s)
assert len(shas) == 3, "build 139, img-c and img-k2 must be three different programs"
assert one(rf'^CRATE_MAP {MAP} sha256 ([0-9a-f]{{64}})$') == sha(MAP), "the frozen crate map changed"
assert any(l.startswith("# moves-sha256 ") for l in MAP.read_text().splitlines()[:3]), "the frozen map is not a generated map"
for c in ("fastapi", "django", "pandas", "dagster"):
    root = one(rf'^INPUTS {c} root=(\S+)$')
    assert (I / f"g59latest63-{c}.root").read_text().strip() == root and root.startswith(f"{R}/corpora/"), (c, "input root")
    if c != "dagster":
        assert subprocess.run(["git", "-C", root, "status", "--porcelain"], check=True, capture_output=True, text=True).stdout == "", (c, "checkout not pristine")
        g = json.loads((E / f"fmx77-restore-{c}-gate.json").read_text())
        assert g["equal"] is True and g["archived_equal"] is True, (c, "build 139 not equal to the archived reference")
for arm, verb, workloads in (("c", "gate", "django pandas fastapi dagster cases"), ("k2", "gate", "django pandas fastapi dagster cases"), ("c", "pairs", "fastapi dagster"), ("k2", "pairs", "fastapi dagster")):
    line = one(rf'^COMMAND {"GATE" if verb == "gate" else "PEAK"} {arm}: (.+)$')
    for need in (f"ONE_PATH_IMAGES={T}/img-{arm} ", "taskset -c 4-9 ", f"price.py {verb} sc2-{arm} {workloads}"):
        assert need in line, (arm, verb, "command line lacks", need)
def gates(tag):
    for w in ("django", "pandas", "fastapi", "dagster", "cases"):
        g = json.loads((E / f"{tag}-{w}-gate.json").read_text())
        if not (g["equal"] is True and g["returncode"] == 0):
            return False
        if w in ("django", "pandas", "fastapi") and g["archived_equal"] is not True:
            return False
    return True
adjudicated = (E / "dagster-ruff-adjudicated.findings.jsonl").read_bytes()
PLACE = {("old", 1): 1, ("entry", 1): 2, ("entry", 2): 3, ("old", 2): 4, ("old", 3): 5, ("entry", 3): 6}
def arm(tag, bench, name, images):
    totals, pids, stamps = [], [], {}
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
        stamps[PLACE[(name, n)]] = os.stat(d / "cg.verified").st_mtime_ns
    return totals, pids, stamps
def pct(a, b):
    return (b - a) / a * 100
def printed(stated, value):
    assert abs(float(stated) - round(value, 3)) < 0.0015, (stated, value)
ok = {}
for name, tag, img in (("C", "sc2-c", "img-c"), ("K2", "sc2-k2", "img-k2")):
    verdict = gates(tag)
    for bench in BENCHES:
        old, po, so = arm(tag, bench, "old", L)
        new, pe, se = arm(tag, bench, "entry", f"{T}/{img}")
        assert len(set(po + pe)) == 6, (tag, bench, "six passes need six pids")
        stamps = so | se
        assert all(stamps[i] < stamps[i + 1] for i in range(1, 6)), (tag, bench, "cg.verified not written in A B B A A B order", stamps)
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
        pnew, pold = [], []
        for rep in range(5):
            for suffix, into in (("", pnew), ("-base", pold)):
                g = json.loads((E / f"{tag}-{bench}-{rep}{suffix}.json").read_text())
                assert g["equal"] is True and g["returncode"] == 0 and g["affinity"] == list(range(4, 10)), (tag, bench, rep, suffix)
                into.append(g["peak_mib"])
        qo, qn = statistics.median(pold), statistics.median(pnew)
        b, s, d = one(rf'^PEAK {name} {bench} b139=(\d+\.\d{{3}}) spike=(\d+\.\d{{3}}) delta=([+-]\d+\.\d{{3}})%$')
        assert abs(float(b) - qo) < 0.0006 and abs(float(s) - qn) < 0.0006, (tag, bench, "peak medians", qo, qn)
        printed(d, pct(qo, qn))
        verdict = verdict and pct(mo, me) <= 0.200 and split.returncode == 0 and pct(qo, qn) <= 0.500
    ok[name] = verdict
for name, label in (("C", "U1"), ("K2", "K2")):
    assert one(rf'^RESULT {label}: (PASS|FAIL)$') == ("PASS" if ok[name] else "FAIL"), (label, "RESULT does not follow from the measurements")
print("ACCEPTED", "U1", "PASS" if ok["C"] else "FAIL", "K2", "PASS" if ok["K2"] else "FAIL")
PY
END ACCEPTANCE

Notes on the acceptance:
- It has no `!` lines (bash ignores errexit for an inverted command), so negative checks use `test -z "$(.. || true)"`.
- It runs `price-root-split.py` 4 times in names mode, 6 trace parses each at 0.6 s measured, so about 1 minute in all. It writes only `CRATE-SPLIT-<bench>.md`.

---

## Decisions for the PM

Made by the PM on 29 Nov and applied: the store lends the key list (decision 1 of the second message); peak is judged for U1 and K2; the counter build is dropped.
One decision remains:

1. **The type at the probe.** The store lends `&[CellWord]` (PM). `Exec::probe` takes `&[u64]`, and so do its 7 callees (fact 4), which M7 keeps. There are two ways to join them
   without a copy: (a) K2 adds `#[repr(transparent)]` to `CellWord` (one line in the language crate) and a zero-copy view `words_of` in the store, one `unsafe`, C's `rows_of`
   pattern; (b) the probe's parameter becomes `&[CellWord]` through all 7 callees, a signature redesign that M7 defers. **Recommend (a)**, with the sheets recording that
   `Exec::probe` takes `&[CellWord]` in operators, so the view disappears in the rebuild. Any conversion that copies is ruled out by decision 1.

## Not checked

- That `price-root-split.py` in names mode accepts tags whose dagster arms carry `UNEQUAL-ALLOWED` (build 139's dagster equals the adjudicated reference, not the
  archive). Its code checks only CPU sets and pass counts.
- That the order of the keys after `sort_unstable` + `dedup` is the same for build 139's `Vec<u64>` and K2's `Vec<CellWord>`. It should be, because `CellWord`'s derived `Ord`
  compares its one `u64`. The gates are the proof.
- That `rustc` accepts `type Keys<'s>: Deref<Target = [CellWord]> where Self: 's` with the guard borrowing `&'s mut Store` while `ex` (another value) is borrowed for `probe`.
  It should, because these are disjoint locals in `over`, but it has not been compiled.
- That `price.py pairs` holds peak noise under 0.5% on dagster: it has never been measured paired. Five repeats per arm are judged by their medians.
- ONE_PATH_IMAGES of a GATE or PEAK record is not provable from the record. It rests on the asserted command lines.

---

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

**REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED).** `column_into` leaves the contract again, with no exception in
no-cell-copies. U1 gains one commit on img-c, K2: the keyed antijoin (`finish/antijoin_kernel.rs:130-133` at `2a207464c`) reads its left
key column through the `Copy` cursor (`TableRead::column`, `ColumnRead::at`) and dedups the keys through the store's `distinct`, in
place of `column_into` and the sort; the CROSSED counters must then show `owned_column_into=0` and `copied_cells=0` on fastapi and dagster.
img-c+K2 is the arm measured against build 139's `vec` by the same RESULT rule; img-c as built is kept as a third arm, so the cost of
the cursor read is K2's difference from img-c.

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

## Scope review, round 2

Round 2 (ROUND=2). It re-grades every row against the narrowed report (U1 and K2), checked against `claude/spike-table-port` at 2a207464c, d98af47df8 and 98fd2fdee9 (read only), mechanisms.md, gate-nocopy.md, gate-outcome.md, gate-repair.md, gate-paths.conf, and the scripts price-line-run.py, price.py, price-root-split.py, price-callgraph.py, build.sh and wait-timing-window.sh. `bash -n` was run on the acceptance and its Python was byte-compiled; both passed. The acceptance itself was not run. Round 1 failed S6 only.

- S1 PASS: U1 is named against the owner's 29 Nov rule: C passed only on the PM's ruling (spike-c.md), and C stays the routing (mechanisms.md M25 KEEP). K2 is named against M6 REMOVED (mechanisms.md:40, checked), whose replacement has never been priced. The cost is stated (about 5.3 h, two serialized Callgrind pairs), and no smaller version gives a pinned pair per RESULT. On overlap: M6's text still says cursor + `distinct`; the scope says PM decision 1 overrides it, and the launch confirms that (note 3). The trunk is only read.
- S2 PASS: The tree, the Interfaces block and the Logical flow with primitives are all present, and they match d98af47df8. `column_into` is at table_port.rs:60 and table_store.rs:206/:244, and its only caller is antijoin_kernel.rs:145 (kernel :144-149). Build 139's form is at antijoin_kernel.rs:130-132@2a207464c. `Store` is a per-call ZST with `type Table = Table`, and the keyed path reads `l` through `OwnedRead`, so `table.cols[..]` in `keys` is the right source. `fact_view::Column::extend_into` keeps callers (finish.rs:3852, fact_view.rs:61), so `dead_code = "deny"` holds after the deletion. The copy sweep misses the other kernel probe-key lists, and criterion 21 is marked n/a (note 1). K2 changes neither, so the build is unaffected.
- S3 PASS: The surface is written as signatures, and the private items are named (LentKeys fields, KEY_POOL). `type Keys<'s> ... where Self: 's` follows C's `Reader<'t>` pattern, whose impl compiles without the where clause (table_store.rs:101). `LentKeys` is public only as the associated type, as `OwnedRead` is, so the existing `unnameable_types`/`private_interfaces` denies are met the same way. `words_of` has a consumer (the kernel). CellWord has one definition (types.rs:289, re-exported at languages.rs:9), so `repr(transparent)` makes the view sound. The guard borrows only `store`, `ex.probe` takes disjoint locals, and `&keys` deref-coerces to `&[CellWord]`, so the design compiles in principle. `tm check` n/a is argued (throwaway, no port or use case).
- S4 PASS: `column_into` is deleted from the trait and from both impls. The keyed read is edited in place, and C's two kernel lists become one store list. There is no switch, alias or second key path, and 2.5 forbids each one by name.
- S5 PASS: Changing how keys are built touches table_store.rs alone (today: antijoin_kernel.rs). The replace-the-store list loses `column_into` from two impls and gains `keys` and `Keys`. That is equal, not shorter as 2.6 says (note 2), and it is no longer than today. `column_into` goes from 4 lines to 0. `unsafe {` rises from 2 to 3, which the PM accepted as recommendation (a).
- S6 FAIL: Round 1's fixes (a)-(d) are applied and hold: names mode in SPLIT and in the acceptance env, the counter grep on C and K2, verdicts from unrounded pct, and cg.verified mtimes in PLACE order. Two new holes let the acceptance accept a K2 that is not the pinned design, so RESULT K2 could price the wrong program. (a) Kernel cell list: the checks at lines 437-438 miss a list built without the grepped tokens, for example `let ks = words_of(&keys).to_vec(); ex.probe(.., &ks)?` or a `.cell(..)`/`.push(..)` loop. That is the PM's named case, 'a kernel still building a cell Vec'. Pin the antijoin_kernel.rs diff instead: the added lines of `git diff -U0 $RV $K2 -- $F/antijoin_kernel.rs` (spaces stripped) are exactly the two pinned body lines plus the `use super::table_store::{.., words_of}` line, and the removed lines are exactly C's :144-149 plus the old use line. (b) Store body: the greps at lines 440-441 are vacuous, because C's table_store.rs already has `sort_unstable` (:139, :154) and `from_raw_parts` (:85), and nothing greps `dedup`. Dropping the sort or the dedup in `keys` is invisible to the gates, because `r` feeds only the `rows()==0` test and knock's key set (antijoin_kernel.rs:156-162; inference: duplicate or reordered right rows leave `keep` unchanged). So the planted-bug rows 'the keys are build 139's' and 'the same keys, in the same order' are not caught as 2.8 claims. Assert `list.sort_unstable();`, `list.dedup();` and `KEY_POOL` in table_store.rs at K2, require `from_raw_parts` to rise from 1 to 2 there, and correct those 2.8 rows to name these greps instead of the gates.
- S7 PASS: Cheapest first: the compiler holds the deleted method, the borrow checker holds the guard, `#[expect(unsafe_code, reason)]` matches the crate's `unsafe_code = "warn"` (Cargo.toml:54), and the acceptance greps hold the rest. No Tastemaker asset is needed (nothing lands), and the target's `no-cell-copies` is named.
- S8 PASS: The criteria are met or argued by number. 5 and 11-16 are n/a for a flat throwaway. 21 is marked n/a when it should be argued (note 1), but that does not change what is built.
- S9 PASS: The scripts exist as named. build.sh refuses an existing OUTDIR/src. The base vec sha256 e7917459.. matches SHA256SUMS, and its revision is 2a207464c. The four input roots are under $B/corpora, and the fmx77 restore gates are equal and archived_equal. No sc2-* outputs exist yet. The spike changes only the executor against 2a207464c. Trace headers carry pid/cmd/summary in the first 8 KB (spc139a), and graph() takes 0.66 s on a 29 MB dagster trace (timed now). A price-root-split refusal is `SystemExit(msg)`: exit 1 with no TOTAL line, which the acceptance asserts against. PLACE matches price-line-run's jobs(). `bash -n` passes, and the embedded Python byte-compiles. The compile-check command should be written out exactly (note 6).
- S10 PASS: Spot-checked antijoin_kernel.rs:130-132@2a207464c (clone, sort_unstable, dedup), spike-c.md:38 (dagster owned_column_into=119471, copied_cells=2007200) and finish.rs:1787@d98af47df8 (`Exec::probe(.., keys: &[u64])`). All hold. Also checked: types.rs:289 (CellWord is not repr(transparent)), finish.rs:4038 (`subset` takes keys in order) and fact 5's parse time. gate-repair.md's lines are off by one (note 7).

Notes for the builder (fix in the first commit, not failures):
1. Copy sweep and one-of-N: other kernels build probe-key lists of cells and keep them. They are band.rs:153-160 and :169-175 (FxHashSet to Vec<u64>, sort), select_kernel.rs:808-819 (pooled `b.keys` from `get`, sort, dedup) and tree_class.rs:60-72. All are unchanged in K2. Add them to the 2.1 sweep, argue criterion 21, and add a 'Findings for the sheets' line: PM decision 1 ('operators never own a Vec of cells') reaches them, and `keys` serves only a stored column.
2. 2.6: the replace-the-store list is equal, not shorter (two `column_into` impls go; `keys` and `Keys` come). Also state that `unsafe {` rises from 2 to 3 under the PM-accepted recommendation (a).
3. mechanisms.md M6 (line 40) still describes K2 as cursor + `distinct`. Record under 'Findings for the sheets' that M6 needs PM decision 1's form (`TablePort::keys`).
4. gate-nocopy.md:14 G2 now reads 'beyond its measured noise floor (was +0.5% until 29 Nov)'. The +0.5% peak bar is the PM's decision 2, not G2's, so reword 2.7.
5. Run PEAK only after both COUNTs have finished, or under `flock -s /workspaces/.quiet.lock` as GATE runs. As written, step 3 can overlap two Callgrind processes on CPUs 4-9, and wait-timing-window.sh only reads the INBOX.
6. Write the K2 compile check out exactly: `cargo check -p idiomatic-sh-ryo-executor` (lane-wrapped).
7. Fact 2 cites gate-repair.md:438-453; the lines are 437-452.
8. Stale images: also assert that `$T/img-<arm>/revision` is older than the first cg.verified of its tag. build.sh already refuses a reused OUTDIR, so only a delete-and-rebuild could swap an image.
9. In LentKeys::drop, use `KEY_POOL.try_with`, so that a guard dropped during thread teardown does not panic.

VERDICT: FAIL

## Scope review, round 3

Round 3 (ROUND=3, BROKEN=the acceptance could accept a wrong K2). This round re-checks S6 and whatever its edits touch. The acceptance was extracted, bash -n passes and the Python byte-compiles; the acceptance was not run. The other rows are carried from round 2.

- S1 PASS: Carried from round 2 (the edits do not touch this row). U1 is named against the owner's 29 Nov rule: C passed only on the PM's ruling (spike-c.md), and C stays the routing (mechanisms.md M25 KEEP). K2 is named against M6 REMOVED (mechanisms.md:40, checked), whose replacement has never been priced. The cost is stated (about 5.3 h, two serialized Callgrind pairs), and no smaller version gives a pinned pair per RESULT. On overlap: M6's text still says cursor + `distinct`; the scope says PM decision 1 overrides it, and the launch confirms that (note 3). The trunk is only read.
- S2 PASS: Carried from round 2 (the edits do not touch this row). The tree, the Interfaces block and the Logical flow with primitives are all present, and they match d98af47df8. `column_into` is at table_port.rs:60 and table_store.rs:206/:244, and its only caller is antijoin_kernel.rs:145 (kernel :144-149). Build 139's form is at antijoin_kernel.rs:130-132@2a207464c. `Store` is a per-call ZST with `type Table = Table`, and the keyed path reads `l` through `OwnedRead`, so `table.cols[..]` in `keys` is the right source. `fact_view::Column::extend_into` keeps callers (finish.rs:3852, fact_view.rs:61), so `dead_code = "deny"` holds after the deletion. The copy sweep misses the other kernel probe-key lists, and criterion 21 is marked n/a (note 1). K2 changes neither, so the build is unaffected.
- S3 PASS: Carried from round 2 (the edits do not touch this row). The surface is written as signatures, and the private items are named (LentKeys fields, KEY_POOL). `type Keys<'s> ... where Self: 's` follows C's `Reader<'t>` pattern, whose impl compiles without the where clause (table_store.rs:101). `LentKeys` is public only as the associated type, as `OwnedRead` is, so the existing `unnameable_types`/`private_interfaces` denies are met the same way. `words_of` has a consumer (the kernel). CellWord has one definition (types.rs:289, re-exported at languages.rs:9), so `repr(transparent)` makes the view sound. The guard borrows only `store`, `ex.probe` takes disjoint locals, and `&keys` deref-coerces to `&[CellWord]`, so the design compiles in principle. `tm check` n/a is argued (throwaway, no port or use case).
- S4 PASS: Carried from round 2 (the edits do not touch this row). `column_into` is deleted from the trait and from both impls. The keyed read is edited in place, and C's two kernel lists become one store list. There is no switch, alias or second key path, and 2.5 forbids each one by name.
- S5 PASS: Carried from round 2 (the edits do not touch this row). Changing how keys are built touches table_store.rs alone (today: antijoin_kernel.rs). The replace-the-store list loses `column_into` from two impls and gains `keys` and `Keys`. That is equal, not shorter as 2.6 says (note 2), and it is no longer than today. `column_into` goes from 4 lines to 0. `unsafe {` rises from 2 to 3, which the PM accepted as recommendation (a).
- S6 FAIL: ROUND=3. FAILs only for something still broken: the acceptance is red on the pinned design. Both round 2 fixes went in and close the stated hole. The kernel diff allows two added lines and greps out to_vec/to_owned/clone(/.push(/.cell(/Vec::. table_store.rs must hold `list.sort_unstable();` and `list.dedup();`, neither of which is in C's file (C has only `kept.sort_unstable()` :154 and `idx.sort_unstable_by` :139). `from_raw_parts` must go from 1 to 2. A K2 that copies the keys in the kernel, or drops the sort or the dedup, is now refused. bash -n passes, and the embedded Python byte-compiles. The new pin is too tight, though, and refuses the correct K2. The kernel calls bare `words_of(&keys)`, and `words_of` lives in table_store.rs. antijoin_kernel.rs imports from table_store only at :8@d98af47df8 (`use super::table_store::{Prepared, Store, rows_of, shape_of};`), and there is no glob re-export. So the pinned design must also change that line, and the diff then has three added lines, so the check at acceptance line 440 can never pass. Round 2's fix named this use line; the applied version dropped it. Fix: add `use super::table_store::{Prepared, Store, rows_of, shape_of, words_of};` to the expected printf set at line 440, and in 2.3 say that this import line changes too. The other imports at :7 stay used (TableRead and ColumnRead in knock, :167-191), so no other line moves.
- S7 PASS: Carried from round 2 (the edits do not touch this row). Cheapest first: the compiler holds the deleted method, the borrow checker holds the guard, `#[expect(unsafe_code, reason)]` matches the crate's `unsafe_code = "warn"` (Cargo.toml:54), and the acceptance greps hold the rest. No Tastemaker asset is needed (nothing lands), and the target's `no-cell-copies` is named.
- S8 PASS: Carried from round 2 (the edits do not touch this row). The criteria are met or argued by number. 5 and 11-16 are n/a for a flat throwaway. 21 is marked n/a when it should be argued (note 1), but that does not change what is built.
- S9 PASS: Carried from round 2. The round 3 edits break no other proof: bash -n is clean and the Python byte-compiles. The one step that cannot be run is the kernel-diff check, which is graded under S6. 
- S10 PASS: Carried from round 2 (the edits do not touch this row). Spot-checked antijoin_kernel.rs:130-132@2a207464c (clone, sort_unstable, dedup), spike-c.md:38 (dagster owned_column_into=119471, copied_cells=2007200) and finish.rs:1787@d98af47df8 (`Exec::probe(.., keys: &[u64])`). All hold. Also checked: types.rs:289 (CellWord is not repr(transparent)), finish.rs:4038 (`subset` takes keys in order) and fact 5's parse time. gate-repair.md's lines are off by one (note 7).

Notes for the builder: round 2's notes 1-9 still stand.

VERDICT: FAIL

## Scope review, round 4

Round 4 (ROUND=4, BROKEN=the acceptance refused the correct K2). This round re-checks S6, and S9's mention of it. The acceptance was extracted, bash -n passes and the Python byte-compiles. The acceptance was not run; its kernel checks were simulated in a scratch repo. The other rows are carried forward.

- S1 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). U1 is named against the owner's 29 Nov rule: C passed only on the PM's ruling (spike-c.md), and C stays the routing (mechanisms.md M25 KEEP). K2 is named against M6 REMOVED (mechanisms.md:40, checked), whose replacement has never been priced. The cost is stated (about 5.3 h, two serialized Callgrind pairs), and no smaller version gives a pinned pair per RESULT. On overlap: M6's text still says cursor + `distinct`; the scope says PM decision 1 overrides it, and the launch confirms that (note 3). The trunk is only read.
- S2 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). The tree, the Interfaces block and the Logical flow with primitives are all present, and they match d98af47df8. `column_into` is at table_port.rs:60 and table_store.rs:206/:244, and its only caller is antijoin_kernel.rs:145 (kernel :144-149). Build 139's form is at antijoin_kernel.rs:130-132@2a207464c. `Store` is a per-call ZST with `type Table = Table`, and the keyed path reads `l` through `OwnedRead`, so `table.cols[..]` in `keys` is the right source. `fact_view::Column::extend_into` keeps callers (finish.rs:3852, fact_view.rs:61), so `dead_code = "deny"` holds after the deletion. The copy sweep misses the other kernel probe-key lists, and criterion 21 is marked n/a (note 1). K2 changes neither, so the build is unaffected.
- S3 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). The surface is written as signatures, and the private items are named (LentKeys fields, KEY_POOL). `type Keys<'s> ... where Self: 's` follows C's `Reader<'t>` pattern, whose impl compiles without the where clause (table_store.rs:101). `LentKeys` is public only as the associated type, as `OwnedRead` is, so the existing `unnameable_types`/`private_interfaces` denies are met the same way. `words_of` has a consumer (the kernel). CellWord has one definition (types.rs:289, re-exported at languages.rs:9), so `repr(transparent)` makes the view sound. The guard borrows only `store`, `ex.probe` takes disjoint locals, and `&keys` deref-coerces to `&[CellWord]`, so the design compiles in principle. `tm check` n/a is argued (throwaway, no port or use case).
- S4 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). `column_into` is deleted from the trait and from both impls. The keyed read is edited in place, and C's two kernel lists become one store list. There is no switch, alias or second key path, and 2.5 forbids each one by name.
- S5 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). Changing how keys are built touches table_store.rs alone (today: antijoin_kernel.rs). The replace-the-store list loses `column_into` from two impls and gains `keys` and `Keys`. That is equal, not shorter as 2.6 says (note 2), and it is no longer than today. `column_into` goes from 4 lines to 0. `unsafe {` rises from 2 to 3, which the PM accepted as recommendation (a).
- S6 PASS: ROUND=4, BROKEN=the pin refused the correct K2. Fixed. The expected set at the acceptance's kernel-diff check now holds the three added lines: the two pinned body lines and `use super::table_store::{Prepared, Store, rows_of, shape_of, words_of};`. Section 2.3 states the import change. Simulated in a scratch repo from antijoin_kernel.rs@d98af47df8, with the acceptance's kernel checks copied verbatim and the acceptance itself not run. The correct K2 (2.3's body in place of :144-149, plus the import at :8) passes the pin, both presence greps, the whole-file negative grep (Vec<CellWord>/Vec<u64>/sort_unstable/.dedup(/distinct(), both added-line negative greps and the column_into grep. The wrong K2s round 2 named all fail: no import (the pin; it would not compile either); `words_of(&keys).to_vec()` on its own line or on the probe line (the pin and the to_vec grep); a `.push(` loop (the pin and the push grep); `distinct(` (the pin, the presence grep and the negative grep); a `.cell(` read (the pin and the cell grep). The table_store.rs checks for a dropped sort or dedup (`list.sort_unstable();`, `list.dedup();`, from_raw_parts 1 to 2) are unchanged from round 3, which verified them. bash -n passes, and the embedded Python byte-compiles.
- S7 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). Cheapest first: the compiler holds the deleted method, the borrow checker holds the guard, `#[expect(unsafe_code, reason)]` matches the crate's `unsafe_code = "warn"` (Cargo.toml:54), and the acceptance greps hold the rest. No Tastemaker asset is needed (nothing lands), and the target's `no-cell-copies` is named.
- S8 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). The criteria are met or argued by number. 5 and 11-16 are n/a for a flat throwaway. 21 is marked n/a when it should be argued (note 1), but that does not change what is built.
- S9 PASS: Carried from round 3. The kernel-diff check, the one step that could not pass in round 3, now passes on the correct K2 (S6). bash -n is clean, and the Python byte-compiles.
- S10 PASS: Carried from rounds 2 and 3 (the round 4 edit does not touch this row). Spot-checked antijoin_kernel.rs:130-132@2a207464c (clone, sort_unstable, dedup), spike-c.md:38 (dagster owned_column_into=119471, copied_cells=2007200) and finish.rs:1787@d98af47df8 (`Exec::probe(.., keys: &[u64])`). All hold. Also checked: types.rs:289 (CellWord is not repr(transparent)), finish.rs:4038 (`subset` takes keys in order) and fact 5's parse time. gate-repair.md's lines are off by one (note 7).

Notes for the builder (adds to rounds 2-3): The acceptance comment above the kernel-diff pin still says 'only these two added lines'. Change it to 'these three added lines (the two body lines and the table_store import)'.

VERDICT: PASS
