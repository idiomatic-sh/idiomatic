# Gate outcome: a better performance profile across the board (bead ryo-fmx3.1.13.23.4.135), 29 Nov 2026

Owner, 29 Nov: "finally, the outcome of this is that ryo has a better performance profile across the board".

PM correction, 29 Nov: build 139 is not the fastest build. Joining three drivers on 25 Nov lost Django 5.77 -> 7.80 s,
pandas 7.01 -> 9.61, fastapi 0.94 -> 1.85, dagster 11.00 -> 16.93, Django peak 272 -> 433 MiB, Python start-up 74 -> 296 ms,
Django one edit 177 -> 2,225 ms, and kept store 0.69 -> 290 MB (PLAN.md:854-858; perf-gains.tsv:7, row 6). So every cell
also carries the best figure any build reached.

RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md): restated after the 22 re-reviews. Row 13 (the frozen prepared set
shared by every worker) is a later perf iteration (mechanisms.md M8, M12, M14), so the ten-worker cells hold at build 139 and
no crate carries it; RUF100's 64 ms re-lowering stays (M11), so the Python start-up estimate is about 299 ms (317.9 less the
19 ms empty epoch, the one improvement programs and lint still carry), and the one-worker CPU cells drop 0.019 s, not 0.083 s.
Each restated cell keeps its old text in a `[RECONCILE 29 Nov: was ..]` tag.

## The rule

- **Gate (the floor; a breach fails the landing).** Each bar cell must be no worse than build 139 beyond that cell's measured
  noise floor. Concretely, `median(new) <= median(b139) x (1 + NF)`. Both medians come from the same quiet window, three passes
  each. This replaces "no cell more than 0.5% worse than build 139". The gate never compares against a recorded figure. Build 139
  is always re-measured beside the new tree. The "build 139" column below is for orientation only.
- **Noise floor NF, per cell.** NF is the largest of three spreads:
  - the range over median of build 139's three passes in the gate's own window;
  - the same spread from the self-window `nf139` below;
  - in `nf139`, the gap between the medians of build 139's two copies of itself.
  A window where build 139's spread on a cell is more than twice its `nf139` spread gives no verdict for that cell, and the
  window is re-run. Otherwise a noisy window could widen its own floor. Store size uses the byte spread, which is about 0 for a
  findings-only store.
- **Outcome (what the plan must show; not a landing failure).** A cell with an expected figure below must come out better than
  build 139 by more than NF.
  - A cell that does not is reported **OWED**, and a perf bead opens on the crate the "expected" cell names.
  - A cell whose best measured figure the plan restores has that figure as its target.
- **Unchanged by this bead (not bar cells).**
  - gate-nocopy.md G1: instructions per crate +0.2%. The measured spread is 0.036-0.140% (gate-repair.md:418-450).
  - G3: allocator calls +0.5%. The measured spread is ±0.0036% (gate-repair.md:416, 446). G3 is a candidate for the same rule:
    the PM's call, since `price-malloc-calls.py` codes the +0.5%.
  - G4.
  - G2 (peak memory) is a bar cell, and now follows this rule.

**Commands** (evidence repository `$E=/workspaces/ryo-poc-evidence/next`; paths from `build/ports/gate-paths.conf`):

```
# nf139: build 139 against itself, three passes, once before the gate
for r in 1 2 3; do bash $E/build/codex/lane.sh window bash $E/build/tm-int/scripts/window-nine.sh nf139r$r \
  "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,self=$REFERENCE_IMAGES@$REFERENCE_REVISION"; done
# the gate: build 139 and the new tree in the same window, three passes
for r in 1 2 3; do bash $E/build/codex/lane.sh window bash $E/build/tm-int/scripts/window-nine.sh gate<rev>r$r \
  "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=<images>@<rev>"; done
```

Each call runs quiet-nine.py, which measures one-worker CPU, peak and ten-worker wall on all nine. startup-nine.py measures
zero-file start-up (Python, TypeScript and Rust) and window-warm.py measures warm, one edit and store size. Records are
`build/tm-int/runs/op-<tag>-<label>-*.json` and `<tag>-<label>-startup.json`.

**Not yet scripted (outside this tree; for the gate's owner).**
- `build/tm-int/scripts/window-table.py:29` still marks a cell ABOVE at more than +0.5%. It also reads one tag, not b139
  against new.
- `window-median.py:3,40` judges against the 5e10c3cbd bar at +0.5%.
- The comparison this rule needs: read nf139 and gate<rev>, compute NF and the verdict per cell, and exit 1 on a breach. This is
  benchmarks/sheet.md G13's "the one comparison that fails a cell".

**The Tastemaker check row.** Tastemaker stays on its pinned Ryo release (owner, 29 Nov; PLAN.md:195, 734;
benchmarks/sheet.md:33-37). No work order edits `crates/tastemaker`. The `tm` image of the new tree is therefore Tastemaker
built on the old SDK; at build 139 that is the path dependency on build 139's own `crates/ryo`
(`crates/tastemaker/Cargo.toml:246-262` at 2a207464c).
- The check cells are measured and held to the floor. A move beyond NF means something other than Ryo changed: the harness,
  the lock, or Tastemaker. That is a gate fault to explain, not a Ryo regression.
- No improvement is expected or credited to the plan there. The double admission's 16.6% of call wall, row 10's +600 M
  instructions and row 52's store are all measured on the check, so they show only when Tastemaker moves to the new Ryo. That
  move is a later bead, and these figures become its expected cells.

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
| dagster | total CPU, one worker | 19.89 CPU-s (G; PP 17.50-20.36, loaded) | 9.65 CPU-s, R60 263836c56 (TABLE.md:65); 10.049 5e10c3cbd (W121:12) | b121 quiet 0.8% (W121:12); b139 loaded 14.4% (PP); measure nf139 | <= b139 x (1+NF) | about 19.87: one admission removes the empty epoch, about 0.019 s of start-up (T1:3; PG 6; programs, lint); RUF100's re-lowering (0.064 s) stays, since M11 lowers a rule with observations alone with its producers as today, and one lowering per load is a later perf iteration (M9) [RECONCILE 29 Nov: programs' and plan's REVIEW 29 Nov: was "about 19.75: one admission and one lowering per load take about 0.083 s"]; variant C -0.29% Ir (domain/table/spike-c.md:36); no column copies, 2,007,200 cells on dagster (domain/table/sheet.md:187), not timed. The 9.65 is not restored (pre-join driver and c63 pack; no plan item) |
| dagster | ten-worker wall | not kept (only a loaded multi-worker price run: one-engine/runs/landing-2a207464ceba…-dagster-gate.json, 13.2 s wall at load 12.4); measure: window-nine | 1.668 s, prototype pool-py 89d13a19e (W121:12); tip best 2.974 b121 (W121:12) | b121 4.8% (W121:12); measure nf139 | <= b139 x (1+NF) | at b139 (<= b139 x (1+NF)): the frozen prepared set shared by every worker (PG 13, parked 89d13a19e) is a later perf iteration (mechanisms.md M8, M12, M14: execute's `open` binds, seeds its dictionary and prepares the screens per worker, as build 139); no crate carries it in this build, so no builder is asked for it. When that iteration lands: prep 1.637 -> 0.351 CPU-s at ten workers on fastapi (one-engine/WORKERS-PRICE.md:86), about 0.13 s wall (estimate), target 1.668 [RECONCILE 29 Nov: programs', symbols', screen's, operators' and lint's REVIEW 29 Nov: was "below b139: the frozen prepared set .. (programs, symbols, screen, operators, lint ..)"] |
| dagster | peak, one worker | 461.5 MiB (G; PP 461.4-461.7) | 285.5 MiB 5e10c3cbd (W87, W121:42); R60 304.3 (TABLE.md:65) | b121 1.8% (W121:12); b139 0.06% (PP); measure nf139 | <= b139 x (1+NF) | 461.5 (floor). No plan item restores the pre-join peak. Row 7's 477 MiB and row 18 are held |
| dagster | warm rerun | 322.3 ms (OS, loaded) | 48 ms build 121 (W121:12); PG 14 claim 49.6 ms | b121 4.2%; measure nf139 | <= b139 x (1+NF) | below b139: K's look-up before any preparation (PG 53, 14; outbound/cache, inbound/lint). Dagster not measured on K |
| dagster | one edit | 9,191.6 ms (OS, loaded) | 203 ms 5e10c3cbd (W121:12) | b121 2.3%; measure nf139 | <= b139 x (1+NF) | below b139: K (PG 53). Not measured on dagster; Django's ratio 2,469 -> 475 suggests about 1.8 s. 203 ms is not restored: no cross-file contribution is kept (cache decision 5, outbound/cache/sheet.md:551-557) |
| dagster | start-up (Python, zero files) | 317.9 ms (G, one figure for Python: fastapi pack, T1:2) | 74.1 ms 5e10c3cbd (W121:12) | b121 0.5%; measure nf139 | <= b139 x (1+NF) | about 299 ms (estimate): one admission (bead ryo-fmx3.1.13.19; PG 6; programs and lint) removes the empty epoch (19 ms) (T1:3); RUF100's re-lowering (64 ms) stays, since M11 keeps a rule with observations lowered alone with its producers and M9 makes one lowering per load a later perf iteration [RECONCILE 29 Nov: programs', plan's and lint's REVIEW 29 Nov: was "about 235 ms (estimate): one admission .. and one lowering per load (PG 1, 8) remove RUF100's re-lowering (64 ms) and the empty epoch (19 ms)"]. Not 74: batch lowering (95-98 ms) and per-rule typing (103 ms) stay, and decision D puts typing on the lint path |
| dagster | store size | 577,005,334 B (OS) | 1.723 MB 5e10c3cbd (W121:12) | b121 0.0%; byte spread | <= b139 + byte spread | a few MB: K, findings only (PG 53, 2). Not measured on dagster (fastapi 0.84 MB, Django 2.6 MB on K) |
| Django | total CPU, one worker | 8.89 CPU-s (G; PP 7.96-9.26) | 4.63 CPU-s R60 (TABLE.md:66); 4.813 5e10c3cbd (W121:9); pre-join 5.768 (W87, PLAN.md:856) | b121 3.3% (W121:9); b139 loaded 14.6%; measure nf139 | <= b139 x (1+NF) | about 8.87: one admission (the empty epoch, -0.019 s, T1:3); RUF100's 0.064 s re-lowering stays (M11) [RECONCILE 29 Nov: was "about 8.81: one admission and lowering (-0.083 s, T1:3)"]. Not restored: pre-join driver, c63 pack |
| Django | ten-worker wall | not kept; measure: window-nine | 0.842 s pool-py (W121:9) | b121 1.4%; measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration, as dagster (target 0.842 then) [RECONCILE 29 Nov: was "below b139: PG 13 as dagster"] |
| Django | peak, one worker | 432.3 MiB (G; PP 430.8-432.7) | 272.3 MiB 5e10c3cbd pre-join (W87; PLAN.md:856) | b121 0.5%; b139 0.45%; measure nf139 | <= b139 x (1+NF) | 432.3 (floor). The join's +160 MiB has no restoring plan item |
| Django | warm rerun | 68.8 ms (SC:147; reps 68.0-68.9) | 29 ms build 121 (W121:9) | SC 1.3%; b121 6.9% (ms-rounded); measure nf139 | <= b139 x (1+NF) | 68.8 (floor). K measured 87 ms, which would fail; section 5b' must close it (outbound/cache/sheet.md:559-564). The 29 ms whole-session store is not restored |
| Django | one edit | 2,469 ms (SC:148; reps 2,427-2,678) | 154 ms 5e10c3cbd (W121:9); 177 ms stage-3 bar | SC 10.2%; b121 1.2%; measure nf139 | <= b139 x (1+NF) | 475 ms: K (PG 53). 154/177 is not restored (cache decision 5) |
| Django | start-up | 317.9 ms (G) | 72.7 ms 5e10c3cbd (W121:9); 73.6 (W87) | b121 0.8%; measure nf139 | <= b139 x (1+NF) | about 299 ms, as dagster [RECONCILE 29 Nov: was about 235 ms] |
| Django | store size | 304,664,147 B (OS); 305 MB (SC:149) | 0.690 MB 5e10c3cbd (W121:9) | b121 0.0%; SC 451 B over three reps | <= b139 + byte spread | 2.6 MB: K (PG 53). 0.69 is not restored |
| pandas | total CPU, one worker | 10.93 CPU-s (G; PP 10.42-11.45) | 6.14 CPU-s R60 (TABLE.md:67); 6.421 5e10c3cbd (W121:10) | b121 0.6%; b139 loaded 9.4%; measure nf139 | <= b139 x (1+NF) | about 10.91: one admission (the empty epoch, -0.019 s); RUF100's 0.064 s re-lowering stays (M11) [RECONCILE 29 Nov: was "about 10.85: one admission and lowering (-0.083 s)"]. Not restored: pre-join driver, c63 pack |
| pandas | ten-worker wall | not kept; measure: window-nine | 1.090 s pool-py (W121:10) | b121 13.7% (one pass at 2.104); measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration (target 1.090 then) [RECONCILE 29 Nov: was "below b139: PG 13"] |
| pandas | peak, one worker | 398.8 MiB (G; PP 398.7-398.9) | 268.1 MiB 5e10c3cbd (W87) | b121 0.4%; b139 0.05%; measure nf139 | <= b139 x (1+NF) | 398.8 (floor) |
| pandas | warm rerun | 95.9 ms (OS, loaded) | 26 ms build 121 (W121:10) | b121 0.0% (ms-rounded); measure nf139 | <= b139 x (1+NF) | 51 ms: K (PG 53) |
| pandas | one edit | 4,935.3 ms (OS, loaded) | 163 ms 5e10c3cbd (W121:10) | b121 0.7%; measure nf139 | <= b139 x (1+NF) | 389 ms: K (PG 53) |
| pandas | start-up | 317.9 ms (G) | 72.4 ms 5e10c3cbd (W87) | b121 1.5%; measure nf139 | <= b139 x (1+NF) | about 299 ms, as dagster [RECONCILE 29 Nov: was about 235 ms] |
| pandas | store size | 389,831,914 B (OS) | 0.624 MB 5e10c3cbd (W121:10) | b121 0.0%; byte spread | <= b139 + byte spread | 2.7 MB: K (PG 53) |
| fastapi | total CPU, one worker | 2.19 CPU-s (G; PP 2.08-2.24) | 0.86 CPU-s R60 (TABLE.md:68); 0.911 5e10c3cbd (W121:11); pre-join 0.941 (W87 control, PG 6) | b121 1.7%; b139 loaded 7.2%; measure nf139 | <= b139 x (1+NF) | about 2.17: one admission (the empty epoch, -0.019 s); RUF100's 0.064 s re-lowering stays (M11) [RECONCILE 29 Nov: was "about 2.11: one admission and lowering (-0.083 s)"]; variant C -0.07% Ir (spike-c.md:35), inside noise. Not restored: pre-join driver, c63 pack (row 3 +12%, open ryo-fmx3.1.16.13) |
| fastapi | ten-worker wall | not kept; measure: window-nine | 0.276 s pool-py (W121:11); ten-worker CPU 1.380 against 3.619 (PG 13) | b121 3.9%; measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration (then prep 1.637 -> 0.351 CPU-s, about 0.13 s wall, WORKERS-PRICE.md:86; target 0.276) [RECONCILE 29 Nov: was "below b139: PG 13 .."] |
| fastapi | peak, one worker | 267.3 MiB (G; PP 266.7-267.7) | 178.7 MiB 5e10c3cbd (W87) | b121 0.1%; b139 0.4%; measure nf139 | <= b139 x (1+NF) | 267.3 (floor) |
| fastapi | warm rerun | 40.6 ms (OS, loaded) | 17 ms build 121 (W121:11) | b121 70.6% (one pass at 29 ms; ms-rounded); measure nf139 | <= b139 x (1+NF) | 23 ms: K (PG 53) |
| fastapi | one edit | 1,775.5 ms (OS, loaded) | 101 ms 5e10c3cbd (W121:11) | b121 3.6%; measure nf139 | <= b139 x (1+NF) | 301 ms: K (PG 53) |
| fastapi | start-up | 317.9 ms (G; T1:2: 12 runs, trunk 351.7 -> fix 325.7) | 71.9 ms 5e10c3cbd (W121:11) | b121 0.7%; T1 range 308.0-332.3 (loaded); measure nf139 | <= b139 x (1+NF) | about 299 ms, as dagster [RECONCILE 29 Nov: was about 235 ms] |
| fastapi | store size | 58,962,786 B (OS) | 0.261 MB 5e10c3cbd (W121:11) | b121 0.0%; byte spread | <= b139 + byte spread | 0.84 MB: K (PG 53) |
| hono | total CPU, one worker | none on record (only a loaded multi-worker price run, 1.221 CPU-s at load 15.7); measure: window-nine | 0.714 CPU-s build 121 (W121:13); R60 0.774 (TABLE.md:69) | b121 1.7%; measure nf139 | <= b139 x (1+NF) | b139 (floor). No plan item with a TypeScript figure; one admission's start-up share is small (start-up below) |
| hono | ten-worker wall | none; measure: window-nine | 0.176 s build 121 (W121:13) | b121 5.1%; measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration; the screens are prepared per worker (M14) [RECONCILE 29 Nov: screen's REVIEW 29 Nov item 4: was "below b139: PG 13 (one prepared set, `prepare_screens` once per language per request set)"] |
| hono | peak, one worker | none one-worker; measure: window-nine | 115.6 MiB build 121 (W121:13) | b121 0.2%; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| hono | warm rerun | 9.9 ms (OS, loaded) | 4 ms build 121 (W121:13) | b121 0.0% (ms-rounded); measure nf139 | <= b139 x (1+NF) | b139 (floor). K not measured on TypeScript |
| hono | one edit | 91.2 ms (OS, loaded) | 24 ms 5e10c3cbd (W121:13) | b121 7.7%; measure nf139 | <= b139 x (1+NF) | below b139: K keeps no session (PG 53). Not measured on hono |
| hono | start-up (TypeScript) | none for build 139; measure: window-nine startup | 16.8 ms 5e10c3cbd (W87) | b121 4.8%; measure nf139 | <= b139 x (1+NF) | below b139: one admission (PG 6). Not quantified |
| hono | store size | 119,559 B (OS) | 0.031 MB 5e10c3cbd (W121:13) | b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor). K's findings-only form not measured on TypeScript |
| vite | total CPU, one worker | none (loaded multi-worker run 2.094 CPU-s); measure: window-nine | 1.269 CPU-s build 121 (W121:14) | b121 0.4%; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| vite | ten-worker wall | none; measure: window-nine | 0.287 s build 121 (W121:14) | b121 2.8%; measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration [RECONCILE 29 Nov: was "below b139: PG 13. Not quantified"] |
| vite | peak, one worker | none; measure: window-nine | 121.6 MiB build 121 (W121:14) | b121 1.1%; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| vite | warm rerun | 15.8 ms (OS, loaded) | 7 ms build 121 (W121:14) | b121 28.6% (ms-rounded); measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| vite | one edit | 111.3 ms (OS, loaded) | 33 ms 5e10c3cbd (W121:14) | b121 2.0%; measure nf139 | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| vite | start-up (TypeScript) | none; measure: window-nine startup | 16.8 ms 5e10c3cbd (W87) | b121 6.8%; measure nf139 | <= b139 x (1+NF) | below b139: one admission. Not quantified |
| vite | store size | 453,989 B (OS) | 0.140 MB 5e10c3cbd (W121:14) | b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| ripgrep | total CPU, one worker | none (loaded multi-worker run 0.669 CPU-s); measure: window-nine | 0.375 CPU-s build 121 (W121:15) | b121 2.4%; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | ten-worker wall | none; measure: window-nine | 0.125 s build 121 (W121:15) | b121 12.0%; measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration [RECONCILE 29 Nov: was "below b139: PG 13. Not quantified"] |
| ripgrep | peak, one worker | none; measure: window-nine | 107.9 MiB 5e10c3cbd (W121:15) | b121 0.3%; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | warm rerun | 5.9 ms (OS, loaded) | 3 ms build 121 (W121:15) | b121 ms-rounded, raw in op-w121r*-warm.json; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| ripgrep | one edit | 86.8 ms (OS, loaded) | 15 ms 5e10c3cbd (W121:15) | b121 28.6% (one pass at 44 ms); measure nf139 | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| ripgrep | start-up (Rust) | none; measure: window-nine startup | 8.5 ms 5e10c3cbd (W87) | b121 2.4%; measure nf139 | <= b139 x (1+NF) | below b139: one admission. Not quantified |
| ripgrep | store size | 45,373 B (OS) | 0.007 MB 5e10c3cbd (W121:15) | b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| clap | total CPU, one worker | none (loaded multi-worker run 0.784 CPU-s); measure: window-nine | 0.420 CPU-s 5e10c3cbd (W121:16) | b121 11.8% (one pass at 0.493); measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| clap | ten-worker wall | none; measure: window-nine | 0.124 s build 121 (W121:16) | b121 11.3%; measure nf139 | <= b139 x (1+NF) | at b139: PG 13 is a later perf iteration [RECONCILE 29 Nov: was "below b139: PG 13. Not quantified"] |
| clap | peak, one worker | none; measure: window-nine | 81.1 MiB build 121 (W121:16) | b121 0.1%; measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| clap | warm rerun | 11.0 ms (OS, loaded) | 3 ms build 121 (W121:16) | b121 0.0% (ms-rounded); measure nf139 | <= b139 x (1+NF) | b139 (floor) |
| clap | one edit | 100.4 ms (OS, loaded) | 17 ms 5e10c3cbd (W121:16) | b121 2.6%; measure nf139 | <= b139 x (1+NF) | below b139: K (PG 53). Not measured |
| clap | start-up (Rust) | none; measure: window-nine startup | 8.3 ms 5e10c3cbd (W87) | b121 1.4%; measure nf139 | <= b139 x (1+NF) | below b139: one admission. Not quantified |
| clap | store size | 73,480 B (OS) | 0.013 MB 5e10c3cbd (W121:16) | b121 0.0%; byte spread | <= b139 + byte spread | b139 (floor) |
| Tastemaker check (old SDK, pinned) | total CPU, one worker | 22.618 CPU-s (G; LP 22.144-24.071, load 3.4-4.8) | 20.611 CPU-s build 87 (W87:47, one run); 20.668 build 121 median (W121:17) | b121 0.6%; b139 loaded 8.7% (LP); measure nf139 | floor only: <= b139 x (1+NF); a breach is a gate fault | b139: pinned, nothing credited. After Tastemaker moves, the double admission (1.59 of 9.62 s call wall, 16.6%; bead ryo-fmx3.1.13.19) and row 10 (+600 M instructions on Root, PG 10) are its expected gains |
| Tastemaker check (old SDK, pinned) | ten-worker wall | not kept (landing-pairs.sh printed it; G keeps CPU 30.859 and peak 1,927.2 only); measure: window-nine | 13.124 s build 121 (W121:17) | b121 1.1%; measure nf139 | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | peak, one worker | 1,343.6 MiB (G; LP 1,338.7-1,352.7) | 1,312.7 MiB build 121 (W121:17) | b121 1.5%; LP 1.0%; measure nf139 | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | warm rerun | 637.5 ms (OS, load 6.5) | 226 ms build 121 (W121:17) | b121 0.4%; measure nf139 | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | one edit | 43,236.8 ms (OS, load 6.9; cold was 56.6 s against G's 22.6, so loaded) | 15,142 ms 5e10c3cbd (W121:17) | b121 0.1%; measure nf139 | floor only | b139: pinned |
| Tastemaker check (old SDK, pinned) | start-up | no cell: start-up is per language, and the check has no zero-file row (W121:26) | none | none | none | none |
| Tastemaker check (old SDK, pinned) | store size | 2,482,937 B (OS; LP store_bytes) | 2,477,287 B, the plain-composition check (engine/STATE.md:10974, PG 52) | b121 0.0%; byte spread | floor only | b139: pinned |

## The plan's improvements and the cells that must show them

| item | perf-gains row / source | crates (work orders) | cells | expected effect |
|---|---|---|---|---|
| frozen prepared set shared by every worker (a later perf iteration, not this build) | 13, parked 89d13a19e; WORKERS-PRICE.md:86; engine/STATE.md:9815-9816 | none in this build (mechanisms.md M8, M12, M14: bound, seeded and screened per worker as build 139); the scheduler keeps jobs borrowed so it can land later (row 170) [RECONCILE 29 Nov: was "programs, symbols, screen, operators, lint; scheduler (borrowed jobs)"] | ten-worker wall, all eight benches | fastapi ten-worker prep 1.637 -> 0.351 CPU-s; ten-worker CPU 3.619 -> 1.380 and 838 -> 387 MiB (tip against prototype); targets 0.276 / 0.842 / 1.090 / 1.668 s |
| removing the double admission | bead ryo-fmx3.1.13.19; PG 6; T1:3 | lint, programs (edges/sdk admits nothing) | Python start-up; the check after the move | about -19 ms Python start-up (the empty epoch; RUF100's 64 ms re-lowering stays, M11) [RECONCILE 29 Nov: was "about -83 ms Python start-up (RUF100 re-lowering 64 ms, empty epoch 19 ms)"]; 16.6% of the check's call wall (pinned) |
| the three-driver join loss | 6; PLAN.md:854-858 | lint, programs, execute (the admission half only) | Python CPU, Django peak, Python start-up, Django one edit, store | restored only for start-up (above) and, through K, for one edit and store. The CPU and peak loss of the base "chosen by generality" has no restoring item, and no split is on record at build 139 (PLAN.md:927). To find it: `PRICE_BASE_IMAGES=$CONTROL_IMAGES python3 $E/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster`, then `price-root-split.py <tag>` |
| the small kept store (K) | 53, parked ba657e79b; 2, 14 | outbound/cache, inbound/lint | warm, one edit, store on the eight benches | fastapi 0.84 MB / 23 ms / 301 ms; Django 2.6 MB / 87 ms (above the 68.8 floor: 5b' owed) / 475 ms; pandas 2.7 MB / 51 ms / 389 ms |
| variant C table contract | domain/table/spike-c.md:35-36 | table, store, operators | fastapi, dagster CPU (G1 instructions) | -0.068% fastapi, -0.294% dagster Ir against build 139 (-0.026% / -0.249% against the control): inside the window's noise, so it shows in G1 only |
| no column copies | domain/table/sheet.md:187; gate-nocopy.md | table, store, operators, execute | dagster CPU and G3 | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go; not timed |
| the scheduler port | parked d2502dca4 (PLAN.md:141) | outbound/scheduler | ten-worker wall | none of its own: it must not cost (G1 +0.2%), and it keeps jobs borrowed so row 13 lands |
| keys only when the cache keeps | 10 | inbound/lint, outbound/cache, edges/sdk | the check after the move; benches not measured | +600 M instructions on Root go (engine/STATE.md:8865, PG 10's source) |
| one lowering per load (a later perf iteration, M9) | 1, 8 | none in this build: plans split per query at load, merged per worker at `open`, as build 139 | Python start-up | not in the start-up estimate [RECONCILE 29 Nov: plan's REVIEW 29 Nov item 5: was "plan, programs, ryoql", "inside the start-up estimate above"] |
| lost rows | 15, 26, 27, 34 lost designs (PLAN.md:934-936); 46, 48 contract restored without a perf claim; 47 room kept only (operators) | none | none | none claimed |

## Summary per bench (build 139 / best measured / expected with the plan)

Key cells for each bench: one-worker CPU, ten-worker wall, peak, warm, one edit, start-up, store. Every other cell is held to
the floor.

- **dagster:** 19.89 / 9.65 (R60) / ~19.87 CPU-s; ten-worker wall ? / 1.668 / b139 (PG 13 later); peak 461.5 / 285.5 / 461.5 MiB;
  warm 322 (loaded) / 48 / below; edit 9,192 (loaded) / 203 / ~1,800 ms; start-up 317.9 / 74.1 / ~299 ms; store 577 MB /
  1.7 MB / a few MB.
- **Django:** 8.89 / 4.63 (R60) / ~8.87 CPU-s; ? / 0.842 / b139; 432.3 / 272.3 / 432.3 MiB; warm 68.8 / 29 / 68.8 ms;
  edit 2,469 / 154 / 475 ms; 317.9 / 72.7 / ~299 ms; 305 MB / 0.69 / 2.6 MB.
- **pandas:** 10.93 / 6.14 (R60) / ~10.91 CPU-s; ? / 1.090 / b139; 398.8 / 268.1 / 398.8 MiB; warm 95.9 (loaded) / 26 / 51 ms;
  edit 4,935 (loaded) / 163 / 389 ms; 317.9 / 72.4 / ~299 ms; 390 MB / 0.62 / 2.7 MB.
- **fastapi:** 2.19 / 0.86 (R60) / ~2.17 CPU-s; ? / 0.276 / b139 (about -0.13 s when PG 13 lands); 267.3 / 178.7 / 267.3 MiB; warm 40.6
  (loaded) / 17 / 23 ms; edit 1,776 (loaded) / 101 / 301 ms; 317.9 / 71.9 / ~299 ms; 59 MB / 0.26 / 0.84 MB.
- **hono:** CPU ? / 0.714 / floor; wall ? / 0.176 / b139; peak ? / 115.6 / floor; warm 9.9 / 4 / floor; edit 91 / 24 /
  below; start-up ? / 16.8 / below; store 0.12 / 0.031 / floor.
- **vite:** ? / 1.269 / floor; ? / 0.287 / below; ? / 121.6 / floor; 15.8 / 7 / floor; 111 / 33 / below; ? / 16.8 / below;
  0.45 / 0.140 / floor.
- **ripgrep:** ? / 0.375 / floor; ? / 0.125 / below; ? / 107.9 / floor; 5.9 / 3 / floor; 87 / 15 / below; ? / 8.5 / below;
  0.045 / 0.007 / floor.
- **clap:** ? / 0.420 / floor; ? / 0.124 / below; ? / 81.1 / floor; 11.0 / 3 / floor; 100 / 17 / below; ? / 8.3 / below;
  0.073 / 0.013 / floor.
- **Tastemaker check (pinned, old SDK):** 22.618 / 20.611 / 22.618 CPU-s; ? / 13.124 / b139; 1,343.6 / 1,312.7 / 1,343.6 MiB;
  warm 638 (loaded) / 226 / b139; edit 43,237 (loaded) / 15,142 / b139; store 2,482,937 / 2,477,287 / b139. No credit until
  Tastemaker moves.

"?" means build 139 was never measured on that cell. `nf139` measures it first.

What the table says plainly:
- The plan reaches the best measured figure on no CPU or peak cell.
- It closes most of the store-size gap on Python (305 MB to 2.6 MB on Django), most of the one-edit gap (2,469 to 475 ms on
  Django), part of the start-up gap (317.9 to about 299 ms); the ten-worker gap (row 13) is a later perf iteration [RECONCILE 29 Nov: was "317.9 to about 235 ms" and "part of the ten-worker gap (row 13)"].
- The pre-join CPU, the Django peak and the c63 pack are not restored by any item in the plan. For "better across the board"
  to hold beyond the floor, those three need items of their own: the join's loss split by crate (the command above), and
  bead ryo-fmx3.1.16.13.
