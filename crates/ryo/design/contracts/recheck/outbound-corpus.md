# RECHECK 29 Nov: outbound/corpus

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Beads: ryo-fmx3.1.13.23.4.166.15 (profiling-beads/15-corpus.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv, the locked spec, REVIEW-CHECKLIST.md A-N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md. Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage (13719 tip files, 0 failures), leaks (0 leaks), dataflow (0 failures), `profiling.py static outbound/corpus`: none prints a line for this crate. Stub compile: `STUB_LOCK=<2a207464c Cargo.lock> python3 checks/stub-workspace.py <contracts> <scratch>/stubs` (30 crates, 1064 definitions, 467 impls), then `RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-corpus -p idiomatic-sh-ryo-scheduler -p idiomatic-sh-ryo-lint -p idiomatic-sh-ryo-validate -p idiomatic-sh-ryo-probe -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo --all-targets --offline` (their dependencies checked with them), before and after the fixes: 0 errors, 0 warnings. `listing-diff.py ryo_<lib> <folder>/api.txt` (the self-check path) prints nothing.

"At build": a line whose script reads the collector's output (`profiling.py outputs`, which exits 2 today: no `by-crate.json` exists before the crate is built) or a gate run (`gate-compare.py`, `price-root-split.py`, G5 `nm`). It passes here when the work order carries the command with its expected result and the points or bench it reads are on the listing and the brief. "(n)": profiling.md section 3 gives `n` for the crate and its note holds.

**Crate result: FAIL on E2.**

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS | api.txt:37, :55, :104, :112 | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in that order |
| A2 | PASS | api.txt:37-53, :55-102 | no use case (FIXES 29 Nov, pick 5); the port and the values it reaches; `CorpusPoint` is N50's point type |
| A3 | PASS | api.txt:56, sheet.md:686-701 | corpus declares the one port lint, the SDK, the command line and the probe hold (pick 5's fix) |
| A4 | PASS | stub compile | every port's trait, types and constructors build; adapters and fixtures compile |
| A5 | PASS | api.txt:112-173 | each private item under NO LONGER PUBLIC with its reason; stub compile |
| A6 | PASS | api.txt:107-108 | one factory per adapter (`ignore`, `memory`); only edges call them |
| A7 | PASS | api.txt:110, brief.md:56 | FAIL before: `impl CorpusPort for CorpusFake` (main fake.rs:43) would be in the generated listing (`--features fixtures`) but was not in api.txt; added (fixed). listing-diff.py in DONE WHEN; derive rule: shared change below |
| B1 | PASS | check-plain.py | prints nothing for the crate |
| B2 | PASS | check-plain.py | prints nothing; `CorpusFake`'s main fields (`fails: bool`, `reads: Arc<AtomicUsize>`) made private and named (moves.tsv:39, fixed) |
| B3 | PASS | check-types.py | 909 types, 0 defined twice |
| B4 | PASS | stub compile |  |
| B5 | PASS | sheet.md:555-557 | no layout word, no I/O type in a signature |
| C1 | PASS | api.txt:107-108 | root, given files, skipped directories and the kit go in once, at the factory |
| C2 | PASS | check-di.py | prints nothing |
| C3 | PASS | api.txt:57-61 | each call takes the listing, entry or path it acts on |
| C4 | PASS | api.txt:107-108 | each adapter holds its inputs and `I` (form A) |
| C5 | PASS | api.txt:56, sheet.md:697 | `Box<dyn CorpusPort>` crossed once per root and once per file (form C) |
| C6 | PASS | api.txt:107-110 | adapters pub(crate); only edges call the factories |
| C7 | PASS | tests.tsv:19, :20 | `CorpusFake` runs the contract; other crates' tests use their own few-line fakes (lint fixtures/corpus.rs) |
| D1 | PASS | tm-entries.md:137-138 | nu-hex 0.4.0 (outbound/inbound) |
| D2 | PASS | check-files.py | prints nothing; Files list names `CorpusPoint` and the test files (sheet.md:433-450, fixed) |
| D3 | PASS | sheet.md:433-450 | a port and its adapters; no domain concept, so no interface/service pair is owed |
| D4 | PASS | brief.md:15-19 | ignore adapter split under 400 lines; no catch-all name |
| D5 | PASS | check-graph.py; sheet.md:546, brief.md:33 | IMPORTS equals MAY IMPORT |
| E1 | PASS | tm-violations.md V13, V26, V41, V63, V64, V75 | each FIXED; no open row |
| E2 | FAIL | tm-entries.md:137-139 | the crate's allowlist lacks `idiomatic-sh-ryo-measure` (shared change below) |
| E3 | PASS | brief.md:52-54 | no rule hard-codes an old corpus path; `io-at-boundary` reads `**/adapters/**` |
| E4 | PASS | brief.md:52-54, tm-entries.md:646-650 | io-at-boundary existing; section 10 rules drafted |
| F1 | PASS | sheet.md:493-500 | rows 50, 51, 4, 10 each name the item that keeps them |
| F2 | PASS | sheet.md:555-557 | no cells; bytes shared by `FileBytes` (one buffer, `Clone` a handle) |
| F3 | PASS | tests.tsv:21, :22, :30 | bytes shared, memo hit allocates nothing, per-file allocations flat at N and 4N (added) |
| F4 | PASS | brief.md:41-51 | gate cells, bar-cell rule, G1 +0.2%, "none of its own" |
| G1 | PASS | tests.tsv:24, moves.tsv:42 | the core corpus bench moves into the crate, rewritten over the factories with `Kit::all_off()` (fixed: the row named no kit); benchmarks sheet:350 still writes `ignore(root, beside, skipped)` (shared change below) |
| G2 | PASS | sheet.md:529-535 | no stderr key or tracing event is the crate's; the strace stat count is the gate line (brief.md:62) |
| H1 | PASS | sheet.md:12-19 | "The files a request covers" |
| H2 | PASS | sheet.md:510-523 | rows 51 and 50's inode half land inside corpus alone; the content half is execute's by design |
| I1 | PASS | check-workorders.py | prints nothing |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS | tests.tsv:3-32, sheet.md:473-491 | main's and the tip's rows carried or restated; contract runs over both adapters and the fake |
| I4 | PASS | brief.md:56-66, :88-90 | FAIL before: brief.md:57 counted 24 test rows (now 27 by name, fixed); every command has its arguments and result |
| I5 | PASS | stub compile | 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py | 1684 quotes, 0 failures |
| J2 | PASS | check-ledger.py | 0 failures |
| J3 | PASS | summary.md:15, :60-70, :93 | FAIL before: summary FACTORIES showed `ignore`/`memory` without the kit, no `CorpusPoint`, "exactly 1 crate"; fixed |
| K1 | PASS | dataflow.dot:200-203 | factories, port and their `implements`/`calls` (n18, n19 -> n173 Instruments) as the listing |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | `idiomatic-sh-ryo-probe` 0 errors, 0 warnings |
| L1 | PASS | leaks.py | 0 leaks |
| L2 | PASS | leaks.py | 0 leaks |
| L3 | PASS | leaks.py; sheet.md:12-19 | names no relation, kind or word |
| L4 | PASS | leaks.py, check-graph.py | reads no benchmark pack |
| M1 | PASS | semantic.md:32, summary.md:73-79 | knows no relation |
| M2 | PASS | semantic.md:32, summary.md:73-79 | promise 1 fixed by SEMANTIC 29 Nov: a language or a type checker may read below the root |
| M3 | PASS | semantic.md:32, summary.md:73-79 |  |
| M4 | PASS | semantic.md:32, summary.md:73-79 |  |
| M5 | PASS | semantic.md:32, summary.md:73-79 |  |
| N1 | PASS | brief.md:88-90; brief.md:43-49 | P1-wall from the crate's profile; bar-cell rule holds wall cells |
| N2 | PASS | brief.md:88-90; brief.md:43-49 | P2-cpu from the crate's profile; bar-cell rule holds CPU cells |
| N3 | PASS | profiling.md:231 | (n) |
| N4 | PASS | profiling.md:232 | (n): start-up is sdk, cli, images |
| N5 | PASS | profiling.md:233 | (n); the warm cells held by the `corpus.stat` landing gate (brief.md:85) |
| N6 | PASS | at build: brief.md:88-90 | P6-samples |
| N7 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | every point drives the clock slot (off_cpu_ns) |
| N8 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | clock rows per point |
| N9 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | latency keys of the clock rows |
| N10 | PASS | profiling.md:238 | (n): no workers of its own |
| N11 | PASS | profiling.md:239 | (n): corpus is not on the zero-file start-up path |
| N12 | PASS | brief.md:64 | PRICE_BY_CRATE=1 command with its +0.2% result |
| N13 | PASS | at build: brief.md:88-90 | P14-inclusive; counts rows carry `calls` |
| N14 | PASS | at build: brief.md:88-90 | P15-cache-misses |
| N15 | PASS | at build: brief.md:88-90 | P16-branch-misses |
| N16 | PASS | at build: brief.md:88-90 | P17: `unsupported` on this host (O5) |
| N17 | PASS | at build: brief.md:88-90 | P18-peak-rss |
| N18 | PASS | at build: brief.md:88-90 | P19-peak-heap; G2 under the bar-cell rule |
| N19 | PASS | at build: brief.md:88-90 | P20-heap-at-peak |
| N20 | PASS | at build: brief.md:88-90 | P21-alloc-calls; G3 +0.5% in PERF TO HOLD |
| N21 | PASS | at build: brief.md:88-90 | P22-alloc-bytes |
| N22 | PASS | tests.tsv:30, :22 | FAIL before: no per-file allocation test at N and 4N on the read path (`read` is per file); `inventory_and_read_allocations_per_file_do_not_grow_with_n` added (fixed) |
| N23 | PASS | profiling.md:251 | (n): touches no cell |
| N24 | PASS | profiling.md:252 | (n): retained bytes are execute's and the store's |
| N25 | PASS | brief.md:81; at build: brief.md:88-90 | P26 faults from the crate's bench profile |
| N26 | PASS | brief.md:81; at build: brief.md:88-90 | P27 switches from the crate's bench profile |
| N27 | PASS | brief.md:81; at build: brief.md:88-90 | P28 migrations from the crate's bench profile |
| N28 | PASS | at build: brief.md:88-90 | P29-syscalls (the stat family; the crate's gate line brief.md:62) |
| N29 | PASS | at build: brief.md:88-90 | P30-io-bytes: corpus is the one crate that reads source files |
| N30 | PASS | profiling.md:258 | (n): kept-store size is the cache's |
| N31 | PASS | profiling.md:259 | (n): feeds no session counter |
| N32 | PASS | profiling.md:260 | (n): counts no node runs |
| N33 | PASS | api.txt:41-53, brief.md:72 | every counts row carries `rows_in`, `rows_out` by the kit's `leave` |
| N34 | PASS | brief.md:73, tests.tsv:31 | FAIL before: the POINTS line named no outcome; the locked spec's (read/missing/unreadable/unstable/too_large, found/missing, file/directory/nothing) added (fixed) |
| N35 | PASS | brief.md:81 | each bench at N and 4N with the three growth measures |
| N36 | PASS | brief.md:81, tests.tsv:24, moves.tsv:42 | FAIL before: `inventory_and_read` alone; benches for `stat`, `observe_entry`, `observed` added (fixed); no use case, so the port's calls are the crate's surface |
| N37 | PASS | profiling.md:265 | (n): compiles no rules |
| N38 | PASS | at build: brief.md:88-90 | P39-binary-bytes (build profile) |
| N39 | PASS | at build: brief.md:88-90 | P40-compile-s (build profile) |
| N40 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the clock slot at every point |
| N41 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the allocations slot at every point |
| N42 | PASS | tests.tsv:32 | `<crate>_enters_every_point` over `RecordingKit`; profiling.py static clean |
| N43 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the trace slot at every point |
| N44 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the instructions slot at every point |
| N45 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the samples slot at every point |
| N46 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the heap slot at every point |
| N47 | PASS | api.txt:41-53, brief.md:72; at build: brief.md:88-90 | `enter`/`leave` drive the hardware slot at every point |
| N48 | PASS | brief.md:71 | (n) for run counters; product composes `ryo_scheduler::GateKit` |
| N49 | PASS | api.txt:107-108, brief.md:71 | both factories take `I: Instruments`, generic |
| N50 | PASS | api.txt:41-53 | point enum in `types` with `From<..> for PointName`; profiling.py static clean |
| N51 | PASS | brief.md:74-78, sheet.md:713-717 | no point in a per-cell, per-row, per-element or per-token loop; each such place named |
| N52 | PASS | brief.md:79, profiling-beads/15-corpus.md:27-28 | corpus itself swappable; the walker private per the locked spec (one implementation, no lever) |
| N53 | PASS | brief.md:85-86, profiling.py static | no profile_tools, real tool or local clock; profiling.py static clean |
| N54 | PASS | brief.md:71 | the edge hands `GateKit`; no METER line on a gate image |
| N55 | PASS | brief.md:82-85 | `read`, `stat`, `observe_entry` (per step) each with the gate line |
| N56 | PASS | brief.md:70-90 | PROFILE item with every label and DONE WHEN results; profiling.py static, check-workorders clean |
| N57 | PASS | sheet.md:546, brief.md:33, :85 | IMPORTS and MAY IMPORT name measure |
| N58 | PASS | api.txt:37-111 | no withdrawn profiling item on the listing; profiling.py static clean |
| N59 | PASS | at build: brief.md:88-90 | `profiling.py outputs --crate ryo_corpus` prints no MISSING line |

## Fixes made (tagged `[changed: RECHECK 29 Nov: <line id>: ..]` in the files)

- A7, A4: api.txt:110 lists `impl CorpusPort for CorpusFake` (main fake.rs:43; the generated listing is built with `--features fixtures`); api.txt:27 a RECHECK COUNT line (66 public lines: 13, 47, 6).
- A7, B2: moves.tsv:39: the restored fake keeps its fields private, each a named type (`fails: bool` -> `listing: FakeListing { Lists, Fails }`, `reads` a private counter newtype); owner: no fixture exemption.
- N34: brief.md:73 OUTCOMES line, the locked spec's outcomes at `corpus.read`, `corpus.stat`, `corpus.observe_entry`.
- N36, G1: brief.md:81 BENCH names `inventory_and_read`, `stat`, `observe_entry`, `observed` through the public factories with `Kit::all_off()`; moves.tsv:42 and tests.tsv:24 say the same.
- N22: tests.tsv:30 `inventory_and_read_allocations_per_file_do_not_grow_with_n` (CountingAllocator, N and 4N files).
- N34, N42: tests.tsv:31 `a_listed_inventory_enters_no_walk_point` (the locked spec's Done when).
- I4: brief.md:11, :30, :35, :57 recounted (59 moves, 66 public lines, 30 test rows, 27 in-crate tests by name).
- J3: summary.md FACTORIES with the kit, `CorpusPoint`, `impl CorpusPort for CorpusFake`; enforcement row "exactly 2 crates"; counts; "public factories" for "public `new`".
- D2, D5: sheet.md Files list names `CorpusPoint`, tests/points.rs, tests/allocation.rs; section 9's import prose names measure.

## Shared-file changes needed (not edited here)

- tm-entries.md, the `internal-package-allowlist` entry of crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml (line 139): `allowed-packages` gains `"idiomatic-sh-ryo-measure"` (now ["idiomatic-sh-ryo-language"]). `idiomatic-sh-ryo-measure` is in section 1's `internal-packages` (tm-entries.md:12) and the crate depends on it (sheet IMPORTS, brief MAY IMPORT), so the allowlist refuses the manifest as written (E2; the same holds for every engine crate's allowlist)
- benchmarks/sheet.md:349-350 (G1): the core `scheduler` and `corpus` benches now build against factories that take the kit: write `rayon(WorkerCount, I)`, `rayon_over(P, I)`, `sequential(I)` and `ignore(root, beside, skipped, I)`, `memory(files, inventory, I)` (each bench passes `ryo_measure::Kit::all_off()`) in the "after" column
- checks/listing-diff.py (A7, every crate): one rule for derived impls. With the DONE WHEN's text input (`cargo public-api -sss`) derived impls are dropped from the built side; with rustdoc JSON (which the line says may stand in) they are kept. So a listing that writes its derives (scheduler) fails the text path and one that omits them (corpus, lint, validate) fails the JSON path. Change: in `built_keys_json`'s `impl()`, skip an impl whose item `attrs` holds `#[automatically_derived]`, and on the listing side skip `impl` lines of a derivable std trait (`Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash`) unless tagged hand-written; or the reverse (keep both) and every listing writes its derives. Either way, one sentence in REVIEW-CHECKLIST.md A7 saying which

## Not checked

- Nothing compiled or run beyond the scripts and the stub type-check; the collector's outputs and the gate lines exist only after the build.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:141 (allowlist gains `idiomatic-sh-ryo-measure`) |
