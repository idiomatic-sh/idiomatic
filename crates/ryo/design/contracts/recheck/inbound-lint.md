# RECHECK 29 Nov: inbound/lint

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Beads: ryo-fmx3.1.13.23.4.166.18 (profiling-beads/18-lint.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv, the locked spec, REVIEW-CHECKLIST.md A-N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md. Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage (13719 tip files, 0 failures), leaks (0 leaks), dataflow (0 failures), `profiling.py static inbound/lint`: none prints a line for this crate. Stub compile: `STUB_LOCK=<2a207464c Cargo.lock> python3 checks/stub-workspace.py <contracts> <scratch>/stubs` (30 crates, 1064 definitions, 467 impls), then `RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-corpus -p idiomatic-sh-ryo-scheduler -p idiomatic-sh-ryo-lint -p idiomatic-sh-ryo-validate -p idiomatic-sh-ryo-probe -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo --all-targets --offline` (their dependencies checked with them), before and after the fixes: 0 errors, 0 warnings. `listing-diff.py ryo_<lib> <folder>/api.txt` (the self-check path) prints nothing.

"At build": a line whose script reads the collector's output (`profiling.py outputs`, which exits 2 today: no `by-crate.json` exists before the crate is built) or a gate run (`gate-compare.py`, `price-root-split.py`, G5 `nm`). It passes here when the work order carries the command with its expected result and the points or bench it reads are on the listing and the brief. "(n)": profiling.md section 3 gives `n` for the crate and its note holds.

**Crate result: FAIL on E1, E2.**

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS | api.txt:46, :178, :205, :271 | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in that order |
| A2 | PASS | api.txt:47-176 | two use cases (`lint`, `rows`), the request, report and error words they reach, `LintPoint`; `print_measurement` (api.txt:227) stays as build 139's `CHECK_SESSION live` printer the SDK calls (benchmarks decision 8) |
| A3 | PASS | api.txt:178-203 | `MemoryPort`, `RefusalPort`, `LoadPort`, `PathGlobsPort` declared by lint, their one user |
| A4 | PASS | stub compile | every port's trait, types and constructors build; adapters and fixtures compile |
| A5 | PASS | api.txt:271-329 | each private item under NO LONGER PUBLIC with its reason; stub compile |
| A6 | PASS | api.txt:206, :222-223 | one factory per adapter (sysinfo, programs, globset); only edges call them |
| A7 | PASS | brief.md:40 | listing-diff.py in DONE WHEN; derive rule: shared change below |
| B1 | PASS | check-plain.py | prints nothing for the crate |
| B2 | PASS | check-plain.py | prints nothing for the crate |
| B3 | PASS | check-types.py | 909 types, 0 defined twice |
| B4 | PASS | stub compile |  |
| B5 | PASS | sheet.md:641, inbound/lint/sheet.md RECONCILE (DECIDED 17.9) | `RunReport.columns`/`rows` are `query run`'s printed table, named by the owner's accepted pick 17.9 |
| C1 | PASS | api.txt:207-219, :269 | every collaborator and the kit in `LintPorts`/`RowsPorts`, given to `new` once |
| C2 | PASS | check-di.py | prints nothing |
| C3 | PASS | api.txt:48, :50 | `lint(requests)`, `rows(request)` |
| C4 | PASS | api.txt:212-216, :269 | more than three collaborators and other crates' services: one environment `LintEnv` (form B) with `Instruments` |
| C5 | PASS | sheet.md:474-480, :514-538 | `Arc<dyn ..Port>` only where crossed once per call, request or job; scan, receive, cross-file, spread generic |
| C6 | PASS | api.txt:207-219 | lint names traits only; the edges name the marker type and concrete parts |
| C7 | PASS | tests.tsv:3-120, :210 | use-case tests run over fixtures of every port (recording fakes of corpus, cache, the language) |
| D1 | PASS | tm-entries.md:153-155 | nu-hex 0.4.0 (outbound/inbound) |
| D2 | PASS | check-files.py | prints nothing |
| D3 | PASS | sheet.md:486-512 | admit, route, decode each `interface.rs` + `service.rs`; no I/O in domain |
| D4 | PASS | brief.md:15 | each service.rs at most 400 lines |
| D5 | PASS | check-graph.py; sheet.md:628, brief.md:26 | IMPORTS equals MAY IMPORT |
| E1 | FAIL | tm-violations.md V50 | the row still reads "FIXED in part .. scan, receive, cross-file, stores: DECISION: inbound/lint 7", but decision 7 is settled by DI 28 Nov (PATTERN.md section 7; brief.md:76; api.txt:212-216): shared change below |
| E2 | FAIL | tm-entries.md:153-155 | the crate's allowlist lacks `idiomatic-sh-ryo-measure` (shared change below) |
| E3 | PASS | brief.md:38 | lint-allocation-test re-pointed at crates/inbound/idiomatic-sh-ryo-lint/tests/allocation.rs |
| E4 | PASS | brief.md:38, tm-entries.md:646-650 | pipeline spec, allocation entry, section 10 rules drafted |
| F1 | PASS | sheet.md:588-614, brief.md:28-29 | rows 6, 10, 17 (and those it keeps working) each name the item that keeps them |
| F2 | PASS | sheet.md:325-338 | answers decoded in place from the store's packed rows (M1, M2): one cursor per column, `at` per cell |
| F3 | PASS | tests.tsv:117-118, :178-179 | allocation bound and NOCOPY crossing counters |
| F4 | PASS | brief.md:28-37 | gate cells, bar-cell rule, G1, every improvement gate-outcome.md assigns with figure and cell |
| G1 | PASS | sheet.md:615-626 | the linter benchmarks reach lint through the SDK's `Linter`, unchanged; lint's own bench added (N36) |
| G2 | PASS | api.txt:227, sheet.md:337, tests.tsv:177 | `CHECK_SESSION live` keys and the `ryo::node_counters` event kept |
| H1 | PASS | sheet.md:23-31, api.txt:10 | one run of rule requests, answered per request or as one table |
| H2 | PASS | sheet.md:588-614 | levers carried inside lint (load once, keep, route); row 13 is a later iteration (M8) |
| I1 | PASS | check-workorders.py | prints nothing |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS | tests.tsv:3-212, brief.md:27 | main's 94 case rows, the tip's entry/session tests, port contracts |
| I4 | PASS | brief.md:40-48, :67-71 | FAIL before: :41 counted 160 tests (159 by name after the bench row, fixed); every command has its arguments and result |
| I5 | PASS | stub compile | 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py | 1684 quotes, 0 failures |
| J2 | PASS | check-ledger.py | 0 failures |
| J3 | PASS | summary.md:23-95, :127 | FAIL before: summary showed `lint -> LintRound`, `LintPorts` with `screens` and without `refusal`/`spread`/`instruments`, `LintEnv` without `Spread`/`Instruments`, `screens::factory::screen`, "exactly 15 crates"; fixed |
| K1 | PASS | dataflow.dot:22-38 | use cases, ports, `LintEnv` (n130 -> n173 Instruments), factories, `implements` and `calls` as the listing |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | `idiomatic-sh-ryo-probe` 0 errors, 0 warnings |
| L1 | PASS | leaks.py | 0 leaks |
| L2 | PASS | leaks.py | 0 leaks |
| L3 | PASS | leaks.py; api.txt:74, sheet.md:539-543 | host relations declared by the host, never named by lint |
| L4 | PASS | leaks.py, check-graph.py | reads no benchmark pack |
| M1 | PASS | semantic.md:34, semantic.md:43-76 |  |
| M2 | PASS | semantic.md:34, semantic.md:43-76 |  |
| M3 | PASS | semantic.md:34, semantic.md:43-76 |  |
| M4 | PASS | semantic.md:34, semantic.md:43-76 | promise 4 fixed by SEMANTIC 29 Nov: a pre-pass over `LintEnv::Scan` fits |
| M5 | PASS | semantic.md:34, semantic.md:43-76 |  |
| N1 | PASS | brief.md:67-71; brief.md:30-31 | P1-wall from the crate's profile; bar-cell rule holds wall cells |
| N2 | PASS | brief.md:67-71; brief.md:30-31 | P2-cpu from the crate's profile; bar-cell rule holds CPU cells |
| N3 | PASS | brief.md:61 | P3 `prep`, `admission`, `assembly` owned, through RunCounters (O8) |
| N4 | PASS | profiling.md:232 | (n): start-up is sdk, cli, images |
| N5 | PASS | brief.md:61, :48 | P5 owned; Django warm and one-edit DONE WHEN line |
| N6 | PASS | at build: brief.md:67-71 | P6-samples |
| N7 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | every point drives the clock slot (off_cpu_ns) |
| N8 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | clock rows per point |
| N9 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | latency keys of the clock rows |
| N10 | PASS | profiling.md:238 | (n) for N10 (scheduler's); lint's P11 `worker_cpu` is printed through `Spread.child_cpu` (N31) |
| N11 | PASS | profiling.md:239 | P12 W: applicable; at build: brief.md:68 |
| N12 | PASS | brief.md:71 | PRICE_BY_CRATE=1 command with its +0.2% result |
| N13 | PASS | at build: brief.md:67-71 | P14-inclusive; counts rows carry `calls` |
| N14 | PASS | at build: brief.md:67-71 | P15-cache-misses |
| N15 | PASS | at build: brief.md:67-71 | P16-branch-misses |
| N16 | PASS | at build: brief.md:67-71 | P17: `unsupported` on this host (O5) |
| N17 | PASS | at build: brief.md:67-71 | P18-peak-rss |
| N18 | PASS | at build: brief.md:67-71 | P19-peak-heap; G2 under the bar-cell rule |
| N19 | PASS | at build: brief.md:67-71 | P20-heap-at-peak |
| N20 | PASS | at build: brief.md:67-71 | P21-alloc-calls; G3 +0.5% in PERF TO HOLD |
| N21 | PASS | at build: brief.md:67-71 | P22-alloc-bytes |
| N22 | PASS | tests.tsv:117-118, :178 | allocations bounded by workers and rules, independent of cell count |
| N23 | PASS | tests.tsv:179 | `findings_decode_with_no_owned_cell_copy`: owned_cell 0, reads in place |
| N24 | PASS | profiling.md:252 | (n): retained bytes are execute's and the store's |
| N25 | PASS | brief.md:62; at build: brief.md:67-71 | P26 faults from the crate's bench profile |
| N26 | PASS | brief.md:62; at build: brief.md:67-71 | P27 switches from the crate's bench profile |
| N27 | PASS | brief.md:62; at build: brief.md:67-71 | P28 migrations from the crate's bench profile |
| N28 | PASS | at build: brief.md:67-71 | P29-syscalls by kind |
| N29 | PASS | at build: brief.md:67-71 | P30-io-bytes |
| N30 | PASS | profiling.md:258 | (n): kept-store size is the cache's |
| N31 | PASS | api.txt:227, brief.md:61 | every `CHECK_SESSION live` key lint feeds still printed by `print_measurement` |
| N32 | PASS | sheet.md:337, tests.tsv:177, brief.md:61 | `ryo::node_counters` `run` with `runs`, `nodes` |
| N33 | PASS | api.txt:154-176, brief.md:52 | every counts row carries `rows_in`, `rows_out` by the kit's `leave` |
| N34 | PASS | brief.md:53 | FAIL before: no outcome on the POINTS line; `refused` at admit/load, `found`/`missing` at kept added (fixed) |
| N35 | PASS | brief.md:62 | each bench at N and 4N with the three growth measures |
| N36 | PASS | brief.md:62, moves.tsv:244-245, tests.tsv:212 | FAIL before: no `[[bench]]`, no bench file and no bench row in the work order; added for both use cases (fixed) |
| N37 | PASS | profiling.md:265 | (n): compiles no rules |
| N38 | PASS | at build: brief.md:67-71 | P39-binary-bytes (build profile) |
| N39 | PASS | at build: brief.md:67-71 | P40-compile-s (build profile) |
| N40 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the clock slot at every point |
| N41 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the allocations slot at every point |
| N42 | PASS | tests.tsv:210-211 | `<crate>_enters_every_point` over `RecordingKit`; profiling.py static clean |
| N43 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the trace slot at every point |
| N44 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the instructions slot at every point |
| N45 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the samples slot at every point |
| N46 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the heap slot at every point |
| N47 | PASS | api.txt:154-176, brief.md:52; at build: brief.md:67-71 | `enter`/`leave` drive the hardware slot at every point |
| N48 | PASS | api.txt:269, brief.md:51, :61, sheet.md:851 | FAIL before: the listing's tag said the product's marker type names `AllOff` (RunCounters Off: `CHECK_SESSION` phase keys would print zeros); now `GateKit` (fixed) |
| N49 | PASS | api.txt:209, :219, :269, brief.md:51, :58 | FAIL before: the adapter factories `programs`, `globset`, `sysinfo` took no kit and were not named under NOT MEASURED AT A POINT; named with their measuring points (fixed) |
| N50 | PASS | api.txt:154-176 | point enum in `types` with `From<..> for PointName`; profiling.py static clean |
| N51 | PASS | brief.md:54-59, sheet.md:840-845 | no point in a per-cell, per-row, per-element or per-token loop; each such place named |
| N52 | PASS | brief.md:60, profiling-beads/18-lint.md:29-56 | swappable parts as the locked spec |
| N53 | PASS | brief.md:63-65 | no profile_tools, real tool or local clock; profiling.py static clean |
| N54 | PASS | api.txt:269, brief.md:51, tests.tsv:211 | `GateKit` in product and gate; `lint_with_all_off_answers_as_before` (the locked spec's Done when) added |
| N55 | PASS | brief.md:63-64 | `lint.lint.read` (per step) with the gate line |
| N56 | PASS | brief.md:50-71 | PROFILE item with every label and DONE WHEN results; profiling.py static, check-workorders clean |
| N57 | PASS | sheet.md:628, brief.md:26, :65 | IMPORTS and MAY IMPORT name measure |
| N58 | PASS | api.txt:46-270, brief.md:4 | none on the listing; brief.md:4's `profile: E::Profile` tagged superseded (fixed) |
| N59 | PASS | at build: brief.md:67-71 | `profiling.py outputs --crate ryo_lint` prints no MISSING line |

## Fixes made (tagged `[changed: RECHECK 29 Nov: <line id>: ..]` in the files)

- N48, N54: api.txt:269 (`LintEnv::Instruments`): the product and gate marker type names `ryo_scheduler::GateKit` (O8), not `AllOff`; api.txt:216 the edge's `SpreadUseCaseImpl::new(.., instruments.clone())`; api.txt:26 a RECHECK COUNT line (176: 128, 25, 23).
- N49: brief.md:58 names the adapter factories without the kit (`programs`, `globset`, `sysinfo`) with the lint points that measure them.
- N34: brief.md:53 OUTCOMES (`refused` at admit and load, `found`/`missing` at kept).
- N36: moves.tsv:3 `[[bench]] performance` and divan; moves.tsv:244-245 the bench files; tests.tsv:212 the bench row (`lint/lint`, `rows/rows`).
- N54: tests.tsv:211 `lint_with_all_off_answers_as_before` (the locked spec's Done when).
- N58: brief.md:4 and sheet.md RECONCILE: `profile: E::Profile` tagged superseded (O2).
- I4: brief.md:13, :25, :26, :27, :41 recounted (243 moves; 176 public lines; 16 crates; 210 test rows, 160 in-crate, 159 tests by name).
- J3: summary.md `lint` answers `Vec<Result<..>>`; `LintEnv`/`LintPorts` as api.txt (Spread, Instruments, refusal; no screens); `screens::factory::screen` gone; `LintPoint`; "exactly 16 crates".

## Shared-file changes needed (not edited here)

- tm-entries.md, the `internal-package-allowlist` entry of crates/inbound/idiomatic-sh-ryo-lint/Cargo.toml (line 155): `allowed-packages` gains `"idiomatic-sh-ryo-measure"` (now the 15 crates of brief item 3). `idiomatic-sh-ryo-measure` is in section 1's `internal-packages` (tm-entries.md:12) and the crate depends on it (sheet IMPORTS, brief MAY IMPORT), so the allowlist refuses the manifest as written (E2; the same holds for every engine crate's allowlist)
- tm-violations.md V50 (E1): status `FIXED: lint api.txt: `LintUseCaseImpl<E: LintEnv>` (form B: `Scan`, `Receive`, `CrossFile`, `Spread`, `Instruments`), every other collaborator `Arc<dyn ..Port>`; decision 7 settled by DI 28 Nov (PATTERN.md section 7)` in place of "FIXED in part .. DECISION: inbound/lint 7"
- profiling-beads/18-lint.md (the locked spec), "Composition (the edge)": `type ActiveInstruments = ryo_measure::AllOff` for product and gate is superseded by O8 (`ryo_scheduler::GateKit`); its UNRESOLVED note under "Not checked" is answered by O8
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
| E1 | PASS | tm-violations.md:130 (V50 FIXED: `LintUseCaseImpl<E: LintEnv>`, decision 7 settled by DI 28 Nov) |
| E2 | PASS | tm-entries.md:157 (allowlist gains `idiomatic-sh-ryo-measure`) |
