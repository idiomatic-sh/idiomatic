# Re-check 29 Nov: edges/cli (bead ryo-fmx3.1.13.23.4.166.21; epic ryo-fmx3.1.13.23.4)

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Judged fresh against REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md (with its settlements), profiling-beads/BRIEF.md and
the locked spec profiling-beads/21-cli.md. Scripts were run from the contracts folder on 29 Nov: check-plain, check-types,
check-files, check-graph, check-workorders, check-di, check-quotes, check-ledger, coverage, leaks, dataflow, decisions,
tests-coverage and `profiling.py static edges/cli`. After the fixes, none printed anything for the crate. The stub compile is the
one in recheck/edges-sdk.md: `idiomatic-sh-ryo` checked with `-D warnings`, 0 errors, 0 warnings.
The `profiling.py outputs` and `gate-compare.py` lines can only run once the crate is built, because no `by-crate.json`
exists before then. Each is judged on the work order: PASS when the brief's DONE WHEN runs the command with its stated
result.

The point lines (N7-N9, N33, N40-N47, N50) are judged against settlement 6, as the sheet reads it (sheet.md:687): "The cli
composes `ryo_scheduler::GateKit` and has no `metered` feature". No real kit can reach the command line, so it has no
point of its own (brief.md:39). Its commands are measured at the SDK's and the engine crates' points in the `*_metered`
images, and out of process by crate. The locked spec's seven `CliPoint`s rested on the withdrawn `metered` feature
(shared change 2).

Line numbers are after the fixes.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS | api.txt:48 USE CASES, :53 PORTS, :56 FACTORIES, :113 NO LONGER PUBLIC |
| A2 | PASS | api.txt:49-51: an edge's entries (`resources`, `command`, `run`), not traits |
| A3 | PASS | api.txt:53-55: no port |
| A4 | PASS | api.txt:60-61 (the two `fixtures` test-support functions the replay suite needs); stub compile |
| A5 | PASS | api.txt:113-247: each line `-- SURFACE private:` or dropped |
| A6 | PASS | the edge; no adapter of its own |
| A7 | PASS | brief.md:29 (`--features fixtures`, listing-diff.py) |
| B1 | PASS | check-plain.py: 0 |
| B2 | PASS | check-plain.py: 0 (api.txt:38, TM 28 Nov) |
| B3 | PASS | check-types.py: 0 defined twice |
| B4 | PASS | stub compile |
| B5 | PASS | no layout word in api.txt:49-61 |
| C1 | PASS | sheet 5r (`WorkersToStartUseCaseImpl::new(edge.machine)`, review.md:30) |
| C2 | PASS | check-di.py prints nothing |
| C3 | PASS | `run(arguments, edge)`, api.txt:152 |
| C4 | PASS | the marker types `Cli*` (api.txt:95-97) |
| C5 | PASS | `Box<dyn Write + Send>` per answer, `Arc<dyn ..Port>` per run (review.md:34) |
| C6 | PASS | the edge |
| C7 | PASS | tests.tsv:142-145 drive `answered` and `composition::build` with fakes |
| D1 | PASS | tm-entries.md:192-193 (`crate-cli`, `idiomatic.arch/cli@0.14.0`); PATTERN.md:73 (no nu-hex for an edge; D1's wording differs: recheck/edges-sdk.md shared change 6) |
| D2 | PASS (after fix) | check-files.py prints nothing. FIXED: moves.tsv:281 gave the restored bench the tip path `crates/ryo/cli/benches/performance.rs` as its destination |
| D3 | PASS | the edge has no concept trait |
| D4 | PASS | sheet 5t files; no catch-all |
| D5 | PASS (after fix) | check-graph.py: 0. FIXED: moves.tsv:3 (Cargo.toml) listed the IMPORTS without `tree` and `measure`; brief.md:22 was missing divan for the bench |
| E1 | PASS | tm-violations.md:200, :219-220 are re-point rows, carried by tm-entries.md section 4 (review.md:42) |
| E2 | FAIL (shared) | tm-entries.md:192-194 exist at the new path, but the allowlist at :194 lacks `idiomatic-sh-ryo-tree` and `idiomatic-sh-ryo-measure`, which brief.md:22 allows (shared change 1) |
| E3 | PASS | tm-entries.md section 4 (the 7 shared rows that hard-code `cli/`), review.md:44 |
| E4 | PASS | tm-entries.md:261, :623 (`idiomatic.arch/cli` 0.14.0 drafted); brief.md:27 |
| F1 | PASS | brief.md:24 (rows 37, 54); perf-gains.tsv rows 37, 54 name edges/cli |
| F2 | PASS | prints lint's decoded `RunReport` (review.md:47) |
| F3 | PASS | tests.tsv:145 `query_run_crosses_lint_once`; nothing per file (brief.md:23) |
| F4 | PASS | brief.md:25-26 |
| G1 | PASS | the `commands` bench is gone; no linter bench calls this crate (sheet section 8) |
| G2 | PASS | `timings` carried path-only (review.md:51) |
| H1 | PASS | api.txt:15: one command line turned into one call, its answer printed (one job) |
| H2 | PASS | allocator in main.rs; teardown in each composition.rs (review.md:53) |
| I1 | PASS (after fix) | check-workorders.py prints nothing. FIXED: brief.md:36 DO NOT "restore the commands bench" read against item 9's restored bench (O4, settlement 7) |
| I2 | PASS | coverage.py: 0 failures |
| I3 | PASS | tests-coverage.py prints nothing |
| I4 | PASS | brief.md:29-35, :49-52: each line is a command with its stated result |
| I5 | PASS | stub compile: 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py: 0 failures |
| J2 | PASS | check-ledger.py: 0 failures |
| J3 | PASS (after fix) | FIXED: api.txt:71 and brief.md:24 `Stores::new()` -> `Stores::new(kit.clone())`; api.txt:106-111 said `Kit::all_off()` in the release `ryo` and a metered build that prints `lines` |
| K1 | PASS | dataflow.dot:13-18 (entries `command`, `run`; factories `linked`, `store_directory`) |
| K2 | PASS | dataflow.py: 0 failures |
| K3 | PASS | stub compile including the probe |
| L1 | PASS | leaks.py: 0 |
| L2 | PASS | leaks.py: 0 |
| L3 | PASS | leaks.py: 0 |
| L4 | PASS | scenarios.rs and the replay rule are left behind to benchmarks (brief.md:3) |
| M1 | PASS | review.md:69: lint's `LintPorts` changes, filled here, not the cli's contract |
| M2 | PASS | as M1 |
| M3 | PASS | as M1 |
| M4 | PASS | as M1 |
| M5 | PASS | as M1 |
| N1 | PASS (work order) | brief.md:49-51 |
| N2 | PASS (work order) | brief.md:49-51 |
| N3 | PASS (n/a) | profiling.md:231: P3 `n` for cli |
| N4 | PASS (work order) | brief.md:26 start-up cells; brief.md:43 OWNS P4 |
| N5 | PASS (n/a) | profiling.md:233: P5 `n` for cli |
| N6 | PASS (work order) | brief.md:50-51 |
| N7 | PASS (n/a: settlement 6) | brief.md:39 no point |
| N8 | PASS (n/a: settlement 6) | brief.md:39 |
| N9 | PASS (n/a: settlement 6) | brief.md:39 |
| N10 | PASS (n/a) | profiling.md:238: P11 `n` |
| N11 | PASS (work order) | brief.md:50-51 |
| N12 | PASS | brief.md:52 `PRICE_BY_CRATE=1` |
| N13 | PASS (work order) | brief.md:51 |
| N14 | PASS (work order) | brief.md:51 |
| N15 | PASS (work order) | brief.md:51 |
| N16 | PASS (work order) | brief.md:51 |
| N17 | PASS (work order) | brief.md:51 |
| N18 | PASS (work order) | brief.md:51 |
| N19 | PASS (work order) | brief.md:51 |
| N20 | PASS (work order) | brief.md:51 |
| N21 | PASS (work order) | brief.md:51 |
| N22 | PASS (n/a) | profiling.md:273: cli `n` |
| N23 | PASS (n/a) | profiling.md:251: P24 `n` |
| N24 | PASS (n/a) | execute only |
| N25 | PASS (work order) | brief.md:51 |
| N26 | PASS (work order) | brief.md:51 |
| N27 | PASS (work order) | brief.md:51 |
| N28 | PASS (work order) | brief.md:51 |
| N29 | PASS (work order) | brief.md:51 |
| N30 | PASS (n/a) | cache only |
| N31 | PASS (n/a) | profiling.md:259: P32 `n` for cli |
| N32 | PASS (n/a) | profiling.md:260: P33 `n` for cli |
| N33 | PASS (n/a: settlement 6) | brief.md:39 |
| N34 | PASS (n/a: settlement 6) | brief.md:39; the exit `Outcome` is printed as build 139 prints it |
| N35 | PASS | brief.md:44 N and 4N, three measures |
| N36 | PASS (after fix) | brief.md:44; moves.tsv:281. FIXED: BENCH said "through the crate's public `new` with `Kit::all_off()`", but the cli has no `new`. The bench now drives the binary the crate builds (`CARGO_BIN_EXE_ryo`) and its `fixtures` |
| N37 | PASS (n/a) | profiling.md:265 |
| N38 | PASS (work order) | brief.md:51 |
| N39 | PASS (work order) | brief.md:51 |
| N40 | PASS (n/a: settlement 6) | brief.md:39 |
| N41 | PASS (n/a: settlement 6) | brief.md:39 |
| N42 | PASS (n/a) | brief.md:39 POINTS none, so there is no `<crate>_enters_every_point`; profiling.py static checks it only where POINTS is not none (profiling.md:401) |
| N43 | PASS (n/a: settlement 6) | brief.md:39 |
| N44 | PASS (n/a: settlement 6) | brief.md:39 |
| N45 | PASS (n/a: settlement 6) | brief.md:39 |
| N46 | PASS (n/a: settlement 6) | brief.md:39 |
| N47 | PASS (n/a: settlement 6) | brief.md:39 |
| N48 | PASS | brief.md:38 `ryo_scheduler::GateKit` (O8); api.txt:106-111 |
| N49 | PASS | an edge composes the kit (profiling.md:388) |
| N50 | PASS (after fix) | brief.md:39 states why there is no `CliPoint` |
| N51 | PASS | brief.md:40-41 (one cell rendered: per cell) |
| N52 | PASS (after fix) | brief.md:42. FIXED: `ActiveInstruments` and "a metered `ryo` wraps it in profile_tools' counting allocator" were the withdrawn `metered` design, and a cut-off fragment "the kit's trac;" was left |
| N53 | PASS | brief.md:47; no profile_tools (settlement 6) |
| N54 | PASS | brief.md:26 G4; GateKit in the release `ryo` (brief.md:38) |
| N55 | PASS | brief.md:45 |
| N56 | PASS | profiling.py static prints nothing; brief.md:37-52 |
| N57 | PASS (after fix) | sheet.md:547, brief.md:22. FIXED: the IMPORTS note named `MeterOff` and `MeterClock` |
| N58 | PASS | profiling.py static prints nothing |
| N59 | PASS (work order) | brief.md:51 |

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line id>: ..]`)
- api.txt: `Stores::new(kit.clone())` (:71); the PROFILING note now says GateKit in every build, no metered build and no `lines` (:108-111).
- brief.md: item 3 adds `divan` (dev); item 5 `Stores::new(kit.clone())`; item 8 DO NOT names the never-run `commands` bench, so it no longer contradicts item 9; item 9 POINTS gives its reason, SWAPPABLE PARTS (no `ActiveInstruments`, no metered `ryo`, the cut fragment removed), and BENCH (through the built binary and `fixtures`).
- sheet.md: the IMPORTS note (GateKit, no metered build).
- moves.tsv: row 3 (Cargo.toml: + tree, measure; `[[bench]]`, divan); row 281 (destination is this crate's `benches/performance.rs`).

## Shared-file changes needed (not edited)
1. tm-entries.md:194 (cli `internal-package-allowlist`): add `"idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-measure"` to `allowed-packages`.
2. profiling-beads/21-cli.md: record that settlement 6 withdrew the cli's `metered` feature. That means dropping the seven `CliPoint`s (:63-72), `ActiveInstruments`/`active_instruments()` (:37-48), the `profile_tools` optional dependency (:55-58), `metered_ryo_prints_a_meter_line_per_point` (:89), and the "not restored" bench note (:82), which O4 and settlement 7 reversed. benchmarks' locked spec row "metered `ryo`" (profiling-beads/23-benchmarks.md:65) goes with it.
3. profiling.md section 3: the cli column's `·1` in P7, P8, P9 and P35 (:235-237, :262) should read `n` with the note "settlement 6: no real kit reaches the command line; its commands are measured at the SDK's and engine crates' points and out of process". Otherwise the owner should be asked whether the command line gets a measured build.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:196 (allowlist gains `idiomatic-sh-ryo-tree`, `idiomatic-sh-ryo-measure`) |
