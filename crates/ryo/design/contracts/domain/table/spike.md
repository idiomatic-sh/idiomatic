# Table spike: FAIL (variant B, +0.465% fastapi, +0.494% dagster; bar +0.200%)

NOT TESTED native_get: finish.rs:920-962 (`native_get`, fact arm :942); fastapi exclusive Ir 6528723 (0.03%)
NOT TESTED cold_pred: finish/cold_pred.rs:19-163 and :291-390; fastapi exclusive Ir 27493798 (0.14%)
NOT TESTED cold_word: finish/cold_word.rs:26-45; fastapi exclusive Ir 7325483 (0.04%)
NOT TESTED view_key: finish/view_key.rs:18, :24-25, :32-43; fastapi exclusive Ir 1826506 (0.01%)
NOT TESTED view_probe: finish/view_probe.rs:183-192; fastapi exclusive Ir 192549061 (0.95%)
NOT TESTED fact_list: finish.rs:1019-1033 (`fact_list` -> `Index::build_column`, finish.rs:3847); fastapi exclusive Ir 34295830 (0.17%)
NOT TESTED population: finish/population.rs:415-425, :536-548, :551-553, :556-565 (`contains_keys` reads the antijoin's raw left table, passed at antijoin_kernel.rs:101); fastapi exclusive Ir 17766 (0.00%)
NOT TESTED fact_meta: finish.rs:988, :1009, :3578, keyed.rs:163, view_choice.rs:36, emptyprop.rs:245-246; fastapi exclusive Ir n/a
NOT TESTED lent_constructor: reader_run/packet.rs:134-137; fastapi exclusive Ir n/a
NOT TESTED kernel2: select_kernel.rs:1079-1095 and :933-956, `Index::build` finish.rs:3838; fastapi exclusive Ir n/a
NOT TESTED raw_writes: the output writes of finish.rs:1835, :1902, :2975, contribution.rs:371, select_kernel.rs:1091, view_pair.rs:95; fastapi exclusive Ir n/a
NOT TESTED union: union_kernel.rs (whole file); fastapi exclusive Ir 133817726 (0.66%)
NOT TESTED interp_select: select_kernel.rs:114-153 (`holds` through `get`), `Exec::select` finish.rs:2559; fastapi exclusive Ir n/a
NOT TESTED tree: the `Native::Tree`, `Child`, `Location`, `Token` arms of view_cols.rs and `native_get`, cold_bucket.rs, walk.rs, cold_pred's kind and field actions; fastapi exclusive Ir n/a
NOT TESTED file_exclusion: finish/view_input.rs:73-103 (`left.n`, `left.cols[*lc][*i as usize]` at :98; passed the raw `&Rc<Table>` at antijoin_kernel.rs:135); fastapi exclusive Ir 2112 (0.00%)
RESULT: FAIL
VARIANT: B
BRANCH: claude/spike-table-port
BASE: /workspaces/idiomatic-target/ryo-redo-ts/landing-139/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
CONTROL: /workspaces/idiomatic-target/ryo-spike-table/img-ctl/vec sha256 74b296f0f8fa9d5b348d660a1a81f511a59de8d00a1ea118eb7bac60151edc6d rev 2a207464cebad3f30235abc5c9276de4bc6a1e9e
SPIKE: /workspaces/idiomatic-target/ryo-spike-table/img-b/vec sha256 1e4b1801f1e991f4bfe20b84915f1ba66e50c45a03fb7249abb4755ac4c6500f rev 03bc6b2660d629754847bfd69f9a20a4b6556280
SPIKE A (counted, not final): /workspaces/idiomatic-target/ryo-spike-table/img-a/vec sha256 cb11a505c38ae2b67933192c820b8bdf9ef259c38075955a948c43b723942513 rev 574c162c195eeb36fa7942671e9aa60968e9081e
NOISE fastapi run1=20303131334 run2=20305625334 delta=+0.012%
CALIBRATION fastapi base=20303131334 control=20306659056 delta=+0.017%
CALIBRATION dagster base=160569392949 control=160447914121 delta=-0.076%
COUNT A fastapi base=20303131334 spike=20593588471 delta=+1.431%
COUNT A dagster base=160569392949 spike=164122039287 delta=+2.213%
COUNT B fastapi base=20303131334 spike=20397439705 delta=+0.465%
COUNT B dagster base=160569392949 spike=161362807782 delta=+0.494%
CROSSED fastapi read=390874 write=115614 release=0 owned_shape=0 owned_rows=205146 owned_cell=3920561 owned_column_into=17380 owned_matching=0 fact_shape=0 fact_rows=0 fact_cell=1086192 fact_column_into=0 fact_matching=0 gather=86579 finish=89576 row=0 column=0 append=0 gathered_cells=1814121 copied_cells=130286 prepare=36130 owned_cursor=1565084 fact_cursor=130141 owned_at=3829768 fact_at=2559864 cell=5006753 rows=205146 cursor=1695225 at=6389632
CROSSED dagster read=2553470 write=755324 release=0 owned_shape=0 owned_rows=1289169 owned_cell=76843511 owned_column_into=119471 owned_matching=0 fact_shape=0 fact_rows=0 fact_cell=30296803 fact_column_into=0 fact_matching=0 gather=576605 finish=585017 row=0 column=0 append=0 gathered_cells=28733685 copied_cells=2007200 prepare=83900 owned_cursor=22338202 fact_cursor=866865 owned_at=61808973 fact_at=45730599 cell=107140314 rows=1289169 cursor=23205067 at=107539572

## Result and validity

- **FAIL on both benches in both variants.** The final variant, B, is +0.465% on fastapi and +0.494% on dagster
  against build 139 (+0.447% and +0.570% against the control). The bar is +0.200%. A is +1.431% and +2.213%.
- **Validity checks.** NOISE on fastapi is +0.012% (within 0.05%). CALIBRATION on fastapi is +0.017% (within). On
  dagster it is -0.076%: **outside** the bound, as recorded in round 1. Under the scope's literal rule, that miss makes
  the run INVALID. The coordinator ruled (28 Nov) that validity is decided from fastapi's NOISE and control, and both
  pass. Under either reading the verdict is the same: on each bench B's excess is several times any calibration gap
  measured.
- **Findings.**
  - dagster and cases: every arm is byte-equal to its reference (gates True for A, B and the count build; the four
    dagster counts are byte-equal to dagster-ruff-adjudicated).
  - django, pandas and fastapi: every arm is byte-identical to **build 139 on the same inputs** (sha256 2f6f1149... /
    abdbd6e0... / be0d2411..., gate tags spk-139chk, spk-a, spk-b, spk-cnt; the five fastapi Callgrind outputs too).
    But build 139 itself no longer equals the archived references: django is 1 missing and 2 extra, pandas 0 and 1,
    fastapi 30 and 31. Each has an extra `E722` near the top of a file, and the later offsets are shifted
    (`UP031` 3767 -> 3752, `SIM102` 10516 -> 10486). This is a **request problem, not a spike result**: the restored
    checkouts (build/corpora/<c>/root/) differ from the originals that the references were taken on. The gate JSONs
    therefore say `equal: false` on these three workloads, and every fastapi count carries a `cg.unequal-findings`
    (equal to build 139's own output).
- **Acceptance block:** it fails, as it must. It first asserts that spk139a fastapi has no `cg.unequal-findings` (the
  request problem), then the dagster calibration bound and the django/pandas/fastapi gate equality.

## Request history (28 Nov)

1. The fastapi/django/pandas requests were missing (the cleanup removed /workspaces/idiomatic-target/ryo-bench-dagster).
   The coordinator restored them with build/corpora/scripts/restore-corpora.sh.
2. `g59latest63-{fastapi,django,pandas}.root/.files` still named the deleted folder, so every run failed with
   "unavailable project root" (hundreds of CPU seconds each); the first fastapi counts were stopped. The coordinator
   repointed them (originals kept as .before-restore).
3. With the repointed inputs, runs are normal (fastapi about 4 s of CPU in the gate), but their findings differ from the
   archived references, on build 139 as well (point 3 under "Result and validity").

## What was run

| Step | Command (scope section 3) | Result |
|---|---|---|
| 0 | `df -h /workspaces` | 479 G free at the start; worktree on claude/spike-table-port at 2a207464c |
| 1 | COUNT spk139a dagster | 160,569,392,949 Ir, verified |
| 1 | BUILD ctl 2a207464c | 2 min 21 s |
| 2-3 | commits 82c33c260e (contract), 574c162c19 (variant A) | the package-scoped compile check of the executor: no errors |
| 4 | BUILD a, GATE a | 1 min 38 s; dagster True, cases True; django/pandas/fastapi equal to build 139, not to the reference |
| 4 | COUNT spk-ctl and spk-a, dagster | 160,447,914,121 and 164,122,039,287 Ir |
| 5 | NOISE (spk139a, spk139b fastapi); CALIBRATION (spk-ctl, both benches) | +0.012%; +0.017% fastapi, -0.076% dagster |
| 4 | COUNT spk-a fastapi | 20,593,588,471 Ir |
| 6 | commit 03bc6b2660 (variant B: D1 + D2), BUILD b, GATE b, COUNT spk-b (both benches) | 2 min 06 s; gates as A's; 20,397,439,705 and 161,362,807,782 Ir |
| 7 | commit 787ebee244 (counters on B), BUILD cnt, GATE cnt | gates as A's; TABLE_PORT_CROSSED from runs/spk-cnt-{fastapi,dagster}-gate.json |
| check | `price.py gate spk-139chk django pandas fastapi` with ONE_PATH_IMAGES=landing-139 | build 139 also differs from the references, with byte-identical output to every spike arm |

One change to a command: COUNT runs `python3 -B` and not `python3 -IB`. Under `-I`, Python does not put the script's own
folder on `sys.path`, so `price-line-run.py` fails on `import price`. Not in the scope: the build-139 check gate
(tag `spk-139chk`), run to show that the reference differences come from the inputs.

## Expected against actual

| # | What | Expected | Actual |
|---|---|---|---|
| H1 | A: per-cell lent reads in the routed copies | 0 to +1.0% fastapi (upper bound) | fastapi about +0.6% (`Columns::cell` +95/+23 M, `view_cols::cell` +38 M, `Column::at` -26 M); dagster about +1.5% |
| H2 | A: the shape copied per output table | +0.1 to +0.5% | fastapi about +0.5% (`with_rows` +32 M, `write` +13 M, `_rjem_malloc`/`sdallocx` +57 M; 115,614 writes); dagster about +0.75% |
| H3 | widening u32 rows to `RowNumber(usize)` | under 0.02% | not separable: `row_numbers` is inlined, and table_store's own rows in B total 0.05% fastapi and 0.04% dagster |
| H4 | owned-table reads in knock and filter | about 0 | about 0: antijoin_kernel 50 -> 49 M, select_kernel 209 -> 209 M fastapi (control -> B) |
| H5 | B (D1 + D2) in total | within +-0.05% | **+0.447% fastapi, +0.570% dagster against control** |

## Trait methods used and how often crossed (count build = variant B + counters)

See the two CROSSED lines. Never crossed on either bench: `matching`, `append`, `row`, `TableWrite::column`, `release`,
and both readers' `shape`. How to read them:
- `fact_cell` (1.09 M fastapi, 30.3 M dagster) is `view_cols::cell`'s fact arm, which B leaves per cell.
- `owned_cell` (3.9 M / 76.8 M) is mostly ksel_one's dedup, whose sort compares by `cell` (the scope pins this for both
  variants).
- `owned_at`/`fact_at` are the D1 cursors: filters, gathers, and `knock`. Multi-key `knock` takes a cursor per call.
- `gathered_cells` and `copied_cells` count cells. `copied_cells` comes from `column_into`, at the antijoin's keyed read
  only.

The callers listed under "What was not exercised" (their reads routed, their writes not) are inside these counts.

Planted bug computed from the counts (scope 2.9): `dyn TableRead` on the routed reads would add about 5 instructions to
each crossing of `cell` and `at`. That is 11.4 M crossings on fastapi (about 57 M Ir, +0.28%) and 215 M on dagster
(about 1.07 B, +0.67%), so the count would see it on both.

## Where the instructions went (exclusive Ir against control; `callgrind_annotate --auto=no --inclusive=no`)

**B, fastapi +90,780,649 Ir (+0.447%); dagster +914,893,661 Ir (+0.570%).** Three causes:

| Mechanism (F8/F9) | fastapi | dagster |
|---|---|---|
| `view_cols::cell`'s fact arm builds a reader on every cell: `FactRead::from(t).cell(..)` creates an `OnceCell<Shape>` each call and checks it when the value is dropped (unchanged from A; `Columns::cell` itself is flat) | `view_cols::cell` +33 M (about 30 Ir per fact cell, 1.09 M crossings) | `view_cols::cell` +854 M, `'2` +56 M (about 28 Ir per fact cell, 30.3 M crossings) |
| ksel_one's dedup reads by `cell`: its sort compares through the reader, closure 5 against today's closure 2 | +19 +18 -16 -14 M, about +8 M | +434 +369 +53 +51 +47 -341 -311 -45 -45 -39 M, about +0.17 B |
| the writer's initial column size: `Table::with_rows(rows.len())` at the first gather, where today's ksel_one takes `empty` (size 0) and then reserves | `with_rows` +21 M, `Writer::gather` +7 M, `view_cols::gather` -8 M | `with_rows` +289 M, `Writer::gather` +51 M, `empty_rows` -28 M, `antijoin_kernel::gather` -70 M, `view_cols::gather` -133/+54 M |
| inlining and order effects | `eval_body` -16 M, `fixed_word` -15/+7 M, path compares +20 M | `eval_body'2` -260 M, `ksel_one` -116/-28 M |

**A, fastapi +286,929,415 Ir; dagster +3,674,125,166 Ir.**
- Per-cell lent reads: A's `FactRead::cell` goes through `Columns::cell` (fact_view.rs:82-98), which bumps the column's
  read counter on every cell and translates the whole column at an eighth of its rows (where `get` counts once per call
  and uses a quarter), so whole-column translation fires at a different point. fastapi about +0.13 B, dagster about
  +2.4 B.
- The shape copied per write: fastapi about +0.1 B, dagster about +1.2 B.
- The rest is the B rows above.

Per-group exclusive sums, control / A / B, fastapi (millions): view_cols 330 / 358 / 362; fact_view 147 / 244 / 147;
select_kernel 209 / 209 / 209; antijoin_kernel 50 / 49 / 49; symbol_predicate 21 / 21 / 21; `_rjem_malloc`
668 / 699 / 675; memcpy 376 / 383 / 378; table_store 0 / 22 / 11. dagster (billions): view_cols 7.40 / 8.26 / 8.24;
fact_view 2.67 / 4.25 / 2.68; select_kernel 2.454 / 2.456 / 2.454; antijoin_kernel 0.74 / 0.69 / 0.69; `_rjem_malloc`
2.14 / 2.33 / 2.15; memcpy 2.18 / 2.23 / 2.19; table_store 0 / 0.15 / 0.06.

## NOT TESTED shares (the lines at the top)

Each share is taken from the spk139a fastapi trace (`callgrind_annotate --auto=no --inclusive=no --threshold=100`): the
sum of the exclusive Ir of the rows whose name matches the step-8 pattern, with thousands separators removed, divided by
the trace's total, 20,303,131,334. `--auto=no` matters: by default the auto-annotated source lines follow, and they
match the patterns too (images.sh's shared `out/src` also means those lines show another arm's code). Each share is a
lower bound: in a fat-LTO, one-codegen-unit image, inlined code is charged to its caller. `cold_pred::` also matches
its types' drop glue, and `view_probe::`/`file_exclusion` also match generic instances such as `cursor::<..>` closures.
dagster's shares, from its spk139a trace: native_get 0.09%, cold_pred 0.37%, cold_word 0.03%, view_key 0.01%,
view_probe 1.96%, fact_list 0.21%, population 0.00%, union 0.98%, file_exclusion 0.00%. The fastapi counts ran on the
restored corpus, whose output differs from the archived reference by 30/31 findings of 2,802.

## What was not exercised

- Methods: `matching`, `append`, `row`, `TableWrite::column`, `release`, `shape` (0 crossings on both benches); the tree
  traits.
- Copies: the fifteen NOT TESTED lines at the top. The sheet's marks for per-cell filter reads over lent columns and for
  key reads become "partly exercised; NOT TESTED copies: native_get, cold_pred, cold_word, view_key, view_probe,
  fact_list, population, file_exclusion".
- Routed reads whose writes are not routed: the `view_cols::cell` callers (finish.rs:2509, :3425, :4026, :4029,
  view_input.rs:126, view_key.rs:40, antijoin_kernel.rs:118, view_cols' own `holds` at :74-81, and `gather_ids`' tree
  branch at :154) and the `view_cols::gather` callers (finish.rs:1835, :2975, contribution.rs:371, select_kernel.rs:1091,
  view_pair.rs:95, `gather_ids` at finish.rs:1902). Their output columns are still written raw.
- The old interpreter antijoin `Exec::antijoin` (finish.rs:2491-2550, behind `VEC_OLD_ANTIJOIN`) is untouched, behind
  the switch, and never run by the measured image (share 0).

## Forced changes

None beyond D1 and D2, written exactly as in 2.3:
- D1: `pub trait ColumnRead { fn at(&self, row: RowNumber) -> CellWord; }`; added to `TableRead`:
  `type Column<'c>: ColumnRead where Self: 'c;` and `fn column(&self, column: ColumnNumber) -> Self::Column<'_>;`. They
  were needed because `cell` resolves the lent column on every call. No slice is handed out: `OwnedColumn`'s field is
  private, and the lent cursor is `fact_view::Column`.
- D2: `type Shape;` and `fn prepare(&mut self, shape: &Shape) -> Self::Shape;`; `fn write(&mut self, shape: &Shape) ->
  Self::Writer;` became `fn write(&mut self, shape: &Self::Shape) -> Self::Writer;`. This was needed because writing
  from a lent `&Shape` copies the names and types into every table.

## Departures from the scope (none changes the contract)

- Commit 1 carries `pub mod table_port;` only, and `pub mod table_store;` comes with commit 2, so each commit compiles.
- `table_store::shape_of` is the free conversion function. The writer's table is taken by a private free function,
  `table_of`, so no type gains an inherent method.
- ksel_one's dedup column list is a thread-local `Vec<ColumnNumber>` (`ALL_COLS`), because `K` gains exactly four
  fields.
- The keyed read's `column_into` fills a `Vec<CellWord>`, which is copied into the `Vec<u64>` that `Exec::probe` takes:
  one more allocation than today's `clone`.
- B's multi-key `knock` takes a cursor per call (`column(c).at(r)`), not one per key.
- The count commit also counts `prepare`, `column` (cursor) and `at`.

## The `.cols` census outside the store

188 lines in 34 files (206 in 35 at 2a207464c): antijoin_kernel.rs 9 -> 0, select_kernel.rs 16 -> 7. This is the scope's
expected figure.

## Findings for the table sheet

- F1: a lent fact has kinds but no column names; `FactRead::shape()` panics. It was never called.
- F2: `RowNumber(pub usize)` against u32 row lists; the spike widens through `row_numbers`, and the cost cannot be
  separated from its callers.
- F3: `read(&self)` beside `write(&mut self)`: ksel_one opens its second writer before its reader. A reader that holds
  an `OnceCell<Shape>` has drop glue, so its borrow of the store lasts to the end of its scope, and every routed function
  needed an explicit block before the next `write` or `gather(&mut store, ..)`.
- F4: `gather` twice on one writer is undefined; the spike calls it once.
- F5: the lent reader is `FactRead::from(fact)`, named directly, not obtained through `TablePort`.
- F6: cold_pred's per-row `dyn Fn` stays; not measured.
- F7: the population's `Words` blocks are a third stored layout, absent from the draft.
- F8: a reader that carries state, here the `OnceCell<Shape>` that answers `shape()`, costs about 28-30 Ir each time one
  is built on a per-cell path: `view_cols::cell`'s `FactRead::from(t).cell(..)`, +33 M fastapi and +0.9 B dagster in B.
  Either `shape` should not live on the reader, or per-cell callers must hold one reader per call site, not one per
  cell.
- F9: D1 and D2 recover what they target: fact_view and the allocator are back at the control's figures on both
  benches. B's remaining +0.45% to +0.57% comes from three uses of the contract, as found:
  - the per-cell reader in `view_cols::cell` (F8);
  - ksel_one's dedup reading by `cell` inside its sort;
  - the writer's initial column size (`with_rows(rows.len())` at the first gather, against today's `empty` then
    `reserve`).

  None of these is the cursor or the prepared shape. Whether removing them brings B under +0.200% is untested; that
  needs a re-scope.

## Not checked

- Whether the -0.076% dagster calibration gap is run-to-run variance; dagster has never been counted twice.
- Findings against the archived references on django, pandas and fastapi: the restored corpora differ. The spike arms
  were checked against build 139 on the same inputs instead.
- Whether the three causes in F9, removed, would bring B under the bar.
