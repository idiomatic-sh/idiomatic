# Gate outcome: Technical Requirements

## 0. Beads

<table>
<tr><th>Bead</th><th>What it tracks</th><th>State</th></tr>
<tr>
<td>ryo-fmx3.1.13.23.4.135</td>
<td>make &quot;a better performance profile across the board&quot; the rebuild's outcome: tighten the gate</td>
<td>closed</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.137</td>
<td>gate outcome follow-ups: build 139 against itself in one window for every cell's noise floor; the commands</td>
<td>closed</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.19</td>
<td>one admission, in this build (<a href="upgrades.md">upgrades.md</a> section 3)</td>
<td>open</td>
</tr>
<tr>
<td>ryo-fmx3.1.16.13</td>
<td>the rule-pack slowdown (perf row 3): I001's rule text in this build (upgrades.md section 7)</td>
<td>open</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.176</td>
<td>the speed upgrades in this build (upgrades.md) and their cells here</td>
<td>open</td>
</tr>
<tr><td>ryo-fmx3.1.11.14</td><td>the findings-only kept store K</td><td>open</td></tr>
</table>

## 1. Purpose

The rebuild must leave Ryo with a better performance profile across the board. Owner: "the outcome of this is that ryo
has a better performance profile across the board". This page defines the gate every landing must pass (no bar cell
worse
than build 139 beyond its measured noise floor), the outcome the plan must show (named cells better than build 139
beyond
that floor), the measured floors, and, per cell, build 139's figure, the best figure any build reached, and what the
plan
is expected to deliver.

Perf row 6 records the join's CPU cost: Django 5.768 to 7.955 CPU-s, pandas 7.008 to 9.706, fastapi 0.941 to
1.702 and dagster 10.998 to 15.146. Django RSS rose from 272.3 to 435.1 MiB and Python startup from 73.6 to
295.5 ms. For edit and store comparisons see §8.4 (W121 control, nf139 and K have distinct windows).

## 2. Scope

<table>
<tr><th>In</th><th>Out</th></tr>
<tr>
<td>The bar cells of the nine benches (eight corpora and the Tastemaker check) and their judged and info metrics</td>
<td>gate-nocopy.md's G1, G3 and G4 lines (their own bars; see &quot;Lines this rule does not change&quot;)</td>
</tr>
<tr>
<td>The noise floor of every cell, measured on build 139 against itself</td>
<td>Live product measurements wait for the candidate-linked product. All migration obligations remain due (§8.3).</td>
</tr>
<tr>
<td>The expected figure per cell and the plan items behind it</td>
<td>Later perf iterations (credited nowhere)</td>
</tr>
</table>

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

<table>
<tr><th>Imports (Ryo crates)</th><th>Outside crates</th><th>Called by</th><th>Crossed per</th></tr>
<tr>
<td>None: it measures built images</td>
<td><code>build/tm-int/scripts/gate-window.py</code>, <code>gate-compare.py</code>, <code>gate_rule.py</code>,
<code>window-table.py</code>, <code>window-median.py</code>; <code>build/ports/gate-paths.conf</code></td>
<td>every landing of the rebuild; the PM's perf beads</td>
<td>landing</td>
</tr>
</table>

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The collector, self-floor generator and comparator share this workload schema (benchmarks/spec.md §8).
For each corpus judge cpu1, heap1, cpu10, wall10, heap10, startup_wall, startup_cpu, warm_cpu, warm_wall,
edit_cpu, edit_wall and store. Record wall1, rss1, rss10 and startup_rss as information. For replay require exactly
cpu1, wall1, wall10, heap1, heap10 and startup_wall, all judged. Supplementary D2 evidence is specified in §8.4.

## 6. Requirements

<table>
<tr><th>ID</th><th>Requirement</th><th>Verified by</th></tr>
<tr>
<td>REQ-GATE-01</td>
<td>Every judged bar cell MUST satisfy <code>median(new) &lt;= median(b139) x (1 + NF)</code> (store: <code>&lt;=
median(b139) + NF</code> bytes), both medians from the same window, three passes each.</td>
<td>§8.1 comparator exits 0</td>
</tr>
<tr>
<td>REQ-GATE-02</td>
<td>The gate MUST NOT compare against a recorded figure; build 139 is re-measured beside the new tree in every
window.</td>
<td><code>gate-window.py</code> runs both arms</td>
</tr>
<tr>
<td>REQ-GATE-03</td>
<td>Fail on a missing floor, measurement, receipt, child failure or integrity violation.</td>
<td>Exit 1</td>
</tr>
<tr>
<td>REQ-GATE-04</td>
<td>Rerun noisy judged cells only without hard failure. Information marks alone never rerun.</td>
<td>Exit 2</td>
</tr>
<tr>
<td>REQ-GATE-05</td>
<td>Report landing, beyond-NF and absolute-target status independently. Each missed outcome is OWED.</td>
<td>§8.4</td>
</tr>
<tr>
<td>REQ-GATE-06</td>
<td>Every gate image MUST compose <code>InstrumentsOff</code>, so every cell is measured on build 139's code path.</td>
<td>gate-nocopy.md G1 and G5</td>
</tr>
</table>

### The rule

- **Gate (the floor; a breach fails the landing).** Each bar cell must be no worse than build 139 beyond that cell's
  measured noise floor: `median(new) <= median(b139) x (1 + NF)`. Both medians come from the same quiet window, three
  passes each. Fresh arm medians govern every brief. Orientation in §§8.4 and 8.8 pools six nf139 passes;
  e.g. Django cpu1 8.195 CPU-s versus separate medians 8.201 and 8.151.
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
  - A judged reference spread above twice the larger calibration-arm spread gives NO-VERDICT. Rerun under a fresh tag
    only without hard failures. Missing judged floors or measurements fail. Info marks never trigger a retry.
- Compare signed delta with +NF and −NF, in bytes for store and relative to the reference median elsewhere.
  Above +NF is FAIL, below −NF is BETTER; both boundaries and everything between are AT.
- Report whether each outcome beat NF and reached its specified target. A miss opens a performance bead assigned to
  the named owner. Passing the landing floor alone cannot close an upgrade.
- **Lines this rule does not change.**
  - G1 on fastapi, dagster, hono, ripgrep and root judges total and non-std mapped groups with at least 1% reference
    share, subject to gate-nocopy §8.1 exclusions. Each must stay within +0.2% Ir.
  - G3: allocator calls +0.5%; the measured spread is ±0.0036% (gate-repair.md:416, 446). `price-malloc-calls.py` codes
    the +0.5% (section 11).
  - G4 checks release images for test-only code under gate-nocopy.md §8.4.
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
    Given a judged reference spread exceeds twice its larger calibration-arm spread
    And no hard failure exists
    Then gate-compare.py exits 2 and both arms rerun under a fresh tag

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

Before calibration implement benchmarks/sheet.md's window, floor, comparator and pricing repairs. Plant a mixed
product/replay layout. Require rejection for either window with a missing/extra arm, pass, receipt or cell, failed
child, altered reference revision or digest, changed manifest/workload/normalized argv, worker count or mask.
Check within and between windows. Validate all expected findings against the oracle and require passing clean controls.
Run the new replay_probe on a 139-based checkout before deleting executor replay (benchmarks/brief.md replay_probe).
Use a reference bundle with the proven 139 replay image and verified digests and provenance for all images.

Define this Bash entry point. Pass absolute candidate image directory and revision. For a retry pass the validated
calibration tag as the third argument; both arms run afresh.

```bash
gate_window() (
  set -eu
  E=/workspaces/ryo-poc-evidence/next/build
  export GATE_CONFIG=${REPLAY_GATE_CONFIG:?verified timing config with the reference replay bundle}
  source "$E/ports/gate-paths.sh"
  images=${1:?candidate images}
  revision=${2:?candidate revision}
  G="$E/tm-int/scripts"
  runs="$E/tm-int/runs/gate"
  ref="$REFERENCE_IMAGES@$REFERENCE_REVISION"
  # Reserve a new result directory for each independent window.
  fresh_tag() { basename "$(mktemp -d "$runs/$1.XXXXXXXX")"; }
  # Run one complete comparison under both machine locks.
  window() {
    bash "$E/ports/wait-timing-window.sh" gate &&
      flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c "$PRICE_CPUS" \
        python3 -IB "$G/gate-window.py" "$@"
  }
  if [[ $# == 2 ]]; then
    floor_tag=$(fresh_tag self139)
    window "$floor_tag" "b139=$ref" "self=$ref"
  else
    floor_tag=$3
  fi
  python3 -IB "$G/gate-compare.py" floors "$floor_tag"
  tag=$(fresh_tag "gate$revision")
  echo "floor=$floor_tag gate=$tag"
  window "$tag" "b139=$ref" "new=$images@$revision"
  python3 -IB "$G/gate-compare.py" "$tag" "$floor_tag"
)
```

Call the function in the same Bash session with the verified candidate image directory and SDK revision:

```bash
gate_window "$IMAGES" "$REV"
```

Each window produces six complete records, alternating A B, B A, A B. Expect GATE-COMPARE PASS and exit 0. Hard
failure exits 1; isolated judged noise exits 2. §5.4 defines the metric sets. Harness affinity is 4–9, one worker
CPU 4, ten workers CPUs 0–9. Record an explicit worker request or available_parallelism fallback (139 worker.rs:77–80).
For each observation retain effective mask, requested and actual workers and a matching metered shard/binding receipt.
Historical nf139 lacks those counters. For one-CPU Ir set GATE_CONFIG to the absolute join-split/gate-paths-1cpu.conf.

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
  core 2, load 3.4-6.9. Use nf139 for per-cell calibration.
- **T1**: `build/ports/stage2/trial-1/summary.txt:2-3`.
- **W121**: `build/tm-int/WINDOW-RESULT-BUILD121.md`, the quiet window on build 121 (13684ed20), three passes. The
  ranges
  describe that earlier quiet window. nf139 is the historical per-cell calibration. W121 rounds warm and edit CPU
  to 1 ms; the raw figures are in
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

BUILD.md pin task .29 keeps the product checker on 139. Benchmarks/sheet.md's replay decision requires one SDK
batch per manifest: register distinct inputs, keep refusals and SDK answers in original slots, fan out canonical
receipts to every entry. Pass cache::memory_with(kit.clone()). Separately run successive calls on the same linter
for answered file-version/binding pairs, closed populations, admissions, host tables and selection memo (M19).
Run all six replay cells (§5.4) and G1/G3 against equivalent 139 replay. Match logical optional inventories and
projects, preserving unset versus empty. Record the reference TM_CORPUS_INVENTORIES and TM_CORPUS_PROJECTS and
candidate --inventories and --projects inputs. Validate each physical invocation against its own adapter.
Require ordered equal receipts, unknowns and refusals.

For the independent live hold, build equivalent product executables on the 139 and candidate SDK in isolated
integration checkouts. Use join-split's preserved price-line-run.py on root with one-CPU configuration, one pass,
the same cold live matrix and `tm check --format sarif`. Require equal oracle SARIF and candidate Ir at or below
both matched 139 and
35,393,101,848 Ir (REPORT §7, 7.3% gain). This obligation stays pending until the candidate-linked product exists.

With E the evidence build root, REV the candidate SDK revision, LIVE_139 and LIVE_NEW the verified product-image
directories for the two SDKs, use the preserved live driver and a fresh tag:

```bash
set -eu
J="$E/join-split"
tag=$(basename "$(mktemp -d "$J/runs/price-line/live.XXXXXXXX")")
unset PRICE_ALLOW_UNEQUAL
GATE_CONFIG="$J/gate-paths-1cpu.conf" PRICE_PASSES=1 PRICE_COMPARE_TAG="$tag" \
  PRICE_ARMS=old,entry PRICE_BASE_IMAGES="$LIVE_139" python3 "$J/scripts/price-line-run.py" "$REV" "$LIVE_NEW" cg root
root="$J/runs/price-line/$tag/root"
cmp "$root/old/cg.verified" "$root/entry/cg.verified"
python3 - "$J/scripts/price-callgraph.py" "$root" <<'PY'
import runpy, sys
from pathlib import Path
graph = runpy.run_path(sys.argv[1])['graph']
totals = {}
for arm in ('old', 'entry'):
    folder = Path(sys.argv[2])/arm
    assert (folder/'cpus').read_text().strip() == '4'
    assert not any(folder.glob('*unequal*')) and not (folder/'UNEQUAL-ALLOWED').exists()
    total = graph(folder/'trace.cg')[2]
    print(arm, total)
    assert total > 0
    totals[arm] = total
assert totals['entry'] <= min(totals['old'], 35393101848)
PY
```

Expect identical SARIF digests. Candidate Ir must meet both the matched 139 count and the absolute ceiling.
At SDK migration also measure live warm CPU and wall, one-edit CPU and wall, and retained store bytes on both
products at the original worker count. Use the same workload, edit, cache state and answer oracle on both arms.
Judge timing against each metric's matched floor and store against its byte floor. Keep all receipts with the live run.
The pinned product rows below are historical.

### 8.4 The table

T1 startup clocks are landing-138 trial diagnostics. Compare fresh metered 139 and candidate phases separately
from the historical zero-file Ir. Do not apply those trial milliseconds as absolute 139 phase baselines.

Fastapi's 0.351 CPU-s prep is the one-worker observation and ten-worker target. Measured ten-worker prep is
1.637 CPU-s (SCOPE gain 1b). Successful lowering admits a lint rule even with a typed fault. Run full validation on
lowering refusal for its diagnostic. Query validate always checks (D3).

<table>
<tr>
<th>bench</th>
<th>cell</th>
<th>build 139 measured</th>
<th>best measured</th>
<th>noise floor</th>
<th>gate</th>
<th>expected with the plan (item, source)</th>
</tr>
<tr>
<td>dagster</td>
<td>total CPU, one worker</td>
<td><strong>nf139 18.167 CPU-s</strong> (wall 18.222 s); recorded earlier: 19.89 CPU-s (G; PP 17.50-20.36, loaded)</td>
<td>9.65 CPU-s, R60 263836c56 (TABLE.md:65); 10.049 5e10c3cbd (W121:12)</td>
<td><strong>0.75%</strong>; indicative, recorded earlier: b121 quiet 0.8% (W121:12); b139 loaded 14.4% (PP)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: <a href="upgrades.md">upgrades.md</a> sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the
pre-join control's 10.998 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one
worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion
(build/join-split/REPORT.md section 3); this bench is not split (REPORT section 8). Variant C (-0.29% Ir) and no column
copies (2,007,200 cells, domain/table/spec.md:679) as before.</td>
</tr>
<tr>
<td>dagster</td>
<td>ten-worker wall</td>
<td><strong>nf139 4,385.3 ms</strong> (CPU 25.620 CPU-s, heap high water 1,492.5 MiB, RSS 1,569.3 MiB); recorded
earlier: not kept (only a loaded multi-worker price run: one-engine/runs/landing-2a207464ceba…-dagster-gate.json, 13.2 s
wall at load 12.4); measure: window-nine</td>
<td>1.668 s, prototype pool-py 89d13a19e (W121:12); tip best 2.974 b121 (W121:12)</td>
<td><strong>1.15%</strong> (CPU 0.83%, heap 0.19%); indicative, recorded earlier: b121 4.8% (W121:12)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target
1.668 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure:
fastapi <code>prep</code> 1.637 CPU-s at ten workers, ten-worker target the measured one-worker 0.351 CPU-s, about 1.29
CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); <code>requirement_bindings</code> 412 at every worker count (REPORT
section 3.3: 2,472 at six shards, +3.98 billion Ir); owner binds, merges and prepares per compatible load/target before
spread; workers seed at open, with remaining records first-ask</td>
</tr>
<tr>
<td>dagster</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 419.3 MiB</strong> (RSS 461.9 MiB, info); recorded earlier: 461.5 MiB (G; PP
461.4-461.7)</td>
<td>285.5 MiB 5e10c3cbd (W87, W121:42); R60 304.3 (TABLE.md:65)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.02%, info); indicative, recorded earlier: b121 1.8% (W121:12);
b139 0.06% (PP)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>dagster</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 225.2 ms</strong> (CPU 224.9 ms)</td>
<td>W121 wall unknown. W121 CPU: 48 ms build 121 (W121:12)</td>
<td><strong>8.98%</strong> (CPU 8.98%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.1106 CPU-s and 0.1108 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>dagster</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 5,384.0 ms</strong> (CPU 5,352.2 ms)</td>
<td>W121 wall unknown. W121 CPU: 203 ms 5e10c3cbd (W121:12)</td>
<td><strong>5.16%</strong> (CPU 3.79%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.3967 CPU-s and 0.397 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>dagster</td>
<td>start-up (Python, zero files)</td>
<td><strong>nf139 299.1 ms</strong> (CPU 298.8 ms); recorded earlier: 317.9 ms (G, one figure for Python: fastapi pack,
T1:2)</td>
<td>74.1 ms 5e10c3cbd (W121:12)</td>
<td><strong>2.21%</strong> (CPU 2.21%); indicative, recorded earlier: b121 0.5%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and
the per-rule typing's 103 ms, landing-138 T1:3). Target 74.1 ms (5e10c3cbd, c63 pack); on the same pack zero-file
start-up is 2.934
-&gt; 0.700 billion Ir (build/join-split/REPORT.md section 4). D3 checks only lowering refusals for their
diagnostics</td>
</tr>
<tr>
<td>dagster</td>
<td>store size</td>
<td><strong>nf139 576,177,274 B</strong>; recorded earlier: 577,005,334 B (OS)</td>
<td>1.723 MB 5e10c3cbd (W121:12)</td>
<td><strong>119,097 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>a few MB: K, findings only (PG 53, 2). Target uncalibrated on dagster (fastapi 0.84 MB, Django 2.6 MB on K)</td>
</tr>
<tr>
<td>Django</td>
<td>total CPU, one worker</td>
<td><strong>nf139 8.195 CPU-s</strong> (wall 8,200.6 ms); recorded earlier: 8.89 CPU-s (G; PP 7.96-9.26)</td>
<td>4.63 CPU-s R60 (TABLE.md:66); 4.813 5e10c3cbd (W121:9); pre-join 5.768 (W87,)</td>
<td><strong>1.30%</strong>; indicative, recorded earlier: b121 3.3% (W121:9); b139 loaded 14.6%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: <a href="upgrades.md">upgrades.md</a> sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the
pre-join control's 5.768 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one
worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion
(build/join-split/REPORT.md section 3); this bench is not split (REPORT section 8).</td>
</tr>
<tr>
<td>Django</td>
<td>ten-worker wall</td>
<td><strong>nf139 1,898.9 ms</strong> (CPU 12.599 CPU-s, heap high water 1,411.6 MiB, RSS 1,521.5 MiB); recorded
earlier: not kept; measure: window-nine</td>
<td>0.842 s pool-py (W121:9)</td>
<td><strong>1.90%</strong> (CPU 1.91%, heap 1.18%); indicative, recorded earlier: b121 1.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target
0.842 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure:
fastapi <code>prep</code> 1.637 CPU-s at ten workers, ten-worker target the measured one-worker 0.351 CPU-s, about 1.29
CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); <code>requirement_bindings</code> 412 at every worker count (REPORT
section 3.3: 2,472 at six shards, +3.98 billion Ir)</td>
</tr>
<tr>
<td>Django</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 386.1 MiB</strong> (RSS 432.7 MiB, info); recorded earlier: 432.3 MiB (G; PP
430.8-432.7)</td>
<td>272.3 MiB 5e10c3cbd pre-join (W87)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.07%, info); indicative, recorded earlier: b121 0.5%; b139
0.45%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>Django</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 85.8 ms</strong> (CPU 85.6 ms)</td>
<td>W121 wall unknown. W121 CPU: 29 ms build 121 (W121:9)</td>
<td><strong>6.67%</strong> (CPU 7.20%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0874 CPU-s and 0.0878 wall-s (§8.6). Hold both floors.</td>
</tr>
<tr>
<td>Django</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 2,313.2 ms</strong> (CPU 2,280.3 ms)</td>
<td>W121 wall unknown. W121 CPU: 154 ms 5e10c3cbd (W121:9)</td>
<td><strong>6.05%</strong> (CPU 5.01%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.4748 CPU-s and 0.4753 wall-s (§8.6). Target each metric separately. Keep the independent 177 ms stage-3
bar.</td>
</tr>
<tr>
<td>Django</td>
<td>start-up</td>
<td><strong>nf139 298.0 ms</strong> (CPU 297.8 ms); recorded earlier: 317.9 ms (G)</td>
<td>72.7 ms 5e10c3cbd (W121:9); 73.6 (W87)</td>
<td><strong>2.69%</strong> (CPU 2.71%); indicative, recorded earlier: b121 0.8%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and
the per-rule typing's 103 ms, landing-138 T1:3). Target 72.7 ms (5e10c3cbd, c63 pack); on the same pack zero-file
start-up is 2.934
-&gt; 0.700 billion Ir (build/join-split/REPORT.md section 4). D3 checks only lowering refusals for their
diagnostics</td>
</tr>
<tr>
<td>Django</td>
<td>store size</td>
<td><strong>nf139 304,275,484 B</strong>; recorded earlier: 304,664,147 B (OS)</td>
<td>0.690 MB 5e10c3cbd (W121:9)</td>
<td><strong>21,172 B</strong></td>
<td>&lt;= b139 + byte spread</td>
<td>2.6 MB: K (PG 53). 0.69 is not restored</td>
</tr>
<tr>
<td>pandas</td>
<td>total CPU, one worker</td>
<td><strong>nf139 10.260 CPU-s</strong> (wall 10.288 s); recorded earlier: 10.93 CPU-s (G; PP 10.42-11.45)</td>
<td>6.14 CPU-s R60 (TABLE.md:67); 6.421 5e10c3cbd (W121:10)</td>
<td><strong>1.85%</strong>; indicative, recorded earlier: b121 0.6%; b139 loaded 9.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: <a href="upgrades.md">upgrades.md</a> sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the
pre-join control's 7.008 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one
worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion
(build/join-split/REPORT.md section 3); this bench is not split (REPORT section 8).</td>
</tr>
<tr>
<td>pandas</td>
<td>ten-worker wall</td>
<td><strong>nf139 2,141.9 ms</strong> (CPU 15.074 CPU-s, heap high water 1,337.6 MiB, RSS 1,485.0 MiB); recorded
earlier: not kept; measure: window-nine</td>
<td>1.090 s pool-py (W121:10)</td>
<td><strong>2.58%</strong> (CPU 1.52%, heap 0.07%); indicative, recorded earlier: b121 13.7% (one pass at 2.104)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target
1.090 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure:
fastapi <code>prep</code> 1.637 CPU-s at ten workers, ten-worker target the measured one-worker 0.351 CPU-s, about 1.29
CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); <code>requirement_bindings</code> 412 at every worker count (REPORT
section 3.3: 2,472 at six shards, +3.98 billion Ir)</td>
</tr>
<tr>
<td>pandas</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 361.3 MiB</strong> (RSS 398.6 MiB, info); recorded earlier: 398.8 MiB (G; PP
398.7-398.9)</td>
<td>268.1 MiB 5e10c3cbd (W87)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.41%, info); indicative, recorded earlier: b121 0.4%; b139
0.05%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>pandas</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 77.5 ms</strong> (CPU 77.3 ms)</td>
<td>W121 wall unknown. W121 CPU: 26 ms build 121 (W121:10)</td>
<td><strong>28.35%</strong> (CPU 28.32%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0511 CPU-s and 0.0514 wall-s (§8.6). Target each metric separately.</td>
</tr>
<tr>
<td>pandas</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 2,524.6 ms</strong> (CPU 2,489.0 ms)</td>
<td>W121 wall unknown. W121 CPU: 163 ms 5e10c3cbd (W121:10)</td>
<td><strong>9.25%</strong> (CPU 4.35%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.3892 CPU-s and 0.3895 wall-s (§8.6). Target each metric separately.</td>
</tr>
<tr>
<td>pandas</td>
<td>start-up</td>
<td><strong>nf139 297.8 ms</strong> (CPU 297.5 ms); recorded earlier: 317.9 ms (G)</td>
<td>72.4 ms 5e10c3cbd (W87)</td>
<td><strong>3.07%</strong> (CPU 2.90%); indicative, recorded earlier: b121 1.5%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and
the per-rule typing's 103 ms, landing-138 T1:3). Target 72.4 ms (5e10c3cbd, c63 pack); on the same pack zero-file
start-up is 2.934
-&gt; 0.700 billion Ir (build/join-split/REPORT.md section 4). D3 checks only lowering refusals for their
diagnostics</td>
</tr>
<tr>
<td>pandas</td>
<td>store size</td>
<td><strong>nf139 389,562,656 B</strong>; recorded earlier: 389,831,914 B (OS)</td>
<td>0.624 MB 5e10c3cbd (W121:10)</td>
<td><strong>257 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>2.7 MB: K (PG 53)</td>
</tr>
<tr>
<td>fastapi</td>
<td>total CPU, one worker</td>
<td><strong>nf139 1.990 CPU-s</strong> (wall 1,993.0 ms); recorded earlier: 2.19 CPU-s (G; PP 2.08-2.24)</td>
<td>0.86 CPU-s R60 (TABLE.md:68); 0.911 5e10c3cbd (W121:11); pre-join 0.941 (W87 control, PG 6)</td>
<td><strong>1.67%</strong>; indicative, recorded earlier: b121 1.7%; b139 loaded 7.2%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: <a href="upgrades.md">upgrades.md</a> sections 1, 2, 3, 5 and 6 (the driver) and 7 (I001). Target: the
pre-join control's 0.941 CPU-s (W87, engine/STATE.md:9808-9813), which read the c63 pack. Measured on fastapi at one
worker: the driver +6.097 billion Ir and the pack +2.279 billion (I001 +0.941) over the control's 7.950 billion
(build/join-split/REPORT.md section 3); the same-pack bound is the control at 10.228 billion Ir against build 139
16.325. Variant C -0.07% Ir, inside noise.</td>
</tr>
<tr>
<td>fastapi</td>
<td>ten-worker wall</td>
<td><strong>nf139 807.1 ms</strong> (CPU 4.000 CPU-s, heap high water 704.8 MiB, RSS 793.1 MiB); recorded earlier: not
kept; measure: window-nine</td>
<td>0.276 s pool-py (W121:11); ten-worker CPU 1.380 against 3.619 (PG 13)</td>
<td><strong>3.95%</strong> (CPU 1.30%, heap 0.52%); indicative, recorded earlier: b121 3.9%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md section 4 (the frozen prepared set; each worker also carries sections 1-3 and 5-7). Target
0.276 s (pool-py 89d13a19e, W121, which also read the c63 pack on the pre-join driver). The set's own measured figure:
fastapi <code>prep</code> 1.637 CPU-s at ten workers, ten-worker target the measured one-worker 0.351 CPU-s, about 1.29
CPU-s (build/join-split/GAINS-SCOPE.md gain 1b); <code>requirement_bindings</code> 412 at every worker count (REPORT
section 3.3: 2,472 at six shards, +3.98 billion Ir)</td>
</tr>
<tr>
<td>fastapi</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 240.0 MiB</strong> (RSS 267.1 MiB, info); recorded earlier: 267.3 MiB (G; PP
266.7-267.7)</td>
<td>178.7 MiB 5e10c3cbd (W87)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.27%, info); indicative, recorded earlier: b121 0.1%; b139
0.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>fastapi</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 33.9 ms</strong> (CPU 33.6 ms)</td>
<td>W121 wall unknown. W121 CPU: 17 ms build 121 (W121:11)</td>
<td><strong>21.43%</strong> (CPU 21.34%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0227 CPU-s and 0.023 wall-s (§8.6). Target each metric separately.</td>
</tr>
<tr>
<td>fastapi</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 835.8 ms</strong> (CPU 805.2 ms)</td>
<td>W121 wall unknown. W121 CPU: 101 ms 5e10c3cbd (W121:11)</td>
<td><strong>1.77%</strong> (CPU 1.35%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.301 CPU-s and 0.3015 wall-s (§8.6). Target each metric separately.</td>
</tr>
<tr>
<td>fastapi</td>
<td>start-up</td>
<td><strong>nf139 298.5 ms</strong> (CPU 297.6 ms); recorded earlier: 317.9 ms (G; T1:2: 12 runs, trunk 351.7 -&gt; fix
325.7)</td>
<td>71.9 ms 5e10c3cbd (W121:11)</td>
<td><strong>6.51%</strong> (CPU 6.50%); indicative, recorded earlier: b121 0.7%; T1 range 308.0-332.3 (loaded)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>below b139: upgrades.md sections 2 and 3 (one lowering: RUF100's 64 ms; one admission: the empty epoch's 19 ms and
the per-rule typing's 103 ms, landing-138 T1:3). Target 71.9 ms (5e10c3cbd, c63 pack); on the same pack zero-file
start-up is 2.934
-&gt; 0.700 billion Ir (build/join-split/REPORT.md section 4). D3 checks only lowering refusals for their
diagnostics</td>
</tr>
<tr>
<td>fastapi</td>
<td>store size</td>
<td><strong>nf139 58,810,561 B</strong>; recorded earlier: 58,962,786 B (OS)</td>
<td>0.261 MB 5e10c3cbd (W121:11)</td>
<td><strong>328 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>0.84 MB: K (PG 53)</td>
</tr>
<tr>
<td>hono</td>
<td>total CPU, one worker</td>
<td><strong>nf139 0.749 CPU-s</strong> (wall 751.7 ms); recorded earlier: none on record (only a loaded multi-worker
price run, 1.221 CPU-s at load 15.7); measure: window-nine</td>
<td>0.714 CPU-s build 121 (W121:13); R60 0.774 (TABLE.md:69)</td>
<td><strong>1.55%</strong>; indicative, recorded earlier: b121 1.7%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor). No plan item with a TypeScript figure</td>
</tr>
<tr>
<td>hono</td>
<td>ten-worker wall</td>
<td><strong>nf139 189.6 ms</strong> (CPU 1.107 CPU-s, heap high water 305.9 MiB, RSS 353.6 MiB); recorded earlier: none;
measure: window-nine</td>
<td>0.176 s build 121 (W121:13)</td>
<td><strong>5.32%</strong> (CPU 2.29%, heap 1.98%); indicative, recorded earlier: b121 5.1%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on TypeScript
(GAINS-SCOPE gain 1b); <code>requirement_programs</code> equal at one and ten workers</td>
</tr>
<tr>
<td>hono</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 94.2 MiB</strong> (RSS 179.8 MiB, info); recorded earlier: none one-worker; measure:
window-nine</td>
<td>115.6 MiB build 121 (W121:13)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 0.2%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>hono</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 7.0 ms</strong> (CPU 6.9 ms)</td>
<td>W121 wall unknown. W121 CPU: 4 ms build 121 (W121:13)</td>
<td><strong>12.61%</strong> (CPU 12.77%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0063 CPU-s and 0.0065 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>hono</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 55.9 ms</strong> (CPU 46.3 ms)</td>
<td>W121 wall unknown. W121 CPU: 24 ms 5e10c3cbd (W121:13)</td>
<td><strong>25.57%</strong> (CPU 5.35%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0406 CPU-s and 0.0455 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>hono</td>
<td>start-up (TypeScript)</td>
<td><strong>nf139 27.4 ms</strong> (CPU 27.2 ms); recorded earlier: none for build 139; measure: window-nine
startup</td>
<td>16.8 ms 5e10c3cbd (W87)</td>
<td><strong>3.20%</strong> (CPU 3.11%); indicative, recorded earlier: b121 4.8%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md sections 2 and 3 apply here too, but TypeScript start-up is not split by cause
(GAINS-SCOPE gain 2b)</td>
</tr>
<tr>
<td>hono</td>
<td>store size</td>
<td><strong>nf139 85,407 B</strong>; recorded earlier: 119,559 B (OS)</td>
<td>0.031 MB 5e10c3cbd (W121:13)</td>
<td><strong>0 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>b139 (floor). K's rebuild target lacks matched calibration</td>
</tr>
<tr>
<td>vite</td>
<td>total CPU, one worker</td>
<td><strong>nf139 1.327 CPU-s</strong> (wall 1,330.7 ms); recorded earlier: none (loaded multi-worker run 2.094 CPU-s);
measure: window-nine</td>
<td>1.269 CPU-s build 121 (W121:14)</td>
<td><strong>0.49%</strong>; indicative, recorded earlier: b121 0.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor)</td>
</tr>
<tr>
<td>vite</td>
<td>ten-worker wall</td>
<td><strong>nf139 328.7 ms</strong> (CPU 1.908 CPU-s, heap high water 330.8 MiB, RSS 398.2 MiB); recorded earlier: none;
measure: window-nine</td>
<td>0.287 s build 121 (W121:14)</td>
<td><strong>10.55%</strong> (CPU 9.59%, heap 1.24%); indicative, recorded earlier: b121 2.8%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on TypeScript
(GAINS-SCOPE gain 1b); <code>requirement_programs</code> equal at one and ten workers</td>
</tr>
<tr>
<td>vite</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 97.6 MiB</strong> (RSS 179.8 MiB, info); recorded earlier: none; measure:
window-nine</td>
<td>121.6 MiB build 121 (W121:14)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 1.1%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>vite</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 14.0 ms</strong> (CPU 13.8 ms)</td>
<td>W121 wall unknown. W121 CPU: 7 ms build 121 (W121:14)</td>
<td><strong>5.67%</strong> (CPU 5.62%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0202 CPU-s and 0.0205 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>vite</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 70.2 ms</strong> (CPU 61.4 ms)</td>
<td>W121 wall unknown. W121 CPU: 33 ms 5e10c3cbd (W121:14)</td>
<td><strong>8.94%</strong> (CPU 1.47%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0571 CPU-s and 0.0619 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>vite</td>
<td>start-up (TypeScript)</td>
<td><strong>nf139 27.4 ms</strong> (CPU 27.2 ms); recorded earlier: none; measure: window-nine startup</td>
<td>16.8 ms 5e10c3cbd (W87)</td>
<td><strong>1.43%</strong> (CPU 1.40%); indicative, recorded earlier: b121 6.8%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md sections 2 and 3 apply here too, but TypeScript start-up is not split by cause
(GAINS-SCOPE gain 2b)</td>
</tr>
<tr>
<td>vite</td>
<td>store size</td>
<td><strong>nf139 298,822 B</strong>; recorded earlier: 453,989 B (OS)</td>
<td>0.140 MB 5e10c3cbd (W121:14)</td>
<td><strong>0 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>b139 (floor)</td>
</tr>
<tr>
<td>ripgrep</td>
<td>total CPU, one worker</td>
<td><strong>nf139 0.394 CPU-s</strong> (wall 394.1 ms); recorded earlier: none (loaded multi-worker run 0.669 CPU-s);
measure: window-nine</td>
<td>0.375 CPU-s build 121 (W121:15)</td>
<td><strong>1.64%</strong>; indicative, recorded earlier: b121 2.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor)</td>
</tr>
<tr>
<td>ripgrep</td>
<td>ten-worker wall</td>
<td><strong>nf139 117.7 ms</strong> (CPU 0.596 CPU-s, heap high water 285.4 MiB, RSS 309.0 MiB); recorded earlier: none;
measure: window-nine</td>
<td>0.125 s build 121 (W121:15)</td>
<td><strong>8.84%</strong> (CPU 0.72%, heap 1.50%); indicative, recorded earlier: b121 12.0%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on Rust (GAINS-SCOPE
gain 1b); <code>requirement_programs</code> equal at one and ten workers</td>
</tr>
<tr>
<td>ripgrep</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 95.5 MiB</strong> (RSS 179.8 MiB, info); recorded earlier: none; measure:
window-nine</td>
<td>107.9 MiB 5e10c3cbd (W121:15)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 0.3%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>ripgrep</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 4.9 ms</strong> (CPU 4.7 ms)</td>
<td>W121 wall unknown. W121 CPU: 3 ms build 121 (W121:15)</td>
<td><strong>10.20%</strong> (CPU 10.63%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0045 CPU-s and 0.0047 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>ripgrep</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 58.7 ms</strong> (CPU 40.9 ms)</td>
<td>W121 wall unknown. W121 CPU: 15 ms 5e10c3cbd (W121:15)</td>
<td><strong>25.49%</strong> (CPU 2.77%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0387 CPU-s and 0.0428 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>ripgrep</td>
<td>start-up (Rust)</td>
<td><strong>nf139 21.7 ms</strong> (CPU 21.5 ms); recorded earlier: none; measure: window-nine startup</td>
<td>8.5 ms 5e10c3cbd (W87)</td>
<td><strong>1.65%</strong> (CPU 1.68%); indicative, recorded earlier: b121 2.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md sections 2 and 3 apply here too, but Rust start-up is not split by cause (GAINS-SCOPE gain
2b)</td>
</tr>
<tr>
<td>ripgrep</td>
<td>store size</td>
<td><strong>nf139 35,989 B</strong>; recorded earlier: 45,373 B (OS)</td>
<td>0.007 MB 5e10c3cbd (W121:15)</td>
<td><strong>0 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>b139 (floor)</td>
</tr>
<tr>
<td>clap</td>
<td>total CPU, one worker</td>
<td><strong>nf139 0.462 CPU-s</strong> (wall 462.2 ms); recorded earlier: none (loaded multi-worker run 0.784 CPU-s);
measure: window-nine</td>
<td>0.420 CPU-s 5e10c3cbd (W121:16)</td>
<td><strong>2.34%</strong>; indicative, recorded earlier: b121 11.8% (one pass at 0.493)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor)</td>
</tr>
<tr>
<td>clap</td>
<td>ten-worker wall</td>
<td><strong>nf139 129.2 ms</strong> (CPU 0.689 CPU-s, heap high water 249.5 MiB, RSS 289.5 MiB); recorded earlier: none;
measure: window-nine</td>
<td>0.124 s build 121 (W121:16)</td>
<td><strong>16.36%</strong> (CPU 2.75%, heap 0.20%); indicative, recorded earlier: b121 11.3%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md section 4 applies here too, but the frozen set was never measured on Rust (GAINS-SCOPE
gain 1b); <code>requirement_programs</code> equal at one and ten workers</td>
</tr>
<tr>
<td>clap</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 67.9 MiB</strong> (RSS 179.8 MiB, info); recorded earlier: none; measure:
window-nine</td>
<td>81.1 MiB build 121 (W121:16)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.00%, info); indicative, recorded earlier: b121 0.1%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>clap</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 5.6 ms</strong> (CPU 5.5 ms)</td>
<td>W121 wall unknown. W121 CPU: 3 ms build 121 (W121:16)</td>
<td><strong>4.33%</strong> (CPU 4.18%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0056 CPU-s and 0.0058 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>clap</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 55.4 ms</strong> (CPU 46.3 ms)</td>
<td>W121 wall unknown. W121 CPU: 17 ms 5e10c3cbd (W121:16)</td>
<td><strong>13.63%</strong> (CPU 2.61%)</td>
<td>&lt;= b139 x (1+NF)</td>
<td>K measured 0.0399 CPU-s and 0.0439 wall-s (§8.6). Hold each floor. Projected gains require matched calibration.</td>
</tr>
<tr>
<td>clap</td>
<td>start-up (Rust)</td>
<td><strong>nf139 21.7 ms</strong> (CPU 21.6 ms); recorded earlier: none; measure: window-nine startup</td>
<td>8.3 ms 5e10c3cbd (W87)</td>
<td><strong>1.26%</strong> (CPU 1.11%); indicative, recorded earlier: b121 1.4%</td>
<td>&lt;= b139 x (1+NF)</td>
<td>b139 (floor): upgrades.md sections 2 and 3 apply here too, but Rust start-up is not split by cause (GAINS-SCOPE gain
2b)</td>
</tr>
<tr>
<td>clap</td>
<td>store size</td>
<td><strong>nf139 50,900 B</strong>; recorded earlier: 73,480 B (OS)</td>
<td>0.013 MB 5e10c3cbd (W121:16)</td>
<td><strong>0 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>&lt;= b139 + byte spread</td>
<td>b139 (floor)</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>total CPU, one worker</td>
<td><strong>nf139 21.476 CPU-s</strong> (wall 21.529 s); recorded earlier: 22.618 CPU-s (G; LP 22.144-24.071, load
3.4-4.8)</td>
<td>20.611 CPU-s build 87 (W87:47, one run); 20.668 build 121 median (W121:17)</td>
<td><strong>1.11%</strong>; indicative, recorded earlier: b121 0.6%; b139 loaded 8.7% (LP)</td>
<td>floor only: &lt;= b139 x (1+NF); a breach is a gate fault</td>
<td>b139: pinned, nothing credited. After Tastemaker moves, the double admission (1.59 of 9.62 s call wall, 16.6%; bead
ryo-fmx3.1.13.19) and row 10 (+600 M instructions on Root, PG 10) are its expected gains</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>ten-worker wall</td>
<td><strong>nf139 13.553 s</strong> (CPU 30.474 CPU-s, heap high water 1,543.6 MiB, RSS 1,959.4 MiB); recorded earlier:
not kept (landing-pairs.sh printed it; G keeps CPU 30.859 and peak 1,927.2 only); measure: window-nine</td>
<td>13.124 s build 121 (W121:17)</td>
<td><strong>0.67%</strong> (CPU 0.55%, heap 0.51%); indicative, recorded earlier: b121 1.1%</td>
<td>floor only</td>
<td>b139: pinned</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>peak, one worker</td>
<td><strong>nf139 heap high water 1,053.4 MiB</strong> (RSS 1,344.0 MiB, info); recorded earlier: 1,343.6 MiB (G; LP
1,338.7-1,352.7)</td>
<td>1,312.7 MiB build 121 (W121:17)</td>
<td><strong>0.00%</strong> on the heap high water (RSS 0.22%, info); indicative, recorded earlier: b121 1.5%; LP
1.0%</td>
<td>floor only</td>
<td>Same-window heap1 × (1 + heap NF). Historical RSS is informational.</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>warm_wall and warm_cpu</td>
<td><strong>nf139 285.0 ms</strong> (CPU 284.8 ms)</td>
<td>W121 wall unknown. W121 CPU: 226 ms build 121 (W121:17)</td>
<td><strong>9.37%</strong> (CPU 9.40%)</td>
<td>floor only</td>
<td>b139: pinned</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>edit_wall and edit_cpu</td>
<td><strong>nf139 15,821.3 ms</strong> (CPU 15,783.1 ms)</td>
<td>W121 wall unknown. W121 CPU: 15,142 ms 5e10c3cbd (W121:17)</td>
<td><strong>1.04%</strong> (CPU 0.93%)</td>
<td>floor only</td>
<td>b139: pinned</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>start-up</td>
<td>no cell: start-up is per language, and the check has no zero-file row (W121:26)</td>
<td>none</td>
<td>none</td>
<td>none</td>
<td>none</td>
</tr>
<tr>
<td>Tastemaker check (old SDK, pinned)</td>
<td>store size</td>
<td><strong>nf139 2,482,937 B</strong>; recorded earlier: 2,482,937 B (OS; LP store_bytes)</td>
<td>2,477,287 B, the plain-composition check (engine/STATE.md:10974, PG 52)</td>
<td><strong>0 B</strong>; indicative, recorded earlier: b121 0.0%; byte spread</td>
<td>floor only</td>
<td>b139: pinned</td>
</tr>
</table>

D2 uses the pinned dagster files and build-139 Ruff suppression input (fragments/noqa-ranges.ryoql). Run the same
suppression selection on both arms, one worker pinned to one CPU. Save byte-equal suppression rows and per-pass
dagster/noqa_ranges_cpu in CPU-s. Calibrate with the two 139 arms and timing NF as §6. Reject missing evidence or
regression. PG56 measured whole suppression CPU (once-per-file, per-rule, plus RUF100 with its detailed share removed
before summation), 2.651 to 0.680 CPU-s across c57/c62 (resolution-facts/RELEASE-C62.md, Suppression).
Use that disjoint grouping over matching operator points and a separate clean RUF100 run. Compare the fresh
139 subtotal against the candidate and retain constituent point totals and suppression result bytes. Extract captured
idiomatic-arch-digest-not-stamp-alone and
idiomatic-arch-no-env-reads inputs. Match each manifest identity, receipt, unknowns and refusals to its 139 oracle on
every arm/pass. Price each named rule independently on its captured input under the same worker count and CPU mask.
Retain each rule’s paired 139 and candidate Ir and matching receipts. Compare each against its own 139 self-run
spread and report any regression. Both per-rule costs and all six aggregate replay cells must pass.

All 24 Python upgrade outcomes require BETTER. Numeric targets apply in addition. §§8.6–8.8 use this inventory.
Owners of cpu1 are screen, plan, programs, execute, lint, languages, corpus, operators, table and benchmarks by
upgrade. Startup belongs to lint, programs and plan. Ten-worker outcomes belong to execute, programs, screen and
operators. W87, W121 and the upgrade rows supply the numeric targets; §8.5 gives individual cell floors.

| Key | Upgrade | Target |
|---|---|---|
| dagster/cpu1 | §§1–3,5–7 | 10.998 CPU-s |
| dagster/wall10 | §4 | 1.668 s |
| dagster/cpu10 | §4 | BETTER |
| dagster/heap10 | §4 | BETTER |
| dagster/startup_wall | §§2–3 | 74.1 ms |
| dagster/startup_cpu | §§2–3 | BETTER |
| django/cpu1 | §§1–3,5–7 | 5.768 CPU-s |
| django/wall10 | §4 | 0.842 s |
| django/cpu10 | §4 | BETTER |
| django/heap10 | §4 | BETTER |
| django/startup_wall | §§2–3 | 72.7 ms |
| django/startup_cpu | §§2–3 | BETTER |
| pandas/cpu1 | §§1–3,5–7 | 7.008 CPU-s |
| pandas/wall10 | §4 | 1.090 s |
| pandas/cpu10 | §4 | BETTER |
| pandas/heap10 | §4 | BETTER |
| pandas/startup_wall | §§2–3 | 72.4 ms |
| pandas/startup_cpu | §§2–3 | BETTER |
| fastapi/cpu1 | §§1–3,5–7 | 0.941 CPU-s |
| fastapi/wall10 | §4 | 0.276 s |
| fastapi/cpu10 | §4 | BETTER |
| fastapi/heap10 | §4 | BETTER |
| fastapi/startup_wall | §§2–3 | 71.9 ms |
| fastapi/startup_cpu | §§2–3 | BETTER |

### 8.5 Noise floors measured

**How nf139 was run.** `gate-window.py nf139 b139=$R self=$R`, build 139's kept images against themselves (the same
bytes:
`2a207464c`, SHA256SUMS checked), with the packs committed at `2a207464c` (`tip-pack.sh`).

- Timing: 08:15 to 09:12 UTC, 6 arm-passes of 9.6 min each.
- Order: b139 1, self 1, self 2, b139 2, b139 3, self 3.
- Load: one-minute load 1.9 to 3.0, of which the window's own harness and ten-worker runs are part.
- Locks: `wait-timing-window.sh` returned at once; the full lock and the quiet lock (exclusive) were held throughout.
- Each of six files contains 143 numeric values, 53 successful answer entries and no errors.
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
  spreads): fastapi wall10 23.60% to 3.95% (median gap 1.41%), hono edit wall 36.99% to 25.57% (gap 5.26%).
  A tighter floor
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
  - section 1, the per-file screen filter; section 5, the file-existence lookups; section 6, the index builds; section
    7,
    I001's rule text: the Python one-worker CPU cells;
  - section 2, one plan per load and one lowering (RUF100's 64 ms re-lowering goes); section 3, one admission (the empty
    epoch's 19 ms and the per-rule typing): the Python start-up cells and the Python one-worker CPU cells;
  - section 4, the frozen prepared set shared by every worker (M8 and M14 superseded for the parts it names): each
    Python
    ten-worker outcome.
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
  - K's matched source for CPU and wall is build/tm-int/runs/op-vecsdk-warm.json, each project's rows.tip.
    Read warm.cpu, warm.wall, edit.cpu and edit.wall separately (seconds). PG53 rounds the CPU figures.
    W121 supplies historical CPU only. Use the raw K value against the corresponding fresh CPU or wall floor.
  - Django warm holds both floors. Fastapi and pandas owe both warm outcomes. All three owe edit and store.
    Keep the separate 5b' replay obligation (outbound/cache/sheet.md:745).
  - Dagster, TypeScript and Rust have older K observations in that same file. Their projected rebuild targets
    lack a comparable calibrated window. Collect that window before assigning a numeric outcome.
- TypeScript and Rust start-up hold their individual floors (nf139 21.7–27.4 ms).
- **Peak:** every one-worker peak cell is held at b139, judged on the heap high water; no upgrade restores the join's
  peak (not split, `build/join-split/REPORT.md` section 8).

### 8.7 The plan's improvements and the cells that must show them

<table>
<tr>
<th>item</th>
<th>perf-gains row / source</th>
<th>crates (work orders)</th>
<th>cells</th>
<th>expected effect</th>
</tr>
<tr>
<td>the per-file screen filter (in this build: upgrades.md section 1)</td>
<td><code>build/join-split/REPORT.md:79</code>, :121; 5e10c3cbd <code>file_skip.rs</code></td>
<td>application/screen</td>
<td>Python CPU at one worker; ten-worker wall</td>
<td>fastapi row &quot;The pair screen&quot; 2,222,024,569 -&gt; the control's 1,455,145,815 Ir; <code>File::pass</code>
2,788,229 -&gt; 350,349 calls</td>
</tr>
<tr>
<td>one plan per load, one lowering (in this build: upgrades.md section 2)</td>
<td>1, 8, 20; REPORT.md:80, :111, :117</td>
<td>domain/plan, domain/programs, domain/operators, application/execute</td>
<td>Python start-up; Python CPU at one worker</td>
<td>fastapi row &quot;Lowering and plan admission&quot; 1,470,823,231 -&gt; the control's 544,088,380 Ir;
<code>expansion::lets</code> at zero files 594,731 -&gt; 272,001; RUF100's 64 ms (T1:3) goes; the split's remainder
recorded (upgrades.md section 2.6)</td>
</tr>
<tr>
<td>one admission (in this build: upgrades.md section 3)</td>
<td>bead ryo-fmx3.1.13.19; PG 6; T1:3</td>
<td>inbound/lint, domain/programs, domain/plan</td>
<td>Python start-up</td>
<td>the empty epoch's 19 ms and the per-rule typing's 103 ms (T1:3); with section 2, zero-file start-up 2,934,340,297
-&gt; the control's 700,471,502 Ir on the same pack (REPORT.md:100-102); target 71.9-74.1 ms (5e10c3cbd, c63 pack)</td>
</tr>
<tr>
<td>frozen prepared set shared by every worker (in this build: upgrades.md section 4)</td>
<td>13, parked 89d13a19e; GAINS-SCOPE gain 1; REPORT.md:92</td>
<td>application/execute, domain/programs, domain/operators, application/screen</td>
<td>ten-worker wall, CPU and heap on four Python benches; preparation count on all eight</td>
<td>fastapi <code>prep</code> 1.637 CPU-s at ten workers, ten-worker target the measured one-worker 0.351 CPU-s (about
1.29 CPU-s); <code>requirement_bindings</code> 412 at every worker count (2,472 at six shards, +3.98 billion Ir);
targets 0.276 / 0.842 / 1.090 / 1.668 s (pool-py, which also carries the pre-join driver and the c63 pack)</td>
</tr>
<tr>
<td>the file-existence lookups once per run (in this build: upgrades.md section 5)</td>
<td>REPORT.md:81, :123</td>
<td>languages (python), outbound/corpus, inbound/lint</td>
<td>Python CPU at one worker</td>
<td>fastapi <code>Environment::physical</code> 693.3 M Ir in 1,586,312 calls and python <code>project_namespace</code>
+154.0 M -&gt; the control's 0 for the environment; the remainder recorded (upgrades.md section 5.6)</td>
</tr>
<tr>
<td>the index builds (in this build: upgrades.md section 6)</td>
<td>REPORT.md:83, :125</td>
<td>domain/table, domain/operators</td>
<td>Python CPU at one worker</td>
<td>fastapi <code>from_keys</code> 548,984,111 Ir in 109,162 calls -&gt; about 391 M (the control's
<code>Index::build</code>) once sections 1 and 2 are in; the remainder recorded</td>
</tr>
<tr>
<td>I001's rule text (in this build: upgrades.md section 7)</td>
<td>3; bead ryo-fmx3.1.16.13; REPORT.md:131</td>
<td>benchmarks (the Ruff pack)</td>
<td>Python CPU at one worker (fastapi, dagster first)</td>
<td>I001's own finishing cost on fastapi 1,354 -&gt; 413 M Ir; I001 alone 0.455 -&gt; 0.22 s</td>
</tr>
<tr>
<td>the three-driver join loss</td>
<td>6; REPORT.md section 3</td>
<td>the sections above</td>
<td>Python CPU, Python start-up, Django peak, Django one edit, store</td>
<td>its CPU half is split and is upgrades.md sections 1, 2, 3, 5 and 6 (fastapi driver +6.097 billion Ir; the control on
build 139's pack 10.228 billion); one edit and store through K; the peak half is not split and has no item</td>
</tr>
<tr>
<td>the small kept store (K)</td>
<td>53, parked ba657e79b; 2, 14</td>
<td>outbound/cache, inbound/lint</td>
<td>warm, one edit, store on the eight benches</td>
<td>See the individual CPU and wall targets in §8.4 and store targets there (PG53).</td>
</tr>
<tr>
<td>variant C table contract</td>
<td>domain/table/spec.md section 8</td>
<td>table, store, operators</td>
<td>dagster G1 instructions</td>
<td>Dagster −0.294% Ir is the observed delta. Fastapi −0.068% fails its noise check; the lending-reader result remains
unproven until the paired S1 rerun passes.</td>
</tr>
<tr>
<td>no column copies</td>
<td>domain/table/spec.md:679; gate-nocopy.md</td>
<td>table, store, operators, execute</td>
<td>dagster CPU and G3</td>
<td>119,471 <code>owned_column_into</code> calls and 2,007,200 copied cells on dagster go; not timed</td>
</tr>
<tr>
<td>the scheduler port</td>
<td>parked d2502dca4 </td>
<td>outbound/scheduler</td>
<td>ten-worker wall</td>
<td>none of its own: it must not cost (G1 +0.2%), and it keeps jobs borrowed so the frozen set (upgrades.md section 4)
is read by reference</td>
</tr>
<tr>
<td>keys only when the cache keeps</td>
<td>10</td>
<td>inbound/lint, outbound/cache, edges/sdk</td>
<td>the check after the move; benches not measured</td>
<td>+600 M instructions on Root go (engine/STATE.md:8865, PG 10's source)</td>
</tr>
<tr>
<td>lost rows</td>
<td>15, 26, 27, 34 lost designs ; 46, 48 contract restored without a perf claim; 47 room kept only (operators)</td>
<td>none</td>
<td>none</td>
<td>none claimed</td>
</tr>
</table>

Every item above holds the three things no upgrade may lose (upgrades.md section 0.3): the Tastemaker check's 7.3%
instruction gain over the pre-join control (`build/join-split/REPORT.md:136`), answers identical on every bench, and no
cell worse than build 139 beyond its floor.

### 8.8 Summary per bench (build 139 / best measured / expected with the plan)

Use §8.4 for each workload's pooled nf139 orientation, best comparable measurement and target, and §8.5 for
the cell-specific floor. The verdict always uses the fresh same-window medians.

- Dagster, Django, pandas and fastapi each owe cpu1, wall10, cpu10, heap10, startup_wall and startup_cpu.
  Apply the owning crate, numeric target and upgrade listed for each key in §8.4.
- For each of these Python corpora, heap1 holds its own heap floor. RSS is informational. Apply §8.6 separately
  to warm_cpu, warm_wall, edit_cpu, edit_wall and store. Keep the independent one-edit bar.
- Hono, vite, ripgrep and clap hold their individual floors. The K projections require a matched workload before
  they can set an additional outcome.
- Root replay has six judged cells. Live migration owes the matched and absolute Root instruction holds and the
  matched warm, one-edit and store checks of §8.3.

Apply all 24 Python outcomes of §8.4, the measured K outcomes of §8.6 and the per-upgrade targets of §8.7.
The independent one-edit bar remains. Report each target miss and bead. TypeScript/Rust and dagster K projections
lack a measured target. All floors apply.

### 8.9 Measurements still open

Every claim the contracts rest on is settled by reading code, by a measurement, or by the owner. What is settled by
reading is written on the sheet it concerns. These measurements remain; each is taken where the table says.

<table>
<tr><th>Item</th><th>Taken by</th><th>What it measures</th><th>Bar</th></tr>
<tr>
<td>S1 Table contract (bead ryo-fmx3.1.13.23.4.121, in progress)</td>
<td>the repaired gate: one CPU (join-split/gate-paths-1cpu.conf), median of three alternating Callgrind passes (order
ABBAAB), on fastapi and dagster</td>
<td>Measure cursor-based keyed antijoin including repeated left keys with different non-key columns; remeasure variant
C; the store's real reader (one enum for computed and filled tables) against an owned column read; one copy per column
in <code>TableFill::column</code> against build 139's lent buffers; pools inside the <code>Store</code> value against
thread-local pools; <code>TableFill::take</code> and the spare per <code>PreparedShape</code> (the python
<code>fillers</code> bench's <code>growth-percent</code>)</td>
<td>Build 139 against itself within 0.05% instructions; variant C +0.200% or less on both; G2 same-window heap medians
within their own NF; each store item +0.2% or less or attributed by crate</td>
</tr>
<tr>
<td>S6 Costs only the built code shows (benchmarks decision 9)</td>
<td>each crate's landing gate, as a named line of the per-crate report (<code>window-nine.sh</code>,
<code>price-line-run.py</code>, <code>price-root-split.py</code>)</td>
<td>Plan size per rule (<code>Cut.steps</code>, about 2.5 MB for 413 rules estimated), the load's plan at start-up, the
parse share of Python start-up, two-probe symbol lookups, one witness program per language and one shared
<code>Screens</code>, decoding answers in the worker, a validate call and its composition per SDK call, corpus stats and
project lookups, spawn cost per shard, <code>Rows::write</code> per file, interning into a worker's layer, cross-request
repeats, fill on first use, one shared plan per reader</td>
<td>No bar-table cell worse than build 139 beyond its floor; start-up within its bar</td>
</tr>
<tr>
<td>S7 Injection timing</td>
<td>an integration lane, where the prototype's binary may run</td>
<td>Form A against form C over 10 million cell reads (<code>di-prototype/crates/edge/src/bin/bench.rs</code>)</td>
<td>Confirms the table spike's <code>dyn</code> read cost (+0.28% fastapi, +0.67% dagster); the injection rule does not
wait on it</td>
</tr>
</table>

Every listing line that names a `ryo_table` type is marked UNPROVEN until S1 passes.

## 9. Dependency injection and measurement

Measuring costs nothing on a gate image (profiling.md):

| Composition | Passes | Gate image |
|---|---|---|
| The product, every gate image, `Linter::new`, the `ryo` binary | `instrumentation::Off` (domain/measure) | yes |
| `ryo-profile` | `InstrumentsOnAdapter`, or the one adapter `--tool <name>` names | no |
| The `*_metered` images | a real `ryo_profile` adapter in their `main` | no: they never stand for a bar cell |

Every real tool is one adapter of `instrumentation::Instruments` in `ryo_profile` (`InstrumentsClockAdapter`,
`InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`,
`InstrumentsInstructionsAdapter`,
`InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`,
`InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for hardware, trace, counts, run counters and clock).
No cargo feature and no runtime tool list exist. No engine crate reads a clock.
Read diagnostic phase clocks in profiling.md §8.1. G1 judges total and qualifying reference shares as in §6,
including Root replay. G5 checks release symbols and G6 the installed product and its build dependencies.

## 10. Decisions

<table>
<tr><th>#</th><th>Decision</th><th>Outcome</th><th>State</th><th>Why</th></tr>
<tr>
<td>1</td>
<td>The noise floor</td>
<td>the gap of the medians in the nf139 window (pick 13)</td>
<td>Accepted</td>
<td>one outlying pass cannot widen it (owner: &quot;sure whatever those look fine&quot;)</td>
</tr>
<tr>
<td>2</td>
<td>A timing cell's floor</td>
<td>no lower than the narrower nf139 copy's pass spread (<code>gate_rule.py</code> <code>TIMING</code>)</td>
<td>Made</td>
<td>the gap alone put clap warm CPU at 0.00% and warm wall at 0.03%, under the passes' own 4.18% and 4.33%</td>
</tr>
<tr>
<td>3</td>
<td>One admission</td>
<td>in this build (upgrades.md section 3): the Python start-up cells are outcome cells</td>
<td>Accepted</td>
<td>owner: &quot;i thought we were aligning on moving the speed upgrades in right off the bat&quot;; on M48: &quot;sure
whatever those look fine&quot;</td>
</tr>
<tr>
<td>4</td>
<td>The frozen prepared set (perf row 13)</td>
<td>in this build (upgrades.md section 4, superseding M8 and M14 for the parts it names): the Python ten-worker cells
are outcome cells</td>
<td>Accepted</td>
<td>owner: &quot;because we had many forks of perf gians we want the best of all&quot;</td>
</tr>
<tr>
<td>6</td>
<td>One-worker figures</td>
<td>taken pinned to one CPU, with the shard count recorded (section 8.1)</td>
<td>Made</td>
<td>build 139 sizes its shards by the CPUs it may use: six pinned CPUs priced fastapi 24% too high
(<code>build/join-split/REPORT.md:16</code>)</td>
</tr>
<tr>
<td>5</td>
<td>Tastemaker in this build</td>
<td>stays on build 139's Ryo (pinned); its gate cells come from the replay image</td>
<td>Settled</td>
<td>the product moves onto the new SDK after this gate</td>
</tr>
</table>

## 11. Open items and not checked

<table>
<tr><th>Item</th><th>Owner</th><th>Why it is open</th></tr>
<tr>
<td>G3 under this rule</td>
<td>PM</td>
<td>a candidate for the noise-floor rule; <code>price-malloc-calls.py</code> codes +0.5%</td>
</tr>
<tr>
<td>Replay calibration</td>
<td>benchmarks</td>
<td>Generate complete validated self-floors before comparison. Missing floors fail.</td>
</tr>
<tr>
<td>The Django peak</td>
<td>PM</td>
<td>no item restores it: the join's peak half is not split (<code>build/join-split/REPORT.md</code> section 8); the CPU
half and the pack are upgrades.md sections 1-7</td>
</tr>
<tr>
<td>The upgrades' remainders</td>
<td>PM</td>
<td>the parts upgrades.md does not settle (sections 2.6, 3.6, 5.6, 6.6, 7.6) are recorded at the gate with their
measured figures</td>
</tr>
<tr>
<td>K's cells on dagster, TypeScript and Rust</td>
<td>PM</td>
<td>projected until a matched K window supplies targets</td>
</tr>
<tr>
<td>S1, S6, S7 (section 8.9)</td>
<td>S1 bead ryo-fmx3.1.13.23.4.121; S6 each crate's landing gate; S7 the integrator</td>
<td>they need the repaired gate, the built crates and an integration lane</td>
</tr>
</table>

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

[How to record this review](REVIEW-CHECKLIST.md#accepted-feedback-review).
