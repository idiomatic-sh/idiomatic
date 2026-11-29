# Re-check 29 Nov: benchmarks (bead ryo-fmx3.1.13.23.4.166.23; epic ryo-fmx3.1.13.23.4)

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Judged fresh against REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md (with its settlements), profiling-beads/BRIEF.md and
the locked spec profiling-beads/23-benchmarks.md. The benchmarks have no api.txt, and sheet.md:277-278 gives the reason:
"The benchmarks offer nothing to Ryo; what is drafted is what they may name in Ryo". So every line about a listing does not
apply. Each such line is marked `n/a` below with the reason. The scripts were run from the contracts folder on 29 Nov:
check-plain, check-types, check-files, check-graph, check-workorders, check-di, check-quotes, check-ledger, coverage,
leaks, dataflow, decisions, tests-coverage and `profiling.py static benchmarks`. After the fixes, none printed anything for the folder.
`profiling.py outputs` and `gate-compare.py` read a `by-crate.json` that exists only after the build. Each of those lines is
judged on the work order: PASS when the brief's DONE WHEN runs the command with its stated result.
For section N: profiling.md:388 makes `benchmarks` "the tools", not an engine crate. It holds no point. It owns the
out-of-process measures (profiling.md section 2, owner column) and the real tools.

Line numbers are after the fixes.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS (n/a) | no listing: sheet.md:277-278 |
| A2 | PASS (n/a) | no listing; the harness keeps its own hex surface (brief.md:31) |
| A3 | PASS (n/a) | no Ryo port; EnginePort is the harness's own (brief.md:31, DECISIONS 23.7) |
| A4 | PASS (n/a) | no listing for the stub compile |
| A5 | PASS (n/a) | no listing |
| A6 | PASS | tools sit outside the tree's directions (sheet.md:531); only edges and tools compose |
| A7 | PASS (n/a) | no listing: brief.md:31 "no api.txt" |
| B1 | PASS (n/a) | check-plain reads listings; there is none |
| B2 | PASS (n/a) | as B1 |
| B3 | PASS | check-types.py: 0 defined twice (the folder defines no Ryo type) |
| B4 | PASS (n/a) | no listing |
| B5 | PASS | sheet.md:533 "no benchmark names a table, a column or a row type" |
| C1 | PASS (n/a) | no Ryo service; the harness's own services are tools |
| C2 | PASS | check-di.py prints nothing (no listing) |
| C3 | PASS (n/a) | as C1 |
| C4 | PASS (n/a) | as C1 |
| C5 | PASS (n/a) | as C1 |
| C6 | PASS | brief.md:47 "name an engine crate from any benchmark" is forbidden; the images call only the SDK |
| C7 | PASS | review.md:57: EnginePort fakes; the restored ProfileToolsPort fake and contract (tests.tsv) |
| D1 | PASS | tm-entries.md:217, :219 (`domain-libraries = []`), :603 `crate-profile-tools` |
| D2 | PASS | check-files.py prints nothing; sheet.md:405 section 5t; the new rows use `<name>.rs` + `<name>/service.rs` |
| D3 | PASS (n/a) | no domain concept |
| D4 | PASS | sheet 5t; no catch-all name |
| D5 | PASS (after fix) | check-graph.py: 0. FIXED: sheet.md:531 IMPORTS gains `measure`, which brief.md:32 already allowed |
| E1 | PASS | review.md:63 (tm-violations row done in tm-entries.md:212-222) |
| E2 | FAIL (shared) | tm-entries.md:596 (lint_images allowlist) lacks `idiomatic-sh-ryo-measure` and `idiomatic-sh-profile-tools`, which the images' `metered` feature needs. No allowlist covers tools/profile_tools, which now imports measure (shared changes 1-2) |
| E3 | PASS | review.md:65 |
| E4 | PASS | review.md:66 (the front-door rule drafted, or the row restated) |
| F1 | PASS | brief.md:34 row 57 (`exit_process`) |
| F2 | PASS | sheet.md:533 |
| F3 | PASS | tests.tsv `clocks_read_per_file_and_phase_only`, `vec_exits_through_exit_process_with_its_outputs_complete` |
| F4 | PASS | brief.md:34 "no improvement of its own", the bar-cell rule |
| G1 | PASS (after fix) | sheet.md:283-286. FIXED: 5(a) named the dropped `WorkerPool::from(Arc<rayon::ThreadPool>)` and lacked `Linter::instrumented` |
| G2 | PASS | sheet.md 5(c) process contracts; brief.md:47 |
| H1 | PASS | sheet.md:26 section 1 (the measurement of Ryo) |
| H2 | PASS | review.md:74 |
| I1 | PASS | check-workorders.py prints nothing |
| I2 | PASS (after fix) | coverage.py: 0 failures. FIXED: the locked spec's new files had no move row (moves.tsv:1208-1235); brief.md:13 count |
| I3 | PASS (after fix) | tests-coverage.py prints nothing. FIXED: + the 11 profile_tools rows (tests.tsv:442-452), one `tool_contract` per real adapter among them |
| I4 | PASS | brief.md:37-46, :60-69: commands with stated results. The `vec_metered` line was rewritten to run through the collector rather than an image invoked with placeholder arguments |
| I5 | PASS (n/a) | no listing in the stub workspace |
| J1 | PASS | check-quotes.py: 0 failures |
| J2 | PASS | check-ledger.py: 0 failures |
| J3 | PASS | summary.md:13 (how it is measured) matches brief item 9 |
| K1 | PASS (n/a) | no listing; dataflow.dot has no benchmarks node (tools sit outside the tree) |
| K2 | PASS | dataflow.py: 0 failures |
| K3 | PASS (n/a) | not in the probe |
| L1 | PASS | leaks.py: 0 |
| L2 | PASS | leaks.py: 0 (rule ids live in the packs, which is allowed under L4) |
| L3 | PASS | leaks.py: 0 |
| L4 | PASS | review.md:89; packs under `languages/*/benchmarks/` and tools/ |
| M1 | PASS | review.md:90 |
| M2 | PASS | as M1 |
| M3 | PASS | as M1 |
| M4 | PASS | as M1 |
| M5 | PASS | as M1 |
| N1 | PASS | owner of P1 (profiling.md:174); brief.md:46 window-nine.sh cells |
| N2 | PASS | owner of P2; brief.md:46 |
| N3 | PASS | brief.md:47 keeps every CHECK_SESSION key; DECISIONS 23.8 |
| N4 | PASS | brief.md:54 OWNS P4; `HARNESS_STARTUP` stays the image's own (brief.md:53) |
| N5 | PASS | brief.md:54 OWNS P5 (window-warm.py) |
| N6 | PASS (after fix) | brief.md:66 (collector `--by-crate` + `profiling.py outputs`) |
| N7 | PASS (work order) | brief.md:65 (the clock adapter's `off_cpu_ns`, profiling.py outputs) |
| N8 | PASS (work order) | brief.md:65 |
| N9 | PASS (work order) | brief.md:65 |
| N10 | PASS (n/a) | profiling.md:238: P11 scheduler and lint |
| N11 | PASS (work order) | brief.md:66 |
| N12 | PASS | brief.md:34 price-line-run.py, G1 (landing-gate) |
| N13 | PASS (work order) | brief.md:66 |
| N14 | PASS (work order) | brief.md:66 (`cachesim`) |
| N15 | PASS (work order) | brief.md:66 (`cachesim`) |
| N16 | PASS (after fix) | brief.md:68; tests.tsv `observer_unsupported_is_recorded_not_numbered` |
| N17 | PASS (work order) | brief.md:66 |
| N18 | PASS (work order) | brief.md:66 |
| N19 | PASS (work order) | brief.md:66 |
| N20 | PASS (work order) | brief.md:66 |
| N21 | PASS (work order) | brief.md:66 |
| N22 | PASS (n/a) | profiling.md:273: bm `n` |
| N23 | PASS (n/a) | profiling.md:251: P24 `n` |
| N24 | PASS (n/a) | execute only |
| N25 | PASS (work order) | brief.md:66 (`counters`) |
| N26 | PASS (work order) | brief.md:66 |
| N27 | PASS (work order) | brief.md:66 |
| N28 | PASS (work order) | brief.md:66 (`io`) |
| N29 | PASS (work order) | brief.md:66 (`io`) |
| N30 | PASS | brief.md:54 OWNS P31's runner (profiling.md:258 bm `O`) |
| N31 | PASS | brief.md:47, DECISIONS 23.8 |
| N32 | PASS | sheet.md 5(c) `ryo::node_counters` read by profile_evidence.rs and writer.rs |
| N33 | PASS (n/a) | no point (brief.md:50); the tools hold the counts adapter (moves.tsv, `counts/service.rs`) |
| N34 | PASS (n/a) | as N33 |
| N35 | PASS | brief.md:55 N and 4N, three measures |
| N36 | PASS (after fix) | brief.md:55. FIXED: the engine template's "public `new` with `Kit::all_off()`", which a tool does not have |
| N37 | PASS | brief.md:54 OWNS P38 (bench-verify) |
| N38 | PASS (after fix) | brief.md:67 `build-profile` (P39); moves.tsv `build_profile/service.rs` |
| N39 | PASS (after fix) | as N38 (P40) |
| N40 | PASS (after fix) | the tools: `clock/service.rs` (moves.tsv), its `tool_contract` row, brief.md:65 |
| N41 | PASS (after fix) | as N40, `allocations` |
| N42 | PASS (n/a for the point test) | no point; the counts adapter has its `tool_contract` row |
| N43 | PASS (after fix) | as N40, `trace` |
| N44 | PASS (after fix) | as N40, `instructions` |
| N45 | PASS (after fix) | as N40, `samples` |
| N46 | PASS (after fix) | as N40, `heap_snapshot` |
| N47 | PASS (after fix) | as N40, `hardware` |
| N48 | PASS | gate images compose the SDK's `GateKit` through `Linter::new` (brief.md:53) |
| N49 | PASS (n/a) | not an engine crate (profiling.md:388) |
| N50 | PASS (n/a) | brief.md:50 POINTS none (a tool) |
| N51 | PASS | brief.md:51-52 |
| N52 | PASS (after fix) | brief.md:53. FIXED: the kit came "from the SDK's feature `metered`", whose `print_measurement` added METER rows. Settlement 6 withdrew both; the images now have their own `metered` feature and call `Linter::instrumented` |
| N53 | PASS (after fix) | brief.md:58, :69. FIXED: the engine template's DO NOT forbade this crate its own tools |
| N54 | PASS (after fix) | brief.md:63-64 (six images built; the `nm` G4/G5 check with its planted failure) |
| N55 | PASS (n/a) | brief.md:56 |
| N56 | PASS | profiling.py static prints nothing; brief.md:48-69 |
| N57 | PASS (n/a) | profiling.md:402: every crate but measure and benchmarks |
| N58 | PASS | profiling.py static prints nothing |
| N59 | PASS (after fix) | brief.md:65-66 |

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line id>: ..]`)
- brief.md: item 1 adds a `new` line (the real tools, the metered images, attribution, build profile) and the move count; item 3 (profile_tools imports measure; lint_images' own `metered` feature); item 4 and the item 7 test counts (450, 421); item 9 SWAPPABLE PARTS (`Linter::instrumented`, no SDK `metered` feature, the image writes its kit's lines), BENCH, DO NOT, and seven DONE WHEN lines (images.sh with the six binaries, `nm` G4/G5, the metered run with `profiling.py outputs`, the collector `--by-crate` over `vec`, `build-profile`, the profile_tools tests, no engine crate depending on profile_tools).
- moves.tsv: 28 new rows (moves.tsv:1208-1235).
- tests.tsv: 11 new rows (tests.tsv:442-452).
- sheet.md: 5(a) (`WorkerPool::over`, `Linter::instrumented`); IMPORTS + measure; the PROFILING section names the new files.

## Shared-file changes needed (not edited)
1. tm-entries.md:596 (lint_images `internal-package-allowlist`): add `"idiomatic-sh-ryo-measure", "idiomatic-sh-profile-tools"`.
2. tm-entries.md (section 9c, beside :603): add `{ rule = "idiomatic.arch/internal-package-allowlist", include = ["tools/profile_tools/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-measure"] } }`, and correct `crate-profile-tools`' description to add "and the real adapters of `ryo_measure`'s eight tool contracts".
3. tm-entries.md:389 (`test-only-features`): lint_images' `metered = [.., "idiomatic-sh-ryo-measure/fixtures"]` installs `ryo_measure`'s test-only `CountingAllocator` in the `*_metered` images (settlement 4, profiling.md:300 "installed only by a metered image's or a bench's `#[global_allocator]`"). The rule refuses that unless it admits a feature named `metered` in `crates/ryo/benchmarks/lint_images/Cargo.toml`. The other way out is for settlement 4 to put a non-test copy in profile_tools, which O3's "one definition" forbids. One of the two must be chosen.
4. profiling-beads/23-benchmarks.md: rows :13, :16 and the composition at :59-86 name "the SDK's feature `metered` (bead .20)" and `CountingAllocator<Jemalloc>` in profile_tools. Under settlement 6, lint_images has its own `metered` feature and calls `Linter::instrumented`; under settlement 4, the allocator is `ryo_measure`'s. The "metered `ryo`" row (:65) goes too, since the cli has no metered build (recheck/edges-cli.md shared change 2).


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:598 (lint_images allowlist gains measure and profile_tools), :599 (new tools/profile_tools allowlist: measure), `crate-profile-tools` description; test-only-features needs no change: the allocator is `ryo_measure::allocations::counting_allocator::value::CountingAllocator` in measure proper (domain/measure/api.txt:232; lint_images feature `metered = ["dep:idiomatic-sh-profile-tools", "dep:idiomatic-sh-ryo-measure"]`, benchmarks/brief.md:32, moves.tsv:1070) |
