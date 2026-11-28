# Gate: hot data stays in the store (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116)

STATUS: drafted 28 Nov 2026, not reviewed, nothing run. Owner, 28 Nov: hot data is never copied outside the store "bc we're
DIing the store around"; "how can we promise this will actually be implemented like that". The rule is `PATTERN.md` section 8.
This file is layer 5, the measurement gate. It adds four lines to PLAN.md section 9's one gate, run on the new tree before it
lands. Every figure is paired: the build under test and build 139 are measured in the same run. Paths are the keys of
`build/ports/gate-paths.conf` (`$KEY` below). Scripts are under `build/` in the evidence repository.

## The lines

| # | Line | Bar | Workloads |
|---|---|---|---|
| G1 | instructions per crate (Callgrind exclusive Ir), and the whole program's total | no crate, and no total, more than **+0.2%** against build 139 | fastapi, dagster (Python), hono (TypeScript), ripgrep (Rust), root (Tastemaker on this repository) |
| G2 | peak memory (maximum resident set) | no workload more than **+0.5%** against build 139, median of three passes | the nine benches of `window-nine.sh`; root through `tm-int/scripts/full.py`'s `heap` mode, once its paths move to `gate-paths.conf` (gate-repair.md, Known limits) |
| G3 | allocator calls per bench, counted by Callgrind | no workload more than build 139's count **+0.5%** | as G1 |
| G4 | no test-only code in a release image | 0 symbols matching `Crossings`, `CountingStore` or `CountingAllocator` in any image | the four images the gate builds (`tm`, `vec`, `vec_ts`, `vec_rust`) |

The other layers are gated where they already run. Layer 2: PLAN.md section 9, "every crate's generated listing equals its
`api.txt`" (`cargo public-api`, prior-art.md row 11; no script yet). Layer 3: the direction rules with the tree-built `tm`,
which carry `no-cell-copies` and `test-only-features` (tm-entries.md section 6). Layer 4: the contract tests run by
`landing/package-tests.py` over `$TEST_WORKSPACES`; a failing NOCOPY test is never added to `landing/known-test-failures.txt`.

## Where each is measured

**Images.** The build under test: `one-engine/scripts/build.sh REV OUTDIR` (gate-repair.md section 1, through `ports/images.sh`).
Build 139: `$REFERENCE_IMAGES` (`/workspaces/ryo-reference-images/2a207464c`, revision `$REFERENCE_REVISION`), proved by its
`SHA256SUMS` as `short-check.sh` does (gate-repair.md section 5).

**G1, instructions per crate.**
1. Traces: `PRICE_BASE_IMAGES=$REFERENCE_IMAGES PRICE_COMPARE_TAG=<tag> python3 one-engine/scripts/price-line-run.py REV OUTDIR cg fastapi dagster hono ripgrep root`.
   It writes `one-engine/runs/price-line/<tag>/<project>/{old,entry}/trace.cg`: `old` is build 139, `entry` the build under test,
   one worker each (`RAYON_NUM_THREADS=1`), and findings must equal the reference or the run stops. `PRICE_BASE_IMAGES` must be
   set. Its default is `$CONTROL_IMAGES` (`5e10c3cbd`), the old engine, which is not this gate's bar.
2. Split: `MECH_PROJECT=<project> OUT_NAME=NOCOPY-SPLIT.md python3 one-engine/scripts/price-root-split.py <tag>`, with
   `one-engine/scripts/crate-map.tsv` (default `PRICE_CRATE_MAP`). It assigns each function of both arms to a row, and build
   139's library names also match their new ones (gate-repair.md section 6).
3. Per crate: each new crate's exclusive Ir is the sum over functions whose path starts with its library (`ryo_store::`,
   `ryo_operators::`, ...). Build 139's side is its functions mapped through `crate-map.tsv`. **Not yet a script**: the gate's
   integrator adds this grouping to `price-root-split.py` as a mode beside its rows (`PRICE_BY_CRATE=1`, reading the same
   map), with a plant that moves a function between two crates and must see both figures change. Known limit (gate-repair.md):
   a retired crate (executor, core, ...) that maps to several new crates is compared at the row level of step 2, since its
   functions cannot be assigned by crate name alone.
4. Total: the `totals` line of both traces. The bar is the same +0.2%. The table spike's noise between two counts of one
   binary was 0.053% (spike-c.md), well inside it.

**G2, peak memory.**
- The gate figure: `codex/lane.sh window bash tm-int/scripts/window-nine.sh <tag> "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=OUTDIR@REV" cold`,
  run inside a quiet window. Both image sets are measured in the same window. Each gets the script's own bar, under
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
- **Not yet a script**: the integrator adds `one-engine/scripts/price-malloc-calls.py <tag> <project>`. It prints
  `MALLOC <project> b139=<n> new=<n> delta=<%>` from the `old` and `entry` traces and exits 1 past +0.5%. Its plant is a
  trace with one extra edge into `_rjem_malloc`, which must move the count by exactly that edge's calls.
- Why calls and not bytes: a copy of cells out of the store shows as allocations made once per table or per row, which grow
  with the input. Peak (G2) catches the bytes.

**G4, release images.** `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust} | grep -cE 'Crossings|CountingStore|CountingAllocator'`
must print 0 for each image. The store's `crossings` feature and the table's `fixtures` feature are `[dev-dependencies]` only
(tm-entries.md 6c), so a release build carries neither. This line proves it on the binary.

## What each line catches, and what it does not

- G1 catches a copy that costs instructions in a crate (a column copied in a kernel shows in `ryo_operators`), and a lost
  inlining when a reader or cursor stops being static.
- G2 catches a copy kept alive (a retained column, a hand-over unpacked twice).
- G3 catches a copy that allocates, even when it is cheap in instructions.
- None of them catches a copy that neither allocates nor costs +0.2%: a reused buffer refilled from a cursor in a loop. That
  is what Tastemaker's `no-cell-copies` (b1, d) and the crossing counters (execute 6n, project 6n: `fact_cell + fact_at` equal
  to the cells read) are for.
