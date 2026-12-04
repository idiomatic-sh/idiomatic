# Gate: hot data stays in the store: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.116 | make "hot data is never copied outside the store" enforced, not promised | closed |
| ryo-fmx3.1.13.23.4.117 | the G1 and G3 gate scripts (`price-root-split.py` per-crate split, `price-malloc-calls.py`) | closed |
| ryo-fmx3.1.13.23.4.129 | the per-crate instruction split maps new crates by file path from moves.tsv | closed |

## 1. Purpose

Hot data (table cells) is never copied outside the store, because the store is injected into every crate that reads it.
Owner: "how can we promise this will actually be implemented like that". The design rule is `PATTERN.md` section 8; this
page is its measurement gate (layer 5). It adds six lines (G1 to G6) to BUILD.md's one gate, run on the new
tree
before it lands.

Status: drafted, not reviewed. The G1 and G3 scripts are written and self-checked on build 139 (gate-repair.md).

## 2. Scope

| In | Out |
|---|---|
| The six gate lines G1 to G6, where and how each is measured, and what each catches | Layers 2 to 4, gated where they already run (table below) |

| Layer | Gate |
|---|---|
| 2 | BUILD.md, "every crate's generated listing equals its `api.txt`" (`cargo public-api` plus `checks/listing-diff.py`). |
| 3 | The direction rules with the tree-built `tm`, which carry `no-cell-copies` and `test-only-features` (tm-entries.md section 6). |
| 4 | The contract tests run by `landing/package-tests.py` over `$TEST_WORKSPACES`; a failing NOCOPY test is never added to `landing/known-test-failures.txt`. |

## 3. Definitions

| Term | Meaning |
|---|---|
| Build 139 | The frozen reference build, commit 2a207464c; its images are `$REFERENCE_IMAGES` (`/workspaces/ryo-reference-images/2a207464c`, revision `$REFERENCE_REVISION`), proved by their `SHA256SUMS` as `short-check.sh` does (gate-repair.md section 5). |
| Build under test | Images built by `one-engine/scripts/build.sh REV OUTDIR` (gate-repair.md section 1, through `ports/images.sh`). |
| Arm | One side of a paired run: `old` (build 139) or `entry` (the build under test). |
| Ir | Instructions executed, as counted by Callgrind (exclusive Ir: in the function itself). |
| Pass | One run of both arms. Each arm runs `PRICE_PASSES` times (default 3). |
| Noise floor | A cell's measured run-to-run spread on build 139 (gate-outcome.md "The rule"). |
| Release image | A default build: `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo`. |
| `$KEY` | A key of `build/ports/gate-paths.conf`. Scripts are under `build/` in the evidence repository. |

Every figure is paired: the build under test and build 139 are measured in the same run.

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: it measures built images | Callgrind, `nm`, `cargo` | BUILD.md's one gate | landing |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The composition every release image uses (domain/measure; real tools are adapters in `ryo_profile`, see profiling.md):

```rust
/// The one measuring contract every service takes through `new` (`enter`, `leave`, `outcome`), so what is measured is
/// decided by the adapter an edge passes, never by the crate.
pub trait ryo_measure::Instruments { /* enter, leave, outcome */ }
/// The one Off adapter: zero-sized and empty, passed by every default and gate composition so a release image measures
/// nothing and links no real tool.
pub struct ryo_measure::InstrumentsOff;
```

`ryo-profile` and the `*_metered` images pass a real adapter and are never gate images.

## 6. Requirements

| ID | Line | Requirement | Verified by (workloads; procedure in section 8) |
|---|---|---|---|
| REQ-NOCOPY-01 (G1) | Instructions per crate and in total | No crate of at least **1%** of build 139's total on that bench (`std` excepted), and no total, MUST exceed build 139 by more than **+0.2%** Ir; a smaller crate is judged only inside the total. | fastapi, dagster (Python), hono (TypeScript), ripgrep (Rust), root (Tastemaker on this repository) |
| REQ-NOCOPY-02 (G2) | Peak memory | No workload MUST be worse than build 139 beyond its measured noise floor (gate-outcome.md), median of three passes. | The nine benches of `window-nine.sh`; root through `tm-int/scripts/full.py`'s `heap` mode, once its paths move to `gate-paths.conf` (gate-repair.md, Known limits) |
| REQ-NOCOPY-03 (G3) | Allocator calls per bench | No workload MUST exceed build 139's count by more than **+0.5%**. | As G1 |
| REQ-NOCOPY-04 (G4) | No test-only code in a release image | An image MUST hold 0 symbols matching `Crossings`, `CountingStore` or `dhat`. | `tm`, `vec`, `vec_ts`, `vec_rust` |
| REQ-NOCOPY-05 (G5) | No real measuring tool in a release image | A binary MUST hold 0 symbols matching `ryo_profile\|idiomatic_sh_ryo_profile\|profile_tools\|InstrumentsOnAdapter\|InstrumentsClockAdapter\|InstrumentsRunCountersAdapter\|RecordingInstruments`; its `main` passes `InstrumentsOff`. | `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` |
| REQ-NOCOPY-06 (G6) | An install of idiomatic-sh-ryo builds and installs `ryo` only and compiles no profiling tool crate; `ryo-profile` is built from the repository's tools | The normal dependency tree of `idiomatic-sh-ryo` MUST list no `idiomatic-sh-ryo-profile` (nor crabgrind, perf-event2, tracing-chrome, dhat), no source file of the package MUST name `ryo_profile`, `target/release/ryo` MUST hold no adapter symbol, and the package MUST have no profiling feature (its one binary is `ryo`). | The command line package's manifest, sources and `ryo` binary; the profiler package's `ryo-profile` (the planted case) |

## 7. Behaviour

```gherkin
Feature: The no-copy gate
  Scenario: A crate's instructions grow past the bar
    Given a crate that is at least 1% of build 139's total Ir on a bench
    When the median of its passes is more than 0.2% above build 139's median
    Then price-root-split.py exits 1 and the landing fails

  Scenario: A small crate moves
    Given a crate below 1% of build 139's total, or std
    When its Ir moves by any amount
    Then it is listed "below floor" and judged only inside the total

  Scenario: Allocator calls grow
    When the build under test makes more than 0.5% more allocator calls than build 139
    Then price-malloc-calls.py exits 1

  Scenario: A test recorder or real tool reaches a release image
    Given a release image holding a symbol matching the G4 or G5 pattern
    When nm --defined-only is grepped for that pattern
    Then the count is not 0 and the gate fails

  Scenario: The profiling binary is the planted case for G6
    When `InstrumentsOnAdapter|InstrumentsClockAdapter` is grepped over the tools' release `ryo-profile`
    Then the count is 1 or more
```

## 8. Performance

Every line is measured paired, build 139 beside the build under test, as below.

### 8.1 G1: instructions per crate

1. **Traces.** `PRICE_COMPARE_TAG=<tag> python3 one-engine/scripts/price-line-run.py REV OUTDIR cg fastapi dagster hono
   ripgrep root`
   writes `one-engine/runs/price-line/<tag>/<project>/{old,entry}/trace.cg`, one worker each (`RAYON_NUM_THREADS=1`).
   Findings must equal the reference or the run stops. The base arm is `PRICE_BASE_IMAGES`, default `$REFERENCE_IMAGES`.
   - Every bench's request and findings sit in one fixed folder (`<ryo-tm-map>/price-line-request`, the same path in
     every
     run and both arms, under a lock): path comparisons inside the image cost with the folder's name, and a random
     temporary name made two passes of build 139 differ by +0.97% in `std`.
   - Every run is pinned to `PRICE_CPUS` (default `4-9`, 6 CPUs) and records it as `<arm>/cpus`. Build 139 sizes its
     plan
     work by the CPUs it may use (6 against 10 CPUs is +14% instructions). `price-root-split.py` (both modes) and
     `price-malloc-calls.py` refuse (exit 1, before comparing) a pair whose recorded sets differ or are not recorded
     (plant: `ports/gate-plants/plant-7-nocopy.sh` c).
   - Each arm runs `PRICE_PASSES` times: pass 1 in `<arm>/`, pass n in `<arm>/pass-<n>/`, in the order A B, B A, A B
     (old
     first in odd passes, entry first in even ones, against an order effect; each pass records its place as
     `<pass>/order`). Steps 3, 4 and G3 compare the **median of the passes per arm**, per crate, for the total and for
     allocator calls. An arm with another number of passes, or any pass on another CPU set, is refused (plant-7 c, d).
     The
     rows of step 2 read pass 1. Two single passes of build 139 spread 0.109% in total, half the bar.
2. **Split.** `MECH_PROJECT=<project> OUT_NAME=NOCOPY-SPLIT.md python3 one-engine/scripts/price-root-split.py <tag>`
   assigns
   each function of both arms to a row; build 139's library names also match the new crates their files went to, read
   from the map of step 3 (gate-repair.md section 6 and "crate map from the work orders").
3. **Per crate, by source file and line.**
   1. Build the map: `build/ports/stage2/contracts/checks/crate-map-from-moves.py` reads every `moves.tsv`
      (`MOVES_ROOT`)
      and writes `CRATE_MAP_FROM_MOVES`: each build-139 source file, and each line range where a work order splits a
      file,
      to its new crate (`(left behind)` for code the new tree does not carry), and each new crate's folder. Rerun it
      whenever a `moves.tsv` changes: the map records a digest of the work orders and the script refuses a stale one.
   2. Run `PRICE_BY_CRATE=1 MECH_PROJECT=<project> python3 one-engine/scripts/price-root-split.py <tag>`. Each
      instruction
      goes to the crate of its Callgrind source file (`fl=`, or the `fi=`/`fe=` of inlined code) and line. An
      instruction
      with no row of its own (line 0; a line no row covers; another library's code inlined into a ryo function) goes
      with
      its function. A function that is not ours (std, hashbrown, ...) keeps the first segment of its name.
   3. It prints `CRATE <name> b139= new= delta=` and `TOTAL ...`, writes `CRATE-SPLIT.md`, and exits 1 on a breach.
      Judge TOTAL and each non-std crate at or above 1% of build 139 TOTAL.
      Below-floor crates and std count inside TOTAL. It refuses a trace with an instruction on a line the map gives two
      crates.

   | Mode or rule | Behaviour |
   |---|---|
   | Map check: `PRICE_MAP_CHECK=1 MECH_PROJECT=<project> python3 one-engine/scripts/price-root-split.py <tag>` | For every pass, prints the Ir of known files with no crate (`unplaced`) or two (`ambiguous`), the totals of this mode and of the names mode, and the lines no row covers (holes in the work orders). Exits 1 on any unplaced or ambiguous Ir. Plant: `ports/gate-plants/plant-8-crate-map.sh` gives 141 lines of `finish.rs` to a second crate; the check counts the ambiguous Ir and exits 1, and the per-crate run refuses. |
   | `PRICE_CRATE_BY=names` | Crates by the first segment of the function's name, old libraries grouped with the new ones their files went to; this puts every engine crate in one group. Plant: `plant-7-nocopy.sh` a. |
   | Floor | The +0.2% bar applies to a crate (or group) of at least 1% of build 139's total on that bench. A smaller one (rayon_core, crossbeam_*, thin_vec, ...) is listed `below floor` and judged only inside the total; two passes of build 139 move such crates by up to 11% (thread scheduling). |
   | `std` | Judged only inside the total: it is not our crate, and two passes of build 139 move it ±1.9% (build 139's `Environment::physical` keeps a path map whose comparisons depend on run order). |
   | `(left behind)`, `(unplaced by the work orders)` | Judged only inside the total. The new tree has no left-behind code, so the work that replaces it shows in the new crates that do it. |

4. **Total.** The `totals` line of both traces, against the same +0.2% bar. The table spike's noise between two counts
   of
   one binary was 0.053% (domain/table/spec.md section 8), well inside it.

### 8.2 G2: peak memory

1. Quick check before the window (one pass, not the gate): `ONE_PATH_IMAGES=<images> python3 one-engine/scripts/price.py
   gate <tag> <projects>`,
   once per image set. It records `peak_mib` (`ru_maxrss`, one worker) in `one-engine/runs/<tag>-<project>-gate.json`.
2. The gate figure, inside a quiet window: `codex/lane.sh window bash tm-int/scripts/window-nine.sh <tag>
   "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=OUTDIR@REV" cold`.
   Both image sets are measured in the same window (given one image set, `window-nine.sh` measures `b139` first and then
   that set). Records go to `tm-int/runs/op-<tag>-*.json` under `<tag>-b139` and `<tag>-new`.
3. `tm-int/scripts/window-table.py <tag>-b139` and `<tag>-new` render the peak cells; the gate compares the two medians
   against build 139 (the script's own bar, `5e10c3cbd`, is not this gate's bar).

### 8.3 G3: allocator calls

The same traces as G1, so no second run.

1. Count the calls into the allocator's entry points, summed over every call edge of the trace: jemalloc's
   `_rjem_malloc`,
   `_rjem_mallocx`, `_rjem_calloc`, `_rjem_realloc`, `_rjem_rallocx` (the images link jemalloc: `price-line-run.py`
   finds
   `_rjem_mallctl`), and glibc's `malloc`, `calloc`, `realloc` for C code. An edge whose caller is itself an entry point
   is
   not counted again. The graph is `one-engine/scripts/price-callgraph.py`'s `graph(trace)`, whose
   `edges[(caller, callee)][0]` is the call count.
2. Run `one-engine/scripts/price-malloc-calls.py <tag> <project>`. It prints `MALLOC <project> b139=<n> new=<n>
   delta=<%>`
   from the `old` and `entry` traces and exits 1 past +0.5%.
3. Plant: a trace with one extra edge into `_rjem_malloc` must move the count by exactly that edge's calls.

Calls, not bytes: a copy of cells out of the store shows as allocations made once per table or per row, which grow with
the input. Peak (G2) catches the bytes.

### 8.4 G4: test-only code

Require successful symbol extraction and a nonempty symbol table from each required plain image before matching.

1. `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust} | grep -cE 'Crossings|CountingStore|dhat'` must print
   0
   for each image.
2. The store's `crossings` feature and the table's `fixtures` feature are `[dev-dependencies]` only (tm-entries.md 6c),
   so
   a release build carries neither; this line proves it on the binary.

### 8.5 G5: real measuring tools

Require successful symbol extraction and a nonempty symbol table from each required plain image before matching.

1. `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust,ryo} | grep -cE
   'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments'`
   must print 0 for each binary.
2. Zero symbols are allowed: the product and every gate image compose `ryo_measure::InstrumentsOff`, so no real tool of
   `ryo_profile` and no test recorder reaches a release image (profiling.md section 1). Build 139's printed clock keys
   are
   read in the measuring images instead (profiling.md 1.7).

### 8.6 G6: an install of idiomatic-sh-ryo

1. `cargo tree -p idiomatic-sh-ryo --edges normal --prefix none | grep -cE
   '^(idiomatic-sh-ryo-profile|crabgrind|perf-event2|tracing-chrome|dhat) '` prints 0: installing idiomatic-sh-ryo
   compiles no profiling tool crate. This is the proof; the symbol lines below are evidence, since fat LTO can inline
   an adapter away and leave no named symbol.
2. `grep -rlE 'ryo_profile|idiomatic-sh-ryo-profile' crates/ryo/crates/edges/idiomatic-sh-ryo | wc -l` prints 0.
3. `cargo build -p idiomatic-sh-ryo --release --bins`, then `nm --defined-only target/release/ryo | grep -cE
   'InstrumentsOnAdapter|InstrumentsClockAdapter'` prints 0.
4. The planted case: `cargo build --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler --release --bins`,
   then the same `nm` line over `tools/target/release/ryo-profile` prints 1 or more. The pattern names only adapter
   types, since the binary's own crate is named `ryo_profile` and that name would match its `main` with no adapter.
5. `cargo metadata` shows no `profile` feature on `idiomatic-sh-ryo`.

| Line | Catches |
|---|---|
| G1 | A copy that costs instructions in a crate (a column copied in a kernel shows in `ryo_operators`), and a lost inlining when a reader or cursor stops being static. |
| G2 | A copy kept alive (a retained column, a hand-over unpacked twice). |
| G3 | A copy that allocates, even when it is cheap in instructions. |
| none | A copy that neither allocates nor costs +0.2%: a reused buffer refilled from a cursor in a loop. Tastemaker's `no-cell-copies` (b1, d) and the crossing counters (execute 6n, project 6n: `fact_cell + fact_at` equal to the cells read) cover it. |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| each release image's `main` | `InstrumentsOff` (`I: Instruments`) | `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| a `profile` cargo feature | `ryo-profile`, in its own package in the repository's tools (`tools/profiler`), which passes a real adapter (G6) |

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where each bench's request and findings sit | one fixed folder, `<ryo-tm-map>/price-line-request`, the same in every run and both arms, under a lock | Made | a random temporary name made two passes of build 139 differ by +0.97% in `std` |
| 2 | CPU set | every run pinned to `PRICE_CPUS`; a pair with differing or unrecorded sets is refused | Made | 6 against 10 CPUs is +14% instructions on build 139 |
| 3 | Passes | `PRICE_PASSES` (default 3) per arm, arms alternated, the median compared | Made | two single passes of build 139 spread 0.109% in total, half the bar |
| 4 | Crate floor | the +0.2% bar applies only to a crate of at least 1% of build 139's total | Made | two passes of build 139 move small crates by up to 11% |
| 5 | `std` | judged only inside the total | Made | not our crate; moves ±1.9% between passes of build 139 |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Layer 2 (`cargo public-api` listing equality) | PM | no script yet |
| G2 on root (Tastemaker on this repository) | PM | `tm-int/scripts/full.py`'s `heap` mode runs once its paths move to `gate-paths.conf` (gate-repair.md, Known limits) |
| A copy that neither allocates nor costs +0.2% | Tastemaker rules | no gate line catches it; `no-cell-copies` and the crossing counters do |
