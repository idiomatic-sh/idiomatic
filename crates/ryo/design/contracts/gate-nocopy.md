# Gate: hot data stays in the store (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116)

STATUS: drafted 28 Nov 2026, not reviewed. G1 and G3 scripts written and self-checked on build 139 (bead ryo-fmx3.1.13.23.4.117, gate-repair.md). Owner, 28 Nov: hot data is never copied outside the store "bc we're
DIing the store around"; "how can we promise this will actually be implemented like that". The rule is `PATTERN.md` section 8.
This file is layer 5, the measurement gate. It adds four lines to PLAN.md section 9's one gate, run on the new tree before it
lands. Every figure is paired: the build under test and build 139 are measured in the same run. Paths are the keys of
`build/ports/gate-paths.conf` (`$KEY` below). Scripts are under `build/` in the evidence repository.

## The lines

| # | Line | Bar | Workloads |
|---|---|---|---|
| G1 | instructions per crate (Callgrind exclusive Ir), and the whole program's total | no crate of at least **1%** of build 139's total on that bench (`std` excepted), and no total, more than **+0.2%** against build 139; a smaller crate is judged only inside the total | fastapi, dagster (Python), hono (TypeScript), ripgrep (Rust), root (Tastemaker on this repository) |
| G2 | peak memory (maximum resident set) | no workload worse than build 139 beyond its measured noise floor (gate-outcome.md; was +0.5% until 29 Nov), median of three passes | the nine benches of `window-nine.sh`; root through `tm-int/scripts/full.py`'s `heap` mode, once its paths move to `gate-paths.conf` (gate-repair.md, Known limits) |
| G3 | allocator calls per bench, counted by Callgrind | no workload more than build 139's count **+0.5%** | as G1 |
| G4 | no test-only code in a release image | 0 symbols matching `Crossings`, `CountingStore` or `CountingAllocator` in any image | the four images the gate builds (`tm`, `vec`, `vec_ts`, `vec_rust`) |
| G5 | no real measuring tool in a release image (PROFILING 29 Nov, settlement 8: its own row) | 0 symbols matching `profile_tools` or `RecordingInstruments` in any image; the kit composed there is `ryo_measure::InstrumentsOff` (every slot Off, RunCounters included, O8) | the four gate images and the release `ryo` | [new: PROFILING 29 Nov: the instruments kit's real tools (tools/profile_tools adapters) and its test recorder stay out of every release image]  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)]  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: zero allowed real-tool symbols: 0 matching `ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsRunCountersAdapter|RecordingInstruments` in the default builds `tm`, `vec`, `vec_ts`, `vec_rust` and `ryo`; the kit there is `InstrumentsOff`; the command line's `profile` build and the `*_metered` images may hold them and are never gate images] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]] [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]  **Now:** per binary: 0 symbols matching `ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments` in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`, each of whose `main` passes `InstrumentsOff`; `ryo-profile` and the `*_metered` images pass an adapter and are never gate images. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
| G6 | the `ryo` binary links no ryo_profile code ([changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]; was: an install with cargo's defaults leaves the `profile` feature off, OPT-IN 29 Nov) | `nm --defined-only target/release/ryo` holds no ryo_profile symbol and the command line package has no profiling feature (`cargo metadata` shows no `profile` feature; its targets are the two binaries `ryo` and `ryo-profile`) | the command line package's `ryo` binary and manifest | [new: OPT-IN 29 Nov] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [was: `profile` absent from the `default` features of `idiomatic-sh-ryo`, and the default dependency tree holds no `idiomatic-sh-ryo-profile`]

The other layers are gated where they already run. Layer 2: PLAN.md section 9, "every crate's generated listing equals its
`api.txt`" (`cargo public-api`, prior-art.md row 11; no script yet). Layer 3: the direction rules with the tree-built `tm`,
which carry `no-cell-copies` and `test-only-features` (tm-entries.md section 6). Layer 4: the contract tests run by
`landing/package-tests.py` over `$TEST_WORKSPACES`; a failing NOCOPY test is never added to `landing/known-test-failures.txt`.

## Where each is measured

**Images.** The build under test: `one-engine/scripts/build.sh REV OUTDIR` (gate-repair.md section 1, through `ports/images.sh`).
Build 139: `$REFERENCE_IMAGES` (`/workspaces/ryo-reference-images/2a207464c`, revision `$REFERENCE_REVISION`), proved by its
`SHA256SUMS` as `short-check.sh` does (gate-repair.md section 5).

**G1, instructions per crate.**
1. Traces: `PRICE_COMPARE_TAG=<tag> python3 one-engine/scripts/price-line-run.py REV OUTDIR cg fastapi dagster hono ripgrep root`.
   It writes `one-engine/runs/price-line/<tag>/<project>/{old,entry}/trace.cg`: `old` is build 139, `entry` the build under test,
   one worker each (`RAYON_NUM_THREADS=1`), and findings must equal the reference or the run stops. The base arm is
   `PRICE_BASE_IMAGES`, default `$REFERENCE_IMAGES` (build 139, from `gate-paths.conf`). Every bench's request and findings sit in one
   fixed folder (`<ryo-tm-map>/price-line-request`, the same path in every run and both arms, under a lock): path comparisons
   inside the image cost with the folder's name, and a random temporary name made two passes of build 139 differ by +0.97% in
   `std` (PM decision, 28 Nov; gate-repair.md, "gate-nocopy scripts").
   Every run is pinned to one CPU set, `gate-paths.conf` `PRICE_CPUS` (default `4-9`, the 6 CPUs of the table spike's traces), and records
   it as `<arm>/cpus`. Build 139 sizes its plan work by the CPUs it may use: 6 against 10 CPUs is +14% instructions. `price-root-split.py`
   (both modes) and `price-malloc-calls.py` refuse (exit 1, before comparing) a pair whose recorded sets differ or are not recorded (PM decision, 28 Nov;
   plant: `ports/gate-plants/plant-7-nocopy.sh` c).
   Each arm is run `PRICE_PASSES` times (`gate-paths.conf`, default 3; PM decision, 29 Nov): pass 1 in `<arm>/`, pass n in
   `<arm>/pass-<n>/`, the arms run A B, B A, A B (old first in odd passes, entry first in even ones, against an order effect;
   each pass records its place as `<pass>/order`). Steps 3, 4 and G3 compare the **median of the passes per arm**, per crate,
   for the total and for allocator calls. An arm with another number of passes, or any pass on another CPU set, is refused (plant-7
   c, d). The rows of step 2 read pass 1. Two single passes of build 139 spread 0.109% in total, half the bar.
2. Split: `MECH_PROJECT=<project> OUT_NAME=NOCOPY-SPLIT.md python3 one-engine/scripts/price-root-split.py <tag>`. It assigns each
   function of both arms to a row, and build 139's library names also match the new ones their files went to, read from the map of
   step 3 (gate-repair.md section 6 and "crate map from the work orders").
3. Per crate, by source file and line (bead ryo-fmx3.1.13.23.4.129). The map: `build/ports/stage2/contracts/checks/crate-map-from-moves.py`
   reads every `moves.tsv` (gate-paths.conf `MOVES_ROOT`) and writes `CRATE_MAP_FROM_MOVES`: each build-139 source file, and each line
   range where a work order splits a file, to its new crate (`(left behind)` for code the new tree does not carry), and each new crate's
   folder. Rerun it whenever a `moves.tsv` changes: the map records a digest of the work orders and the script refuses a stale one.
   Script: `PRICE_BY_CRATE=1 MECH_PROJECT=<project> python3 one-engine/scripts/price-root-split.py <tag>`. Each instruction of both
   arms goes to the crate of its Callgrind source file (`fl=`, or the `fi=`/`fe=` of inlined code) and line. An instruction with no row
   of its own (line 0; a line no row covers; another library's code inlined into a ryo function) goes with its function. A function
   that is not ours (std, hashbrown, ...) keeps the first segment of its name. Prints `CRATE <name> b139= new= delta=` and `TOTAL ...`,
   writes `CRATE-SPLIT.md`, exits 1 on a breach. Every new crate is judged on its own, with no groups. It refuses a trace with an
   instruction on a line the map gives two crates.
   - Check of the map: `PRICE_MAP_CHECK=1 MECH_PROJECT=<project> python3 one-engine/scripts/price-root-split.py <tag>`. For every
     pass it prints the Ir of known files with no crate (`unplaced`) or two (`ambiguous`), and the totals of this mode and of the
     earlier one. It lists the lines no row covers, which are holes in the work orders. It exits 1 on any unplaced or ambiguous Ir.
     Its plant is `ports/gate-plants/plant-8-crate-map.sh`: a row giving 141 lines of `finish.rs` to a second crate. The check
     counts the ambiguous Ir and exits 1, and the per-crate run refuses.
   - `PRICE_CRATE_BY=names` is the earlier mode: crates by the first segment of the function's name, with old libraries grouped with
     the new ones their files went to. That puts every engine crate in one group. Its plant is `plant-7-nocopy.sh` a.
   - Floor (PM decision, 28 Nov): the +0.2% bar applies to a crate, or group, that is at least 1% of build 139's total on that
     bench. A smaller one (rayon_core, crossbeam_*, thin_vec, ...) is listed `below floor` and judged only inside the total.
     Two passes of build 139 move such crates by up to 11% (thread scheduling).
   - `std` is judged only inside the total too (PM decision, 28 Nov): it is not our crate, and two passes of build 139 move it
     ±1.9% (build 139's `Environment::physical` keeps a path map whose comparisons depend on run order); the total bounds it.
   - `(left behind)` and `(unplaced by the work orders)` are judged only inside the total. The new tree has no left-behind code,
     so the work that replaces it shows in the new crates that do it.
4. Total: the `totals` line of both traces. The bar is the same +0.2%. The table spike's noise between two counts of one
   binary was 0.053% (spike-c.md), well inside it.

**G2, peak memory.**
- The gate figure: `codex/lane.sh window bash tm-int/scripts/window-nine.sh <tag> "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=OUTDIR@REV" cold`,
  run inside a quiet window. Both image sets are measured in the same window. It is also `window-nine.sh`'s default: given one image set, it measures `b139` first and then the set given. Each gets the script's own bar, under
  `<tag>-b139` and `<tag>-new`; records go to `tm-int/runs/op-<tag>-*.json`. `tm-int/scripts/window-table.py <tag>-b139` and
  `<tag>-new` render the peak cells, and the gate compares the two medians. The script's own bar (`5e10c3cbd`) is not this gate's
  bar; build 139 is.
- A quick check before the window: `ONE_PATH_IMAGES=<images> python3 one-engine/scripts/price.py gate <tag> <projects>`, once with
  each image set. It records `peak_mib` (`ru_maxrss`, one worker) in `one-engine/runs/<tag>-<project>-gate.json`. It is not the
  gate: it is one pass.

**G3, allocator calls.** The same traces as G1, so no second run.
- The count is the number of calls into the allocator's entry points, summed over every call edge of the trace. The entry
  points are jemalloc's `_rjem_malloc`, `_rjem_mallocx`, `_rjem_calloc`, `_rjem_realloc` and `_rjem_rallocx` (the images link
  jemalloc: `price-line-run.py` finds `_rjem_mallctl`), and glibc's `malloc`, `calloc` and `realloc` for C code. An edge whose
  caller is itself an entry point is not counted again.
- Computed with `one-engine/scripts/price-callgraph.py`'s `graph(trace)`, whose `edges[(caller, callee)][0]` is the call count.
- Script: `one-engine/scripts/price-malloc-calls.py <tag> <project>`. It prints
  `MALLOC <project> b139=<n> new=<n> delta=<%>` from the `old` and `entry` traces and exits 1 past +0.5%. Its plant is a
  trace with one extra edge into `_rjem_malloc`, which must move the count by exactly that edge's calls.
- Why calls and not bytes: a copy of cells out of the store shows as allocations made once per table or per row, which grow
  with the input. Peak (G2) catches the bytes.

**G4, release images.** `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust} | grep -cE 'Crossings|CountingStore|CountingAllocator'`
must print 0 for each image. The store's `crossings` feature and the table's `fixtures` feature are `[dev-dependencies]` only
(tm-entries.md 6c), so a release build carries neither. This line proves it on the binary.

**G5, release images (PROFILING 29 Nov).** `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust,ryo} | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsRunCountersAdapter|RecordingInstruments'` [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
[changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] [was: `'profile_tools|RecordingCounts'`]
must print 0 for each default build: the product composes `ryo_measure::InstrumentsOff`, so no real tool of `ryo_profile` and no test  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
recorder reaches a release image (profiling.md section 1). Zero symbols are allowed: no tool is real in any product or gate
composition, RunCounters included.

**G6, the `ryo` binary (ADAPTERS 29 Nov).** `cargo build -p idiomatic-sh-ryo --release --bins`, then `nm --defined-only target/release/ryo | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|InstrumentsOnAdapter|InstrumentsClockAdapter|InstrumentsRunCountersAdapter'` prints 0 and the same over `target/release/ryo-profile` prints 1 or more (the planted case); `cargo metadata` shows no `profile` feature on `idiomatic-sh-ryo`. The paragraph below is the record. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]

**G6, the default install (OPT-IN 29 Nov).** `cargo metadata --format-version 1 --no-deps --manifest-path
crates/ryo/crates/edges/idiomatic-sh-ryo/Cargo.toml` shows `idiomatic-sh-ryo`'s `default` features without `profile`, and
`cargo tree -p idiomatic-sh-ryo --edges normal --prefix none | grep -c idiomatic-sh-ryo-profile` prints 0, so an install with
cargo's defaults builds no real tool; the same `cargo tree` with `--features profile` prints 1 or more (the planted case). [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: superseded by the G6 paragraph above (the `ryo` binary links no ryo_profile code)

## What each line catches, and what it does not

- G1 catches a copy that costs instructions in a crate (a column copied in a kernel shows in `ryo_operators`), and a lost
  inlining when a reader or cursor stops being static.
- G2 catches a copy kept alive (a retained column, a hand-over unpacked twice).
- G3 catches a copy that allocates, even when it is cheap in instructions.
- None of them catches a copy that neither allocates nor costs +0.2%: a reused buffer refilled from a cursor in a loop. That
  is what Tastemaker's `no-cell-copies` (b1, d) and the crossing counters (execute 6n, project 6n: `fact_cell + fact_at` equal
  to the cells read) are for.
