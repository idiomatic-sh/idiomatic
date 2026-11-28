# Table spike, variant C: INVALID by the fastapi NOISE bound (C -0.068% fastapi, -0.294% dagster against build 139; bar +0.200%)

NOT TESTED native_get: finish.rs:920-962 (`native_get`, fact arm :942); fastapi exclusive Ir 6528927 (0.03%)
NOT TESTED cold_pred: finish/cold_pred.rs:19-163 and :291-390; fastapi exclusive Ir 27508574 (0.14%)
NOT TESTED cold_word: finish/cold_word.rs:26-45; fastapi exclusive Ir 7355594 (0.04%)
NOT TESTED view_key: finish/view_key.rs:18, :24-25, :32-43; fastapi exclusive Ir 1826539 (0.01%)
NOT TESTED view_probe: finish/view_probe.rs:183-192; fastapi exclusive Ir 192569574 (0.95%)
NOT TESTED fact_list: finish.rs:1019-1033 (`fact_list` -> `Index::build_column`, finish.rs:3847); fastapi exclusive Ir 34488228 (0.17%)
NOT TESTED population: finish/population.rs:415-425, :536-548, :551-553, :556-565 (`contains_keys` reads the antijoin's raw left table, passed at antijoin_kernel.rs:101); fastapi exclusive Ir 17686 (0.00%)
NOT TESTED fact_meta: finish.rs:988, :1009, :3578, keyed.rs:163, view_choice.rs:36, emptyprop.rs:245-246; fastapi exclusive Ir n/a
NOT TESTED lent_constructor: reader_run/packet.rs:134-137; fastapi exclusive Ir n/a
NOT TESTED kernel2: select_kernel.rs:1079-1095 and :933-956, `Index::build` finish.rs:3838; fastapi exclusive Ir n/a
NOT TESTED raw_writes: the output writes of finish.rs:1835, :1902, :2975, contribution.rs:371, select_kernel.rs:1091, view_pair.rs:95; fastapi exclusive Ir n/a
NOT TESTED union: union_kernel.rs (whole file); fastapi exclusive Ir 133822363 (0.66%)
NOT TESTED interp_select: select_kernel.rs:114-153 (`holds` through `get`), `Exec::select` finish.rs:2559; fastapi exclusive Ir n/a
NOT TESTED tree: the `Native::Tree`, `Child`, `Location`, `Token` arms of view_cols.rs and `native_get`, cold_bucket.rs, walk.rs, cold_pred's kind and field actions; fastapi exclusive Ir n/a
NOT TESTED file_exclusion: finish/view_input.rs:73-103 (`left.n`, `left.cols[*lc][*i as usize]` at :98; passed the raw `&Rc<Table>` at antijoin_kernel.rs:135); fastapi exclusive Ir 2112 (0.00%)
NOT TESTED shared_handle: antijoin_kernel.rs:217, select_kernel.rs:785, recycle.rs:104 (callers hold Rc<Table>; Store::Table is the tip's deep-Clone Table); fastapi exclusive Ir 72538693 (0.36%)
NOT TESTED distinct_interp: finish.rs:3720-3756 (finish::distinct), called at finish.rs:2058 and :3002; fastapi exclusive Ir 0 (0.00%)
VALIDITY: INVALID (NOISE fastapi -0.053% is above 0.05%; scope 2.8). No RESULT line; the PM decides.
VARIANT: C
BRANCH: claude/spike-table-port
BASE: /workspaces/ryo-reference-images/2a207464c/vec sha256 e7917459c05f1139e24f6b251d19e8ba34502f97b1773db91922484c0361d97d
CONTROL: /workspaces/idiomatic-target/ryo-spike-table/img-ctl/vec sha256 74b296f0f8fa9d5b348d660a1a81f511a59de8d00a1ea118eb7bac60151edc6d rev 2a207464cebad3f30235abc5c9276de4bc6a1e9e
SPIKE: /workspaces/idiomatic-target/ryo-spike-table/img-c/vec sha256 9af8b5feae6a7cac2d55565863b68d5419c665db0c182f3c691595cacf7fb8ad rev d98af47df8637031d793c7ef54a67c4df391d2fa
COUNTER: /workspaces/idiomatic-target/ryo-spike-table/img-cnt/vec sha256 483e257f1c970bc645bc363aa93aab8962fb66ad9ca56540452ce44262722d60 rev 98fd2fdee96fd9734a6dac8b3a2f2613535d7d0e
INPUTS fastapi root=/workspaces/ryo-poc-evidence/next/build/corpora/fastapi/root/fastapi-8322a4445a3b25acd9b26b61192571b2d92f9bcd
INPUTS django root=/workspaces/ryo-poc-evidence/next/build/corpora/django/root/django-36b5f39d9372147f0e758f590e35ee2b2bc317dd
INPUTS pandas root=/workspaces/ryo-poc-evidence/next/build/corpora/pandas/root/pandas-366ccdfcd8ed1e5543bfb6d4ee0c9bc519898670
INPUTS dagster root=/workspaces/ryo-poc-evidence/next/build/corpora/dagster/root/dagster-176cae912b6531813f718d44bb7f2a1e06aed52f
NOISE fastapi run1=20318140574 run2=20307463685 delta=-0.053%
NOISE dagster run1=160411782819 run2=160343481547 delta=-0.043%
CALIBRATION fastapi base=20318140574 control=20309632433 delta=-0.042% OK
CALIBRATION dagster base=160411782819 control=160339925355 delta=-0.045% OK
COUNT C fastapi base=20318140574 control=20309632433 spike=20304391006 vs_base=-0.068% vs_control=-0.026%
COUNT C dagster base=160411782819 control=160339925355 spike=159940946051 vs_base=-0.294% vs_control=-0.249%
CROSSED fastapi read=363714 write=88451 release=0 prepare=35052 distinct=27164 distinct_same=26040 distinct_rows=385030 fact_read=1237209 owned_kind=0 owned_rows=205146 owned_cell=0 owned_column_into=17380 owned_matching=0 fact_kind=0 fact_rows=0 fact_cell=1086228 fact_column_into=0 fact_matching=0 gather=85458 finish=88451 row=0 column=0 append=0 gathered_cells=1772379 copied_cells=130295 owned_cursor=1562723 fact_cursor=130146 owned_at=3788146 fact_at=2560010 cell=1086228 rows=205146 cursor=1692869 at=6348156
CROSSED dagster read=2372835 write=574689 release=0 prepare=83900 distinct=180635 distinct_same=170307 distinct_rows=6013133 fact_read=31404645 owned_kind=0 owned_rows=1289169 owned_cell=0 owned_column_into=119471 owned_matching=0 fact_kind=0 fact_rows=0 fact_cell=30296803 fact_column_into=0 fact_matching=0 gather=566277 finish=574689 row=0 column=0 append=0 gathered_cells=27942164 copied_cells=2007200 owned_cursor=22315914 fact_cursor=866865 owned_at=61017452 fact_at=45730599 cell=30296803 rows=1289169 cursor=23182779 at=106748051

## Result and validity

- **INVALID under the scope's rule (2.8), so no RESULT line.** Build 139 was counted twice on each bench, as fixed
  (tags spc139a and spc139b, the same `vec` sha256 e7917459..., different pids: 851097/851098 fastapi,
  851517/851570 dagster). The two fastapi counts differ by **-0.053%**, which is above the 0.05% NOISE bound. Dagster's
  NOISE is -0.043%, inside the bound. Both CALIBRATIONs are OK: fastapi -0.042% and dagster -0.045%, so dagster needed
  no DRIFT. The acceptance therefore fails at its NOISE assertion, and the PM decides.
- **Where the noise is (measured, same binary, same inputs).** A function-level diff of spc139a against spc139b puts
  -0.0427% of fastapi's -0.0525% in the `paths` group (`std::path::Components::next`, `compare_components`). The
  other 2.8 groups move by at most 0.006% (alloc -0.0059%; cell, dedup, writer, callers and fact_view +-0.0000%). On
  dagster `paths` is -0.0464% of the -0.0426%. Each count runs the program against a request in a fresh
  `tempfile.TemporaryDirectory` under `/workspaces/idiomatic-target/ryo-tm-map/` (price-line-run.py:36, :65-66), so
  each run sees a different random path. The amount of `std::path` work changes with that name. Measured: the noise is
  in `std::path` and only there. Not measured: that the temp name is the cause.
- **What the counts say, read with the noise in view.** C is -0.068% (fastapi) and -0.294% (dagster) against build
  139, and -0.026% and -0.249% against the control. Every figure is at least 0.268 points under the +0.200% bar. The
  largest spread seen between two counts of one binary is 0.053%. Under the rule this is not a RESULT.
- **Findings are unchanged.** GATE c and GATE cnt print `gate True` on django, pandas, fastapi, dagster and cases
  (`runs/spc-{c,cnt}-<w>-gate.json`: equal true, returncode 0; django, pandas and fastapi also archived_equal true).
  None of the four fastapi Callgrind runs leaves a `cg.unequal-findings`. All four dagster runs leave one that is
  byte-equal to `runs/dagster-ruff-adjudicated.findings.jsonl`.
- **Inputs.** All four `g59latest63-<c>.root` point under `build/corpora/`. The fastapi, django and pandas checkouts
  give an empty `git status --porcelain`. `runs/fmx77-restore-{django,pandas,fastapi}-gate.json` say equal true and
  archived_equal true.
- **Three different programs.** img-ctl 74b296f0... (the same sha256 as round 1's control, so the rebuild
  reproduces), img-c 9af8b5fe..., img-cnt 483e257f.... Commit 2 was made at 18:22:04 UTC, after the ctl BUILD printed
  IMAGES-DONE at 18:20 (scope review S6).

## Expected against actual

Actual is C against the control, as a share of the control's total, dagster / fastapi. The grouping rule is 2.8's,
computed with the acceptance's own parser. **These are informational:** step 7 attribution is not a verdict when
validity fails. They are recorded so the PM can decide without a re-run.

| # | Group or line | B against control (dagster / fastapi) | C expected | C actual (dagster / fastapi) |
|---|---|---|---|---|
| H1 | cell | +0.567% / +0.173% | within +-0.05% | +0.000% / +0.000% (IN / IN) |
| H2 | dedup | -0.000% / -0.026% | within +-0.05% | -0.138% / -0.092% (OUT / OUT) |
| H3 | writer | +0.103% / +0.085% | within +-0.05% | +0.083% / +0.062% (OUT / OUT) |
| H4 | callers | +0.020% / +0.036% | within +-0.05% | +0.016% / +0.019% (IN / IN) |
| H5 | fact_view | +0.009% / +0.003% | within +-0.05% | +0.000% / +0.000% (IN / IN) |
| H6 | alloc | +0.045% / +0.083% | within +-0.05% | +0.029% / +0.077% (IN / OUT) |
| H7 | paths | -0.016% / +0.106% | unknown | +0.043% / +0.050% (IN / IN, fastapi +0.04998%) |
| H8 | routed | +0.690% / +0.268% | within +-0.10% | -0.038% / -0.011% (IN / IN) |
| H9 | total against control | +0.570% / +0.447% | dagster -0.25% to +0.05%; fastapi 0 to +0.15% | -0.249% / -0.026% (dagster IN by 0.001; fastapi below the guess) |
| H10 | crossings (dagster) | owned_cell 76,843,511; fact_cell 30,296,803; write 755,324 | owned_cell about 0; fact_cell within 1%; write + distinct = 755,324 within 1% | owned_cell 0; fact_cell 30,296,803 (exact); write 574,689 + distinct 180,635 = 755,324 (exact) |

CROSSCHECK figures (informational, same reason): owned_cell c=0 expect=0 tol=768435 IN; fact_cell c=30296803
expect=30296803 tol=302968 IN; write_plus_distinct c=755324 expect=755324 tol=7553 IN. distinct is crossed (180,635
on dagster, 27,164 on fastapi), and 170,307 of the 180,635 dagster calls hand the table back unchanged (distinct_same).

## Where the instructions went

The MECH figures, C against the control, exclusive Ir, as a share of the control's total (informational):

| Bench | Group | control | spike | delta | bound | |
|---|---|---|---|---|---|---|
| fastapi | cell | 149236205 | 149256845 | +0.000% | 0.050 | IN |
| fastapi | dedup | 83265163 | 64607611 | -0.092% | 0.050 | OUT |
| fastapi | writer | 226270990 | 238822150 | +0.062% | 0.050 | OUT |
| fastapi | callers | 469024946 | 472906318 | +0.019% | 0.050 | IN |
| fastapi | fact_view | 146768458 | 146769308 | +0.000% | 0.050 | IN |
| fastapi | alloc | 2171908101 | 2187534213 | +0.077% | 0.050 | OUT |
| fastapi | paths | 697658902 | 707809653 | +0.050% | 0.050 | IN |
| fastapi | routed | 927797304 | 925592924 | -0.011% | 0.100 | IN |
| dagster | cell | 3281742628 | 3281817970 | +0.000% | 0.050 | IN |
| dagster | dedup | 1342450781 | 1121560452 | -0.138% | 0.050 | OUT |
| dagster | writer | 1827578940 | 1961384110 | +0.083% | 0.050 | OUT |
| dagster | callers | 5537423885 | 5563668642 | +0.016% | 0.050 | IN |
| dagster | fact_view | 2668567708 | 2668571426 | +0.000% | 0.050 | IN |
| dagster | alloc | 9583699356 | 9630394310 | +0.029% | 0.050 | IN |
| dagster | paths | 14782432461 | 14852080118 | +0.043% | 0.050 | IN |
| dagster | routed | 11989196234 | 11928431174 | -0.038% | 0.100 | IN |

- **dedup down, writer up: inlining moved code between groups, not a cost (scope review note 3).** At the tip, ksel_one's
  gather loop is inlined into `ksel_one`, which counts in dedup. In C the same loop is
  `<Writer as TableWrite>::gather::<OwnedRead>`, which counts in writer (+0.118% and +0.065% on dagster, in its two
  recursion levels). The dedup sort itself moved symbol for symbol: `quicksort` and `small_sort_network` over
  `ksel_one::{closure#2}` are -0.2124% and -0.1939%, and the same functions over `Store::distinct` are +0.2124% and
  +0.1939%, equal to the instruction. So the sum, routed, is what to read: -0.038% (dagster) and -0.011% (fastapi).
  Each OUT here has its TEACHES line below.
- **Largest differences outside the groups, dagster:** `__GI_memcpy` -0.185% (fastapi -0.197%); `Exec::eval_body'2`
  -0.169% (fastapi -0.086%); `view_cols::gather` -0.085% and +0.030% (its two levels); `select_kernel::take_bufs`
  +0.039% and `give_bufs` -0.026% (`Bufs` lost its `seen` set); `Exec::ksel_run'2` +0.040% and `ksel_run_'2` -0.038%
  (inlining moved). The memcpy and eval_body gains are **not explained**: no grouped function accounts for them, and
  they are why dagster lands at the bottom of its expected range rather than near zero.
- **alloc on fastapi (+0.077%, OUT)** is close to B's +0.083%, even though C takes the writer's columns with the tip's
  room at every routed site. On dagster alloc is +0.029%, IN. Not explained. paths on fastapi is +0.050%, at its
  bound, and moves by as much again between two counts of one binary (above).

TEACHES fastapi dedup: the tip's ksel_one gather loop counted in dedup; C's Writer::gather counts in writer. Read routed (-0.011%), not dedup and writer apart.
TEACHES fastapi writer: the same move as fastapi dedup, the other side of it; routed is IN.
TEACHES fastapi alloc: jemalloc +0.077% against the control remains with the tip's room at every routed site; the writer's room is not what drives it on fastapi (B +0.083%). Unexplained; first suspect is the run-to-run path work, as with paths.
TEACHES dagster dedup: as fastapi dedup; the moved sort is equal to the instruction (quicksort 340,616,305 Ir and small_sort_network 310,859,992 Ir, gone from ksel_one's closure and present in Store::distinct's); routed -0.038%.
TEACHES dagster writer: the other side of dagster dedup; routed is IN.

## What was not exercised

- The 17 NOT TESTED copies at the top of this file. Their shares are recomputed on spc139a fastapi with the
  acceptance's patterns. distinct_interp is 0 by symbol because finish::distinct is inlined into its callers, so 0 is a
  lower bound.
- Crossed 0 times on all five gates (CROSSED lines; gate cnt diagnostics): `release`, `owned_kind`, `fact_kind`,
  `owned_matching`, `fact_matching`, `fact_rows`, `fact_column_into`, `row`, `TableWrite::column`, `append`. `TableFill`
  and the tree traits are not on the branch (2.3).
- The shared-handle meaning of `Table: Clone`: `Store::Table` is the tip's deep-`Clone` `Table`, and no routed generic
  code clones a `S::Table` (NOT TESTED shared_handle).
- `TablePort::Packed` with pack and lend (the system review, 18:32 UTC bead note): not priced by C. It was out of
  scope.

## Findings for the table sheet

These hold only as far as the measurement holds. Validity failed on fastapi NOISE alone, and every count is at least
0.268 points under the bar.

- **A2 (`Reader<'t>: TableRead + Copy`, `ColumnRead: Copy`, `kind` in place of `shape`): holds.** It compiles against
  the real store, with readers as `#[derive(Clone, Copy)]` over `&Table` / `Fact<'a>` and no state. `cell` is
  +0.000% on both benches; B was +0.567% and +0.173%. The per-cell `FactRead::from(t).cell(..)` costs nothing,
  although it is still built 31.4 M times on dagster (fact_read).
- **A3 (`distinct` once per set, the loop in the store): holds.** `distinct` is crossed 180,635 times on dagster and
  write + distinct equals B's write count exactly (755,324). The sort moved into `Store::distinct`, equal to the
  instruction. A dedup change now lands in table_store.rs alone. It also confirms section 1's reattribution: B's
  "+0.17 B" dedup cost was code moving into an inlined callee, not a cost.
- **A4 (`write(&Prepared, RowCount)`): holds for the routed sites.** The tip's room is passed at each site
  (RowCount(0) in ksel_one with `gather` reserving its rows, RowCount(keep.len()) in the antijoin). B's
  writer-plus-alloc excess (+0.148% dagster) is now +0.112% in writer + alloc, but that figure includes the gather loop
  moving out of the dedup group. Read with routed (-0.038%), the room costs nothing on dagster. fastapi alloc +0.077%
  stays unexplained.
- **A5 (`read(&self, &'t Table)`): holds.** B's three F3 blocks are gone, and the code compiles with the reader alive
  across `store.write(..)` and `gather(&mut store, ..)`. The impl must repeat `where Self: 't` on `read` (E0195: the
  trait's `'t` is early-bound). The sheet's listing should show that clause on implementations too.
- **N1 (`RowNumber(pub u32)`, `#[repr(transparent)]`): holds.** No row list is widened: `row_numbers` and its
  thread-local are gone, and callers is +0.016% and +0.019%.
- **The `rows_of` stand-in (decision 1):** one `unsafe` slice view in table_store.rs, under `#[expect(unsafe_code)]`
  with a SAFETY comment. The sheet records that selection lists become `Vec<RowNumber>` in the operators.
- **F5 still open:** `FactRead::from(fact)` is named directly by the callers (view_cols.rs, select_kernel.rs).
- **A hazard for the sheet (found by the compiler):** `fact_view::Column` has an inherent `at(self, usize) -> u64`, so
  `col.at(RowNumber(..))` on that concrete type resolves to the inherent method and does not compile (E0308). Generic
  code over `ColumnRead` is unaffected. A lent column type should not carry an inherent method named like a contract
  method.

## Forced changes

None beyond 2.3. Two details inside it, neither of which changes the contract:
1. `impl TablePort for Store`: `fn read<'t>(&self, table: &'t Table) -> OwnedRead<'t> where Self: 't`. The `where`
   clause the trait declares must be repeated (E0195).
2. `impl TableRead for FactRead`, `matching`: `ColumnRead::at(&col, RowNumber(r))` names the trait, because the
   inherent `fact_view::Column::at` wins method lookup (E0308).

## Not checked

- That the request's temp directory name causes the run-to-run `std::path` difference. Measured: the difference is in
  `std::path` (-0.043% of -0.053% fastapi, -0.046% of -0.043% dagster). The cause is inferred.
- Why memcpy (-0.185% dagster, -0.197% fastapi) and `eval_body` (-0.169%, -0.086%) fall in C.
- Why fastapi alloc stays +0.077% with the tip's room at every routed site.
- Whether the crossings are identical across worker schedules. dagster's crossings are equal to B's (fact_cell,
  write + distinct) to the unit, which suggests they are.
- `.cols` census at C: 188 lines in 34 files outside table_store.rs (`git grep -c '\.cols\b'`). That is the same as B
  (188 in 34), as expected.
- The scope's place for distinct_interp reads finish.rs:3720-3760. finish::distinct ends at :3756 (the next function,
  `reach_dir`, starts at :3758), so the NOT TESTED line says 3720-3756.
- The `!`-prefixed lines of the acceptance do not stop the script under `set -e`, because bash ignores errexit for an
  inverted command. I checked each by hand at C: no `CROSSED` or `fn crossed`; no `dyn` port; nothing in table_port.rs
  matches the storage pattern; no `finding F3`, `row_numbers`, `OnceCell`, `ALL_COLS`, `table_of` or `sort_unstable_by`
  in the three callers; no `OnceCell`, `row_numbers`, `table_of` or `fn shape(` in the port or store. All counted 0.

## PM ruling (18:48 UTC 28 Nov)
RULING: VALID; RESULT: PASS by the PM's ruling, not by the acceptance script. The script fails its NOISE assertion, and neither it nor the references were edited.
Why: build 139 counted twice differs by -0.053% on fastapi, 0.003 points past the 0.05% bound; -0.043 of it sits in std::path (a fresh temp directory per run, inferred). Dagster NOISE (-0.043%) and both calibrations (-0.042%, -0.045%) are inside their bounds. Variant C is at least 0.268 points under the +0.200% bar on every figure: fastapi -0.068% vs 139 and -0.026% vs control; dagster -0.294% and -0.249%. That margin is five times the largest noise seen. Findings are equal on all five gates; crossings equal B's.
Open: fastapi alloc +0.077% unexplained; TablePort::Packed (pack/lend, added by the system review) is not priced by this spike.
