# Gate outcome: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.135 | make "a better performance profile across the board" the rebuild's outcome: tighten the gate | closed |
| ryo-fmx3.1.13.23.4.137 | gate outcome follow-ups: build 139 against itself in one window for every cell's noise floor; the commands | closed |
| ryo-fmx3.1.13.19 | one admission, in this build ([upgrades.md](upgrades.md) section 3) | open |
| ryo-fmx3.1.16.13 | the rule-pack slowdown (perf row 3): I001's rule text in this build (upgrades.md section 7) | open |
| ryo-fmx3.1.13.23.4.176 | the speed upgrades in this build (upgrades.md) and their cells here | open |
| ryo-fmx3.1.11.14 | the findings-only kept store K | open |

## 1. Purpose

The rebuild must leave Ryo with a better performance profile across the board. Owner: "the outcome of this is that ryo
has a better performance profile across the board". This page defines the gate every landing must pass (no bar cell
worse
than build 139 beyond its measured noise floor), the outcome the plan must show (named cells better than build 139
beyond
that floor), the measured floors, and, per cell, build 139's figure, the best figure any build reached, and what the
plan
is expected to deliver.

Build 139 is not the fastest build: joining three drivers lost Django 5.77 -> 7.80 s, pandas 7.01 -> 9.61, fastapi
0.94 -> 1.85, dagster 11.00 -> 16.93, Django peak 272 -> 433 MiB, Python start-up 74 -> 296 ms, Django one edit
177 -> 2,225 ms, and kept store 0.69 -> 290 MB (perf-gains.tsv:7, row 6). So every cell also carries
the
best figure any build reached.

## 2. Scope

| In | Out |
|---|---|
| The bar cells of the nine benches (eight corpora and the Tastemaker check) and their judged and info metrics | gate-nocopy.md's G1, G3 and G4 lines (their own bars; see "Lines this rule does not change") |
| The noise floor of every cell, measured on build 139 against itself | The Tastemaker product's own `tm check` cells (not run in this build; section 8.3) |
| The expected figure per cell and the plan items behind it | Later perf iterations (credited nowhere) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Build 139 (b139) | The frozen reference build, commit 2a207464c; always re-measured beside the new tree. |
| Bar cell | `<bench>/<metric>`, one value per pass (gate-window.py records). |
| Pass | One run of one arm over every cell; each arm runs three passes (`PRICE_PASSES`). |
| Window | One quiet measurement session holding both arms, A B / B A / A B. |
| nf139 | The noise-floor window: build 139 against itself (labels `b139` and `self`), which sets every cell's floor. |
| NF | A cell's noise floor (section 6, "The rule"). |
| Spread | Range over median of a copy's passes (bytes for a store cell). |
| Gap of the medians | The difference of the two copies' medians over the smaller (bytes for a store cell). |
| OWED | An outcome cell that did not come out better than build 139 by more than NF. |
| K | The findings-only kept store (perf row 53, parked at ba657e79b; mechanisms.md M26). |
| 5b' | Cross-file answers replayed on a full hit, K's own part (outbound/cache/sheet.md 5b'). |
| PG n | perf-gains.tsv row n. |
| Heap high water | The heap observer's exact requested-heap peak (gate-paths.conf `HEAP_OBSERVER`). |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: it measures built images | `build/tm-int/scripts/gate-window.py`, `gate-compare.py`, `gate_rule.py`, `window-table.py`, `window-median.py`; `build/ports/gate-paths.conf` | every landing of the rebuild; the PM's perf beads | landing |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The judged and info metrics (`gate_rule.py`):

| Kind | Metrics |
|---|---|
| Judged | `cpu1`, `heap1`, `cpu10`, `wall10`, `heap10`; `startup_wall`, `startup_cpu`; `warm_cpu`, `warm_wall`, `edit_cpu`, `edit_wall`; `store` |
| Info (a floor and a mark, never a failure) | `wall1`, `rss1`, `rss10`, `startup_rss`, and the check's `engine_cpu1` and `engine_cpu10` |
| Timing (floor no lower than the narrower copy's pass spread) | `cpu1`, `cpu10`, `wall10`, `startup_wall`, `startup_cpu`, `warm_cpu`, `warm_wall`, `edit_cpu`, `edit_wall`, `wall1`, `engine_cpu1`, `engine_cpu10` |
| Bytes | `store` |

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-GATE-01 | Every judged bar cell MUST satisfy `median(new) <= median(b139) x (1 + NF)` (store: `<= median(b139) + NF` bytes), both medians from the same window, three passes each. | `gate-compare.py gate<rev>` exits 0 |
| REQ-GATE-02 | The gate MUST NOT compare against a recorded figure; build 139 is re-measured beside the new tree in every window. | `gate-window.py` runs both arms |
| REQ-GATE-03 | A judged cell missing, without a floor, with an unequal answer, or from an arm without exactly three passes or on another CPU set MUST fail the gate. | `gate-compare.py` exit 1; plant `build/ports/gate-plants/plant-9-gate-compare.sh` (all 12 planted cases caught) |
| REQ-GATE-04 | A window where build 139's pass spread on a cell is more than twice its nf139 pass spread MUST give no verdict for that cell, and the window MUST be re-run. | `gate-compare.py` exit 2 |
| REQ-GATE-05 | A cell with an expected figure below build 139 MUST come out better than build 139 by more than NF, or be reported OWED with a perf bead on the crate its expected cell names. | the outcome column, section 8.4 |
| REQ-GATE-06 | Every gate image MUST compose `InstrumentsOff`, so every cell is measured on build 139's code path. | gate-nocopy.md G1 and G5 |

### The rule

- **Gate (the floor; a breach fails the landing).** Each bar cell must be no worse than build 139 beyond that cell's
  measured noise floor: `median(new) <= median(b139) x (1 + NF)`. Both medians come from the same quiet window, three
  passes each. The gate never compares against a recorded figure; the "build 139" column below is for orientation only.
- **Noise floor NF, per cell: the spread of the medians.** In the nf139 window each of build 139's two copies of itself
  is
  the median of its three passes; NF is the gap between those two medians, over the smaller. One outlying pass cannot
  widen it.
  - A timing cell's NF (CPU, wall, start-up, warm, edit) is never below its passes' spread: NF = max(the gap of the
    medians, the narrower nf139 copy's pass spread). The narrower copy is used so one outlying pass in one copy (clap
    cpu1
    self 30.69%) still cannot widen the floor.
  - Heap high water, RSS and store keep the gap; the one-worker heap is exact to the byte. Store size uses the byte gap
    of
    the medians, which is about 0 for a findings-only store.
  - A window where build 139's pass spread on a cell is more than twice its nf139 pass spread (the larger copy's) gives
    no
    verdict for that cell, and the window is re-run: the pass spread guards the window and never becomes the floor.
- **Verdicts.** FAIL: `median(new) > median(b139) x (1 + NF)`. BETTER: `median(new) < median(b139) x (1 - NF)`. AT:
  otherwise. NO-VERDICT: the guard above. NO-FLOOR: the cell has no nf139 floor.
- **Outcome (what the plan must show; not a landing failure).** A cell with an expected figure below build 139 must come
  out better than build 139 by more than NF. A cell that does not is reported **OWED**, and a perf bead opens on the
  crate
  the "expected" cell names. A cell whose best measured figure the plan restores has that figure as its target.
- **Lines this rule does not change.**
  - gate-nocopy.md G1: instructions per crate +0.2%; the measured spread is 0.036-0.140% (gate-repair.md:418-450).
  - G3: allocator calls +0.5%; the measured spread is ±0.0036% (gate-repair.md:416, 446). `price-malloc-calls.py` codes
    the +0.5% (section 11).
  - G4.
  - G2 (peak memory) is a bar cell and follows this rule, judged on the heap high water at one and at ten workers.

## 7. Behaviour

```gherkin
Feature: The gate's verdict on one bar cell

  Scenario: The new tree is worse beyond the floor
    Given the median of the new tree's three passes on a judged cell
    When it exceeds build 139's median in the same window by more than NF
    Then the cell is FAIL
    And gate-compare.py exits 1 and the landing fails

  Scenario: The new tree is within the floor
    When the new tree's median lies within NF of build 139's
    Then the cell is AT and holds

  Scenario: The new tree is better beyond the floor
    When the new tree's median is below build 139's by more than NF
    Then the cell is BETTER

  Scenario: The window is noisy
    Given build 139's pass spread on a cell in this window is more than twice its nf139 pass spread
    Then the cell is NO-VERDICT
    And gate-compare.py exits 2 and the window is re-run

  Scenario: A cell has no floor
    Given a judged cell with no nf139 floor
    Then the cell is NO-FLOOR and the gate fails

  Scenario: An outcome cell is not met
    Given a cell whose expected figure is below build 139
    When it does not come out better than build 139 by more than NF
    Then it is reported OWED
    And a perf bead opens on the crate its expected cell names
```

## 8. Performance

### 8.1 How the gate is run

**Commands** (evidence repository `$E=/workspaces/ryo-poc-evidence/next`; paths from
`build/ports/gate-paths.conf`; run through `bash -c`):

```bash
source $E/build/ports/gate-paths.sh; R=$REFERENCE_IMAGES@$REFERENCE_REVISION
W="bash $E/build/ports/wait-timing-window.sh gate && flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c $PRICE_CPUS"
# nf139: build 139 against itself, once (done: the floors in 8.5)
bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py nf139 b139=$R self=$R"
# the gate: build 139 and the new tree in one window, then the verdict
bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"
python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>      # exit 1: a cell FAILs; exit 2: no verdict, re-run the window
```

- **The window** (`build/tm-int/scripts/gate-window.py`). Two arms, three passes each, in the order A B | B A | A B.
  Every run
  is pinned to `PRICE_CPUS` (4-9) and every answer is checked against the reference. One arm-pass measures every cell:
  - one-worker and ten-worker cold runs of the eight benches: CPU, wall and RSS;
  - the same runs under the heap observer;
  - zero-file start-up, the median of 5 runs;
  - warm, one edit and store size (`--retain-findings`, window-warm.py's series);
  - the Tastemaker cells: the replay image's `tm --tm-batch` over the check's captured manifests at one and ten workers
    (CPU,
    wall, the observer's heap) and its empty-manifest start-up; keeper-live.py's `tm check` and window-warm.py's
    Tastemaker series
    are not run in this build ("The Tastemaker check row" below).
  - Records: `build/tm-int/runs/gate/<tag>/<label>-p<n>.json`.
- **Ten workers.** The benches run with `RAYON_NUM_THREADS=10`, and the check with `TM_BENCH_WORKERS=10`. Both run on
  the same
  6 pinned CPUs. These figures are not comparable with window-nine.sh's, which ran on 10 CPUs.
- **Peak.** The judged peak is the observer's exact requested-heap high water (`heap1`, `heap10`; gate-paths.conf
  `HEAP_OBSERVER`, the PEAK BAR NOTE of bead .137). Peak RSS (`rss1`, `rss10`) is printed as info and never fails a
  cell.
- **The comparison** (`build/tm-int/scripts/gate-compare.py`; the rule itself is `gate_rule.py`). It is
  benchmarks/sheet.md
  G13's "the one comparison that fails a cell", and it exits 1 on:
  - any judged cell worse than build 139 beyond its floor;
  - a judged cell missing, or with no floor;
  - an answer that is not equal;
  - an arm without exactly three passes, or runs on another CPU set.
  - It exits 2 when a cell has no verdict.
  - `gate-compare.py floors` prints the floors table below.
  - Planted failure: `build/ports/gate-plants/plant-9-gate-compare.sh`.
- `window-table.py` and `window-median.py` (old-bar tables, not the gate) mark cells by the same rule, using these
  floors. They
  no longer use +0.5%.
- **Judged metrics:**
  - `cpu1`, `heap1`, `cpu10`, `wall10`, `heap10`;
  - `startup_wall`, `startup_cpu`;
  - `warm_cpu`, `warm_wall`, `edit_cpu`, `edit_wall`;
  - `store`.
- **Info metrics:** `wall1`, `rss1`, `rss10`, `startup_rss`, and the check's `engine_cpu1` and `engine_cpu10`.
- **One worker means one CPU.** Build 139 sizes its shards by the CPUs it may use (`available_parallelism`), not by
  `RAYON_NUM_THREADS` (`2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:76-79`). A "one worker" run
  pinned to six CPUs is six shards, each binding every program: on fastapi 20.304 against 16.325 billion Ir, 24% too
  high (`build/join-split/REPORT.md:16`, section 3.3). So every one-worker figure, timed or counted (the `cpu1`, `heap1`
  and start-up cells, `price-line-run.py`, `price-root-split.py`, Callgrind), is taken pinned to one CPU
  (`GATE_ONE_CPU=4`; for the price scripts `PRICE_CPUS=4`, as `build/join-split/gate-paths-1cpu.conf`), and its record
  states the shard count (`requirement_bindings` 412 on fastapi is one shard).

### 8.2 Sources

Short keys used in the table:

- **G**: `build/ports/stage2/gates.tsv:3` (build 139 landing; `pairs_quiet` NO except tm ten workers and
  start-up).
- **PP**: `build/one-engine/runs/pairs-py-9139-<bench>-p{0,1,2}.json`, the three one-worker runs behind G. Pinned to
  core 6,
  load 2.7-6.0.
- **LP**: `build/tm-int/runs/op-landing-2a207464cebad3f30235abc5c9276de4bc6a1e9e-one-pair1.json`, behind G's tm columns.
- **OS**: `build/tm-int/runs/op-stage2-2a207464c-warm.json`, window-warm.py on 2a207464c, the build 139 warm run. One
  run, one worker,
  core 2, load 3.4-6.9, so it is loaded: its Django warm of 118.2 ms is 1.7 times SC's.
- **SC**: `build/ports/stage2/contracts/checks/stub-workspace.py:147-149`. window-warm.py on build 139, three
  repetitions, load 4.1-4.6.
- **T1**: `build/ports/stage2/trial-1/summary.txt:2-3`.
- **W121**: `build/tm-int/WINDOW-RESULT-BUILD121.md`, the quiet window on build 121 (13684ed20), three passes. The
  ranges
  give the only measured quiet spread per cell type. The md rounds warm and edit to 1 ms; the raw figures are in
  `op-w121r{1,2,3}-warm.json`. Its "bar" is 5e10c3cbd (claude/tm-int, before the join; engine/STATE.md:7424) with the
  frozen c63 pack. Its ten-worker Python bar is the many-worker prototype pool-py (89d13a19e).
- **W87**: the quiet window on build 87 (2a165ffde), `WINDOW-RESULT-BUILD121.md:39-47`, engine/STATE.md:9806-9820.
- **R60**: redo-int round 60, head 263836c56 (`build/redo-int/TABLE.md:569`; absolute figures at `TABLE.md:65-72`). Pack
  c63,
  cases 12,702, three repeats, prototype harness.
- **K**: the findings-only kept store, parked at ba657e79b (perf-gains.tsv:54, row 53; bead ryo-fmx3.1.11.14).
- **PG n**: perf-gains.tsv row n.

**Pack caveat for "best measured".** R60 and 5e10c3cbd read the frozen c63 pack. Build 139 and the new tree read the
tree pack.
Row 3 (Python relations made general, +12% fastapi, +16 to +27% dagster; bead ryo-fmx3.1.16.13) is in this build as
I001's rule text (upgrades.md section 7: I001 is 41% of the pack's +2.279 billion Ir on fastapi). The pre-join figures
read the c63 pack, so a Python CPU cell reaches them only with section 7; on build 139's pack the driver's bound is the
control's 10.228 billion Ir on fastapi against build 139's 16.325 (`build/join-split/REPORT.md` section 3).

### 8.3 The Tastemaker check row

The Tastemaker product stays on build 139's Ryo through this build: bead .1 pins its
Ryo dependencies (`crates/tastemaker/Cargo.toml:249-262` at 2a207464c) to git rev 2a207464c of
github.com/idiomatic-sh/idiomatic,
so it builds and runs unchanged while `crates/ryo` is replaced; moving it onto the new SDK is a later step, after this
gate.

- **The gate's Tastemaker cells come from the replay image.** The `tm` image of the new tree is the benchmarks work
  order's
  replay image (`crates/tastemaker/benchmarks/project/live`, benchmarks DECISIONS.md 23.1): Tastemaker's captured calls
  replayed
  as `Linter::lint` calls through the NEW SDK, linking the SDK and the nine languages and no Tastemaker product code.
  The comparator and floor generator use the same six replay cells. One-worker wall is judged. Compare identical
  normalized commands, workload identities and worker counts on both arms. The cells are
  `tm --tm-batch` over the check's captured manifests, CPU and wall at one worker and ten-worker wall, the heap
  observer's high
  water at one and ten workers, and start-up on an empty manifest, each against build 139's `tm --tm-batch` (the
  executor
  replay) by the rule above; the identity receipts byte-equal (full.py, the probe of decision 23.1 first). G5 on `tm` is
  read
  on this image.
- **Floors.** These replay cells have no nf139 floor in this file yet: nf139 measured the product's `tm check`. Before
  the gate,
  build 139's replay image is run against itself the nf139 way (two copies, three passes each) and the floors are added
  to
  "Noise floors measured"; a replay cell without its floor gives no verdict.
- **Not run in this build:** the product's own `tm check` cells (keeper-live.py at one and ten workers, window-warm.py's
  warm
  rerun, one edit and store size). Reason: they measure the Tastemaker product, which in this build is built on build
  139's Ryo
  (the pin), so both arms would run the old SDK and the cells could not show the new tree. They return when Tastemaker
  moves onto the new SDK.
- **No line waives a Tastemaker cell** (owner D4, inbound/lint decision 4): the replay image passes the SDK's
  `cache::memory()` (owner D4: a linter called again keeps its answers within the process), so every replay cell above,
  the repeated calls of the check among them, is judged by the rule above against build 139; no reuse between calls is
  dropped (mechanisms.md M19).
  The table's "Tastemaker check (old SDK, pinned)" rows below are kept as the record and are no cell of this gate.
- No figure is credited there. One admission (upgrades.md section 3) also runs in the replay image, but the double
  admission's 16.6% of call wall, row 10's +600 M instructions and row 52's store are all measured on the product's
  check, so they become the expected cells of the step that moves Tastemaker to the new Ryo. The replay cells are held
  to build 139, and the check's 7.3% instruction gain over the pre-join control (Root 38.18 -> 35.39 billion Ir,
  `build/join-split/REPORT.md:136`) is kept: `price-line-run.py` on `root` no higher than build 139.

### 8.4 The table

| bench | cell | build 139 measured | best measured | noise floor | gate | expected with the plan (item, source) |
|---|---|---|---|---|---|---|
| dagster | total CPU, one worker | **nf139 18.167 CPU-s** (wall 18.222 s); recorded earlier: 19.89 CPU-s (G; PP 17.50-20.36, loaded) | 9.65 CPU-s, R60 263836c56 (TABLE.md:65); 10.049 5e10c3cbd (W121:12) | **0.75%**; indicative, recorded earlier: b121 quiet 0.8% (W121:12); b139 loaded 14.4% (PP) | <= b139 x (1+NF) | below b139: [upgrades.md](upgrades.md) sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the pre-join control's 10.998 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion (build/join-split/REPORT.md section 3); this bench is not split (REPORT section 8). Variant C (-0.29% Ir) and no column copies (2,007,200 cells, domain/table/sheet.md:187) as before. |
| dagster | ten-worker wall | **nf139 4,385.3 ms** (CPU 25.620 CPU-s, heap high water 1,492.5 MiB, RSS 1,569.3 MiB); recorded earlier: not kept (only a loaded multi-worker price run: one-engine/runs/landing-2a207464ceba…-dagster-gate.json, 13.2 s wall at load 12.4); measure: window-nine | 1.668 s, prototype pool-py 89d13a19e (W121:12); tip best 2.974 b121 (W121:12) | **1.15%** (CPU 0.83%, heap 0.19%); indicative, recorded earlier: b121 4.8% (W121:12) | <= b139 x (1+NF) | below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target 1.668 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure: fastapi `prep` 1.637 -> 0.351 CPU-s at ten workers, about 1.29 CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); `requirement_bindings` 412 at every worker count (REPORT section 3.3: 2,472 at six shards, +3.98 billion Ir); owner binds, merges and prepares once per call and language before spread; workers seed at open, with remaining records first-ask |
| dagster | peak, one worker | **nf139 heap high water 419.3 MiB** (RSS 461.9 MiB, info); recorded earlier: 461.5 MiB (G; PP 461.4-461.7) | 285.5 MiB 5e10c3cbd (W87, W121:42); R60 304.3 (TABLE.md:65) | **0.00%** on the heap high water (RSS 0.02%, info); indicative, recorded earlier: b121 1.8% (W121:12); b139 0.06% (PP) | <= b139 x (1+NF) | 461.5 (floor). No plan item restores the pre-join peak. Row 7's 477 MiB and row 18 are held |
| dagster | warm rerun | **nf139 225.2 ms** (CPU 224.9 ms); recorded earlier: 322.3 ms (OS, loaded) | 48 ms build 121 (W121:12); PG 14 claim 49.6 ms | **8.98%** (CPU 8.98%); indicative, recorded earlier: b121 4.2% | <= b139 x (1+NF) | below b139: K's look-up before any preparation (PG 53, 14; outbound/cache, inbound/lint). Dagster not measured on K |
| dagster | one edit | **nf139 5,384.0 ms** (CPU 5,352.2 ms); recorded earlier: 9,191.6 ms (OS, loaded) | 203 ms 5e10c3cbd (W121:12) | **5.16%** (CPU 3.79%); indicative, recorded earlier: b121 2.3% | <= b139 x (1+NF) | below b139: K (PG 53). Not measured on dagster; Django's ratio 2,469 -> 475 suggests about 1.8 s. 203 ms is not restored: no cross-file contribution is kept (cache decision 5, outbound/cache/sheet.md:551-557) |
| dagster | start-up (Python, zero files) | **nf139 299.1 ms** (CPU 298.8 ms); recorded earlier: 317.9 ms (G, one figure for Python: fastapi pack, T1:2) | 74.1 ms 5e10c3cbd (W121:12) | **2.21%** (CPU 2.21%); indicative, recorded earlier: b121 0.5% | <= b139 x (1+NF) | below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and the per-rule typing's 103 ms, T1:3). Target 74.1 ms (5e10c3cbd, c63 pack); on the same pack zero-file start-up is 2.934 -> 0.700 billion Ir (build/join-split/REPORT.md section 4). A lint load runs no typed check (owner D3) |
| dagster | store size | **nf139 576,177,274 B**; recorded earlier: 577,005,334 B (OS) | 1.723 MB 5e10c3cbd (W121:12) | **119,097 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | a few MB: K, findings only (PG 53, 2). Not measured on dagster (fastapi 0.84 MB, Django 2.6 MB on K) |
| Django | total CPU, one worker | **nf139 8.195 CPU-s** (wall 8,200.6 ms); recorded earlier: 8.89 CPU-s (G; PP 7.96-9.26) | 4.63 CPU-s R60 (TABLE.md:66); 4.813 5e10c3cbd (W121:9); pre-join 5.768 (W87,) | **1.30%**; indicative, recorded earlier: b121 3.3% (W121:9); b139 loaded 14.6% | <= b139 x (1+NF) | below b139: [upgrades.md](upgrades.md) sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the pre-join control's 5.768 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion (build/join-split/REPORT.md section 3); this bench is not split (REPORT section 8). |
| Django | ten-worker wall | **nf139 1,898.9 ms** (CPU 12.599 CPU-s, heap high water 1,411.6 MiB, RSS 1,521.5 MiB); recorded earlier: not kept; measure: window-nine | 0.842 s pool-py (W121:9) | **1.90%** (CPU 1.91%, heap 1.18%); indicative, recorded earlier: b121 1.4% | <= b139 x (1+NF) | below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target 0.842 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure: fastapi `prep` 1.637 -> 0.351 CPU-s at ten workers, about 1.29 CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); `requirement_bindings` 412 at every worker count (REPORT section 3.3: 2,472 at six shards, +3.98 billion Ir) |
| Django | peak, one worker | **nf139 heap high water 386.1 MiB** (RSS 432.7 MiB, info); recorded earlier: 432.3 MiB (G; PP 430.8-432.7) | 272.3 MiB 5e10c3cbd pre-join (W87) | **0.00%** on the heap high water (RSS 0.07%, info); indicative, recorded earlier: b121 0.5%; b139 0.45% | <= b139 x (1+NF) | 432.3 (floor). The join's +160 MiB has no restoring plan item |
| Django | warm rerun | **nf139 85.8 ms** (CPU 85.6 ms); recorded earlier: 68.8 ms (SC:147; reps 68.0-68.9) | 29 ms build 121 (W121:9) | **6.67%** (CPU 7.20%); indicative, recorded earlier: SC 1.3%; b121 6.9% (ms-rounded) | <= b139 x (1+NF) | b139 (floor): K's 87 ms is +1.35% against nf139's 85.8 ms, inside NF 6.67% (CPU 7.20%), so the cell is held at build 139; 5b' stays as K's own part (outbound/cache/sheet.md 5b'), not a gate repair; K and nf139 are different windows, so the gate decides. The 29 ms whole-session store is not restored |
| Django | one edit | **nf139 2,313.2 ms** (CPU 2,280.3 ms); recorded earlier: 2,469 ms (SC:148; reps 2,427-2,678) | 154 ms 5e10c3cbd (W121:9); 177 ms stage-3 bar | **6.05%** (CPU 5.01%); indicative, recorded earlier: SC 10.2%; b121 1.2% | <= b139 x (1+NF) | 475 ms: K (PG 53). 154/177 is not restored (cache decision 5) |
| Django | start-up | **nf139 298.0 ms** (CPU 297.8 ms); recorded earlier: 317.9 ms (G) | 72.7 ms 5e10c3cbd (W121:9); 73.6 (W87) | **2.69%** (CPU 2.71%); indicative, recorded earlier: b121 0.8% | <= b139 x (1+NF) | below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and the per-rule typing's 103 ms, T1:3). Target 72.7 ms (5e10c3cbd, c63 pack); on the same pack zero-file start-up is 2.934 -> 0.700 billion Ir (build/join-split/REPORT.md section 4). A lint load runs no typed check (owner D3) |
| Django | store size | **nf139 304,275,484 B**; recorded earlier: 304,664,147 B (OS); 305 MB (SC:149) | 0.690 MB 5e10c3cbd (W121:9) | **21,172 B**; indicative, recorded earlier: b121 0.0%; SC 451 B over three reps | <= b139 + byte spread | 2.6 MB: K (PG 53). 0.69 is not restored |
| pandas | total CPU, one worker | **nf139 10.260 CPU-s** (wall 10.288 s); recorded earlier: 10.93 CPU-s (G; PP 10.42-11.45) | 6.14 CPU-s R60 (TABLE.md:67); 6.421 5e10c3cbd (W121:10) | **1.85%**; indicative, recorded earlier: b121 0.6%; b139 loaded 9.4% | <= b139 x (1+NF) | below b139: [upgrades.md](upgrades.md) sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the pre-join control's 7.008 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion (build/join-split/REPORT.md section 3); this bench is not split (REPORT section 8). |
| pandas | ten-worker wall | **nf139 2,141.9 ms** (CPU 15.074 CPU-s, heap high water 1,337.6 MiB, RSS 1,485.0 MiB); recorded earlier: not kept; measure: window-nine | 1.090 s pool-py (W121:10) | **2.58%** (CPU 1.52%, heap 0.07%); indicative, recorded earlier: b121 13.7% (one pass at 2.104) | <= b139 x (1+NF) | below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target 1.090 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure: fastapi `prep` 1.637 -> 0.351 CPU-s at ten workers, about 1.29 CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); `requirement_bindings` 412 at every worker count (REPORT section 3.3: 2,472 at six shards, +3.98 billion Ir) |
| pandas | peak, one worker | **nf139 heap high water 361.3 MiB** (RSS 398.6 MiB, info); recorded earlier: 398.8 MiB (G; PP 398.7-398.9) | 268.1 MiB 5e10c3cbd (W87) | **0.00%** on the heap high water (RSS 0.41%, info); indicative, recorded earlier: b121 0.4%; b139 0.05% | <= b139 x (1+NF) | 398.8 (floor) |
| pandas | warm rerun | **nf139 77.5 ms** (CPU 77.3 ms); recorded earlier: 95.9 ms (OS, loaded) | 26 ms build 121 (W121:10) | **28.35%** (CPU 28.32%); indicative, recorded earlier: b121 0.0% (ms-rounded) | <= b139 x (1+NF) | 51 ms: K (PG 53) |
| pandas | one edit | **nf139 2,524.6 ms** (CPU 2,489.0 ms); recorded earlier: 4,935.3 ms (OS, loaded) | 163 ms 5e10c3cbd (W121:10) | **9.25%** (CPU 4.35%); indicative, recorded earlier: b121 0.7% | <= b139 x (1+NF) | 389 ms: K (PG 53) |
| pandas | start-up | **nf139 297.8 ms** (CPU 297.5 ms); recorded earlier: 317.9 ms (G) | 72.4 ms 5e10c3cbd (W87) | **3.07%** (CPU 2.90%); indicative, recorded earlier: b121 1.5% | <= b139 x (1+NF) | below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and the per-rule typing's 103 ms, T1:3). Target 72.4 ms (5e10c3cbd, c63 pack); on the same pack zero-file start-up is 2.934 -> 0.700 billion Ir (build/join-split/REPORT.md section 4). A lint load runs no typed check (owner D3) |
| pandas | store size | **nf139 389,562,656 B**; recorded earlier: 389,831,914 B (OS) | 0.624 MB 5e10c3cbd (W121:10) | **257 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | 2.7 MB: K (PG 53) |
| fastapi | total CPU, one worker | **nf139 1.990 CPU-s** (wall 1,993.0 ms); recorded earlier: 2.19 CPU-s (G; PP 2.08-2.24) | 0.86 CPU-s R60 (TABLE.md:68); 0.911 5e10c3cbd (W121:11); pre-join 0.941 (W87 control, PG 6) | **1.67%**; indicative, recorded earlier: b121 1.7%; b139 loaded 7.2% | <= b139 x (1+NF) | below b139: [upgrades.md](upgrades.md) sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the pre-join control's 0.941 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion (build/join-split/REPORT.md section 3); the same-pack bound is the control at 10.228 billion Ir against build 139 16.325. Variant C -0.07% Ir, inside noise. |
| fastapi | ten-worker wall | **nf139 807.1 ms** (CPU 4.000 CPU-s, heap high water 704.8 MiB, RSS 793.1 MiB); recorded earlier: not kept; measure: window-nine | 0.276 s pool-py (W121:11); ten-worker CPU 1.380 against 3.619 (PG 13) | **3.95%** (CPU 1.30%, heap 0.52%); indicative, recorded earlier: b121 3.9% | <= b139 x (1+NF) | below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target 0.276 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure: fastapi `prep` 1.637 -> 0.351 CPU-s at ten workers, about 1.29 CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); `requirement_bindings` 412 at every worker count (REPORT section 3.3: 2,472 at six shards, +3.98 billion Ir) |
| fastapi | peak, one worker | **nf139 heap high water 240.0 MiB** (RSS 267.1 MiB, info); recorded earlier: 267.3 MiB (G; PP 266.7-267.7) | 178.7 MiB 5e10c3cbd (W87) | **0.00%** on the heap high water (RSS 0.27%, info); indicative, recorded earlier: b121 0.1%; b139 0.4% | <= b139 x (1+NF) | 267.3 (floor) |
| fastapi | warm rerun | **nf139 33.9 ms** (CPU 33.6 ms); recorded earlier: 40.6 ms (OS, loaded) | 17 ms build 121 (W121:11) | **21.43%** (CPU 21.34%); indicative, recorded earlier: b121 70.6% (one pass at 29 ms; ms-rounded) | <= b139 x (1+NF) | 23 ms: K (PG 53) |
| fastapi | one edit | **nf139 835.8 ms** (CPU 805.2 ms); recorded earlier: 1,775.5 ms (OS, loaded) | 101 ms 5e10c3cbd (W121:11) | **1.77%** (CPU 1.35%); indicative, recorded earlier: b121 3.6% | <= b139 x (1+NF) | 301 ms: K (PG 53) |
| fastapi | start-up | **nf139 298.5 ms** (CPU 297.6 ms); recorded earlier: 317.9 ms (G; T1:2: 12 runs, trunk 351.7 -> fix 325.7) | 71.9 ms 5e10c3cbd (W121:11) | **6.51%** (CPU 6.50%); indicative, recorded earlier: b121 0.7%; T1 range 308.0-332.3 (loaded) | <= b139 x (1+NF) | below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and the per-rule typing's 103 ms, T1:3). Target 71.9 ms (5e10c3cbd, c63 pack); on the same pack zero-file start-up is 2.934 -> 0.700 billion Ir (build/join-split/REPORT.md section 4). A lint load runs no typed check (owner D3) |
| fastapi | store size | **nf139 58,810,561 B**; recorded earlier: 58,962,786 B (OS) | 0.261 MB 5e10c3cbd (W121:11) | **328 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | 0.84 MB: K (PG 53) |
| hono | total CPU, one worker | **nf139 0.749 CPU-s** (wall 751.7 ms); recorded earlier: none on record (only a loaded multi-worker price run, 1.221 CPU-s at load 15.7); measure: window-nine | 0.714 CPU-s build 121 (W121:13); R60 0.774 (TABLE.md:69) | **1.55%**; indicative, recorded earlier: b121 1.7% | <= b139 x (1+NF) | b139 (floor). No plan item with a TypeScript figure |
| hono | ten-worker wall | **nf139 189.6 ms** (CPU 1.107 CPU-s, heap high water 305.9 MiB, RSS 353.6 MiB); recorded earlier: none; measure: window-nine | 0.176 s build 121 (W121:13) | **5.32%** (CPU 2.29%, heap 1.98%); indicative, recorded earlier: b121 5.1% | <= b139 x (1+NF) | b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on TypeScript (GAINS-SCOPE gain 1b); `requirement_programs` equal at one and ten workers |
| hono | peak, one worker | **nf139 heap high water 94.2 MiB** (RSS 179.8 MiB, info); recorded earlier: none one-worker; measure: window-nine | 115.6 MiB build 121 (W121:13) | **0.00%** on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 0.2% | <= b139 x (1+NF) | b139 (floor) |
| hono | warm rerun | **nf139 7.0 ms** (CPU 6.9 ms); recorded earlier: 9.9 ms (OS, loaded) | 4 ms build 121 (W121:13) | **12.61%** (CPU 12.77%); indicative, recorded earlier: b121 0.0% (ms-rounded) | <= b139 x (1+NF) | b139 (floor). K not measured on TypeScript |
| hono | one edit | **nf139 55.9 ms** (CPU 46.3 ms); recorded earlier: 91.2 ms (OS, loaded) | 24 ms 5e10c3cbd (W121:13) | **25.57%** (CPU 5.35%); indicative, recorded earlier: b121 7.7% | <= b139 x (1+NF) | below b139: K keeps no session (PG 53). Not measured on hono |
| hono | start-up (TypeScript) | **nf139 27.4 ms** (CPU 27.2 ms); recorded earlier: none for build 139; measure: window-nine startup | 16.8 ms 5e10c3cbd (W87) | **3.20%** (CPU 3.11%); indicative, recorded earlier: b121 4.8% | <= b139 x (1+NF) | b139 (floor): upgrades.md sections 2 and 3 apply here too, but TypeScript start-up is not split by cause (GAINS-SCOPE gain 2b) |
| hono | store size | **nf139 85,407 B**; recorded earlier: 119,559 B (OS) | 0.031 MB 5e10c3cbd (W121:13) | **0 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor). K's findings-only form not measured on TypeScript |
| vite | total CPU, one worker | **nf139 1.327 CPU-s** (wall 1,330.7 ms); recorded earlier: none (loaded multi-worker run 2.094 CPU-s); measure: window-nine | 1.269 CPU-s build 121 (W121:14) | **0.49%**; indicative, recorded earlier: b121 0.4% | <= b139 x (1+NF) | b139 (floor) |
| vite | ten-worker wall | **nf139 328.7 ms** (CPU 1.908 CPU-s, heap high water 330.8 MiB, RSS 398.2 MiB); recorded earlier: none; measure: window-nine | 0.287 s build 121 (W121:14) | **10.55%** (CPU 9.59%, heap 1.24%); indicative, recorded earlier: b121 2.8% | <= b139 x (1+NF) | b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on TypeScript (GAINS-SCOPE gain 1b); `requirement_programs` equal at one and ten workers |
| vite | peak, one worker | **nf139 heap high water 97.6 MiB** (RSS 179.8 MiB, info); recorded earlier: none; measure: window-nine | 121.6 MiB build 121 (W121:14) | **0.00%** on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 1.1% | <= b139 x (1+NF) | b139 (floor) |
| vite | warm rerun | **nf139 14.0 ms** (CPU 13.8 ms); recorded earlier: 15.8 ms (OS, loaded) | 7 ms build 121 (W121:14) | **5.67%** (CPU 5.62%); indicative, recorded earlier: b121 28.6% (ms-rounded) | <= b139 x (1+NF) | b139 (floor) |
| vite | one edit | **nf139 70.2 ms** (CPU 61.4 ms); recorded earlier: 111.3 ms (OS, loaded) | 33 ms 5e10c3cbd (W121:14) | **8.94%** (CPU 1.47%); indicative, recorded earlier: b121 2.0% | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| vite | start-up (TypeScript) | **nf139 27.4 ms** (CPU 27.2 ms); recorded earlier: none; measure: window-nine startup | 16.8 ms 5e10c3cbd (W87) | **1.43%** (CPU 1.40%); indicative, recorded earlier: b121 6.8% | <= b139 x (1+NF) | b139 (floor): upgrades.md sections 2 and 3 apply here too, but TypeScript start-up is not split by cause (GAINS-SCOPE gain 2b) |
| vite | store size | **nf139 298,822 B**; recorded earlier: 453,989 B (OS) | 0.140 MB 5e10c3cbd (W121:14) | **0 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| ripgrep | total CPU, one worker | **nf139 0.394 CPU-s** (wall 394.1 ms); recorded earlier: none (loaded multi-worker run 0.669 CPU-s); measure: window-nine | 0.375 CPU-s build 121 (W121:15) | **1.64%**; indicative, recorded earlier: b121 2.4% | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | ten-worker wall | **nf139 117.7 ms** (CPU 0.596 CPU-s, heap high water 285.4 MiB, RSS 309.0 MiB); recorded earlier: none; measure: window-nine | 0.125 s build 121 (W121:15) | **8.84%** (CPU 0.72%, heap 1.50%); indicative, recorded earlier: b121 12.0% | <= b139 x (1+NF) | b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on Rust (GAINS-SCOPE gain 1b); `requirement_programs` equal at one and ten workers |
| ripgrep | peak, one worker | **nf139 heap high water 95.5 MiB** (RSS 179.8 MiB, info); recorded earlier: none; measure: window-nine | 107.9 MiB 5e10c3cbd (W121:15) | **0.00%** on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 0.3% | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | warm rerun | **nf139 4.9 ms** (CPU 4.7 ms); recorded earlier: 5.9 ms (OS, loaded) | 3 ms build 121 (W121:15) | **10.20%** (CPU 10.63%); indicative, recorded earlier: b121 ms-rounded, raw in op-w121r*-warm.json | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | one edit | **nf139 58.7 ms** (CPU 40.9 ms); recorded earlier: 86.8 ms (OS, loaded) | 15 ms 5e10c3cbd (W121:15) | **25.49%** (CPU 2.77%); indicative, recorded earlier: b121 28.6% (one pass at 44 ms) | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| ripgrep | start-up (Rust) | **nf139 21.7 ms** (CPU 21.5 ms); recorded earlier: none; measure: window-nine startup | 8.5 ms 5e10c3cbd (W87) | **1.65%** (CPU 1.68%); indicative, recorded earlier: b121 2.4% | <= b139 x (1+NF) | b139 (floor): upgrades.md sections 2 and 3 apply here too, but Rust start-up is not split by cause (GAINS-SCOPE gain 2b) |
| ripgrep | store size | **nf139 35,989 B**; recorded earlier: 45,373 B (OS) | 0.007 MB 5e10c3cbd (W121:15) | **0 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| clap | total CPU, one worker | **nf139 0.462 CPU-s** (wall 462.2 ms); recorded earlier: none (loaded multi-worker run 0.784 CPU-s); measure: window-nine | 0.420 CPU-s 5e10c3cbd (W121:16) | **2.34%**; indicative, recorded earlier: b121 11.8% (one pass at 0.493) | <= b139 x (1+NF) | b139 (floor) |
| clap | ten-worker wall | **nf139 129.2 ms** (CPU 0.689 CPU-s, heap high water 249.5 MiB, RSS 289.5 MiB); recorded earlier: none; measure: window-nine | 0.124 s build 121 (W121:16) | **16.36%** (CPU 2.75%, heap 0.20%); indicative, recorded earlier: b121 11.3% | <= b139 x (1+NF) | b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on Rust (GAINS-SCOPE gain 1b); `requirement_programs` equal at one and ten workers |
| clap | peak, one worker | **nf139 heap high water 67.9 MiB** (RSS 179.8 MiB, info); recorded earlier: none; measure: window-nine | 81.1 MiB build 121 (W121:16) | **0.00%** on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 0.1% | <= b139 x (1+NF) | b139 (floor) |
| clap | warm rerun | **nf139 5.6 ms** (CPU 5.5 ms); recorded earlier: 11.0 ms (OS, loaded) | 3 ms build 121 (W121:16) | **4.33%** (CPU 4.18%); indicative, recorded earlier: b121 0.0% (ms-rounded) | <= b139 x (1+NF) | b139 (floor) |
| clap | one edit | **nf139 55.4 ms** (CPU 46.3 ms); recorded earlier: 100.4 ms (OS, loaded) | 17 ms 5e10c3cbd (W121:16) | **13.63%** (CPU 2.61%); indicative, recorded earlier: b121 2.6% | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| clap | start-up (Rust) | **nf139 21.7 ms** (CPU 21.6 ms); recorded earlier: none; measure: window-nine startup | 8.3 ms 5e10c3cbd (W87) | **1.26%** (CPU 1.11%); indicative, recorded earlier: b121 1.4% | <= b139 x (1+NF) | b139 (floor): upgrades.md sections 2 and 3 apply here too, but Rust start-up is not split by cause (GAINS-SCOPE gain 2b) |
| clap | store size | **nf139 50,900 B**; recorded earlier: 73,480 B (OS) | 0.013 MB 5e10c3cbd (W121:16) | **0 B**; indicative, recorded earlier: b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| Tastemaker check (old SDK, pinned) | total CPU, one worker | **nf139 21.476 CPU-s** (wall 21.529 s); recorded earlier: 22.618 CPU-s (G; LP 22.144-24.071, load 3.4-4.8) | 20.611 CPU-s build 87 (W87:47, one run); 20.668 build 121 median (W121:17) | **1.11%**; indicative, recorded earlier: b121 0.6%; b139 loaded 8.7% (LP) | floor only: <= b139 x (1+NF); a breach is a gate fault | b139: pinned, nothing credited. After Tastemaker moves, the double admission (1.59 of 9.62 s call wall, 16.6%; bead ryo-fmx3.1.13.19) and row 10 (+600 M instructions on Root, PG 10) are its expected gains |
| Tastemaker check (old SDK, pinned) | ten-worker wall | **nf139 13.553 s** (CPU 30.474 CPU-s, heap high water 1,543.6 MiB, RSS 1,959.4 MiB); recorded earlier: not kept (landing-pairs.sh printed it; G keeps CPU 30.859 and peak 1,927.2 only); measure: window-nine | 13.124 s build 121 (W121:17) | **0.67%** (CPU 0.55%, heap 0.51%); indicative, recorded earlier: b121 1.1% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | peak, one worker | **nf139 heap high water 1,053.4 MiB** (RSS 1,344.0 MiB, info); recorded earlier: 1,343.6 MiB (G; LP 1,338.7-1,352.7) | 1,312.7 MiB build 121 (W121:17) | **0.00%** on the heap high water (RSS 0.22%, info); indicative, recorded earlier: b121 1.5%; LP 1.0% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | warm rerun | **nf139 285.0 ms** (CPU 284.8 ms); recorded earlier: 637.5 ms (OS, load 6.5) | 226 ms build 121 (W121:17) | **9.37%** (CPU 9.40%); indicative, recorded earlier: b121 0.4% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | one edit | **nf139 15,821.3 ms** (CPU 15,783.1 ms); recorded earlier: 43,236.8 ms (OS, load 6.9; cold was 56.6 s against G's 22.6, so loaded) | 15,142 ms 5e10c3cbd (W121:17) | **1.04%** (CPU 0.93%); indicative, recorded earlier: b121 0.1% | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | start-up | no cell: start-up is per language, and the check has no zero-file row (W121:26) | none | none | none | none |
| Tastemaker check (old SDK, pinned) | store size | **nf139 2,482,937 B**; recorded earlier: 2,482,937 B (OS; LP store_bytes) | 2,477,287 B, the plain-composition check (engine/STATE.md:10974, PG 52) | **0 B**; indicative, recorded earlier: b121 0.0%; byte spread | floor only | b139: pinned |
| dagster | Ruff suppression (`fragments/noqa-ranges.ryoql` reads `indent-region`, now python's named relation; owner D2, mechanisms.md M51) | measured beside the new tree in the gate's window (perf row 56: 2.651 -> 0.680 s at c57 -> c62, engine/STATE.md:4902-4911) | 0.680 s, c62 5d7a2846c (perf row 56) | measured before the gate, the nf139 way | answers identical; <= b139 x (1+NF) | b139: the relation moves from the catalog fill to the named path with no new mechanism; nothing below build 139 is expected |
| Tastemaker replay (`tm --tm-batch`) | the rules that read `mention`, now rust's named relation (`idiomatic-arch-digest-not-stamp-alone`, `idiomatic-arch-no-env-reads`; owner D2, mechanisms.md M51) | the replay image's identity receipts and CPU on build 139 | none | the replay cells' floors (section 8.3) | receipts byte-equal; the replay CPU cells by the rule above | b139: no change of answer or cost |

### 8.5 Noise floors measured

**How nf139 was run.** `gate-window.py nf139 b139=$R self=$R`, build 139's kept images against themselves (the same
bytes:
`2a207464c`, SHA256SUMS checked), with the packs committed at `2a207464c` (`tip-pack.sh`).

- Timing: 08:15 to 09:12 UTC, 6 arm-passes of 9.6 min each.
- Order: b139 1, self 1, self 2, b139 2, b139 3, self 3.
- Load: one-minute load 1.9 to 3.0, of which the window's own harness and ten-worker runs are part.
- Locks: `wait-timing-window.sh` returned at once; the full lock and the quiet lock (exclusive) were held throughout.
- Answers: every answer of the 6 × 143 cells was equal (benches against price.py's reference; the check against
  `live-reference-ryo.sarif`; the warm series against their cold output).
- Records: `build/tm-int/runs/gate/nf139/{b139,self}-p{1,2,3}.json` and the log `build/tm-int/runs/gate/nf139.log`.
- This table is `gate-compare.py floors nf139`. The NF column is the floor the gate uses: the gap of the medians (pick
  13), raised
  on a timing cell to the narrower copy's pass spread, never widened by a gate window's own spread.

**What the floors say:**

- **One-worker heap high water is deterministic.** Both copies' medians are equal to the byte on every bench (the check
  0.00%, hono 0.00%), so any growth of the one-worker requested heap fails the gate. At ten workers the gap of the
  medians
  runs from 0.07% (pandas) to 1.98% (hono), median 0.52%.
- **Median floor by metric**:
  - cpu1 1.55%, cpu10 1.52%, wall10 3.95%;
  - heap1 0.00%, heap10 0.52% (the gap, unchanged);
  - start-up wall 2.45%, CPU 2.46%;
  - warm wall 9.37%, CPU 9.40%;
  - edit wall 8.94%, CPU 2.77%.
- **The narrowest judged timing cells:** vite/cpu1 0.49%, check/cpu10 0.55%, check/wall10 0.67%, ripgrep/cpu10 0.72%,
  dagster/cpu1 0.75%, dagster/cpu10 0.83%. No timing floor is 0.00% now.
- **The widest judged cells:** pandas/warm_wall 28.35%, pandas/warm_cpu 28.32%, hono/edit_wall 25.57%, ripgrep/edit_wall
  25.49%, fastapi/warm_wall 21.43%, fastapi/warm_cpu 21.34%.
- **Stores:** check 0 B, clap 0 B, dagster 119,097 B, django 21,172 B, fastapi 328 B, hono 0 B, pandas 257 B,
  ripgrep 0 B, vite 0 B.
- **Against floors set by the largest pass spread.** Every floor is the same or narrower (the gap was already one of the
  three
  spreads): clap cpu1 30.69% -> 2.34%, fastapi wall10 23.60% -> 1.41%, hono edit wall 36.99% -> 5.26%. A tighter floor
  makes the NO-VERDICT guard (a window's pass spread over twice nf139's) the main protection against a noisy window. A
  re-run
  of nf139 would replace these medians.
- **Ten workers here are not window-nine's.** One worker is pinned to CPU 4 (gate-paths.conf `GATE_ONE_CPU`). Ten
  workers
  run on CPUs 0-9 (`GATE_TEN_CPUS`), since build 139 sizes its pool by its CPU set (lint_image `available_parallelism`;
  check_session/worker.rs:78). `RAYON_NUM_THREADS` does not change the pool: a probe with it set to 1 and to 10 on CPUs
  4-9 gave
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

### 8.6 The expected column

The rebuild moves build 139's mechanisms (mechanisms.md) and builds each crate once with the speed upgrades of
[upgrades.md](upgrades.md) in from the start. Each expected claim was checked against its fate there, then against the
measured floors above. An expected change inside its cell's floor is no outcome: the cell is held at build 139.

- **In this build, from the start** (upgrades.md; the owner: "i thought we were aligning on moving the speed upgrades
  in right off the bat"):
  - section 1, the per-file screen filter; section 5, the file-existence lookups; section 6, the index builds; section 7,
    I001's rule text: the Python one-worker CPU cells;
  - section 2, one plan per load and one lowering (RUF100's 64 ms re-lowering goes); section 3, one admission (the empty
    epoch's 19 ms and the per-rule typing): the Python start-up cells and the Python one-worker CPU cells;
  - section 4, the frozen prepared set shared by every worker (M8 and M14 superseded for the parts it names): every
    ten-worker cell.
- **Later perf iterations, credited nowhere:** answers as store tables (M1), the frozen dictionary layer (M12, M13;
  lever L8), pooling the retained columns (M47), the per-rule split itself (upgrades.md section 2.6).
- **Kept and credited:**
  - K, the findings-only kept store (M26 KEEP), with its full-hit replay (M28) and section 5b';
  - variant C's table (M25 KEEP): dagster −0.294% Ir in G1; fastapi fails its noise check;
  - dropping the whole-call memo (M27 KEEP): the check only, pinned.
- **The Python one-worker CPU cells:** below build 139 (floors 0.75% dagster to 1.85% pandas: Django 1.30%, fastapi
  1.67%): outcome cells.
- **Python start-up:** below build 139 (nf139 297.8-299.1 ms; floors 2.21% dagster, 2.69% Django, 3.07% pandas,
  6.51% fastapi): outcome cells.
- **Ten-worker cells:** below build 139 on the four Python benches (outcome cells); held to the floor on the
  TypeScript and Rust benches, where the frozen set was never measured.
- **K's cells:**
  - Python one edit and store: far beyond the floors, so outcome cells.
  - pandas and fastapi warm: -34.2% and -32.1% against floors of 28.35% and 21.43%, so still outcome cells.
  - Django warm: K's 87 ms is +1.35% against nf139's 85.8 ms, inside its floor of 6.67% (CPU 7.20%).
    - So on these figures K holds the cell at build 139, and 5b' is not owed for the gate. It stays in the draft as K's
      own part (outbound/cache/sheet.md 5b'), which takes the cross-file rules out of an unchanged rerun.
    - K's figures come from another window (bead ryo-fmx3.1.11.14), so only the gate decides.
  - dagster warm and edit, and every TypeScript and Rust one-edit cell: "below" with no figure, so no outcome can be
    owed until K is measured there.
- **TypeScript and Rust start-up:** b139 (floor). Sections 2 and 3 run there too, but their start-up is not split by
  cause. nf139 puts these cells at 21.7-27.4 ms.
- **Peak:** every one-worker peak cell is held at b139, judged on the heap high water; no upgrade restores the join's
  peak (not split, `build/join-split/REPORT.md` section 8).

### 8.7 The plan's improvements and the cells that must show them

| item | perf-gains row / source | crates (work orders) | cells | expected effect |
|---|---|---|---|---|
| the per-file screen filter (in this build: upgrades.md section 1) | `build/join-split/REPORT.md:79`, :121; 5e10c3cbd `file_skip.rs` | application/screen | Python CPU at one worker; ten-worker wall | fastapi row "The pair screen" 2,222,024,569 -> the control's 1,455,145,815 Ir; `File::pass` 2,788,229 -> 350,349 calls |
| one plan per load, one lowering (in this build: upgrades.md section 2) | 1, 8, 20; REPORT.md:80, :111, :117 | domain/plan, domain/programs, domain/operators, application/execute | Python start-up; Python CPU at one worker | fastapi row "Lowering and plan admission" 1,470,823,231 -> the control's 544,088,380 Ir; `expansion::lets` at zero files 594,731 -> 272,001; RUF100's 64 ms (T1:3) goes; the split's remainder recorded (upgrades.md section 2.6) |
| one admission (in this build: upgrades.md section 3) | bead ryo-fmx3.1.13.19; PG 6; T1:3 | inbound/lint, domain/programs, domain/plan | Python start-up | the empty epoch's 19 ms and the per-rule typing's 103 ms (T1:3); with section 2, zero-file start-up 2,934,340,297 -> the control's 700,471,502 Ir on the same pack (REPORT.md:100-102); target 71.9-74.1 ms (5e10c3cbd, c63 pack) |
| frozen prepared set shared by every worker (in this build: upgrades.md section 4) | 13, parked 89d13a19e; GAINS-SCOPE gain 1; REPORT.md:92 | application/execute, domain/programs, domain/operators, application/screen | ten-worker wall, CPU and heap, all eight benches | fastapi `prep` 1.637 -> 0.351 CPU-s at ten workers (about 1.29 CPU-s); `requirement_bindings` 412 at every worker count (2,472 at six shards, +3.98 billion Ir); targets 0.276 / 0.842 / 1.090 / 1.668 s (pool-py, which also carries the pre-join driver and the c63 pack) |
| the file-existence lookups once per run (in this build: upgrades.md section 5) | REPORT.md:81, :123 | languages (python), outbound/corpus, inbound/lint | Python CPU at one worker | fastapi `Environment::physical` 693.3 M Ir in 1,586,312 calls and python `project_namespace` +154.0 M -> the control's 0 for the environment; the remainder recorded (upgrades.md section 5.6) |
| the index builds (in this build: upgrades.md section 6) | REPORT.md:83, :125 | domain/table, domain/operators | Python CPU at one worker | fastapi `from_keys` 548,984,111 Ir in 109,162 calls -> about 391 M (the control's `Index::build`) once sections 1 and 2 are in; the remainder recorded |
| I001's rule text (in this build: upgrades.md section 7) | 3; bead ryo-fmx3.1.16.13; REPORT.md:131 | benchmarks (the Ruff pack) | Python CPU at one worker (fastapi, dagster first) | I001's own finishing cost on fastapi 1,354 -> 413 M Ir; I001 alone 0.455 -> 0.22 s |
| the three-driver join loss | 6; REPORT.md section 3 | the sections above | Python CPU, Python start-up, Django peak, Django one edit, store | its CPU half is split and is upgrades.md sections 1, 2, 3, 5 and 6 (fastapi driver +6.097 billion Ir; the control on build 139's pack 10.228 billion); one edit and store through K; the peak half is not split and has no item |
| the small kept store (K) | 53, parked ba657e79b; 2, 14 | outbound/cache, inbound/lint | warm, one edit, store on the eight benches | fastapi 0.84 MB / 23 ms / 301 ms; Django 2.6 MB / 87 ms (+1.35% against nf139's 85.8, inside NF 6.67%) / 475 ms; pandas 2.7 MB / 51 ms / 389 ms |
| variant C table contract | domain/table/spec.md section 8 | table, store, operators | dagster G1 instructions | Dagster −0.294% Ir is the observed delta. Fastapi −0.068% fails its noise check; the lending-reader result remains unproven until the paired S1 rerun passes. |
| no column copies | domain/table/sheet.md:187; gate-nocopy.md | table, store, operators, execute | dagster CPU and G3 | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go; not timed |
| the scheduler port | parked d2502dca4  | outbound/scheduler | ten-worker wall | none of its own: it must not cost (G1 +0.2%), and it keeps jobs borrowed so the frozen set (upgrades.md section 4) is read by reference |
| keys only when the cache keeps | 10 | inbound/lint, outbound/cache, edges/sdk | the check after the move; benches not measured | +600 M instructions on Root go (engine/STATE.md:8865, PG 10's source) |
| lost rows | 15, 26, 27, 34 lost designs ; 46, 48 contract restored without a perf claim; 47 room kept only (operators) | none | none | none claimed |

Every item above holds the three things no upgrade may lose (upgrades.md section 0.3): the Tastemaker check's 7.3%
instruction gain over the pre-join control (`build/join-split/REPORT.md:136`), answers identical on every bench, and no
cell worse than build 139 beyond its floor.

### 8.8 Summary per bench (build 139 / best measured / expected with the plan)

Build 139 is nf139's median: one worker on one pinned CPU, ten workers on ten. The peak is the heap
observer's high water, with RSS in brackets. The best measured peaks are RSS. "In NF" means the expected change lies
inside the cell's noise floor, so the cell is held at build 139 and no outcome is owed. Every other cell is held to the
floor. "Below" names the upgrades.md sections that carry the cell.

- **dagster:**
  - CPU 18.167 / 9.65 (R60) / below (sections 1-3, 5-7; target 10.998, pre-join; NF 0.75%).
  - Ten-worker wall 4.385 / 1.668 / below (section 4).
  - Peak 419.3 (461.9) / 285.5 / b139.
  - Warm 225.2 / 48 / below (K).
  - Edit 5,384 / 203 / about 1,800 ms (K, by Django's ratio).
  - Start-up 299.1 / 74.1 / below (sections 2, 3).
  - Store 576 MB / 1.7 MB / a few MB (K).
- **Django:**
  - CPU 8.195 / 4.63 / below (sections 1-3, 5-7; target 5.768, pre-join; NF 1.30%).
  - Ten-worker wall 1.899 / 0.842 / below (section 4).
  - Peak 386.1 (432.7) / 272.3 / b139.
  - Warm 85.8 / 29 / b139: K's 87 ms, +1.35%, inside NF 6.67%.
  - Edit 2,313 / 154 / 475 ms.
  - Start-up 298.0 / 72.7 / below (sections 2, 3).
  - Store 304 MB / 0.69 / 2.6 MB.
- **pandas:**
  - CPU 10.260 / 6.14 / below (sections 1-3, 5-7; target 7.008, pre-join; NF 1.85%).
  - Ten-worker wall 2.142 / 1.090 / below (section 4).
  - Peak 361.3 (398.6) / 268.1 / b139.
  - Warm 77.5 / 26 / 51 ms (-34.2%, beyond NF 28.35%).
  - Edit 2,525 / 163 / 389 ms.
  - Start-up 297.8 / 72.4 / below (sections 2, 3).
  - Store 390 MB / 0.62 / 2.7 MB.
- **fastapi:**
  - CPU 1.990 / 0.86 / below (sections 1-3, 5-7; target 0.941, pre-join; NF 1.67%).
  - Ten-worker wall 0.807 / 0.276 / below (section 4; `prep` 1.637 -> 0.351 CPU-s).
  - Peak 240.0 (267.1) / 178.7 / b139.
  - Warm 33.9 / 17 / 23 ms (-32.1%, beyond NF 21.43%).
  - Edit 836 / 101 / 301 ms.
  - Start-up 298.5 / 71.9 / below (sections 2, 3; 2.934 -> 0.700 billion Ir on the same pack).
  - Store 58.8 MB / 0.26 / 0.84 MB.
- **hono:** CPU 0.749 / 0.714 / floor; wall 0.190 / 0.176 / floor (section 4 not measured on TypeScript); peak 94.2
  (179.8) / 115.6 / floor; warm 7.0 / 4 / floor; edit 56 / 24 / below (K, not measured); start-up 27.4 / 16.8 / floor
  (sections 2, 3 not split on TypeScript); store 85,407 B / 0.031 MB / floor.
- **vite:** CPU 1.327 / 1.269 / floor; wall 0.329 / 0.287 / floor; peak 97.6 / 121.6 / floor; warm 14.0 / 7 / floor;
  edit 70 / 33 / below (K, not measured); start-up 27.4 / 16.8 / floor; store 298,822 B / 0.140 MB / floor.
- **ripgrep:** CPU 0.394 / 0.375 / floor; wall 0.118 / 0.125 / floor; peak 95.5 / 107.9 / floor; warm 4.9 / 3 / floor;
  edit 59 / 15 / below (K, not measured); start-up 21.7 / 8.5 / floor; store 35,989 B / 0.007 MB / floor.
- **clap:** CPU 0.462 / 0.420 / floor; wall 0.129 / 0.124 / floor; peak 67.9 / 81.1 / floor; warm 5.6 / 3 / floor;
  edit 55 / 17 / below (K, not measured); start-up 21.7 / 8.3 / floor; store 50,900 B / 0.013 MB / floor.
- **Tastemaker check (pinned, old SDK):** the record of build 139's product check; no cell of this gate (the replay
  image's cells stand for Tastemaker here, "The Tastemaker check row"):
  - CPU 21.476 / 20.611;
  - ten-worker wall 13.553 / 13.124;
  - peak 1,053.4 (1,344.1) / 1,312.7;
  - warm 285.0 / 226 ms;
  - edit 15,821 / 15,142 ms;
  - store 2,482,937 B / 2,477,287 B.

What the table says plainly:

- The plan aims at the pre-join figures on every Python CPU, ten-worker and start-up cell, through the seven upgrades of
  upgrades.md. The pre-join CPU figures read the c63 pack, so they are reached only with section 7; each upgrade's own
  target is an instruction line measured on fastapi (upgrades.md sections 1.4 to 7.4).
- It closes most of the store-size gap on Python (304 MB to 2.6 MB on Django) and most of the one-edit gap (2,313 to 475
  ms on Django), through K.
- On the measured floors, the plan's outcome cells (better than build 139 beyond NF) are these:
  - Python one-worker CPU, ten-worker wall and start-up on dagster, Django, pandas and fastapi (upgrades.md);
  - Python one edit and store on Django, pandas and fastapi (K);
  - pandas and fastapi warm (K);
  - Django warm is held at build 139: K's 87 ms is inside its floor of 6.67%.
- The Django peak is not restored by any item: the join's peak half is not split (`build/join-split/REPORT.md` section
  8). An upgrade that does not reach its target is reported OWED and recorded with its measured reason in upgrades.md.

### 8.9 Measurements still open

Every claim the contracts rest on is settled by reading code, by a measurement, or by the owner. What is settled by
reading is written on the sheet it concerns. These measurements remain; each is taken where the table says.

| Item | Taken by | What it measures | Bar |
|---|---|---|---|
| S1 Table contract (bead ryo-fmx3.1.13.23.4.121, in progress) | the repaired gate: pinned CPUs 4-9, median of three alternating Callgrind passes (order ABBAAB), on fastapi and dagster | Measure cursor-based keyed antijoin including repeated left keys with different non-key columns; remeasure variant C; the store's real reader (one enum for computed and filled tables) against an owned column read; one copy per column in `TableFill::column` against build 139's lent buffers; pools inside the `Store` value against thread-local pools; `TableFill::take` and the spare per `PreparedShape` (the python `fillers` bench's `growth-percent`) | Build 139 against itself within 0.05% instructions; variant C +0.200% or less on both; peak memory build 139 +0.5% or less; each store item +0.2% or less or attributed by crate |
| S6 Costs only the built code shows (benchmarks decision 9) | each crate's landing gate, as a named line of the per-crate report (`window-nine.sh`, `price-line-run.py`, `price-root-split.py`) | Plan size per rule (`Cut.steps`, about 2.5 MB for 413 rules estimated), the load's plan at start-up, the parse share of Python start-up, two-probe symbol lookups, one witness program per language and one shared `Screens`, decoding answers in the worker, a validate call and its composition per SDK call, corpus stats and project lookups, spawn cost per shard, `Rows::write` per file, interning into a worker's layer, cross-request repeats, fill on first use, one shared plan per reader | No bar-table cell worse than build 139 beyond its floor; start-up within its bar |
| S7 Injection timing | an integration lane, where the prototype's binary may run | Form A against form C over 10 million cell reads (`di-prototype/crates/edge/src/bin/bench.rs`) | Confirms the table spike's `dyn` read cost (+0.28% fastapi, +0.67% dagster); the injection rule does not wait on it |

Every listing line that names a `ryo_table` type is marked UNPROVEN until S1 passes.

## 9. Dependency injection and measurement

Measuring costs nothing on a gate image (profiling.md):

| Composition | Passes | Gate image |
|---|---|---|
| The product, every gate image, `Linter::new`, the `ryo` binary | `InstrumentsOff::new()` (domain/measure) | yes |
| `ryo-profile` | `InstrumentsOnAdapter`, or the one adapter `--tool <name>` names | no |
| The `*_metered` images | a real `ryo_profile` adapter in their `main` | no: they never stand for a bar cell |

Every real tool is one adapter of `ryo_measure::Instruments` in `ryo_profile` (`InstrumentsClockAdapter`,
`InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`,
`InstrumentsInstructionsAdapter`,
`InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`,
`InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for hardware, trace, counts, run counters and clock).
No cargo feature and no runtime tool list exist. No engine crate reads a clock.
Build 139's printed clock keys are `InstrumentsRunCountersAdapter`'s readings at
the
owners' points, read in the measuring images (profiling.md 1.7), so they are not gate cells; the judged cells (CPU,
wall,
peak, start-up, warm, one edit) are unchanged. G1 (+0.2% instructions or less per crate) and G5 (0 real-tool symbols in
`ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`) prove a gate image runs build 139's code path; G6 proves the `ryo` binary
links
no `ryo_profile` code.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | The noise floor | the gap of the medians in the nf139 window (pick 13) | Accepted | one outlying pass cannot widen it (owner: "sure whatever those look fine") |
| 2 | A timing cell's floor | no lower than the narrower nf139 copy's pass spread (`gate_rule.py` `TIMING`) | Made | the gap alone put clap warm CPU at 0.00% and warm wall at 0.03%, under the passes' own 4.18% and 4.33% |
| 3 | One admission | in this build (upgrades.md section 3): the Python start-up cells are outcome cells | Accepted | owner: "i thought we were aligning on moving the speed upgrades in right off the bat"; on M48: "sure whatever those look fine" |
| 4 | The frozen prepared set (perf row 13) | in this build (upgrades.md section 4, superseding M8 and M14 for the parts it names): the Python ten-worker cells are outcome cells | Accepted | owner: "because we had many forks of perf gians we want the best of all" |
| 6 | One-worker figures | taken pinned to one CPU, with the shard count recorded (section 8.1) | Made | build 139 sizes its shards by the CPUs it may use: six pinned CPUs priced fastapi 24% too high (`build/join-split/REPORT.md:16`) |
| 5 | Tastemaker in this build | stays on build 139's Ryo (pinned); its gate cells come from the replay image | Settled | the product moves onto the new SDK after this gate |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| G3 under this rule | PM | a candidate for the noise-floor rule; `price-malloc-calls.py` codes +0.5% |
| Floors for the replay image's cells | PM | build 139's replay image is run against itself the nf139 way before the gate; until then those cells give no verdict |
| The Django peak | PM | no item restores it: the join's peak half is not split (`build/join-split/REPORT.md` section 8); the CPU half and the pack are upgrades.md sections 1-7 |
| The upgrades' remainders | PM | the parts upgrades.md does not settle (sections 2.6, 5.6, 6.6, 7.6) are recorded at the gate with their measured figures |
| K's cells on dagster, TypeScript and Rust | PM | "below" with no figure until K is measured there |
| S1, S6, S7 (section 8.9) | S1 bead ryo-fmx3.1.13.23.4.121; S6 each crate's landing gate; S7 the integrator | they need the repaired gate, the built crates and an integration lane |
