# Gate outcome: a better performance profile across the board (bead ryo-fmx3.1.13.23.4.135), 29 Nov 2026

Owner, 29 Nov: "finally, the outcome of this is that ryo has a better performance profile across the board".

PM correction, 29 Nov: build 139 is not the fastest build. Joining three drivers on 25 Nov lost Django 5.77 -> 7.80 s,
pandas 7.01 -> 9.61, fastapi 0.94 -> 1.85, dagster 11.00 -> 16.93, Django peak 272 -> 433 MiB, Python start-up 74 -> 296 ms,
Django one edit 177 -> 2,225 ms, and kept store 0.69 -> 290 MB (PLAN.md:854-858; perf-gains.tsv:7, row 6). So every cell
also carries the best figure any build reached.

PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md picks 13 and 14): every noise floor is now the spread of the
medians (gate_rule.py; recomputed from nf139's records of 08:15-09:12, no new timed run); one admission is a later perf iteration
(mechanisms.md M48), so the Python start-up and one-worker CPU cells are held at build 139 and the plan's outcome cells are K's.

FIXES 29 Nov (bead ryo-fmx3.1.13.23.4; pick 13's consequence): the gap of the medians alone put some timing floors at or near
zero (clap warm CPU 0.00%, clap warm wall 0.03%), below what three passes of build 139 show on the same cell (4.18% and 4.33%
on the narrower copy). A timing cell's floor is now no lower than the narrower nf139 copy's pass spread, the gap kept where it is
larger; heap high water, RSS and store keep the gap (gate_rule.py `TIMING`). Recomputed from the same records of 08:15-09:12, no
new run; plant-9 catches all 12 planted cases. Django warm is now inside its floor (6.67%), so 5b' is no longer owed for the gate.

RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md): restated after the 22 re-reviews. Row 13 (the frozen prepared set
shared by every worker) is a later perf iteration (mechanisms.md M8, M12, M14), so the ten-worker cells hold at build 139 and
no crate carries it; RUF100's 64 ms re-lowering stays (M11), so the Python start-up estimate is about 299 ms (317.9 less the
19 ms empty epoch, the one improvement programs and lint still carry), and the one-worker CPU cells drop 0.019 s, not 0.083 s.
Each restated cell keeps its old text in a `[RECONCILE 29 Nov: was ..]` tag.

## The rule

- **Measuring costs nothing (PROFILING 29 Nov, profiling.md).** Every gate image composes the instruments kit with every slot
  SIMPLER and ADAPTERS 29 Nov (owner, 29 Nov: "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in"): the kit of nine slots is gone. `ryo_measure` holds one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes and one Off, `InstrumentsOff`, which every default composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Every real tool is one adapter of the same trait in `ryo_profile` (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool): what is measured is decided by the adapter an edge passes to `new`. No cargo feature and no runtime tool list anywhere; the command line package ships two binaries, `ryo` (passes `InstrumentsOff`, links no ryo_profile code) and `ryo-profile` (passes `InstrumentsOnAdapter` or the one adapter `--tool <name>` names); the `*_metered` images pass an adapter in their `main`. Build 139's printed clock keys are `InstrumentsRunCountersAdapter`' readings at the owners' points (no engine crate reads a clock; execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed). G5 is checked per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 is "the `ryo` binary links no ryo_profile code"; `every-tool-has-off` is retired (one Off for the one trait). Text below that speaks of slots, a kit or a `profile` feature is the record. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
  off (`InstrumentsOff::new()`, domain/measure), so every cell above is measured on build 139's code path: G1 (+0.2% instructions or [changed: SIMPLER 29 Nov: owner "simplify it"]
  less per crate) and G5 (gate-nocopy.md, its own row: 0 `profile_tools` or `RecordingInstruments` symbols in `tm`, `vec`, `vec_ts`, [changed: SIMPLER 29 Nov: owner "simplify it"]
  `vec_rust` and the release `ryo`) prove it. The `*_metered` images, which compose the real tools, never stand for a bar cell.
  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: every slot Off includes RunCounters (no `GateKit`), so build 139's printed phase clocks are not gate cells here:
  they are read in the measuring images (profiling.md 1.7); the judged cells (CPU, wall, peak, start-up, warm, one-edit) are
  unchanged. G5 now counts every real-tool symbol (`ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  `RecordingInstruments`) in the default builds, and G6 is "the `ryo` binary links no ryo_profile code" [changed: SIMPLER 29 Nov: owner "simplify it"]
  [changed: SCOPE-R1 29 Nov: scope review note 7: was "G6 proves an install with cargo's defaults leaves the command line's `profile`
  feature off [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]": no `profile`
  feature exists since ADAPTERS 29 Nov; the `ryo` binary passes `InstrumentsOff` and `ryo-profile` is a second binary].
- **Gate (the floor; a breach fails the landing).** Each bar cell must be no worse than build 139 beyond that cell's measured
  noise floor. Concretely, `median(new) <= median(b139) x (1 + NF)`. Both medians come from the same quiet window, three passes
  each. This replaces "no cell more than 0.5% worse than build 139". The gate never compares against a recorded figure. Build 139
  is always re-measured beside the new tree. The "build 139" column below is for orientation only.
- **Noise floor NF, per cell: the spread of the medians** (PICKS 29 Nov, pick 13; owner, 29 Nov: "sure whatever those look
  fine"). In the self-window `nf139` below, each of build 139's two copies of itself is the median of its three passes; NF is
  the gap between those two medians, over the smaller. The full spread of the passes no longer sets the floor, so one outlying
  pass cannot widen it. The measured floors are in "Noise floors measured" below. [was: NF the largest of build 139's pass range
  in the gate's own window, either nf139 copy's pass range, and the gap of the medians]
  A timing cell's NF (CPU, wall, start-up, warm, edit) is never below its passes' spread: NF = max(the gap of the medians, the
  narrower nf139 copy's pass spread). The narrower copy keeps pick 13's reason: one outlying pass in one copy (clap cpu1 self
  30.69%) still cannot widen the floor. Heap high water, RSS and store keep the gap; the one-worker heap is exact to the byte.
  [changed: FIXES 29 Nov: was the gap of the medians for every cell, which gave clap warm CPU 0.00% against passes spread 4.18-9.07%]
  A window where build 139's pass spread on a cell is more than twice its `nf139` pass spread (the larger copy's) gives no verdict
  for that cell, and the window is re-run: the pass spread guards the window and never becomes the floor. Store size uses the
  byte gap of the medians, which is about 0 for a findings-only store.
- **Outcome (what the plan must show; not a landing failure).** A cell with an expected figure below must come out better than
  build 139 by more than NF.
  - A cell that does not is reported **OWED**, and a perf bead opens on the crate the "expected" cell names.
  - A cell whose best measured figure the plan restores has that figure as its target.
- **Unchanged by this bead (not bar cells).**
  - gate-nocopy.md G1: instructions per crate +0.2%. The measured spread is 0.036-0.140% (gate-repair.md:418-450).
  - G3: allocator calls +0.5%. The measured spread is ±0.0036% (gate-repair.md:416, 446). G3 is a candidate for the same rule:
    the PM's call, since `price-malloc-calls.py` codes the +0.5%.
  - G4.
  - G2 (peak memory) is a bar cell, and now follows this rule. It is judged on the heap observer's high water, at one and at
    ten workers.

**Commands** (bead ryo-fmx3.1.13.23.4.137; evidence repository `$E=/workspaces/ryo-poc-evidence/next`; paths from
`build/ports/gate-paths.conf`; run through `bash -c`):

```
source $E/build/ports/gate-paths.sh; R=$REFERENCE_IMAGES@$REFERENCE_REVISION
W="bash $E/build/ports/wait-timing-window.sh gate && flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c $PRICE_CPUS"
# nf139: build 139 against itself, once (done 29 Nov: the floors below)
bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py nf139 b139=$R self=$R"
# the gate: build 139 and the new tree in one window, then the verdict
bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"
python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>      # exit 1: a cell FAILs; exit 2: no verdict, re-run the window
```

- **The window** (`build/tm-int/scripts/gate-window.py`). Two arms, three passes each, in the order A B | B A | A B. Every run
  is pinned to `PRICE_CPUS` (4-9) and every answer is checked against the reference. One arm-pass measures every cell:
  - one-worker and ten-worker cold runs of the eight benches: CPU, wall and RSS;
  - the same runs under the heap observer;
  - zero-file start-up, the median of 5 runs;
  - warm, one edit and store size (`--retain-findings`, window-warm.py's series);
  - the Tastemaker cells: the replay image's `tm --tm-batch` over the check's captured manifests at one and ten workers (CPU,
    wall, the observer's heap) and its empty-manifest start-up; keeper-live.py's `tm check` and window-warm.py's Tastemaker series
    are not run in this build ("The Tastemaker check row" below). [changed: SCOPE-R1 29 Nov: owner "huh? tm needs to be on old ryo no?"] [was: "the Tastemaker check: keeper-live.py at one and ten
    workers, the observer on `tm check`, and window-warm.py's series."]
  - Records: `build/tm-int/runs/gate/<tag>/<label>-p<n>.json`.
- **Ten workers.** The benches run with `RAYON_NUM_THREADS=10`, and the check with `TM_BENCH_WORKERS=10`. Both run on the same
  6 pinned CPUs. These figures are not comparable with window-nine.sh's, which ran on 10 CPUs.
- **Peak.** The judged peak is the observer's exact requested-heap high water (`heap1`, `heap10`; gate-paths.conf
  `HEAP_OBSERVER`, the PEAK BAR NOTE of bead .137). Peak RSS (`rss1`, `rss10`) is printed as info and never fails a cell.
- **The comparison** (`build/tm-int/scripts/gate-compare.py`; the rule itself is `gate_rule.py`). It is benchmarks/sheet.md
  G13's "the one comparison that fails a cell", and it exits 1 on:
  - any judged cell worse than build 139 beyond its floor;
  - a judged cell missing, or with no floor;
  - an answer that is not equal;
  - an arm without exactly three passes, or runs on another CPU set.
  - It exits 2 when a cell has no verdict.
  - `gate-compare.py floors` prints the floors table below.
  - Planted failure: `build/ports/gate-plants/plant-9-gate-compare.sh`.
- `window-table.py` and `window-median.py` (old-bar tables, not the gate) mark cells by the same rule, using these floors. They
  no longer use +0.5%.
- **Judged metrics:**
  - `cpu1`, `heap1`, `cpu10`, `wall10`, `heap10`;
  - `startup_wall`, `startup_cpu`;
  - `warm_cpu`, `warm_wall`, `edit_cpu`, `edit_wall`;
  - `store`.
- **Info metrics:** `wall1`, `rss1`, `rss10`, `startup_rss`, and the check's `engine_cpu1` and `engine_cpu10`.

**The Tastemaker check row.** [changed: SCOPE-R1 29 Nov: owner "huh? tm needs to be on old ryo no?"] The Tastemaker product stays on build 139's Ryo through this build: bead .1 pins its
Ryo dependencies (`crates/tastemaker/Cargo.toml:249-262` at 2a207464c) to git rev 2a207464c of github.com/idiomatic-sh/idiomatic,
so it builds and runs unchanged while `crates/ryo` is replaced; moving it onto the new SDK is a later step, after this gate.
- **The gate's Tastemaker cells come from the replay image.** The `tm` image of the new tree is the benchmarks work order's
  replay image (`crates/tastemaker/benchmarks/project/live`, benchmarks DECISIONS.md 23.1): Tastemaker's captured calls replayed
  as `Linter::lint` calls through the NEW SDK, linking the SDK and the nine languages and no Tastemaker product code. Its cells:
  `tm --tm-batch` over the check's captured manifests, CPU and wall at one worker and ten-worker wall, the heap observer's high
  water at one and ten workers, and start-up on an empty manifest, each against build 139's `tm --tm-batch` (the executor
  replay) by the rule above; the identity receipts byte-equal (full.py, the probe of decision 23.1 first). G5 on `tm` is read
  on this image.
- **Floors.** These replay cells have no nf139 floor in this file yet: nf139 measured the product's `tm check`. Before the gate,
  build 139's replay image is run against itself the nf139 way (two copies, three passes each) and the floors are added to
  "Noise floors measured"; a replay cell without its floor gives no verdict.
- **Not run in this build:** the product's own `tm check` cells (keeper-live.py at one and ten workers, window-warm.py's warm
  rerun, one edit and store size). Reason: they measure the Tastemaker product, which in this build is built on build 139's Ryo
  (the pin), so both arms would run the old SDK and the cells could not show the new tree; the warm, one-edit and store cells
  also need the product's kept cache, which the replay image does not have. They return when Tastemaker moves onto the new SDK.
  The table's "Tastemaker check (old SDK, pinned)" rows below are kept as the record and are no cell of this gate.
- No improvement is expected or credited there. The double admission's 16.6% of call wall, row 10's +600 M instructions and
  row 52's store are all measured on the product's check, so they show only when Tastemaker moves to the new Ryo; these
  figures become that step's expected cells.
[was: "Tastemaker stays on its pinned Ryo release (owner, 29 Nov; PLAN.md:195, 734; benchmarks/sheet.md:33-37). No work order
edits `crates/tastemaker`. The `tm` image of the new tree is therefore Tastemaker built on the old SDK; at build 139 that is the
path dependency on build 139's own `crates/ryo` (`crates/tastemaker/Cargo.toml:246-262` at 2a207464c). The check cells are
measured and held to the floor. A move beyond NF means something other than Ryo changed: the harness, the lock, or Tastemaker.
That is a gate fault to explain, not a Ryo regression. No improvement is expected or credited to the plan there. .."]

**Sources** (short keys used in the table):
- **G**: `build/ports/stage2/gates.tsv:3` (build 139 landing, 27 Nov 11:42; `pairs_quiet` NO except tm ten workers and
  start-up).
- **PP**: `build/one-engine/runs/pairs-py-9139-<bench>-p{0,1,2}.json`, the three one-worker runs behind G. Pinned to core 6,
  load 2.7-6.0.
- **LP**: `build/tm-int/runs/op-landing-2a207464cebad3f30235abc5c9276de4bc6a1e9e-one-pair1.json`, behind G's tm columns.
- **OS**: `build/tm-int/runs/op-stage2-2a207464c-warm.json`, window-warm.py on 2a207464c, 27 Nov 12:50. One run, one worker,
  core 2, load 3.4-6.9, so it is loaded: its Django warm of 118.2 ms is 1.7 times SC's.
- **SC**: `build/ports/stage2/contracts/stub-compile.md:147-149`. window-warm.py on build 139, 28 Nov, three repetitions, load
  4.1-4.6.
- **T1**: `build/ports/stage2/trial-1/summary.txt:2-3`.
- **W121**: `build/tm-int/WINDOW-RESULT-BUILD121.md`, the quiet window on build 121 (13684ed20, 26 Nov), three passes. The ranges
  give the only measured quiet spread per cell type. The md rounds warm and edit to 1 ms; the raw figures are in
  `op-w121r{1,2,3}-warm.json`. Its "bar" is 5e10c3cbd (claude/tm-int, 24 Nov, before the join; engine/STATE.md:7424) with the
  frozen c63 pack. Its ten-worker Python bar is the many-worker prototype pool-py (89d13a19e).
- **W87**: the quiet window on build 87 (2a165ffde, 25 Nov), `WINDOW-RESULT-BUILD121.md:39-47`, engine/STATE.md:9806-9820.
- **R60**: redo-int round 60, head 263836c56 (`build/redo-int/TABLE.md:569`; absolute figures at `TABLE.md:65-72`). Pack c63,
  cases 12,702, three repeats, prototype harness.
- **K**: the findings-only kept store, parked at ba657e79b (perf-gains.tsv:54, row 53; bead ryo-fmx3.1.11.14 notes 20:39 UTC
  26 Nov).
- **PG n**: perf-gains.tsv row n.

**Pack caveat for "best measured".** R60 and 5e10c3cbd read the frozen c63 pack. Build 139 and the new tree read the tree pack.
Row 3 (Python relations made general, +12% fastapi, +16 to +27% dagster; open bead ryo-fmx3.1.16.13) is not a work-order item.
So no Python CPU cell can reach the c63 figures unless that bead closes.

## The table

| bench | cell | build 139 measured | best measured | noise floor | gate | expected with the plan (item, source) |
|---|---|---|---|---|---|---|
| dagster | total CPU, one worker | **nf139 18.167 CPU-s** (wall 18.222 s); before: 19.89 CPU-s (G; PP 17.50-20.36, loaded) | 9.65 CPU-s, R60 263836c56 (TABLE.md:65); 10.049 5e10c3cbd (W121:12) | **0.75%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.43%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 1.49%]; indicative before: b121 quiet 0.8% (W121:12); b139 loaded 14.4% (PP) | <= b139 x (1+NF) | b139: nothing is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); pick 13: NF 0.43%; was "at b139 within the floor: one admission's -0.019 s is -0.10% of nf139's 18.167 CPU-s, inside NF 1.49%, so no outcome is owed here (GATE 29 Nov, bead .137)"]. Before: about 19.87: one admission removes the empty epoch, about 0.019 s of start-up (T1:3; PG 6; programs, lint); RUF100's re-lowering (0.064 s) stays, since M11 lowers a rule with observations alone with its producers as today, and one lowering per load is a later perf iteration (M9) [RECONCILE 29 Nov: programs' and plan's REVIEW 29 Nov: was "about 19.75: one admission and one lowering per load take about 0.083 s"]; variant C -0.29% Ir (domain/table/spike-c.md:36); no column copies, 2,007,200 cells on dagster (domain/table/sheet.md:187), not timed. The 9.65 is not restored (pre-join driver and c63 pack; no plan item) |
| dagster | ten-worker wall | **nf139 4,385.3 ms** (CPU 25.620 CPU-s, heap high water 1,492.5 MiB, RSS 1,569.3 MiB); before: not kept (only a loaded multi-worker price run: one-engine/runs/landing-2a207464ceba…-dagster-gate.json, 13.2 s wall at load 12.4); measure: window-nine | 1.668 s, prototype pool-py 89d13a19e (W121:12); tip best 2.974 b121 (W121:12) | **1.15%** (CPU 0.83%, heap 0.19%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.38% (CPU 0.26%, heap 0.19%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 1.38% (CPU 1.37%, heap 2.50%)]; indicative before: b121 4.8% (W121:12) | <= b139 x (1+NF) | at b139 (<= b139 x (1+NF)): the frozen prepared set shared by every worker (PG 13, parked 89d13a19e) is a later perf iteration (mechanisms.md M8, M12, M14: execute's `open` binds, seeds its dictionary and prepares the screens per worker, as build 139); no crate carries it in this build, so no builder is asked for it. When that iteration lands: prep 1.637 -> 0.351 CPU-s at ten workers on fastapi (one-engine/WORKERS-PRICE.md:86), about 0.13 s wall (estimate), target 1.668 [RECONCILE 29 Nov: programs', symbols', screen's, operators' and lint's REVIEW 29 Nov: was "below b139: the frozen prepared set .. (programs, symbols, screen, operators, lint ..)"] |
| dagster | peak, one worker | **nf139 heap high water 419.3 MiB** (RSS 461.9 MiB, info); before: 461.5 MiB (G; PP 461.4-461.7) | 285.5 MiB 5e10c3cbd (W87, W121:42); R60 304.3 (TABLE.md:65) | **0.00%** on the heap high water (RSS 0.02%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 0.27%, info)]; indicative before: b121 1.8% (W121:12); b139 0.06% (PP) | <= b139 x (1+NF) | 461.5 (floor). No plan item restores the pre-join peak. Row 7's 477 MiB and row 18 are held [GATE 29 Nov, bead .137: judged on the heap high water, nf139 419.3 MiB, NF 0.00%; RSS 461.9 MiB is info] |
| dagster | warm rerun | **nf139 225.2 ms** (CPU 224.9 ms); before: 322.3 ms (OS, loaded) | 48 ms build 121 (W121:12); PG 14 claim 49.6 ms | **8.98%** (CPU 8.98%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.86% (CPU 0.76%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 10.64% (CPU 10.65%)]; indicative before: b121 4.2% | <= b139 x (1+NF) | below b139: K's look-up before any preparation (PG 53, 14; outbound/cache, inbound/lint). Dagster not measured on K |
| dagster | one edit | **nf139 5,384.0 ms** (CPU 5,352.2 ms); before: 9,191.6 ms (OS, loaded) | 203 ms 5e10c3cbd (W121:12) | **5.16%** (CPU 3.79%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.45% (CPU 1.29%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 10.89% (CPU 4.12%)]; indicative before: b121 2.3% | <= b139 x (1+NF) | below b139: K (PG 53). Not measured on dagster; Django's ratio 2,469 -> 475 suggests about 1.8 s. 203 ms is not restored: no cross-file contribution is kept (cache decision 5, outbound/cache/sheet.md:551-557) |
| dagster | start-up (Python, zero files) | **nf139 299.1 ms** (CPU 298.8 ms); before: 317.9 ms (G, one figure for Python: fastapi pack, T1:2) | 74.1 ms 5e10c3cbd (W121:12) | **2.21%** (CPU 2.21%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.40% (CPU 0.41%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 3.80% (CPU 3.44%)]; indicative before: b121 0.5% | <= b139 x (1+NF) | b139 (floor, NF 0.40%): build 139's two admissions move as they are, the empty epoch included, so no start-up figure is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "about 280 ms against nf139's 299.1 ms (-6.35%, beyond NF 3.80%: an outcome cell), if one admission stays in the rebuild (see "Move-only" below; GATE 29 Nov, bead .137)"]. Before: about 299 ms (estimate): one admission (bead ryo-fmx3.1.13.19; PG 6; programs and lint) removes the empty epoch (19 ms) (T1:3); RUF100's re-lowering (64 ms) stays, since M11 keeps a rule with observations lowered alone with its producers and M9 makes one lowering per load a later perf iteration [RECONCILE 29 Nov: programs', plan's and lint's REVIEW 29 Nov: was "about 235 ms (estimate): one admission .. and one lowering per load (PG 1, 8) remove RUF100's re-lowering (64 ms) and the empty epoch (19 ms)"]. Not 74: batch lowering (95-98 ms) and per-rule typing (103 ms) stay, and decision D puts typing on the lint path |
| dagster | store size | **nf139 576,177,274 B**; before: 577,005,334 B (OS) | 1.723 MB 5e10c3cbd (W121:12) | **119,097 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 399,296 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | a few MB: K, findings only (PG 53, 2). Not measured on dagster (fastapi 0.84 MB, Django 2.6 MB on K) |
| Django | total CPU, one worker | **nf139 8.195 CPU-s** (wall 8,200.6 ms); before: 8.89 CPU-s (G; PP 7.96-9.26) | 4.63 CPU-s R60 (TABLE.md:66); 4.813 5e10c3cbd (W121:9); pre-join 5.768 (W87, PLAN.md:856) | **1.30%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.61%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 2.51%]; indicative before: b121 3.3% (W121:9); b139 loaded 14.6% | <= b139 x (1+NF) | b139: nothing is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); pick 13: NF 0.61%; was "at b139 within the floor: one admission's -0.019 s is -0.23% of nf139's 8.195 CPU-s, inside NF 2.51%, so no outcome is owed here (GATE 29 Nov, bead .137)"]. Before: about 8.87: one admission (the empty epoch, -0.019 s, T1:3); RUF100's 0.064 s re-lowering stays (M11) [RECONCILE 29 Nov: was "about 8.81: one admission and lowering (-0.083 s, T1:3)"]. Not restored: pre-join driver, c63 pack |
| Django | ten-worker wall | **nf139 1,898.9 ms** (CPU 12.599 CPU-s, heap high water 1,411.6 MiB, RSS 1,521.5 MiB); before: not kept; measure: window-nine | 0.842 s pool-py (W121:9) | **1.90%** (CPU 1.91%, heap 1.18%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.14% (CPU 0.43%, heap 1.18%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 8.97% (CPU 5.91%, heap 2.14%)]; indicative before: b121 1.4% | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration, as dagster (target 0.842 then) [RECONCILE 29 Nov: was "below b139: PG 13 as dagster"] |
| Django | peak, one worker | **nf139 heap high water 386.1 MiB** (RSS 432.7 MiB, info); before: 432.3 MiB (G; PP 430.8-432.7) | 272.3 MiB 5e10c3cbd pre-join (W87; PLAN.md:856) | **0.00%** on the heap high water (RSS 0.07%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 0.19%, info)]; indicative before: b121 0.5%; b139 0.45% | <= b139 x (1+NF) | 432.3 (floor). The join's +160 MiB has no restoring plan item [GATE 29 Nov, bead .137: judged on the heap high water, nf139 386.1 MiB, NF 0.00%; RSS 432.7 MiB is info] |
| Django | warm rerun | **nf139 85.8 ms** (CPU 85.6 ms); before: 68.8 ms (SC:147; reps 68.0-68.9) | 29 ms build 121 (W121:9) | **6.67%** (CPU 7.20%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.95% (CPU 0.93%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 12.63% (CPU 10.32%)]; indicative before: SC 1.3%; b121 6.9% (ms-rounded) | <= b139 x (1+NF) | 68.8 (floor). K measured 87 ms, which would fail; section 5b' must close it (outbound/cache/sheet.md:559-564). The 29 ms whole-session store is not restored [GATE 29 Nov, bead .137: nf139 measures build 139 at 85.8 ms on one pinned CPU, so K's 87 ms is +1.35%, inside NF 12.63%: on these figures K no longer fails the floor; K and nf139 are different windows, so the gate decides] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 0.95%: K's 87 ms is +1.35% against nf139's 85.8 ms, beyond NF: on these figures K fails the floor again, so section 5b' (outbound/cache/sheet.md:559-564) is owed for the gate, not only for the outcome] [changed: FIXES 29 Nov: a timing floor no lower than its passes' spread: NF 6.67% (CPU 7.20%), so K's 87 ms, +1.35% against nf139's 85.8 ms, is inside the floor and the cell is held at build 139; 5b' stays in the draft as K's own part (outbound/cache/sheet.md 5b'), not as a gate repair; K and nf139 are different windows, so the gate decides] |
| Django | one edit | **nf139 2,313.2 ms** (CPU 2,280.3 ms); before: 2,469 ms (SC:148; reps 2,427-2,678) | 154 ms 5e10c3cbd (W121:9); 177 ms stage-3 bar | **6.05%** (CPU 5.01%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.40% (CPU 0.30%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 6.99% (CPU 6.21%)]; indicative before: SC 10.2%; b121 1.2% | <= b139 x (1+NF) | 475 ms: K (PG 53). 154/177 is not restored (cache decision 5) [GATE 29 Nov, bead .137: 475 ms is -79.47% against nf139's 2,313.2 ms, NF 6.99%: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 0.40%: still beyond NF, an outcome cell] |
| Django | start-up | **nf139 298.0 ms** (CPU 297.8 ms); before: 317.9 ms (G) | 72.7 ms 5e10c3cbd (W121:9); 73.6 (W87) | **2.69%** (CPU 2.71%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.74% (CPU 0.28%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 2.97% (CPU 2.97%)]; indicative before: b121 0.8% | <= b139 x (1+NF) | b139 (floor, NF 0.74%): build 139's two admissions move as they are, the empty epoch included, so no start-up figure is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "about 279 ms against nf139's 298.0 ms (-6.38%, beyond NF 2.97%: an outcome cell), if one admission stays in the rebuild (see "Move-only" below; GATE 29 Nov, bead .137)"]. Before: about 299 ms, as dagster [RECONCILE 29 Nov: was about 235 ms] |
| Django | store size | **nf139 304,275,484 B**; before: 304,664,147 B (OS); 305 MB (SC:149) | 0.690 MB 5e10c3cbd (W121:9) | **21,172 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 53,497 B]; indicative before: b121 0.0%; SC 451 B over three reps | <= b139 + byte spread | 2.6 MB: K (PG 53). 0.69 is not restored [GATE 29 Nov, bead .137: 2.6 MB is -301,675,484 B against nf139's 304,275,484 B, NF 53,497 B: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 21,172 B: still beyond NF, an outcome cell] |
| pandas | total CPU, one worker | **nf139 10.260 CPU-s** (wall 10.288 s); before: 10.93 CPU-s (G; PP 10.42-11.45) | 6.14 CPU-s R60 (TABLE.md:67); 6.421 5e10c3cbd (W121:10) | **1.85%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.19%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 2.55%]; indicative before: b121 0.6%; b139 loaded 9.4% | <= b139 x (1+NF) | b139: nothing is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); pick 13: NF 1.19%; was "at b139 within the floor: one admission's -0.019 s is -0.19% of nf139's 10.260 CPU-s, inside NF 2.55%, so no outcome is owed here (GATE 29 Nov, bead .137)"]. Before: about 10.91: one admission (the empty epoch, -0.019 s); RUF100's 0.064 s re-lowering stays (M11) [RECONCILE 29 Nov: was "about 10.85: one admission and lowering (-0.083 s)"]. Not restored: pre-join driver, c63 pack |
| pandas | ten-worker wall | **nf139 2,141.9 ms** (CPU 15.074 CPU-s, heap high water 1,337.6 MiB, RSS 1,485.0 MiB); before: not kept; measure: window-nine | 1.090 s pool-py (W121:10) | **2.58%** (CPU 1.52%, heap 0.07%) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 5.90% (CPU 1.52%, heap 1.46%)]; indicative before: b121 13.7% (one pass at 2.104) | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration (target 1.090 then) [RECONCILE 29 Nov: was "below b139: PG 13"] |
| pandas | peak, one worker | **nf139 heap high water 361.3 MiB** (RSS 398.6 MiB, info); before: 398.8 MiB (G; PP 398.7-398.9) | 268.1 MiB 5e10c3cbd (W87) | **0.00%** on the heap high water (RSS 0.41%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 0.60%, info)]; indicative before: b121 0.4%; b139 0.05% | <= b139 x (1+NF) | 398.8 (floor) [GATE 29 Nov, bead .137: judged on the heap high water, nf139 361.3 MiB, NF 0.00%; RSS 398.6 MiB is info] |
| pandas | warm rerun | **nf139 77.5 ms** (CPU 77.3 ms); before: 95.9 ms (OS, loaded) | 26 ms build 121 (W121:10) | **28.35%** (CPU 28.32%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.27% (CPU 1.25%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 29.42% (CPU 29.49%)]; indicative before: b121 0.0% (ms-rounded) | <= b139 x (1+NF) | 51 ms: K (PG 53) [GATE 29 Nov, bead .137: 51 ms is -34.23% against nf139's 77.5 ms, NF 29.42%: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 1.27%: still beyond NF, an outcome cell] |
| pandas | one edit | **nf139 2,524.6 ms** (CPU 2,489.0 ms); before: 4,935.3 ms (OS, loaded) | 163 ms 5e10c3cbd (W121:10) | **9.25%** (CPU 4.35%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.25% (CPU 0.20%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 10.88% (CPU 9.16%)]; indicative before: b121 0.7% | <= b139 x (1+NF) | 389 ms: K (PG 53) [GATE 29 Nov, bead .137: 389 ms is -84.59% against nf139's 2,524.6 ms, NF 10.88%: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 0.25%: still beyond NF, an outcome cell] |
| pandas | start-up | **nf139 297.8 ms** (CPU 297.5 ms); before: 317.9 ms (G) | 72.4 ms 5e10c3cbd (W87) | **3.07%** (CPU 2.90%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 3.07% (CPU 2.55%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 3.68% (CPU 3.72%)]; indicative before: b121 1.5% | <= b139 x (1+NF) | b139 (floor, NF 3.07%): build 139's two admissions move as they are, the empty epoch included, so no start-up figure is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "about 279 ms against nf139's 297.8 ms (-6.38%, beyond NF 3.68%: an outcome cell), if one admission stays in the rebuild (see "Move-only" below; GATE 29 Nov, bead .137)"]. Before: about 299 ms, as dagster [RECONCILE 29 Nov: was about 235 ms] |
| pandas | store size | **nf139 389,562,656 B**; before: 389,831,914 B (OS) | 0.624 MB 5e10c3cbd (W121:10) | **257 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 98,380 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | 2.7 MB: K (PG 53) [GATE 29 Nov, bead .137: 2.7 MB is -386,862,656 B against nf139's 389,562,656 B, NF 98,380 B: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 257 B: still beyond NF, an outcome cell] |
| fastapi | total CPU, one worker | **nf139 1.990 CPU-s** (wall 1,993.0 ms); before: 2.19 CPU-s (G; PP 2.08-2.24) | 0.86 CPU-s R60 (TABLE.md:68); 0.911 5e10c3cbd (W121:11); pre-join 0.941 (W87 control, PG 6) | **1.67%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.43%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 7.86%]; indicative before: b121 1.7%; b139 loaded 7.2% | <= b139 x (1+NF) | b139: nothing is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); pick 13: NF 0.43%; was "at b139 within the floor: one admission's -0.019 s is -0.95% of nf139's 1.990 CPU-s, inside NF 7.86%, so no outcome is owed here (GATE 29 Nov, bead .137)"]. Before: about 2.17: one admission (the empty epoch, -0.019 s); RUF100's 0.064 s re-lowering stays (M11) [RECONCILE 29 Nov: was "about 2.11: one admission and lowering (-0.083 s)"]; variant C -0.07% Ir (spike-c.md:35), inside noise. Not restored: pre-join driver, c63 pack (row 3 +12%, open ryo-fmx3.1.16.13) |
| fastapi | ten-worker wall | **nf139 807.1 ms** (CPU 4.000 CPU-s, heap high water 704.8 MiB, RSS 793.1 MiB); before: not kept; measure: window-nine | 0.276 s pool-py (W121:11); ten-worker CPU 1.380 against 3.619 (PG 13) | **3.95%** (CPU 1.30%, heap 0.52%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.41% (CPU 1.30%, heap 0.52%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 23.60% (CPU 7.63%, heap 0.67%)]; indicative before: b121 3.9% | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration (then prep 1.637 -> 0.351 CPU-s, about 0.13 s wall, WORKERS-PRICE.md:86; target 0.276) [RECONCILE 29 Nov: was "below b139: PG 13 .."] |
| fastapi | peak, one worker | **nf139 heap high water 240.0 MiB** (RSS 267.1 MiB, info); before: 267.3 MiB (G; PP 266.7-267.7) | 178.7 MiB 5e10c3cbd (W87) | **0.00%** on the heap high water (RSS 0.27%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 0.76%, info)]; indicative before: b121 0.1%; b139 0.4% | <= b139 x (1+NF) | 267.3 (floor) [GATE 29 Nov, bead .137: judged on the heap high water, nf139 240.0 MiB, NF 0.00%; RSS 267.1 MiB is info] |
| fastapi | warm rerun | **nf139 33.9 ms** (CPU 33.6 ms); before: 40.6 ms (OS, loaded) | 17 ms build 121 (W121:11) | **21.43%** (CPU 21.34%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 9.37% (CPU 9.25%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 28.51% (CPU 28.33%)]; indicative before: b121 70.6% (one pass at 29 ms; ms-rounded) | <= b139 x (1+NF) | 23 ms: K (PG 53) [GATE 29 Nov, bead .137: 23 ms is -32.10% against nf139's 33.9 ms, NF 28.51%: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 9.37%: still beyond NF, an outcome cell] |
| fastapi | one edit | **nf139 835.8 ms** (CPU 805.2 ms); before: 1,775.5 ms (OS, loaded) | 101 ms 5e10c3cbd (W121:11) | **1.77%** (CPU 1.35%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.87% (CPU 1.28%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 23.17% (CPU 9.68%)]; indicative before: b121 3.6% | <= b139 x (1+NF) | 301 ms: K (PG 53) [GATE 29 Nov, bead .137: 301 ms is -63.99% against nf139's 835.8 ms, NF 23.17%: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 0.87%: still beyond NF, an outcome cell] |
| fastapi | start-up | **nf139 298.5 ms** (CPU 297.6 ms); before: 317.9 ms (G; T1:2: 12 runs, trunk 351.7 -> fix 325.7) | 71.9 ms 5e10c3cbd (W121:11) | **6.51%** (CPU 6.50%) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 7.02% (CPU 7.06%)]; indicative before: b121 0.7%; T1 range 308.0-332.3 (loaded) | <= b139 x (1+NF) | b139 (floor, NF 6.51%): build 139's two admissions move as they are, the empty epoch included, so no start-up figure is expected below build 139 [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "about 279 ms against nf139's 298.5 ms (-6.37%, inside NF 7.02%: no outcome owed), if one admission stays in the rebuild (see "Move-only" below; GATE 29 Nov, bead .137)"]. Before: about 299 ms, as dagster [RECONCILE 29 Nov: was about 235 ms] |
| fastapi | store size | **nf139 58,810,561 B**; before: 58,962,786 B (OS) | 0.261 MB 5e10c3cbd (W121:11) | **328 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 665 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | 0.84 MB: K (PG 53) [GATE 29 Nov, bead .137: 0.84 MB is -57,970,561 B against nf139's 58,810,561 B, NF 665 B: beyond NF: an outcome cell] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 328 B: still beyond NF, an outcome cell] |
| hono | total CPU, one worker | **nf139 0.749 CPU-s** (wall 751.7 ms); before: none on record (only a loaded multi-worker price run, 1.221 CPU-s at load 15.7); measure: window-nine | 0.714 CPU-s build 121 (W121:13); R60 0.774 (TABLE.md:69) | **1.55%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.97%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 3.65%]; indicative before: b121 1.7% | <= b139 x (1+NF) | b139 (floor). No plan item with a TypeScript figure [PICKS 29 Nov, pick 14: was "; one admission's start-up share is small (start-up below)"] |
| hono | ten-worker wall | **nf139 189.6 ms** (CPU 1.107 CPU-s, heap high water 305.9 MiB, RSS 353.6 MiB); before: none; measure: window-nine | 0.176 s build 121 (W121:13) | **5.32%** (CPU 2.29%, heap 1.98%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 2.03% (CPU 1.24%, heap 1.98%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 13.35% (CPU 2.46%, heap 3.67%)]; indicative before: b121 5.1% | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration; the screens are prepared per worker (M14) [RECONCILE 29 Nov: screen's REVIEW 29 Nov item 4: was "below b139: PG 13 (one prepared set, `prepare_screens` once per language per request set)"] |
| hono | peak, one worker | **nf139 heap high water 94.2 MiB** (RSS 179.8 MiB, info); before: none one-worker; measure: window-nine | 115.6 MiB build 121 (W121:13) | **0.00%** on the heap high water (RSS 0.00%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.13% on the heap high water (RSS 1.33%, info)]; indicative before: b121 0.2% | <= b139 x (1+NF) | b139 (floor) [GATE 29 Nov, bead .137: judged on the heap high water, nf139 94.2 MiB, NF 0.13%; RSS 179.8 MiB is info] [PICKS 29 Nov, pick 13 (the spread of the medians): NF now 0.00%] |
| hono | warm rerun | **nf139 7.0 ms** (CPU 6.9 ms); before: 9.9 ms (OS, loaded) | 4 ms build 121 (W121:13) | **12.61%** (CPU 12.77%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 8.94% (CPU 8.86%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 32.57% (CPU 31.18%)]; indicative before: b121 0.0% (ms-rounded) | <= b139 x (1+NF) | b139 (floor). K not measured on TypeScript |
| hono | one edit | **nf139 55.9 ms** (CPU 46.3 ms); before: 91.2 ms (OS, loaded) | 24 ms 5e10c3cbd (W121:13) | **25.57%** (CPU 5.35%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 5.26% (CPU 5.21%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 36.99% (CPU 15.00%)]; indicative before: b121 7.7% | <= b139 x (1+NF) | below b139: K keeps no session (PG 53). Not measured on hono |
| hono | start-up (TypeScript) | **nf139 27.4 ms** (CPU 27.2 ms); before: none for build 139; measure: window-nine startup | 16.8 ms 5e10c3cbd (W87) | **3.20%** (CPU 3.11%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.67% (CPU 0.57%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 7.03% (CPU 7.04%)]; indicative before: b121 4.8% | <= b139 x (1+NF) | b139 (floor) [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "below b139: one admission (PG 6). Not quantified"] |
| hono | store size | **nf139 85,407 B**; before: 119,559 B (OS) | 0.031 MB 5e10c3cbd (W121:13) | **0 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor). K's findings-only form not measured on TypeScript |
| vite | total CPU, one worker | **nf139 1.327 CPU-s** (wall 1,330.7 ms); before: none (loaded multi-worker run 2.094 CPU-s); measure: window-nine | 1.269 CPU-s build 121 (W121:14) | **0.49%** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 7.83%]; indicative before: b121 0.4% | <= b139 x (1+NF) | b139 (floor) |
| vite | ten-worker wall | **nf139 328.7 ms** (CPU 1.908 CPU-s, heap high water 330.8 MiB, RSS 398.2 MiB); before: none; measure: window-nine | 0.287 s build 121 (W121:14) | **10.55%** (CPU 9.59%, heap 1.24%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 6.68% (CPU 9.59%, heap 1.24%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 18.54% (CPU 13.21%, heap 2.69%)]; indicative before: b121 2.8% | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration [RECONCILE 29 Nov: was "below b139: PG 13. Not quantified"] |
| vite | peak, one worker | **nf139 heap high water 97.6 MiB** (RSS 179.8 MiB, info); before: none; measure: window-nine | 121.6 MiB build 121 (W121:14) | **0.00%** on the heap high water (RSS 0.00%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 1.33%, info)]; indicative before: b121 1.1% | <= b139 x (1+NF) | b139 (floor) [GATE 29 Nov, bead .137: judged on the heap high water, nf139 97.6 MiB, NF 0.00%; RSS 179.8 MiB is info] |
| vite | warm rerun | **nf139 14.0 ms** (CPU 13.8 ms); before: 15.8 ms (OS, loaded) | 7 ms build 121 (W121:14) | **5.67%** (CPU 5.62%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 3.45% (CPU 3.41%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 7.87% (CPU 7.98%)]; indicative before: b121 28.6% (ms-rounded) | <= b139 x (1+NF) | b139 (floor) |
| vite | one edit | **nf139 70.2 ms** (CPU 61.4 ms); before: 111.3 ms (OS, loaded) | 33 ms 5e10c3cbd (W121:14) | **8.94%** (CPU 1.47%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.97% (CPU 1.42%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 9.43% (CPU 4.23%)]; indicative before: b121 2.0% | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| vite | start-up (TypeScript) | **nf139 27.4 ms** (CPU 27.2 ms); before: none; measure: window-nine startup | 16.8 ms 5e10c3cbd (W87) | **1.43%** (CPU 1.40%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.75% (CPU 0.76%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 2.34% (CPU 2.26%)]; indicative before: b121 6.8% | <= b139 x (1+NF) | b139 (floor) [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "below b139: one admission. Not quantified"] |
| vite | store size | **nf139 298,822 B**; before: 453,989 B (OS) | 0.140 MB 5e10c3cbd (W121:14) | **0 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| ripgrep | total CPU, one worker | **nf139 0.394 CPU-s** (wall 394.1 ms); before: none (loaded multi-worker run 0.669 CPU-s); measure: window-nine | 0.375 CPU-s build 121 (W121:15) | **1.64%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.20%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 9.63%]; indicative before: b121 2.4% | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | ten-worker wall | **nf139 117.7 ms** (CPU 0.596 CPU-s, heap high water 285.4 MiB, RSS 309.0 MiB); before: none; measure: window-nine | 0.125 s build 121 (W121:15) | **8.84%** (CPU 0.72%, heap 1.50%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.75% (CPU 0.18%, heap 1.50%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 12.34% (CPU 1.98%, heap 2.58%)]; indicative before: b121 12.0% | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration [RECONCILE 29 Nov: was "below b139: PG 13. Not quantified"] |
| ripgrep | peak, one worker | **nf139 heap high water 95.5 MiB** (RSS 179.8 MiB, info); before: none; measure: window-nine | 107.9 MiB 5e10c3cbd (W121:15) | **0.00%** on the heap high water (RSS 0.00%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 1.33%, info)]; indicative before: b121 0.3% | <= b139 x (1+NF) | b139 (floor) [GATE 29 Nov, bead .137: judged on the heap high water, nf139 95.5 MiB, NF 0.00%; RSS 179.8 MiB is info] |
| ripgrep | warm rerun | **nf139 4.9 ms** (CPU 4.7 ms); before: 5.9 ms (OS, loaded) | 3 ms build 121 (W121:15) | **10.20%** (CPU 10.63%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 7.61% (CPU 7.79%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 12.57% (CPU 12.97%)]; indicative before: b121 ms-rounded, raw in op-w121r*-warm.json | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | one edit | **nf139 58.7 ms** (CPU 40.9 ms); before: 86.8 ms (OS, loaded) | 15 ms 5e10c3cbd (W121:15) | **25.49%** (CPU 2.77%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 15.05% (CPU 2.77%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 34.23% (CPU 3.40%)]; indicative before: b121 28.6% (one pass at 44 ms) | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| ripgrep | start-up (Rust) | **nf139 21.7 ms** (CPU 21.5 ms); before: none; measure: window-nine startup | 8.5 ms 5e10c3cbd (W87) | **1.65%** (CPU 1.68%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.55% (CPU 0.51%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 3.08% (CPU 3.04%)]; indicative before: b121 2.4% | <= b139 x (1+NF) | b139 (floor) [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "below b139: one admission. Not quantified"] |
| ripgrep | store size | **nf139 35,989 B**; before: 45,373 B (OS) | 0.007 MB 5e10c3cbd (W121:15) | **0 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| clap | total CPU, one worker | **nf139 0.462 CPU-s** (wall 462.2 ms); before: none (loaded multi-worker run 0.784 CPU-s); measure: window-nine | 0.420 CPU-s 5e10c3cbd (W121:16) | **2.34%** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 30.69%]; indicative before: b121 11.8% (one pass at 0.493) | <= b139 x (1+NF) | b139 (floor) |
| clap | ten-worker wall | **nf139 129.2 ms** (CPU 0.689 CPU-s, heap high water 249.5 MiB, RSS 289.5 MiB); before: none; measure: window-nine | 0.124 s build 121 (W121:16) | **16.36%** (CPU 2.75%, heap 0.20%) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 18.37% (CPU 8.43%, heap 5.86%)]; indicative before: b121 11.3% | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration [RECONCILE 29 Nov: was "below b139: PG 13. Not quantified"] |
| clap | peak, one worker | **nf139 heap high water 67.9 MiB** (RSS 179.8 MiB, info); before: none; measure: window-nine | 81.1 MiB build 121 (W121:16) | **0.00%** on the heap high water (RSS 0.00%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 1.33%, info)]; indicative before: b121 0.1% | <= b139 x (1+NF) | b139 (floor) [GATE 29 Nov, bead .137: judged on the heap high water, nf139 67.9 MiB, NF 0.00%; RSS 179.8 MiB is info] |
| clap | warm rerun | **nf139 5.6 ms** (CPU 5.5 ms); before: 11.0 ms (OS, loaded) | 3 ms build 121 (W121:16) | **4.33%** (CPU 4.18%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.03% (CPU 0.00%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 8.76% (CPU 9.07%)]; indicative before: b121 0.0% (ms-rounded) | <= b139 x (1+NF) | b139 (floor) |
| clap | one edit | **nf139 55.4 ms** (CPU 46.3 ms); before: 100.4 ms (OS, loaded) | 17 ms 5e10c3cbd (W121:16) | **13.63%** (CPU 2.61%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 3.94% (CPU 0.67%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 18.63% (CPU 10.06%)]; indicative before: b121 2.6% | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| clap | start-up (Rust) | **nf139 21.7 ms** (CPU 21.6 ms); before: none; measure: window-nine startup | 8.3 ms 5e10c3cbd (W87) | **1.26%** (CPU 1.11%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 1.26% (CPU 1.00%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 6.04% (CPU 5.77%)]; indicative before: b121 1.4% | <= b139 x (1+NF) | b139 (floor) [PICKS 29 Nov, pick 14 (owner: "sure whatever those look fine"): one admission is a later perf iteration (mechanisms.md M48); was "below b139: one admission. Not quantified"] |
| clap | store size | **nf139 50,900 B**; before: 73,480 B (OS) | 0.013 MB 5e10c3cbd (W121:16) | **0 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0 B]; indicative before: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| Tastemaker check (old SDK, pinned) | total CPU, one worker | **nf139 21.476 CPU-s** (wall 21.529 s); before: 22.618 CPU-s (G; LP 22.144-24.071, load 3.4-4.8) | 20.611 CPU-s build 87 (W87:47, one run); 20.668 build 121 median (W121:17) | **1.11%** [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.81%] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 1.27%]; indicative before: b121 0.6%; b139 loaded 8.7% (LP) | floor only: <= b139 x (1+NF); a breach is a gate fault | b139: pinned, nothing credited. After Tastemaker moves, the double admission (1.59 of 9.62 s call wall, 16.6%; bead ryo-fmx3.1.13.19) and row 10 (+600 M instructions on Root, PG 10) are its expected gains |
| Tastemaker check (old SDK, pinned) | ten-worker wall | **nf139 13.553 s** (CPU 30.474 CPU-s, heap high water 1,543.6 MiB, RSS 1,959.4 MiB); before: not kept (landing-pairs.sh printed it; G keeps CPU 30.859 and peak 1,927.2 only); measure: window-nine | 13.124 s build 121 (W121:17) | **0.67%** (CPU 0.55%, heap 0.51%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.09% (CPU 0.55%, heap 0.51%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.75% (CPU 2.71%, heap 9.10%)]; indicative before: b121 1.1% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | peak, one worker | **nf139 heap high water 1,053.4 MiB** (RSS 1,344.0 MiB, info); before: 1,343.6 MiB (G; LP 1,338.7-1,352.7) | 1,312.7 MiB build 121 (W121:17) | **0.00%** on the heap high water (RSS 0.22%, info) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0.00% on the heap high water (RSS 1.51%, info)]; indicative before: b121 1.5%; LP 1.0% | floor only | b139: pinned [GATE 29 Nov, bead .137: judged on the heap high water, nf139 1,053.4 MiB, NF 0.00%; RSS 1,344.0 MiB is info] |
| Tastemaker check (old SDK, pinned) | warm rerun | **nf139 285.0 ms** (CPU 284.8 ms); before: 637.5 ms (OS, load 6.5) | 226 ms build 121 (W121:17) | **9.37%** (CPU 9.40%) [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 13.25% (CPU 13.28%)]; indicative before: b121 0.4% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | one edit | **nf139 15,821.3 ms** (CPU 15,783.1 ms); before: 43,236.8 ms (OS, load 6.9; cold was 56.6 s against G's 22.6, so loaded) | 15,142 ms 5e10c3cbd (W121:17) | **1.04%** (CPU 0.93%) [changed: FIXES 29 Nov: a timing floor is no lower than the narrower nf139 copy's pass spread (gate_rule.py; heap and store keep the gap of the medians); was 0.89% (CPU 0.84%)] [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 1.33% (CPU 1.27%)]; indicative before: b121 0.1% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | start-up | no cell: start-up is per language, and the check has no zero-file row (W121:26) | none | none | none | none |
| Tastemaker check (old SDK, pinned) | store size | **nf139 2,482,937 B**; before: 2,482,937 B (OS; LP store_bytes) | 2,477,287 B, the plain-composition check (engine/STATE.md:10974, PG 52) | **0 B** [PICKS 29 Nov, pick 13 (owner: "sure whatever those look fine"): the spread of the medians; was 0 B]; indicative before: b121 0.0%; byte spread | floor only | b139: pinned |

## Noise floors measured (nf139, 29 Nov, bead ryo-fmx3.1.13.23.4.137)

**How nf139 was run.** `gate-window.py nf139 b139=$R self=$R`, build 139's kept images against themselves (the same bytes:
`2a207464c`, SHA256SUMS checked), with the packs committed at `2a207464c` (`tip-pack.sh`).
- Timing: 08:15 to 09:12 UTC, 6 arm-passes of 9.6 min each.
- Order: b139 1, self 1, self 2, b139 2, b139 3, self 3.
- Load: one-minute load 1.9 to 3.0, of which the window's own harness and ten-worker runs are part.
- Locks: `wait-timing-window.sh` returned at once; the full lock and the quiet lock (exclusive) were held throughout.
- Answers: every answer of the 6 × 143 cells was equal (benches against price.py's reference; the check against
  `live-reference-ryo.sarif`; the warm series against their cold output).
- Records: `build/tm-int/runs/gate/nf139/{b139,self}-p{1,2,3}.json` and the log `build/tm-int/runs/gate/nf139.log`.
- This table is `gate-compare.py floors nf139`. The NF column is the floor the gate uses: the gap of the medians (pick 13), raised
  on a timing cell to the narrower copy's pass spread [changed: FIXES 29 Nov], never widened by a gate window's own spread. [PICKS 29 Nov, pick 13: recomputed from the same records of 08:15-09:12, no new run; was
  the largest of the two pass spreads and the gap]

**What the floors say** (PICKS 29 Nov, pick 13: the spread of the medians; the earlier text, on the largest pass spread, is in
the evidence repository's history):
- **One-worker heap high water is deterministic.** Both copies' medians are equal to the byte on every bench (the check
  0.00%, hono 0.00%), so any growth of the one-worker requested heap fails the gate. At ten workers the gap of the medians
  runs from 0.07% (pandas) to 1.98% (hono), median 0.52%.
- **Median floor by metric** [changed: FIXES 29 Nov: a timing floor no lower than the narrower copy's pass spread; was cpu1
  0.61%, cpu10 1.24%, wall10 1.41%, start-up wall 0.74% CPU 0.67%, warm wall 3.45% CPU 3.41%, edit wall 1.45% CPU 1.28%]:
  - cpu1 1.55%, cpu10 1.52%, wall10 3.95%;
  - heap1 0.00%, heap10 0.52% (the gap, unchanged);
  - start-up wall 2.45%, CPU 2.46%;
  - warm wall 9.37%, CPU 9.40%;
  - edit wall 8.94%, CPU 2.77%.
- **The narrowest judged timing cells:** vite/cpu1 0.49%, check/cpu10 0.55%, check/wall10 0.67%, ripgrep/cpu10 0.72%,
  dagster/cpu1 0.75%, dagster/cpu10 0.83%. No timing floor is 0.00% now. [changed: FIXES 29 Nov: was clap/warm_cpu 0.00%,
  clap/warm_wall 0.03%, check/wall10 0.09%, ripgrep/cpu10 0.18%, pandas/edit_cpu 0.20%, ripgrep/cpu1 0.20%]
- **The widest judged cells:** pandas/warm_wall 28.35%, pandas/warm_cpu 28.32%, hono/edit_wall 25.57%, ripgrep/edit_wall
  25.49%, fastapi/warm_wall 21.43%, fastapi/warm_cpu 21.34%. [changed: FIXES 29 Nov: was clap/wall10 16.36%, ripgrep/edit_wall
  15.05%, vite/cpu10 9.59%, check/warm_cpu 9.40%, fastapi/warm_wall 9.37%, check/warm_wall 9.37%]
- **Stores:** check 0 B, clap 0 B, dagster 119,097 B, django 21,172 B, fastapi 328 B, hono 0 B, pandas 257 B, ripgrep 0 B, vite 0 B.
- **What changed from the pass-spread floors.** Every floor is the same or narrower (the gap was already one of the three
  spreads): clap cpu1 30.69% -> 2.34%, fastapi wall10 23.60% -> 1.41%, hono edit wall 36.99% -> 5.26%. A tighter floor
  makes the NO-VERDICT guard (a window's pass spread over twice nf139's) the main protection against a noisy window. A re-run
  of nf139 would replace these medians.
- **Ten workers here are not window-nine's.** One worker is pinned to CPU 4 (gate-paths.conf `GATE_ONE_CPU`). Ten workers
  run on CPUs 0-9 (`GATE_TEN_CPUS`), since build 139 sizes its pool by its CPU set (lint_image `available_parallelism`;
  check_session/worker.rs:78). `RAYON_NUM_THREADS` does not change the pool: a probe with it set to 1 and to 10 on CPUs 4-9 gave
  the same CPU, wall and threads. So no run of a 1- or 10-worker cell can be pinned to the six CPUs 4-9. The one-worker
  figures match G's one-core figures (fastapi 1.99 CPU-s and 267 MiB RSS, against G's 2.19 and 267.3).

| cell | judged | b139 median | self median | b139 spread | self spread | gap of medians | NF |
|---|---|---|---|---|---|---|---|
| django/cpu1 | yes | 8.201 s | 8.151 s | 2.51% | 1.30% | 0.61% | **1.30%** |
| django/heap1 | yes | 386.06 MiB | 386.06 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| django/cpu10 | yes | 12.626 s | 12.572 s | 1.91% | 5.91% | 0.43% | **1.91%** |
| django/wall10 | yes | 1,893.0 ms | 1,914.5 ms | 1.90% | 8.97% | 1.14% | **1.90%** |
| django/heap10 | yes | 1,426.53 MiB | 1,409.95 MiB | 2.14% | 1.33% | 1.18% | **1.18%** |
| django/startup_wall | yes | 300.0 ms | 297.8 ms | 2.69% | 2.97% | 0.74% | **2.69%** |
| django/startup_cpu | yes | 298.3 ms | 297.5 ms | 2.71% | 2.97% | 0.28% | **2.71%** |
| django/warm_cpu | yes | 86.0 ms | 85.2 ms | 10.32% | 7.20% | 0.93% | **7.20%** |
| django/warm_wall | yes | 86.3 ms | 85.4 ms | 12.63% | 6.67% | 0.95% | **6.67%** |
| django/edit_cpu | yes | 2,283.8 ms | 2,276.9 ms | 5.01% | 6.21% | 0.30% | **5.01%** |
| django/edit_wall | yes | 2,317.8 ms | 2,308.6 ms | 6.99% | 6.05% | 0.40% | **6.05%** |
| django/store | yes | 304,268,459 B | 304,289,631 B | 33,217 B | 53,497 B | 21,172 B | **21,172 B** |
| django/wall1 | info | 8,206.5 ms | 8,156.6 ms | 3.05% | 1.37% | 0.61% | **1.37%** |
| django/rss1 | info | 432.9 MiB | 432.6 MiB | 0.08% | 0.19% | 0.07% | **0.07%** |
| django/rss10 | info | 1,525.0 MiB | 1,518.0 MiB | 1.00% | 1.42% | 0.46% | **0.46%** |
| django/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| pandas/cpu1 | yes | 10.321 s | 10.199 s | 2.55% | 1.85% | 1.19% | **1.85%** |
| pandas/heap1 | yes | 361.28 MiB | 361.28 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| pandas/cpu10 | yes | 15.112 s | 14.885 s | 1.25% | 1.39% | 1.52% | **1.52%** |
| pandas/wall10 | yes | 2,122.6 ms | 2,177.3 ms | 2.12% | 5.90% | 2.58% | **2.58%** |
| pandas/heap10 | yes | 1,337.10 MiB | 1,338.06 MiB | 0.60% | 1.46% | 0.07% | **0.07%** |
| pandas/startup_wall | yes | 303.1 ms | 294.1 ms | 3.68% | 2.88% | 3.07% | **3.07%** |
| pandas/startup_cpu | yes | 301.3 ms | 293.9 ms | 3.72% | 2.90% | 2.55% | **2.90%** |
| pandas/warm_cpu | yes | 77.8 ms | 76.8 ms | 29.49% | 28.32% | 1.25% | **28.32%** |
| pandas/warm_wall | yes | 78.0 ms | 77.1 ms | 29.42% | 28.35% | 1.27% | **28.35%** |
| pandas/edit_cpu | yes | 2,486.4 ms | 2,491.5 ms | 9.16% | 4.35% | 0.20% | **4.35%** |
| pandas/edit_wall | yes | 2,521.5 ms | 2,527.7 ms | 10.88% | 9.25% | 0.25% | **9.25%** |
| pandas/store | yes | 389,562,729 B | 389,562,472 B | 98,380 B | 98,115 B | 257 B | **257 B** |
| pandas/wall1 | info | 10.374 s | 10.202 s | 3.00% | 2.32% | 1.68% | **2.32%** |
| pandas/rss1 | info | 398.3 MiB | 400.0 MiB | 0.14% | 0.60% | 0.41% | **0.41%** |
| pandas/rss10 | info | 1,484.8 MiB | 1,485.3 MiB | 0.93% | 1.87% | 0.04% | **0.04%** |
| pandas/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| fastapi/cpu1 | yes | 1.987 s | 1.995 s | 1.67% | 7.86% | 0.43% | **1.67%** |
| fastapi/heap1 | yes | 240.03 MiB | 240.03 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| fastapi/cpu10 | yes | 3.996 s | 4.048 s | 1.23% | 7.63% | 1.30% | **1.30%** |
| fastapi/wall10 | yes | 798.0 ms | 809.3 ms | 3.95% | 23.60% | 1.41% | **3.95%** |
| fastapi/heap10 | yes | 707.56 MiB | 703.93 MiB | 0.67% | 0.46% | 0.52% | **0.52%** |
| fastapi/startup_wall | yes | 312.4 ms | 293.3 ms | 7.02% | 3.89% | 6.51% | **6.51%** |
| fastapi/startup_cpu | yes | 312.1 ms | 293.1 ms | 7.06% | 3.50% | 6.50% | **6.50%** |
| fastapi/warm_cpu | yes | 35.1 ms | 32.1 ms | 28.33% | 21.34% | 9.25% | **21.34%** |
| fastapi/warm_wall | yes | 35.3 ms | 32.3 ms | 28.51% | 21.43% | 9.37% | **21.43%** |
| fastapi/edit_cpu | yes | 801.6 ms | 811.9 ms | 1.35% | 9.68% | 1.28% | **1.35%** |
| fastapi/edit_wall | yes | 832.2 ms | 839.4 ms | 1.77% | 23.17% | 0.87% | **1.77%** |
| fastapi/store | yes | 58,810,627 B | 58,810,299 B | 164 B | 665 B | 328 B | **328 B** |
| fastapi/wall1 | info | 1,989.1 ms | 1,997.4 ms | 1.82% | 10.40% | 0.42% | **1.82%** |
| fastapi/rss1 | info | 266.7 MiB | 267.4 MiB | 0.76% | 0.66% | 0.27% | **0.27%** |
| fastapi/rss10 | info | 795.5 MiB | 791.1 MiB | 1.35% | 0.35% | 0.55% | **0.55%** |
| fastapi/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| dagster/cpu1 | yes | 18.206 s | 18.128 s | 1.49% | 0.75% | 0.43% | **0.75%** |
| dagster/heap1 | yes | 419.28 MiB | 419.28 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| dagster/cpu10 | yes | 25.586 s | 25.653 s | 0.83% | 1.37% | 0.26% | **0.83%** |
| dagster/wall10 | yes | 4,377.1 ms | 4,393.6 ms | 1.15% | 1.38% | 0.38% | **1.15%** |
| dagster/heap10 | yes | 1,491.11 MiB | 1,493.89 MiB | 1.06% | 2.50% | 0.19% | **0.19%** |
| dagster/startup_wall | yes | 298.5 ms | 299.7 ms | 2.21% | 3.80% | 0.40% | **2.21%** |
| dagster/startup_cpu | yes | 298.2 ms | 299.4 ms | 2.21% | 3.44% | 0.41% | **2.21%** |
| dagster/warm_cpu | yes | 224.1 ms | 225.8 ms | 8.98% | 10.65% | 0.76% | **8.98%** |
| dagster/warm_wall | yes | 224.3 ms | 226.2 ms | 8.98% | 10.64% | 0.86% | **8.98%** |
| dagster/edit_cpu | yes | 5,386.5 ms | 5,317.8 ms | 3.79% | 4.12% | 1.29% | **3.79%** |
| dagster/edit_wall | yes | 5,422.7 ms | 5,345.3 ms | 10.89% | 5.16% | 1.45% | **5.16%** |
| dagster/store | yes | 576,128,730 B | 576,247,827 B | 223,912 B | 399,296 B | 119,097 B | **119,097 B** |
| dagster/wall1 | info | 18.264 s | 18.179 s | 1.46% | 0.81% | 0.47% | **0.81%** |
| dagster/rss1 | info | 461.8 MiB | 461.9 MiB | 0.27% | 0.20% | 0.02% | **0.02%** |
| dagster/rss10 | info | 1,571.5 MiB | 1,568.9 MiB | 0.78% | 0.97% | 0.17% | **0.17%** |
| dagster/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| hono/cpu1 | yes | 0.749 s | 0.756 s | 1.55% | 3.65% | 0.97% | **1.55%** |
| hono/heap1 | yes | 94.20 MiB | 94.20 MiB | 0.00% | 0.13% | 0.00% | **0.00%** |
| hono/cpu10 | yes | 1.095 s | 1.109 s | 2.46% | 2.29% | 1.24% | **2.29%** |
| hono/wall10 | yes | 189.0 ms | 192.8 ms | 5.32% | 13.35% | 2.03% | **5.32%** |
| hono/heap10 | yes | 302.70 MiB | 308.69 MiB | 3.67% | 2.11% | 1.98% | **1.98%** |
| hono/startup_wall | yes | 27.3 ms | 27.5 ms | 3.20% | 7.03% | 0.67% | **3.20%** |
| hono/startup_cpu | yes | 27.2 ms | 27.3 ms | 3.11% | 7.04% | 0.57% | **3.11%** |
| hono/warm_cpu | yes | 6.5 ms | 7.1 ms | 12.77% | 31.18% | 8.86% | **12.77%** |
| hono/warm_wall | yes | 6.7 ms | 7.3 ms | 12.61% | 32.57% | 8.94% | **12.61%** |
| hono/edit_cpu | yes | 46.1 ms | 48.5 ms | 5.35% | 15.00% | 5.21% | **5.35%** |
| hono/edit_wall | yes | 54.4 ms | 57.3 ms | 25.57% | 36.99% | 5.26% | **25.57%** |
| hono/store | yes | 85,407 B | 85,407 B | 0 B | 0 B | 0 B | **0 B** |
| hono/wall1 | info | 750.1 ms | 757.7 ms | 1.40% | 3.60% | 1.02% | **1.40%** |
| hono/rss1 | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| hono/rss10 | info | 347.5 MiB | 354.4 MiB | 3.81% | 3.03% | 1.98% | **1.98%** |
| hono/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| vite/cpu1 | yes | 1.333 s | 1.327 s | 7.83% | 0.41% | 0.49% | **0.49%** |
| vite/heap1 | yes | 97.58 MiB | 97.58 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| vite/cpu10 | yes | 2.088 s | 1.906 s | 13.21% | 0.83% | 9.59% | **9.59%** |
| vite/wall10 | yes | 341.2 ms | 319.8 ms | 18.54% | 10.55% | 6.68% | **10.55%** |
| vite/heap10 | yes | 328.76 MiB | 332.82 MiB | 2.69% | 2.53% | 1.24% | **1.24%** |
| vite/startup_wall | yes | 27.5 ms | 27.3 ms | 1.43% | 2.34% | 0.75% | **1.43%** |
| vite/startup_cpu | yes | 27.3 ms | 27.1 ms | 1.40% | 2.26% | 0.76% | **1.40%** |
| vite/warm_cpu | yes | 13.4 ms | 13.9 ms | 7.98% | 5.62% | 3.41% | **5.62%** |
| vite/warm_wall | yes | 13.6 ms | 14.1 ms | 7.87% | 5.67% | 3.45% | **5.67%** |
| vite/edit_cpu | yes | 60.9 ms | 61.8 ms | 4.23% | 1.47% | 1.42% | **1.47%** |
| vite/edit_wall | yes | 70.9 ms | 69.5 ms | 8.94% | 9.43% | 1.97% | **8.94%** |
| vite/store | yes | 298,822 B | 298,822 B | 0 B | 0 B | 0 B | **0 B** |
| vite/wall1 | info | 1,338.1 ms | 1,330.1 ms | 10.87% | 0.66% | 0.60% | **0.66%** |
| vite/rss1 | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| vite/rss10 | info | 399.7 MiB | 396.6 MiB | 5.54% | 3.39% | 0.77% | **0.77%** |
| vite/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| ripgrep/cpu1 | yes | 0.394 s | 0.393 s | 9.63% | 1.64% | 0.20% | **1.64%** |
| ripgrep/heap1 | yes | 95.53 MiB | 95.53 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| ripgrep/cpu10 | yes | 0.595 s | 0.596 s | 0.72% | 1.98% | 0.18% | **0.72%** |
| ripgrep/wall10 | yes | 117.2 ms | 118.1 ms | 8.84% | 12.34% | 0.75% | **8.84%** |
| ripgrep/heap10 | yes | 288.09 MiB | 283.84 MiB | 2.58% | 1.49% | 1.50% | **1.50%** |
| ripgrep/startup_wall | yes | 21.8 ms | 21.6 ms | 1.65% | 3.08% | 0.55% | **1.65%** |
| ripgrep/startup_cpu | yes | 21.6 ms | 21.5 ms | 1.68% | 3.04% | 0.51% | **1.68%** |
| ripgrep/warm_cpu | yes | 4.4 ms | 4.8 ms | 12.97% | 10.63% | 7.79% | **10.63%** |
| ripgrep/warm_wall | yes | 4.6 ms | 4.9 ms | 12.57% | 10.20% | 7.61% | **10.20%** |
| ripgrep/edit_cpu | yes | 40.5 ms | 41.7 ms | 2.52% | 3.40% | 2.77% | **2.77%** |
| ripgrep/edit_wall | yes | 54.6 ms | 62.8 ms | 34.23% | 25.49% | 15.05% | **25.49%** |
| ripgrep/store | yes | 35,989 B | 35,989 B | 0 B | 0 B | 0 B | **0 B** |
| ripgrep/wall1 | info | 394.7 ms | 393.5 ms | 9.72% | 1.69% | 0.30% | **1.69%** |
| ripgrep/rss1 | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| ripgrep/rss10 | info | 303.9 MiB | 309.8 MiB | 4.00% | 1.11% | 1.94% | **1.94%** |
| ripgrep/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| clap/cpu1 | yes | 0.457 s | 0.467 s | 1.81% | 30.69% | 2.34% | **2.34%** |
| clap/heap1 | yes | 67.88 MiB | 67.88 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| clap/cpu10 | yes | 0.682 s | 0.701 s | 2.54% | 8.43% | 2.75% | **2.75%** |
| clap/wall10 | yes | 124.3 ms | 144.6 ms | 9.80% | 18.37% | 16.36% | **16.36%** |
| clap/heap10 | yes | 249.77 MiB | 249.27 MiB | 5.86% | 2.75% | 0.20% | **0.20%** |
| clap/startup_wall | yes | 21.7 ms | 21.9 ms | 1.11% | 6.04% | 1.26% | **1.26%** |
| clap/startup_cpu | yes | 21.5 ms | 21.7 ms | 1.11% | 5.77% | 1.00% | **1.11%** |
| clap/warm_cpu | yes | 5.5 ms | 5.5 ms | 9.07% | 4.18% | 0.00% | **4.18%** |
| clap/warm_wall | yes | 5.6 ms | 5.6 ms | 8.76% | 4.33% | 0.03% | **4.33%** |
| clap/edit_cpu | yes | 46.4 ms | 46.1 ms | 10.06% | 2.61% | 0.67% | **2.61%** |
| clap/edit_wall | yes | 55.4 ms | 53.3 ms | 18.63% | 13.63% | 3.94% | **13.63%** |
| clap/store | yes | 50,900 B | 50,900 B | 0 B | 0 B | 0 B | **0 B** |
| clap/wall1 | info | 457.3 ms | 468.1 ms | 1.81% | 42.27% | 2.36% | **2.36%** |
| clap/rss1 | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| clap/rss10 | info | 288.9 MiB | 290.1 MiB | 1.34% | 2.24% | 0.44% | **0.44%** |
| clap/startup_rss | info | 179.8 MiB | 179.8 MiB | 1.33% | 0.00% | 0.00% | **0.00%** |
| check/cpu1 | yes | 21.562 s | 21.389 s | 1.11% | 1.27% | 0.81% | **1.11%** |
| check/heap1 | yes | 1,053.40 MiB | 1,053.40 MiB | 0.00% | 0.00% | 0.00% | **0.00%** |
| check/cpu10 | yes | 30.636 s | 30.468 s | 2.71% | 0.38% | 0.55% | **0.55%** |
| check/wall10 | yes | 13.547 s | 13.559 s | 0.75% | 0.67% | 0.09% | **0.67%** |
| check/heap10 | yes | 1,537.80 MiB | 1,545.68 MiB | 9.10% | 3.94% | 0.51% | **0.51%** |
| check/warm_cpu | yes | 288.4 ms | 263.6 ms | 2.83% | 13.28% | 9.40% | **9.40%** |
| check/warm_wall | yes | 288.6 ms | 263.9 ms | 2.88% | 13.25% | 9.37% | **9.37%** |
| check/edit_cpu | yes | 15.820 s | 15.688 s | 0.93% | 1.27% | 0.84% | **0.93%** |
| check/edit_wall | yes | 15.858 s | 15.718 s | 1.04% | 1.33% | 0.89% | **1.04%** |
| check/store | yes | 2,482,937 B | 2,482,937 B | 0 B | 0 B | 0 B | **0 B** |
| check/wall1 | info | 21.592 s | 21.466 s | 1.13% | 1.54% | 0.59% | **1.13%** |
| check/rss1 | info | 1,345.5 MiB | 1,342.6 MiB | 1.51% | 1.04% | 0.22% | **0.22%** |
| check/rss10 | info | 1,962.8 MiB | 1,956.1 MiB | 4.13% | 3.47% | 0.34% | **0.34%** |
| check/engine_cpu1 | info | 12.737 s | 12.757 s | 0.57% | 0.49% | 0.16% | **0.49%** |
| check/engine_cpu10 | info | 18.701 s | 18.390 s | 3.56% | 0.69% | 1.69% | **1.69%** |

## Move-only: the expected column recomputed (GATE 29 Nov, bead ryo-fmx3.1.13.23.4.137)

The rebuild moves build 139's mechanisms (mechanisms.md, bead .136). Each expected claim was checked against its fate there,
then against the measured floors above. An expected change inside its cell's floor is no outcome: the cell is held at build 139.

- **Later perf iterations, credited nowhere.** RECONCILE had already taken row 13 out, and no expected cell rests on the other
  later iterations:
  - row 13, the frozen prepared set (M8, M12, M14): every ten-worker cell, at b139;
  - one lowering per load (M9);
  - RUF100's re-lowering, which M11 keeps (64 ms);
  - answers as store tables (M1), the frozen dictionary layer (M12, M13), and pooling the retained columns (M47).
- **Kept and credited:**
  - K, the findings-only kept store (M26 KEEP), with its full-hit replay (M28) and section 5b';
  - variant C's table (M25 KEEP): -0.07% / -0.29% Ir, inside every CPU floor, so it shows in G1 only;
  - dropping the whole-call memo (M27 KEEP): the check only, pinned.
- **One admission (bead ryo-fmx3.1.13.19): a later perf iteration** (PICKS 29 Nov, pick 14; owner, 29 Nov: "sure whatever
  those look fine"; the bead's note of 27 Nov: "DECIDED .. NOT stage 2 .. MOVED TO STAGE 3"). mechanisms.md M48 (REVERT): build
  139's two admissions move as they are (lint's use case moves the SDK's `admit` and `epoch`; programs' `load` admits again),
  and the lint and programs work orders no longer remove the second one. So no CPU or start-up cell is owed, and the plan's
  outcome cells are K's alone. [was: "for the PM": the drafts still removed it, and the Python start-up cells were outcome cells
  "if one admission stays"]
- **The one-worker CPU cells:** b139 (floors 0.75% dagster to 1.85% pandas: Django 1.30%, fastapi 1.67%). [changed: FIXES 29 Nov: was "floors now 0.43% dagster to 0.43% fastapi, pick 13"]
- **Python start-up:** b139 (nf139 297.8-299.1 ms; floors 2.21% dagster, 2.69% Django, 3.07% pandas,
  6.51% fastapi) [changed: FIXES 29 Nov: was 0.40% dagster, 0.74% Django]. [was: about 279-280 ms, -6.4%, outcome cells on Django, pandas and dagster]
- **K's cells:**
  - Python one edit and store: far beyond the floors, so outcome cells.
  - pandas and fastapi warm: -34.2% and -32.1% against floors of 28.35% and 21.43%, so still outcome cells. [changed: FIXES 29
    Nov: was floors of 1.27% and 9.37% (pick 13)]
  - Django warm: K's 87 ms is +1.35% against nf139's 85.8 ms, inside its floor of 6.67% (CPU 7.20%). [changed: FIXES 29 Nov:
    was "beyond its floor of 0.95% (pick 13; was inside 12.63%)"]
    - So on these figures K holds the cell at build 139, and 5b' is not owed for the gate. It stays in the draft as K's own
      part (outbound/cache/sheet.md 5b'), which takes the cross-file rules out of an unchanged rerun. [changed: FIXES 29 Nov:
      was "K fails that floor: section 5b' .. is owed for the gate"]
    - K's figures come from another window (bead ryo-fmx3.1.11.14), so only the gate decides.
  - dagster warm and edit, and every TypeScript and Rust one-edit cell: "below" with no figure, so no outcome can be owed
    until K is measured there.
- **TypeScript and Rust start-up:** b139 (one admission is a later perf iteration, M48). nf139 puts these cells at
  21.7-27.4 ms. [was: "below, not quantified" (one admission)]
- **Peak:** every peak cell is held at b139, now judged on the heap high water.

## The plan's improvements and the cells that must show them

| item | perf-gains row / source | crates (work orders) | cells | expected effect |
|---|---|---|---|---|
| frozen prepared set shared by every worker (a later perf iteration, not this build) | 13, parked 89d13a19e; WORKERS-PRICE.md:86; engine/STATE.md:9815-9816 | none in this build (mechanisms.md M8, M12, M14: bound, seeded and screened per worker as build 139); the scheduler keeps jobs borrowed so it can land later (row 170) [RECONCILE 29 Nov: was "programs, symbols, screen, operators, lint; scheduler (borrowed jobs)"] | ten-worker wall, all eight benches | fastapi ten-worker prep 1.637 -> 0.351 CPU-s; ten-worker CPU 3.619 -> 1.380 and 838 -> 387 MiB (tip against prototype); targets 0.276 / 0.842 / 1.090 / 1.668 s |
| removing the double admission (a later perf iteration, not this build) | bead ryo-fmx3.1.13.19; PG 6; T1:3 | none in this build (mechanisms.md M48: lint's `admit` and programs' `load` both admit, as build 139) | Python start-up; the check after the move | none in this build; when it lands: about -19 ms Python start-up (the empty epoch) and 16.6% of the check's call wall [PICKS 29 Nov, pick 14: was "lint, programs (edges/sdk admits nothing)" and "about -19 ms Python start-up (the empty epoch; RUF100's 64 ms re-lowering stays, M11)"] |
| the three-driver join loss | 6; PLAN.md:854-858 | lint, programs, execute (the admission half only) | Python CPU, Django peak, Python start-up, Django one edit, store | restored only through K, for one edit and store (the start-up half waits on one admission, M48; PICKS 29 Nov, pick 14). The CPU and peak loss of the base "chosen by generality" has no restoring item, and no split is on record at build 139 (PLAN.md:927). To find it: `PRICE_BASE_IMAGES=$CONTROL_IMAGES python3 $E/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster`, then `price-root-split.py <tag>` |
| the small kept store (K) | 53, parked ba657e79b; 2, 14 | outbound/cache, inbound/lint | warm, one edit, store on the eight benches | fastapi 0.84 MB / 23 ms / 301 ms; Django 2.6 MB / 87 ms (+1.35% against nf139's 85.8, inside NF 6.67% [changed: FIXES 29 Nov: was "above the 68.8 floor: 5b' owed"]) / 475 ms; pandas 2.7 MB / 51 ms / 389 ms |
| variant C table contract | domain/table/spike-c.md:35-36 | table, store, operators | fastapi, dagster CPU (G1 instructions) | -0.068% fastapi, -0.294% dagster Ir against build 139 (-0.026% / -0.249% against the control): inside the window's noise, so it shows in G1 only |
| no column copies | domain/table/sheet.md:187; gate-nocopy.md | table, store, operators, execute | dagster CPU and G3 | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go; not timed |
| the scheduler port | parked d2502dca4 (PLAN.md:141) | outbound/scheduler | ten-worker wall | none of its own: it must not cost (G1 +0.2%), and it keeps jobs borrowed so row 13 lands |
| keys only when the cache keeps | 10 | inbound/lint, outbound/cache, edges/sdk | the check after the move; benches not measured | +600 M instructions on Root go (engine/STATE.md:8865, PG 10's source) |
| one lowering per load (a later perf iteration, M9) | 1, 8 | none in this build: plans split per query at load, merged per worker at `open`, as build 139 | Python start-up | not in the start-up estimate [RECONCILE 29 Nov: plan's REVIEW 29 Nov item 5: was "plan, programs, ryoql", "inside the start-up estimate above"] |
| lost rows | 15, 26, 27, 34 lost designs (PLAN.md:934-936); 46, 48 contract restored without a perf claim; 47 room kept only (operators) | none | none | none claimed |

## Summary per bench (build 139 / best measured / expected with the plan)

Build 139 is nf139's median (29 Nov, bead .137): one worker on one pinned CPU, ten workers on ten. The peak is the heap
observer's high water, with RSS in brackets. The best measured peaks are RSS. "In NF" means the expected change lies inside
the cell's noise floor, so the cell is held at build 139 and no outcome is owed. Every other cell is held to the floor.
[GATE 29 Nov: the build 139 figures were G/OS/SC figures, some loaded, with "?" where none existed; the table keeps them as
"before:", and the earlier summary is in the evidence repository's history]

- **dagster:**
  - CPU 18.167 / 9.65 (R60) / b139 (one admission later, M48; NF 0.75% [changed: FIXES 29 Nov: was 0.43%]).
  - Ten-worker wall 4.385 / 1.668 / b139 (PG 13 later).
  - Peak 419.3 (461.9) / 285.5 / b139.
  - Warm 225.2 / 48 / below (K).
  - Edit 5,384 / 203 / about 1,800 ms (K, by Django's ratio).
  - Start-up 299.1 / 74.1 / b139 (one admission later, M48).
  - Store 576 MB / 1.7 MB / a few MB (K).
- **Django:**
  - CPU 8.195 / 4.63 / b139 (one admission later, M48; NF 1.30% [changed: FIXES 29 Nov: was 0.61%]).
  - Ten-worker wall 1.899 / 0.842 / b139.
  - Peak 386.1 (432.7) / 272.3 / b139.
  - Warm 85.8 / 29 / b139: K's 87 ms, +1.35%, inside NF 6.67% [changed: FIXES 29 Nov: was "beyond NF 0.95%: 5b' owed"].
  - Edit 2,313 / 154 / 475 ms.
  - Start-up 298.0 / 72.7 / b139 (one admission later, M48).
  - Store 304 MB / 0.69 / 2.6 MB.
- **pandas:**
  - CPU 10.260 / 6.14 / b139 (one admission later, M48; NF 1.85% [changed: FIXES 29 Nov: was 1.19%]).
  - Ten-worker wall 2.142 / 1.090 / b139.
  - Peak 361.3 (398.6) / 268.1 / b139.
  - Warm 77.5 / 26 / 51 ms (-34.2%, beyond NF 28.35% [changed: FIXES 29 Nov: was 1.27%]).
  - Edit 2,525 / 163 / 389 ms.
  - Start-up 297.8 / 72.4 / b139 (one admission later, M48).
  - Store 390 MB / 0.62 / 2.7 MB.
- **fastapi:**
  - CPU 1.990 / 0.86 / b139 (one admission later, M48; NF 1.67% [changed: FIXES 29 Nov: was 0.43%]).
  - Ten-worker wall 0.807 / 0.276 / b139 (about -0.13 s when PG 13 lands).
  - Peak 240.0 (267.1) / 178.7 / b139.
  - Warm 33.9 / 17 / 23 ms (-32.1%, beyond NF 21.43% [changed: FIXES 29 Nov: was 9.37%]).
  - Edit 836 / 101 / 301 ms.
  - Start-up 298.5 / 71.9 / b139 (one admission later, M48).
  - Store 58.8 MB / 0.26 / 0.84 MB.
- **hono:** CPU 0.749 / 0.714 / floor; wall 0.190 / 0.176 / b139; peak 94.2 (179.8) / 115.6 / floor; warm 7.0 / 4 / floor;
  edit 56 / 24 / below (K, not measured); start-up 27.4 / 16.8 / b139 (one admission later); store 85,407 B / 0.031 MB / floor.
- **vite:** CPU 1.327 / 1.269 / floor; wall 0.329 / 0.287 / b139; peak 97.6 / 121.6 / floor; warm 14.0 / 7 / floor;
  edit 70 / 33 / below (K, not measured); start-up 27.4 / 16.8 / b139 (one admission later); store 298,822 B / 0.140 MB / floor.
- **ripgrep:** CPU 0.394 / 0.375 / floor; wall 0.118 / 0.125 / b139; peak 95.5 / 107.9 / floor; warm 4.9 / 3 / floor;
  edit 59 / 15 / below (K, not measured); start-up 21.7 / 8.5 / b139 (one admission later); store 35,989 B / 0.007 MB / floor.
- **clap:** CPU 0.462 / 0.420 / floor; wall 0.129 / 0.124 / b139; peak 67.9 / 81.1 / floor; warm 5.6 / 3 / floor;
  edit 55 / 17 / below (K, not measured); start-up 21.7 / 8.3 / b139 (one admission later); store 50,900 B / 0.013 MB / floor.
- **Tastemaker check (pinned, old SDK):** the record of build 139's product check; no cell of this gate (the replay image's cells
  stand for Tastemaker here, "The Tastemaker check row") [changed: SCOPE-R1 29 Nov: owner "huh? tm needs to be on old ryo no?"] [was: "held at b139 on every cell, with no credit until Tastemaker moves:"]:
  - CPU 21.476 / 20.611;
  - ten-worker wall 13.553 / 13.124;
  - peak 1,053.4 (1,344.1) / 1,312.7;
  - warm 285.0 / 226 ms;
  - edit 15,821 / 15,142 ms;
  - store 2,482,937 B / 2,477,287 B.

What the table says plainly:
- The plan reaches the best measured figure on no CPU or peak cell.
- It closes most of the store-size gap on Python (304 MB to 2.6 MB on Django) and most of the one-edit gap (2,313 to 475 ms on
  Django). The start-up gap (one admission, M48) and the ten-worker gap (row 13) are later perf iterations. [PICKS 29 Nov,
  pick 14: was "It closes part of the start-up gap (about 298 to 279 ms), if one admission stays"]
  [GATE 29 Nov: figures from nf139; was "305 MB", "2,469 to 475 ms", "317.9 to about 299 ms"] [RECONCILE 29 Nov: was "317.9 to
  about 235 ms" and "part of the ten-worker gap (row 13)"]
- On the measured floors, the plan's outcome cells (better than build 139 beyond NF) are these:
  - Python one edit and store on Django, pandas and fastapi (K);
  - pandas and fastapi warm (K);
  - not any start-up or one-worker CPU cell: one admission is a later perf iteration (M48; PICKS 29 Nov, pick 14);
  - Django warm is held at build 139: K's 87 ms is inside its floor of 6.67% [changed: FIXES 29 Nov: was "owed at the gate itself: K's 87 ms is beyond the pick-13 floor (5b')"].
- The pre-join CPU, the Django peak and the c63 pack are not restored by any item in the plan. For "better across the board"
  to hold beyond the floor, those three need items of their own: the join's loss split by crate (the command above), and
  bead ryo-fmx3.1.16.13.
