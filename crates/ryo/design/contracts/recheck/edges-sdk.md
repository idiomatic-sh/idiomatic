# Re-check 29 Nov: edges/sdk (bead ryo-fmx3.1.13.23.4.166.20; epic ryo-fmx3.1.13.23.4)

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Judged fresh against REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md (with its settlements), profiling-beads/BRIEF.md and
the locked spec profiling-beads/20-sdk.md. Scripts run from the contracts folder on 29 Nov: check-plain, check-types,
check-files, check-graph, check-workorders, check-di, check-quotes, check-ledger, coverage, leaks, dataflow, decisions,
tests-coverage, `profiling.py static edges/sdk`. Each printed nothing for the crate after the fixes. The stub workspace
was regenerated with `checks/stub-workspace.py` into a scratch folder (30 crates, 1064 definitions, 467 impls), and then
`RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo -p idiomatic-sh-ryo-probe --all-targets --offline` ran with 0 errors and 0 warnings.
The `profiling.py outputs` and `gate-compare.py` lines can only run once the crate is built and profiled, because no
`by-crate.json` exists before the build. Those lines are judged on the work order: PASS when the brief's DONE WHEN runs the command
with its stated result, and the measure applies to the crate.

Line numbers are after the fixes.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS | api.txt:45 USE CASES, :164 PORTS, :167 FACTORIES, :231 NO LONGER PUBLIC |
| A2 | PASS | the entry functions are api.txt:47-49, :128-129, and the rest are re-exports of reachable types. `Linter::instrumented` (:49) is a second constructor entry like `new`, settled by profiling.md:68-69 (settlement 6) and flagged to the owner on its line. A2's enumerated list does not name it yet (shared change 2) |
| A3 | PASS | api.txt:164-165: no port is declared, so there is none to place |
| A4 | PASS | no port; the stub compile type-checks the crate (0 errors, 0 warnings) |
| A5 | PASS | api.txt:231-311: every private item has its reason; stub compile |
| A6 | PASS | edge: sheet.md:410 "the one file that names a factory" |
| A7 | PASS | brief.md:34-36 (listing-diff.py and the `cargo public-api` diff in DONE WHEN) |
| B1 | PASS | check-plain.py: 0 lines |
| B2 | PASS | check-plain.py: 0 lines (`RunError` fields typed, api.txt:135-141) |
| B3 | PASS | check-types.py: 905 types, 0 defined twice |
| B4 | PASS | stub compile, 0 errors |
| B5 | PASS | sheet.md:563-564 |
| C1 | PASS | api.txt:47-49: cache, pool and languages go in once through `new`/`instrumented`; sheet.md:410-438 |
| C2 | PASS | check-di.py prints nothing |
| C3 | PASS | api.txt:46 `lint(&self, Vec<LintRequest>)`; sheet.md:437-438 |
| C4 | PASS | sheet.md:414-420: six marker types implement the form-B environments; `instrumented<K>` is generic (api.txt:49) |
| C5 | PASS | sheet.md:565-569: `dyn` only at handles crossed once per call, job or set |
| C6 | PASS | edge (sheet.md:383, :410) |
| C7 | PASS | tests.tsv:72 (`WorkerPool::over` over scheduler's `CountingSchedulerFake`) |
| D1 | PASS | tm-entries.md:182-185 (`crate-sdk`, `idiomatic.arch/sdk`). PATTERN.md:72 gives an edge the `sdk` spec with no nu-hex, which D1's wording contradicts (shared change 6) |
| D2 | PASS (after fix) | check-files.py prints nothing. FIXED: sheet.md:356-357 and moves.tsv:35 still named `languages.rs`, and sheet.md:479 still said it holds five `pub use` lines, against pick 10 (brief.md:44) |
| D3 | PASS | the edge has no concept trait (sheet.md:479: wiring types only) |
| D4 | PASS | sheet.md:352-369: no catch-all name |
| D5 | PASS (after fix) | check-graph.py: 0 failures. FIXED: brief.md:26 and moves.tsv:3 named the store's `crossings` feature as a dev-dependency, but settlement 5 dropped that feature (outbound/store api.txt:38) |
| E1 | PASS | tm-violations.md:149 V69 FIXED, :168 V88 FIXED |
| E2 | FAIL (shared) | tm-entries.md:182-185 exist and point at the new path, but the allowlist at :184 lacks `idiomatic-sh-ryo-tree` and `idiomatic-sh-ryo-measure`, which brief.md:26 allows (shared change 1) |
| E3 | PASS | sheet.md:488-497; tm-entries.md:560 carries the new `test-contracts` |
| E4 | PASS | tm-entries.md:613 drafts `the-sdk-picks-nothing-below` with intent and globs. FIXED: the stale note in tests.tsv:85 |
| F1 | PASS | brief.md:28; sheet.md:521-532 (rows 2, 17, 52, 54) |
| F2 | PASS | sheet.md:534-535: the SDK holds no hot code |
| F3 | PASS | tests.tsv crossing row (one `LintUseCase::lint` call); no allocation test of its own, by brief.md:27 |
| F4 | PASS | brief.md:29-31 |
| G1 | PASS (SDK side) | sheet.md:545-548. benchmarks/sheet.md:284 still names the dropped `WorkerPool::from(Arc<rayon::ThreadPool>)`, which the benchmarks recheck fixes in its own folder |
| G2 | PASS | api.txt:122 `print_measurement` from lint; sheet.md:548 `ryo::node_counters` from lint |
| H1 | PASS | api.txt:8-10 "the composed calls a user of Ryo makes" |
| H2 | PASS | sheet.md:534-540 |
| I1 | PASS | check-workorders.py prints nothing |
| I2 | PASS | coverage.py: 0 failures. FIXED: brief.md:22 row count |
| I3 | PASS (after fix) | tests-coverage.py prints nothing. FIXED: tests.tsv:70 read the dropped store counters, and the brief.md:27 counts were stale |
| I4 | PASS (after fix) | FIXED: brief.md:32 and :39 said "the 16 crates of 3", but item 3 names 17; brief.md:37-38 test counts 91 -> 92 |
| I5 | PASS | stub compile: 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py: 1684 quotes, 0 failures |
| J2 | PASS | check-ledger.py: 0 failures |
| J3 | PASS (after fix) | FIXED: summary.md:25-26 and :96, api.txt:11-14, brief.md:25 counts (117 = 95 + 22; `instrumented` was uncounted); the summary block still showed the dropped `ledger` and lacked `instrumented`; "no point of its own" (summary.md:21) |
| K1 | PASS | dataflow.dot:4-11 (the six entries including `Linter::instrumented`); FIXED: api.txt:222 `Stores::new()` -> `Stores::new(kit.clone())` |
| K2 | PASS | dataflow.py: 0 failures |
| K3 | PASS | stub compile including `idiomatic-sh-ryo-probe`, 0 errors, 0 warnings |
| L1 | PASS | leaks.py: 0 leaks |
| L2 | PASS | leaks.py: 0 leaks |
| L3 | PASS | leaks.py; the edge names no relation (sheet.md:387-393) |
| L4 | PASS | sheet.md:390-393 (validate_contract leaves for the benchmark tool) |
| M1 | PASS | the SDK re-exports and composes; no relation family in its contract (api.txt:57-161) |
| M2 | PASS | nothing in the listing assumes a parser fills a relation |
| M3 | PASS | `lint(Vec<..>)` hands whole requests to lint; the cross-file use case is composed (sheet.md:427) |
| M4 | PASS | a new phase would sit inside lint's use case behind `Box<dyn LintUseCase>` (api.txt:45) |
| M5 | PASS | nothing folded but names (sheet.md:235-238, vocabulary only) |
| N1 | PASS (work order) | brief.md:59-61 (bench and crate profile); the SDK is not a lint-path cell owner beyond the bar table at brief.md:30 |
| N2 | PASS (work order) | as N1 |
| N3 | PASS | brief.md:53 OWNS P3 through `print_measurement` (lint's, api.txt:122) |
| N4 | PASS (work order) | brief.md:30 start-up cells; brief.md:53 OWNS P4 |
| N5 | PASS (work order) | brief.md:30 warm rerun and one edit; OWNS P5 |
| N6 | PASS (work order) | brief.md:60-61 |
| N7 | PASS (work order) | brief.md:49 two points on the kit's clock; brief.md:61 |
| N8 | PASS (after fix) | brief.md:49. FIXED: POINTS said "none", against profiling-beads/20-sdk.md:10-15 and profiling.md:236 (P8 `·1` for sdk) |
| N9 | PASS (after fix) | as N8 |
| N10 | PASS (n/a) | profiling.md:238: P11 `n` for sdk |
| N11 | PASS (work order) | brief.md:60-61 |
| N12 | PASS | brief.md:62 `PRICE_BY_CRATE=1` |
| N13 | PASS (work order) | brief.md:61 |
| N14 | PASS (work order) | brief.md:61 |
| N15 | PASS (work order) | brief.md:61 |
| N16 | PASS (work order) | brief.md:61 (`unsupported` on this host, profiling.md O5) |
| N17 | PASS (work order) | brief.md:61 |
| N18 | PASS (work order) | brief.md:30 peak; :61 |
| N19 | PASS (work order) | brief.md:61 |
| N20 | PASS (work order) | brief.md:61; `sdk.linter.*` drive the allocations slot |
| N21 | PASS (work order) | as N20 |
| N22 | PASS (n/a) | profiling.md:273: sdk `n` (not on the per-file path) |
| N23 | PASS (n/a) | profiling.md:251: P24 `n` for sdk (touches no cell) |
| N24 | PASS (n/a) | profiling.md:252: P25 execute only |
| N25 | PASS (work order) | brief.md:61 |
| N26 | PASS (work order) | brief.md:61 |
| N27 | PASS (work order) | brief.md:61 |
| N28 | PASS (work order) | brief.md:61 (an edge, its count is not held at 0) |
| N29 | PASS (work order) | brief.md:61 |
| N30 | PASS (n/a) | profiling.md:258: P31 cache only |
| N31 | PASS | brief.md:53 OWNS P32 through lint's `print_measurement` (api.txt:122) |
| N32 | PASS | sheet.md:548 (`ryo::node_counters`, emitted by lint as build 139) |
| N33 | PASS (after fix) | brief.md:49 `sdk.linter.lint` rows in = requests, rows out = reports |
| N34 | PASS | brief.md:49: neither SDK point is an answer that matters on its own; lint's refusals are its own points |
| N35 | PASS | brief.md:54 N and 4N, three measures |
| N36 | PASS (after fix) | brief.md:54. FIXED: BENCH covered `linter/*` only, so `query/run` and `query/validate` are added; moves.tsv:7 left the bench file behind and is now rewritten; sheet.md:549 |
| N37 | PASS (n/a) | profiling.md:265: P38 `n` for sdk |
| N38 | PASS (work order) | brief.md:61 |
| N39 | PASS (work order) | brief.md:61 |
| N40 | PASS (after fix) | brief.md:49 (two points drive the clock slot) |
| N41 | PASS (after fix) | as N40, allocations slot |
| N42 | PASS (after fix) | tests.tsv:71 `sdk_enters_every_point` (new) |
| N43 | PASS (after fix) | as N40, trace slot |
| N44 | PASS (after fix) | as N40, instructions slot |
| N45 | PASS (after fix) | as N40, samples slot |
| N46 | PASS (after fix) | as N40, heap slot |
| N47 | PASS (after fix) | as N40, hardware slot |
| N48 | PASS | api.txt:47 `Linter::new` composes `ryo_scheduler::GateKit` (O8) |
| N49 | PASS | an edge composes the kit (profiling.md:388); `instrumented<K: Instruments>` is generic, never `dyn` (api.txt:49) |
| N50 | PASS (after fix) | brief.md:49: `SdkPoint` is private, as the locked spec writes it (20-sdk.md:71-80), so it is not on the listing; sheet.md:368-369 places it in `src/domain/wiring/types.rs` (shared change 2: N50's wording) |
| N51 | PASS | brief.md:50-51; the per-row mapping moves to lint (20-sdk.md:22) |
| N52 | PASS (after fix) | brief.md:52. FIXED: `ActiveInstruments` and "print_measurement reads the kit's lines" were the locked spec's `metered`-feature design, which settlement 6 withdrew |
| N53 | PASS | brief.md:48, :57: no profile_tools, the SDK is an edge |
| N54 | PASS | api.txt:47 GateKit; brief.md:30 G4 |
| N55 | PASS | brief.md:55: no per-step point |
| N56 | PASS | profiling.py static prints nothing; brief.md:47-62 |
| N57 | PASS (after fix) | sheet.md:552, brief.md:26. FIXED: the IMPORTS note named `MeterOff` and `MeterClock`, the withdrawn design's names |
| N58 | PASS (after fix) | profiling.py static prints nothing. FIXED: the api.txt:232 reason pointed at `Timed<T>` and edges/measure (design A) |
| N59 | PASS (work order) | brief.md:61 |

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line id>: ..]`)
- api.txt: COUNT note (117 = 95 + 22); `Stores::new(kit.clone())`; the PROFILING comment (the SDK calls `enter`/`leave`, not `lines`); the `ledger` reason no longer cites `Timed<T>`.
- brief.md: item 1 (`languages.rs` not built; the bench file is rewritten; moves count); item 2 count; item 3 dev-dependencies (store `crossings` out; divan and measure fixtures in); item 4 counts; item 6 and the `cargo tree` line (17 crates and measure); test counts 92; item 10 POINTS (`sdk.linter.new`, `sdk.linter.lint`), SWAPPABLE PARTS, OWNS and BENCH (+ `query/run`, `query/validate`).
- sheet.md: IMPORTS note; 5t lib.rs, resources.rs and types.rs (+ `SdkPoint`); 5r item 2 `Stores::new(kit.clone())`; 5r Files (`languages.rs` not built); 5r Manifest; section 8 bench row; the PROFILING section.
- summary.md: how it is measured; counts 117/22; the code block shows `instrumented`, not the dropped `ledger`.
- moves.tsv: row 3 (Cargo.toml: 17 crates and measure, dev-dependencies, `[[bench]]`); row 7 (bench rewritten); row 35 (lib.rs).
- tests.tsv: row 70 (the active-workers test counts `store.factory.worker` through `RecordingCounts`); new row 71 `sdk_enters_every_point`; row 85 E4 note.

## Shared-file changes needed (not edited)
1. tm-entries.md:184 (SDK `internal-package-allowlist`): add `"idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-measure"` to `allowed-packages` (tree: RECONCILE 29 Nov; measure: PROFILING 29 Nov).
2. REVIEW-CHECKLIST.md A2: in "(the SDK's plain functions, `Linter::new`, `Linter::lint`, `query::run`, `query::validate`)" add `Linter::instrumented` (profiling.md settlement 6). In N50, add: "an edge's `<Crate>Point` is private (`pub(crate)`), named on its brief's POINTS line, not on its listing".
3. profiling-beads/20-sdk.md: drop the four `query` points (rows at :12-15, the `SdkPoint::Query*` lines at :76-79) and the `metered`/`ActiveInstruments`/`active_instruments()` composition (:25-34, :39-68). Under settlement 6, `Linter::new` composes `GateKit`, `Linter::instrumented` takes the caller's kit, and the query calls take no kit. Keep `LinterNew` and `LinterLint`.
4. profiling.md 1.4 (`print_measurement` "prints, after the build-139 lines unchanged, the kit's `lines()`") and 1.1 rule 4: under settlement 6, `ryo::linter::print_measurement` is lint's no-argument re-export (edges/sdk api.txt:122) and holds no real kit. Say instead: "the `*_metered` image that built the real kit writes its `lines()` after `print_measurement`" (benchmarks bead .23).
5. tm-entries.md:449 (`test-only-features` scenario 1): `[dev-dependencies] idiomatic-sh-ryo-store = { .., features = ["crossings"] }` in the SDK no longer exists (settlement 5). Use `idiomatic-sh-ryo-measure = { workspace = true, features = ["fixtures"] }` in the SDK.
6. REVIEW-CHECKLIST.md D1 says "`nu-hex` 0.4.0 for application, outbound, inbound and edges", but PATTERN.md:72-73 gives the edges `sdk`/`cli` alone. Align D1 with PATTERN.md section 4.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:186 (allowlist gains `idiomatic-sh-ryo-tree`, `idiomatic-sh-ryo-measure`) |
