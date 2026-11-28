# Table spike: INVALID and BLOCKED (no RESULT line; scope section 2.8 and step 5)

NOT TESTED native_get: finish.rs:920-962 (`native_get`, fact arm :942); fastapi not counted (request missing); dagster exclusive Ir 150887043 (0.09%)
NOT TESTED cold_pred: finish/cold_pred.rs:19-163 and :291-390; fastapi not counted (request missing); dagster exclusive Ir 598242457 (0.37%)
NOT TESTED cold_word: finish/cold_word.rs:26-45; fastapi not counted (request missing); dagster exclusive Ir 41856991 (0.03%)
NOT TESTED view_key: finish/view_key.rs:18, :24-25, :32-43; fastapi not counted (request missing); dagster exclusive Ir 13404594 (0.01%)
NOT TESTED view_probe: finish/view_probe.rs:183-192; fastapi not counted (request missing); dagster exclusive Ir 3146683908 (1.96%)
NOT TESTED fact_list: finish.rs:1019-1033 (`fact_list` -> `Index::build_column`, finish.rs:3847); fastapi not counted (request missing); dagster exclusive Ir 333798899 (0.21%)
NOT TESTED population: finish/population.rs:415-425, :536-548, :551-553, :556-565 (`contains_keys` reads the antijoin's raw left table, passed at antijoin_kernel.rs:101); fastapi not counted (request missing); dagster exclusive Ir 234133 (0.00%)
NOT TESTED fact_meta: finish.rs:988, :1009, :3578, keyed.rs:163, view_choice.rs:36, emptyprop.rs:245-246; fastapi exclusive Ir n/a
NOT TESTED lent_constructor: reader_run/packet.rs:134-137; fastapi exclusive Ir n/a
NOT TESTED kernel2: select_kernel.rs:1079-1095 and :933-956, `Index::build` finish.rs:3838; fastapi exclusive Ir n/a
NOT TESTED raw_writes: the output writes of finish.rs:1835, :1902, :2975, contribution.rs:371, select_kernel.rs:1091, view_pair.rs:95; fastapi exclusive Ir n/a
NOT TESTED union: union_kernel.rs (whole file); fastapi not counted (request missing); dagster exclusive Ir 1577303217 (0.98%)
NOT TESTED interp_select: select_kernel.rs:114-153 (`holds` through `get`), `Exec::select` finish.rs:2559; fastapi exclusive Ir n/a
NOT TESTED tree: the `Native::Tree`, `Child`, `Location`, `Token` arms of view_cols.rs and `native_get`, cold_bucket.rs, walk.rs, cold_pred's kind and field actions; fastapi exclusive Ir n/a
NOT TESTED file_exclusion: finish/view_input.rs:73-103 (`left.n`, `left.cols[*lc][*i as usize]` at :98; passed the raw `&Rc<Table>` at antijoin_kernel.rs:135); fastapi not counted (request missing); dagster exclusive Ir 70247 (0.00%)
STATUS: INVALID (CALIBRATION dagster -0.076%, bound 0.05%) and BLOCKED (fastapi, django and pandas requests missing)
VARIANT: A (B written and compiled, not built: see "Variant B")
BRANCH: claude/spike-table-port
BASE: /workspaces/idiomatic-target/ryo-redo-ts/landing-139/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
CONTROL: /workspaces/idiomatic-target/ryo-spike-table/img-ctl/vec sha256 74b296f0f8fa9d5b348d660a1a81f511a59de8d00a1ea118eb7bac60151edc6d rev 2a207464cebad3f30235abc5c9276de4bc6a1e9e
SPIKE: /workspaces/idiomatic-target/ryo-spike-table/img-a/vec sha256 cb11a505c38ae2b67933192c820b8bdf9ef259c38075955a948c43b723942513 rev 574c162c195eeb36fa7942671e9aa60968e9081e
NOISE fastapi: not run (fastapi request missing)
CALIBRATION fastapi: not run (fastapi request missing)
CALIBRATION dagster base=160569392949 control=160447914121 delta=-0.076%
COUNT A fastapi: not run (fastapi request missing)
COUNT A dagster base=160569392949 spike=164122039287 delta=+2.213%   (against control: +2.290%)
CROSSED: not run (the count commit is written, not built; its gate needs the five workloads)

## The two stops

1. **CALIBRATION failed on dagster.** 2a207464c rebuilt by the same images.sh call (control) counts 121,478,828 Ir
   (-0.076%) fewer than landing-139 on dagster. The scope's bound is 0.05%, so under step 5 the measurement is INVALID.
   The difference is in `std::path::compare_components` and `Components::next` (about -113 M together) and
   `pair_checks::ReservedWords::text` (about -3 M net, with large swings between its call-depth variants). The rest is
   `grow_one` symbols renamed by code folding (net about 0). Path comparison counts that depend on input order suggest
   run-to-run variance (an unseeded hash order feeding a sort) rather than a code difference. But dagster has never
   been counted twice, and NOISE (fastapi) could not run, so this is not established. Not checked.
2. **The fastapi, django and pandas requests are gone.** `price.py inputs` and `price-line-run.py` get them from
   `redo-honest/scripts/req.py`, which globs
   `/workspaces/idiomatic-target/ryo-bench-dagster/benchmark/python/ruff/bench/state/trial-*/*/candidate/request.json`.
   That folder no longer exists (`/workspaces/idiomatic-target` now holds only ryo-redo-empty, ryo-redo-ts, ryo-tm-map,
   ryo-warm and images-target besides this spike). `req.py` prints an empty line, and both tools fail with
   `IsADirectoryError: '.'`. The last gate that read them ran on 2026-11-27 at 14:11. Dagster and cases read a request
   tracked in git (corpora/dagster/runs/dagster-request.json), so they still run. NOISE, both fastapi counts and the
   django, pandas and fastapi gates cannot run. No substitute request was used.

**Variant A fails on dagster whatever the calibration says.** +2.213% against build 139 and +2.290% against the
control are about thirty times the calibration gap and eleven times the +0.200% bar. Under the scope (decision 3),
variant B is next. It is written and compiles, but it is not committed or built: the PM decides on the INVALID first.

## What was run

| Step | Command (scope section 3) | Result |
|---|---|---|
| 0 | `df -h /workspaces` | 479 G free at the start; worktree on claude/spike-table-port at 2a207464c |
| 1 | COUNT spk139a, spk139b fastapi | failed: request missing (see stop 2) |
| 1 | COUNT spk139a dagster | verified; 160,569,392,949 Ir; findings byte-equal to dagster-ruff-adjudicated |
| 1 | BUILD ctl 2a207464c | 2 min 21 s; sha256 74b296f0... |
| 2-3 | commits 82c33c260e (contract), 574c162c19 (variant A) | `cargo check -p idiomatic-sh-ryo-executor` clean of errors |
| 4 | BUILD a 574c162c19 | 1 min 38 s; sha256 cb11a505... |
| 4 | GATE a (five workloads) | failed at django: request missing |
| 4 | GATE a, dagster and cases only | `dagster gate True 30.47 1529.4`, `cases gate True 11.82 1221.4` (runs/spk-a-{dagster,cases}-gate.json) |
| 4 | COUNT spk-ctl dagster | verified; 160,447,914,121 Ir; byte-equal to the adjudicated reference |
| 4 | COUNT spk-a dagster | verified; 164,122,039,287 Ir; byte-equal to the adjudicated reference |
| 5 | CALIBRATION dagster | -0.076%: INVALID |

One change to a command: COUNT runs `python3 -B` and not `python3 -IB`. Under `-I`, Python does not put the script's own
folder on `sys.path`, so `price-line-run.py` fails on `import price` (ModuleNotFoundError). That is the first failure
in the three step-1 logs. GATE runs `price.py` itself, so it keeps `-IB`.

## Where variant A's instructions went (dagster, A against control, `callgrind_annotate --auto=no --inclusive=no`)

Total +3,674,125,166 Ir.

| Mechanism | Rows (exclusive Ir) | Sum |
|---|---|---|
| H1, per-cell lent reads (`FactRead::cell` -> `Columns::cell`, the cache check and read counter on every cell; D1's question) | `Columns::cell'2` +1,571 M, `Columns::cell` +441 M, `view_cols::cell` +967 M, `Column::at` -487 M, `view_cols::gather` -150 M, `retain_original` +54 M, `extend_into` +48 M | about +2.4 B (+1.5%) |
| H2, the shape copied per write (fresh `Names`/`Tys` from `&Shape`; D2's question) | `Table::with_rows` +481 M, `Store::write` +93 M, `_rjem_malloc`/`sdallocx` +368 M, `String::write_str` +129 M, `finish_grow`/`do_reserve` +155 M | about +1.2 B (+0.75%) |
| the dedup read by `cell` (the scope pins `cell` for the dedup in both variants) | ksel_one's sort, closure 5 against closure 2: +434 +369 +53 +51 +47 -341 -311 M | about +0.3 B |
| antijoin and select (owned reads, H4) | `antijoin_kernel::gather` -70 M; select_kernel group +2 M; table_store's own +151 M (gather loops) | about 0 to +0.1 B |
| inlining changes | `eval_body` -273/+52 M, `ksel_one` -110/-51 M | about -0.4 B |

Per-group exclusive sums, control against A: view_cols 7.40 B / 8.26 B; fact_view 2.67 B / 4.25 B; select_kernel
2.45 B / 2.46 B; antijoin_kernel 0.74 B / 0.69 B; symbol_predicate 0.18 B / 0.19 B; `_rjem_malloc` 2.14 B / 2.33 B;
memcpy 2.18 B / 2.23 B; table_store 0 / 0.15 B.

Part of the `view_cols::cell` growth may be on B's path too: B leaves `cell`'s fact arm as A has it
(`FactRead::from(t).cell(..)`). That arm builds a `FactRead` with its `OnceCell<Shape>` on every call, then checks it
when the value is dropped. It is also where `Columns::cell` stopped being inlined (`Columns::cell'2` is now its own
row). Not separated.

## NOT TESTED shares (the lines at the top)

These are dagster's shares, from the spk139a dagster trace, not fastapi's. fastapi could not be counted. Each is the
sum of the exclusive Ir of the rows whose name matches the step-8 pattern, with thousands separators removed, divided
by the trace's total (`callgrind_annotate --auto=no --inclusive=no --threshold=100`). `--auto=no` matters: by default
the auto-annotated source lines follow, and they also match the patterns. In this image the source lines read are A's,
because images.sh extracts every arm into one `out/src` without clearing it. Each share is a lower bound: in a
fat-LTO, one-codegen-unit image, inlined code is charged to its caller. `cold_pred::` also matches the drop glue of
its types, and `view_probe::`/`file_exclusion` also match generic instances such as `cursor::<..>` closures.

## What was not exercised

- Methods: `matching`, `append`, `row`, `TableWrite::column`, `release`; the tree traits. No routed path calls them.
- Copies: the fifteen NOT TESTED lines above. The `view_cols::cell` callers (finish.rs:2509, :3425, :4026, :4029,
  view_input.rs:126, view_key.rs:40, antijoin_kernel.rs:118, view_cols' own `holds` at :74-81 and `gather_ids`' tree
  branch at :154) and the `view_cols::gather` callers (finish.rs:1835, :2975, contribution.rs:371, select_kernel.rs:1091,
  view_pair.rs:95, `gather_ids` at finish.rs:1902) have their lent reads routed through `cell`'s and `gather_ids`'
  fact arms, while their output columns are still written raw. A crossing count would include them.
- The old interpreter antijoin `Exec::antijoin` (finish.rs:2491-2550, behind `VEC_OLD_ANTIJOIN`) is another copy of
  key hashing and row gathering. It is untouched, behind the switch, and never run by the measured image (share 0).

## Departures from the scope (none changes the contract)

- Commit 1 carries `pub mod table_port;` only, and `pub mod table_store;` comes with commit 2, so that each commit
  compiles. Both lines sit after `pub mod fact_view;`.
- The shape conversion is a free function, `table_store::shape_of(&[String], &[Ty]) -> Shape`. `Writer`'s table is
  taken by a private free function, `table_of`, so that no type gains an inherent method.
- ksel_one's dedup gathers all output columns. Its column list is a thread-local `Vec<ColumnNumber>` in
  select_kernel.rs (`ALL_COLS`), because `K` gains exactly the four fields the scope names.
- The keyed read (`column_into`) fills a `Vec<CellWord>`, which is sorted and deduplicated and then copied into the
  `Vec<u64>` that `Exec::probe` takes: one more allocation than today's `clone`.
- Census: `.cols` outside table_store.rs is **188 lines in 34 files** (206 in 35 at 2a207464c): antijoin_kernel.rs
  9 -> 0, select_kernel.rs 16 -> 7. This is the scope's expected figure.

## Variant B (written, compiles, not committed, not built)

D1 and D2 are written exactly as in 2.3: `ColumnRead::at`, `TableRead::{Column, column}`, `TablePort::{Shape, prepare}`,
`write(&Self::Shape)`, `Prepared`, `OwnedColumn`, and `fact_view::Column` as the lent cursor. `cargo check -p
idiomatic-sh-ryo-executor` passes. One note: the multi-key part of `knock` takes a cursor per call
(`l.column(c).at(r)`) and not one per key, because holding a cursor per key would need an allocation. For an owned table
that costs the same as `cell`. The patch is kept untracked in the worktree,
`/workspaces/ryo-spike-table/spike-variant-b.patch` (321 lines; `git apply` on 574c162c19). The count commit is written
against A, in `/workspaces/ryo-spike-table/spike-counters-a.patch`.

## Findings for the table sheet (from the design; F1-F7 as scoped)

- F1: a lent fact has kinds but no column names; `FactRead::shape()` panics ("not exercised").
- F2: `RowNumber(pub usize)` against u32 row lists; the spike widens through `row_numbers` (one thread-local buffer).
- F3: `read(&self)` beside `write(&mut self)`: ksel_one opens its second writer before its reader. Also, a reader holding
  an `OnceCell<Shape>` has drop glue, so its borrow of the store lasts to the end of its scope: every routed function
  needed an explicit block or a temporary before the next `write` or `gather(&mut store, ..)`.
- F4: `gather` twice on one writer is undefined; the spike calls it once and adds the rows to `n`.
- F5: the lent reader is `FactRead::from(fact)`, named directly, not obtained through `TablePort`.
- F6: cold_pred's per-row `dyn Fn` (cold_pred.rs:7) stays; not measured.
- F7: the population's `Words` blocks are a third stored layout, absent from the draft.
- New: in A, the D2 cost (one `Names`/`Tys` allocation per write) is about +0.75% of dagster on its own, and the D1
  cost (a per-cell column lookup and cache check) about +1.5%. Each alone is several times the bar.

## Not checked

- Whether the -0.076% calibration gap is run-to-run variance or a build difference (dagster never counted twice).
- Anything on fastapi, django or pandas.
- Variant B's count, and the crossing counts.
