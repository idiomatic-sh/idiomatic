# RECHECK 29 Nov: inbound/validate

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Beads: ryo-fmx3.1.13.23.4.166.19 (profiling-beads/19-validate.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv, the locked spec, REVIEW-CHECKLIST.md A-N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md. Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage (13719 tip files, 0 failures), leaks (0 leaks), dataflow (0 failures), `profiling.py static inbound/validate`: none prints a line for this crate. Stub compile: `STUB_LOCK=<2a207464c Cargo.lock> python3 checks/stub-workspace.py <contracts> <scratch>/stubs` (30 crates, 1064 definitions, 467 impls), then `RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-corpus -p idiomatic-sh-ryo-scheduler -p idiomatic-sh-ryo-lint -p idiomatic-sh-ryo-validate -p idiomatic-sh-ryo-probe -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo --all-targets --offline` (their dependencies checked with them), before and after the fixes: 0 errors, 0 warnings. `listing-diff.py ryo_<lib> <folder>/api.txt` (the self-check path) prints nothing.

"At build": a line whose script reads the collector's output (`profiling.py outputs`, which exits 2 today: no `by-crate.json` exists before the crate is built) or a gate run (`gate-compare.py`, `price-root-split.py`, G5 `nm`). It passes here when the work order carries the command with its expected result and the points or bench it reads are on the listing and the brief. "(n)": profiling.md section 3 gives `n` for the crate and its note holds.

**Crate result: FAIL on E2.**

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS | api.txt:39, :66, :73, :82 | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in that order |
| A2 | PASS | api.txt:40-64 | one use case, its request, report and error words, `ValidatePoint` |
| A3 | PASS | api.txt:67-71 | `CheckPort`, `JudgePort` declared by validate, their one user |
| A4 | PASS | stub compile | every port's trait, types and constructors build; adapters and fixtures compile |
| A5 | PASS | api.txt:82-99 | each private item under NO LONGER PUBLIC with its reason; stub compile |
| A6 | PASS | api.txt:79-80 | one factory per adapter (ryoql, plan) |
| A7 | PASS | brief.md:21, api.txt:17-23 | listing-diff.py in DONE WHEN; FAIL before on the count: the COUNT header said 11 items, 23 lines (the locked spec asks it restated); 12 items, 35 lines (fixed); derive rule: shared change below |
| B1 | PASS | check-plain.py | prints nothing for the crate |
| B2 | PASS | check-plain.py | prints nothing for the crate |
| B3 | PASS | check-types.py | 909 types, 0 defined twice |
| B4 | PASS | stub compile |  |
| B5 | PASS | sheet.md:342 |  |
| C1 | PASS | api.txt:75, :78 | three ports and the kit in `ValidatePorts`, at `new` |
| C2 | PASS | check-di.py | prints nothing |
| C3 | PASS | api.txt:41 | `validate(request)` |
| C4 | PASS | api.txt:74-78 | one type parameter (the kit); the three ports are form C |
| C5 | PASS | api.txt:78, summary.md:63-65 | `Arc<dyn ..Port>` crossed once per query |
| C6 | PASS | api.txt:74-80 | names only traits; adapters pub(crate) |
| C7 | PASS | tests.tsv:3-13 | use_case_test over the check and judge fakes; fakes run the contracts |
| D1 | PASS | tm-entries.md:162-163 | nu-hex 0.4.0 (outbound/inbound) |
| D2 | PASS | check-files.py | prints nothing |
| D3 | PASS | sheet.md:251-271 | the use case and two ports with adapters; no domain concept |
| D4 | PASS | sheet.md:251-271 |  |
| D5 | PASS | check-graph.py; sheet.md:336, brief.md:16 | IMPORTS equals MAY IMPORT |
| E1 | PASS | tm-violations.md V25, V51 | each FIXED; no open row |
| E2 | FAIL | tm-entries.md:162-164 | the crate's allowlist lacks `idiomatic-sh-ryo-measure` (shared change below) |
| E3 | PASS | brief.md:19 |  |
| E4 | PASS | tm-entries.md:646-650 | section 10 rules drafted |
| F1 | PASS | sheet.md:298-316, brief.md:18 | no perf-gains row names validate |
| F2 | PASS | sheet.md:342 | no cell crosses |
| F3 | PASS | brief.md:17 | no table type crosses (sheet 9): (n) |
| F4 | PASS | brief.md:18 | bar-cell rule, G1, G3, Asymptote ratchet, "EXPECTED IMPROVEMENTS: none" |
| G1 | PASS | brief.md:18, sheet.md:317-334 | `performance query/validate` run by the command line's bench; oracle tests restated |
| G2 | PASS | sheet.md:317-334 | no stderr key or tracing event is the crate's |
| H1 | PASS | sheet.md:15, api.txt:6 | "the verdict on one RyoQL query" |
| H2 | PASS | sheet.md:298-316 | no lever of its own (L5, L6 are plan's and ryoql's) |
| I1 | PASS | check-workorders.py | prints nothing |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS | tests.tsv:3-19, brief.md:17 | main's rows restated, port contracts, oracle owned by benchmarks and the SDK |
| I4 | PASS | brief.md:21-28, :41-43 | FAIL before: :22 named 9 tests (10 with `validate_enters_every_point`, fixed); every command has its arguments and result |
| I5 | PASS | stub compile | 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py | 1684 quotes, 0 failures |
| J2 | PASS | check-ledger.py | 0 failures |
| J3 | PASS | summary.md:51-66, :83 | FAIL before: summary showed `ValidateUseCaseImpl` with "no type parameter", `ValidatePorts` without `instruments`, "exactly 5 crates"; fixed |
| K1 | PASS | dataflow.dot:40-48 | use case, ports, factories; n346 -> n173 (the kit), n343, n344, n76 |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | `idiomatic-sh-ryo-probe` 0 errors, 0 warnings |
| L1 | PASS | leaks.py | 0 leaks |
| L2 | PASS | leaks.py | 0 leaks |
| L3 | PASS | leaks.py; sheet.md:196-222 | checks against the catalog and the host's declarations |
| L4 | PASS | leaks.py, check-graph.py | reads no benchmark pack |
| M1 | PASS | semantic.md:35 |  |
| M2 | PASS | semantic.md:35 |  |
| M3 | PASS | semantic.md:35 |  |
| M4 | PASS | semantic.md:35 |  |
| M5 | PASS | semantic.md:35 |  |
| N1 | PASS | brief.md:41-43; brief.md:18 | P1-wall from the crate's profile (not a lint-path crate: P13 `·4`) |
| N2 | PASS | brief.md:41-43; brief.md:18 | P2-cpu from the crate's profile (not a lint-path crate) |
| N3 | PASS | profiling.md:231 | (n) |
| N4 | PASS | profiling.md:232 | (n): start-up is sdk, cli, images |
| N5 | PASS | profiling.md:233 | (n) |
| N6 | PASS | at build: brief.md:41-43 | P6-samples |
| N7 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | every point drives the clock slot (off_cpu_ns) |
| N8 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | clock rows per point |
| N9 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | latency keys of the clock rows |
| N10 | PASS | profiling.md:238 | (n): no workers of its own |
| N11 | PASS | profiling.md:239 | (n): validate is not on the zero-file start-up path |
| N12 | PASS | brief.md:28 | FAIL before: item 5's G1 cell had no command; the PRICE_BY_CRATE=1 line added with its result (fixed) |
| N13 | PASS | at build: brief.md:41-43 | P14-inclusive; counts rows carry `calls` |
| N14 | PASS | at build: brief.md:41-43 | P15-cache-misses |
| N15 | PASS | at build: brief.md:41-43 | P16-branch-misses |
| N16 | PASS | at build: brief.md:41-43 | P17: `unsupported` on this host (O5) |
| N17 | PASS | at build: brief.md:41-43 | P18-peak-rss |
| N18 | PASS | at build: brief.md:41-43 | P19-peak-heap; G2 under the bar-cell rule |
| N19 | PASS | at build: brief.md:41-43 | P20-heap-at-peak |
| N20 | PASS | at build: brief.md:41-43 | P21-alloc-calls; G3 +0.5% in PERF TO HOLD |
| N21 | PASS | at build: brief.md:41-43 | P22-alloc-bytes |
| N22 | PASS | profiling.md:250 | (n): once per query, not on the per-file path |
| N23 | PASS | profiling.md:251 | (n): touches no cell |
| N24 | PASS | profiling.md:252 | (n): retained bytes are execute's and the store's |
| N25 | PASS | brief.md:39; at build: brief.md:41-43 | P26 faults from the crate's bench profile |
| N26 | PASS | brief.md:39; at build: brief.md:41-43 | P27 switches from the crate's bench profile |
| N27 | PASS | brief.md:39; at build: brief.md:41-43 | P28 migrations from the crate's bench profile |
| N28 | PASS | at build: brief.md:41-43 | P29-syscalls by kind |
| N29 | PASS | at build: brief.md:41-43 | P30-io-bytes |
| N30 | PASS | profiling.md:258 | (n): kept-store size is the cache's |
| N31 | PASS | profiling.md:259 | (n): feeds no session counter |
| N32 | PASS | profiling.md:260 | (n): counts no node runs |
| N33 | PASS | api.txt:53-64, brief.md:32 | every counts row carries `rows_in`, `rows_out` by the kit's `leave` |
| N34 | PASS | brief.md:33 | FAIL before: no outcome; `valid`, `refused`, `uncompilable`, `unknown_kind` at `validate.validate` added (fixed) |
| N35 | PASS | brief.md:39 | each bench at N and 4N with the three growth measures |
| N36 | PASS | brief.md:39, moves.tsv:42-43, tests.tsv:19 | FAIL before: no `[[bench]]`, no bench file and no bench row in the work order; added (fixed) |
| N37 | PASS | profiling.md:265 | (n): compiles no rules |
| N38 | PASS | at build: brief.md:41-43 | P39-binary-bytes (build profile) |
| N39 | PASS | at build: brief.md:41-43 | P40-compile-s (build profile) |
| N40 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the clock slot at every point |
| N41 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the allocations slot at every point |
| N42 | PASS | tests.tsv:18 | `<crate>_enters_every_point` over `RecordingKit`; profiling.py static clean |
| N43 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the trace slot at every point |
| N44 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the instructions slot at every point |
| N45 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the samples slot at every point |
| N46 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the heap slot at every point |
| N47 | PASS | api.txt:53-64, brief.md:32; at build: brief.md:41-43 | `enter`/`leave` drive the hardware slot at every point |
| N48 | PASS | brief.md:31 | (n) for run counters; product composes `ryo_scheduler::GateKit` |
| N49 | PASS | api.txt:75, brief.md:31, :36 | FAIL before: `ryoql(C)` and `plan(L)` took no kit and were not named under NOT MEASURED AT A POINT; named (pass-throughs measured at check, locate, judge; fixed) |
| N50 | PASS | api.txt:53-64 | point enum in `types` with `From<..> for PointName`; profiling.py static clean |
| N51 | PASS | brief.md:34-36, sheet.md:433-435 | no point in a per-cell, per-row, per-element or per-token loop; each such place named |
| N52 | PASS | brief.md:37, profiling-beads/19-validate.md:20-22 | swappable parts as the locked spec |
| N53 | PASS | brief.md:38-39 | no profile_tools, real tool or local clock; profiling.py static clean |
| N54 | PASS | brief.md:31 | the edge hands `GateKit`; no METER line on a gate image |
| N55 | PASS | brief.md:40 | no per-step point ("LANDING GATE: none") |
| N56 | PASS | brief.md:29-43 | PROFILE item with every label and DONE WHEN results; profiling.py static, check-workorders clean |
| N57 | PASS | sheet.md:336, brief.md:16, :38 | IMPORTS and MAY IMPORT name measure |
| N58 | PASS | api.txt:39-81 | no withdrawn profiling item on the listing; profiling.py static clean |
| N59 | PASS | at build: brief.md:41-43 | `profiling.py outputs --crate ryo_validate` prints no MISSING line |

## Fixes made (tagged `[changed: RECHECK 29 Nov: <line id>: ..]` in the files)

- A7, J3: api.txt:21-22 COUNT restated as the locked spec asks (12 items; 35 lines: 23, 5, 7).
- N49: brief.md:36 names `ryoql(C)`, `plan(L)` (pass-throughs, measured at check, locate, judge).
- N34: brief.md:33 OUTCOMES (`valid`, `refused`, `uncompilable`, `unknown_kind`).
- N12, I4: brief.md:28 the PRICE_BY_CRATE=1 line for item 5's G1 cell.
- N36: moves.tsv:3 `[[bench]] performance` and divan; moves.tsv:42-43 the bench files; tests.tsv:19 the bench row (`validate/validate`).
- I4: brief.md:7, :15, :17, :22 recounted (41 moves; 35 public lines; 17 test rows; 10 tests by name with `validate_enters_every_point`).
- J3: summary.md `ValidateUseCaseImpl<I>`, `ValidatePorts<I>` with `instruments`, `ValidatePoint`; "exactly 6 crates".

## Shared-file changes needed (not edited here)

- tm-entries.md, the `internal-package-allowlist` entry of crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml (line 164): `allowed-packages` gains `"idiomatic-sh-ryo-measure"` (now relations, operators, ryoql, plan, language). `idiomatic-sh-ryo-measure` is in section 1's `internal-packages` (tm-entries.md:12) and the crate depends on it (sheet IMPORTS, brief MAY IMPORT), so the allowlist refuses the manifest as written (E2; the same holds for every engine crate's allowlist)
- checks/listing-diff.py (A7, every crate): one rule for derived impls. With the DONE WHEN's text input (`cargo public-api -sss`) derived impls are dropped from the built side; with rustdoc JSON (which the line says may stand in) they are kept. So a listing that writes its derives (scheduler) fails the text path and one that omits them (corpus, lint, validate) fails the JSON path. Change: in `built_keys_json`'s `impl()`, skip an impl whose item `attrs` holds `#[automatically_derived]`, and on the listing side skip `impl` lines of a derivable std trait (`Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash`) unless tagged hand-written; or the reverse (keep both) and every listing writes its derives. Either way, one sentence in REVIEW-CHECKLIST.md A7 saying which

## Not checked

- Nothing compiled or run beyond the scripts and the stub type-check.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:166 (allowlist gains `idiomatic-sh-ryo-measure`) |
