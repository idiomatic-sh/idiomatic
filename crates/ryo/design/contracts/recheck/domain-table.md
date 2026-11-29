# RECHECK 29 Nov: domain/table (briefs/RECHECK-29NOV.md)

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Beads: ryo-fmx3.1.13.23.4.166.1 (profiling-beads/1-table.md) and the parent epic ryo-fmx3.1.13.23.4.
Read: REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md, profiling-beads/1-table.md, and this
crate's api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv.
Scripts run from the contracts folder after the fixes, each silent for this crate: check-plain, check-types, check-di,
check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage, leaks, dataflow, tests-coverage,
`profiling.py static domain/table`; `stub-workspace.py` into a scratch workspace, then
`RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-table --all-targets` and `-p idiomatic-sh-ryo-probe`: 0 errors, 0 warnings.

How the `profiling.py outputs` lines are judged here: nothing is built yet, so no `by-crate.json` exists. An out-of-process
measure needs no code in the crate. Such a line is PASS when the brief's PROFILE DONE WHEN carries the `benchmark-collector
profile` and `profiling.py outputs` commands for this crate. A bench-measured line also needs the crate to have the bench the
profile runs. The script runs after the build. A point-measured line is judged against profiling.md section 3's cell for this
crate: `n` passes, and a gap (`·1`) with no point in the crate fails.

**Verdict: FAIL (N7, N8, N9, N34 left; each needs the shared profiling.md fix below).**

| # | Result | Where (file:line) | Note |
|---|---|---|---|
| A1 | PASS | domain/table/api.txt (# USE CASES, # PORTS, # FACTORIES, # NO LONGER PUBLIC in that order) | Script, silent |
| A2 | PASS | domain/table/api.txt:61, :99 | two contract concepts, each one trait named for its directory (`tables/` Tables, `store_factory/` StoreFactory); USE CASES holds only the words other crates' use cases name |
| A3 | PASS | domain/table/sheet.md:452 (Surface) | `Tables`, `StoreFactory` are declared here: operators, execute and project use them, and the store implements them; the sheet names them |
| A4 | PASS | stub workspace | the crate's stub and the probe type-check, 0 errors 0 warnings |
| A5 | PASS | domain/table/api.txt NO LONGER PUBLIC | every private line has its reason; stub compile |
| A6 | PASS | domain/table/api.txt:142-143 | no factory: an edge builds the store |
| A7 | PASS | domain/table/brief.md item 7, first DONE WHEN line | `listing-diff.py` command present |
| B1 | PASS | checks/check-plain.py | Script, silent |
| B2 | PASS | checks/check-plain.py | Script, silent |
| B3 | PASS | checks/check-types.py | Script, silent |
| B4 | PASS | stub workspace | stub compile |
| B5 | PASS | domain/table/api.txt:6-7, domain/table/sheet.md:700 | no `cols`/`cells`/`Vec<Vec<..>>`. `Vec<CellWord>` appears only on the fill's lent spare (`TableFill::take`/`column`, PATTERN.md section 8) |
| C1 | PASS | domain/table/sheet.md:436 (5j) | no service; `StoreFactory` is what callers take at `new` |
| C2 | PASS | checks/check-di.py | Script, silent |
| C3 | PASS | domain/table/api.txt:67-97 | each call takes the table, shape or reader it acts on |
| C4 | PASS | domain/table/api.txt:148 | callers are generic over `S: Tables`; no service here |
| C5 | PASS | tm-entries.md `static-domain-interfaces` | no `dyn` on this crate's interfaces (only `TableFill`, allowed) |
| C6 | PASS | domain/table/api.txt | names no concrete implementation of a collaborator |
| C7 | PASS | domain/table/tests.tsv:15, :26 | `CountingStore` is the fixture store; every contract case runs over it and over `Stores` |
| D1 | PASS | tm-entries.md (crate- and domain- entries) | `idiomatic.arch/domain@0.1.0` |
| D2 | PASS | checks/check-files.py | Script, silent |
| D3 | PASS | domain/table/sheet.md:370-402, :414 | contract concepts: interface.rs plus fixtures/contract.rs, no service.rs (PATTERN.md section 3); no I/O |
| D4 | PASS | domain/table/sheet.md:370-402 | no ignore; no catch-all name |
| D5 | PASS | domain/table/sheet.md IMPORTS = domain/table/brief.md item 3 | checks/check-graph.py silent |
| E1 | PASS | tm-violations.md | every row for this crate is FIXED |
| E2 | PASS | tm-entries.md:23-24 | `crate-table`, `domain-table` at crates/domain/idiomatic-sh-ryo-table |
| E3 | PASS | domain/table/brief.md item 6 | no rule of this crate hard-codes an old path, or its re-point is listed |
| E4 | PASS | domain/table/brief.md item 6; tm-entries.md:389 | `static-domain-interfaces` (dyn-allowed TableFill), `test-only-features` (table/fixtures), `no-default-trait-methods` drafted |
| F1 | PASS | domain/table/sheet.md section 7 row 18 | perf-gains.tsv row 18 names domain/table; kept by `Tables::Answers`/`answers`, `Packed`/`pack`/`renumber` |
| F2 | PASS | domain/table/api.txt:63, :86, :62 | `Reader<'t>: TableRead + Copy`, `ColumnRead: Copy`, `Table: Clone` a handle |
| F3 | PASS | domain/table/tests.tsv:9-15 | allocation and crossing cases listed (`reading_n_cells_allocates_nothing`, `crossings_count_each_call_once`, ..) |
| F4 | PASS | domain/table/brief.md:36-46 | gate cells, bar-cell rule with nf139, G1 +0.2%, both improvements with figure and cell |
| G1 | PASS | domain/table/sheet.md section 8 (8a-8c) | the images name no table type; benchmarks sheet: no `ryo_table` type |
| G2 | PASS | domain/table/brief.md item 9 OWNS: none | the crate produces no stderr key or tracing event the gate reads |
| H1 | PASS (fixed) | domain/table/sheet.md:13 | was "its rows, and its cells" |
| H2 | PASS | domain/table/sheet.md section 7, Aim 3 |  |
| I1 | PASS | checks/check-workorders.py | Script, silent |
| I2 | PASS | checks/coverage.py | 0 failures |
| I3 | PASS | domain/table/tests.tsv; checks/tests-coverage.py | every old test carried or restated; contract cases for the store's adapter (tests.tsv:26) |
| I4 | PASS (fixed) | domain/table/brief.md:84 | the `cargo bench` line had no bench to run; `benches/performance.rs` added (moves.tsv:36) |
| I5 | PASS | stub-workspace.py + cargo check | 0 errors, 0 warnings |
| J1 | PASS | checks/check-quotes.py | Script, silent |
| J2 | PASS | checks/check-ledger.py | Script, silent |
| J3 | PASS (fixed) | domain/table/summary.md:52-53, domain/table/sheet.md:85 | `renumber` showed `&[CellWord]` twice; now `FileRenumbering<'_>`, `WordRenumbering<'_>` as api.txt:75 |
| K1 | PASS | dataflow.dot:325-331 | the six interfaces are nodes; the store's `implements` edges |
| K2 | PASS | checks/dataflow.py | Script, silent |
| K3 | PASS | idiomatic-sh-ryo-probe | cold check with -D warnings, 0 errors 0 warnings |
| L1 | PASS | checks/leaks.py | Script, silent |
| L2 | PASS | checks/leaks.py | Script, silent |
| L3 | PASS | checks/leaks.py | names no relation or kind |
| L4 | PASS | checks/leaks.py + check-graph.py | Script, silent |
| M1 | PASS | domain/table/api.txt | logical cells only; a semantic family is new relations, no table line |
| M2 | PASS | domain/table/api.txt:95-97 | a fill is any writer (`TableFill`); nothing assumes the parser |
| M3 | PASS | domain/table/api.txt:66, :76 | `Packed` and `population` carry repository-wide inputs |
| M4 | PASS | domain/table/api.txt | no method assumes it runs only in the per-file phase |
| M5 | PASS | domain/table/api.txt | nothing semantic folded or dropped |
| N1 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N2 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N3 | PASS | profiling.md section 3 P3 `n` | no phase clock in this crate |
| N4 | PASS | profiling.md section 3 P4 `n` | not a start-up owner |
| N5 | PASS | profiling.md section 3 P5 `n` |  |
| N6 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N7 | FAIL | profiling.md section 3 row P7 (`tab` `·1`) | section 3 gives table a gap closed by points (M1), but the crate places no point. Its contract calls are timed at the store's `StorePoint`s. Shared fix below |
| N8 | FAIL | profiling.md section 3 row P8 (`tab` `·1`) | same as N7 |
| N9 | FAIL | profiling.md section 3 row P9 (`tab` `·1`) | same as N7 |
| N10 | PASS | profiling.md section 3 P11 `n` | runs no workers |
| N11 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N12 | PASS | domain/table/brief.md item 7, the PRICE_BY_CRATE=1 line | the command is carried; the +0.2% is the integrator's gate |
| N13 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N14 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N15 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N16 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N17 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N18 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N19 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N20 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N21 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N22 | PASS | domain/table/tests.tsv:13, :6 | `set_calls_allocate_per_set_not_per_cell` (same count at N = 1,000 and 100,000), main's allocation test restated |
| N23 | PASS | domain/table/tests.tsv:10, :14 | reads allocate nothing; `crossings_count_each_call_once` proves the counter execute and project use |
| N24 | PASS | profiling.md section 3 P25 `n` | keeps no answers past the run |
| N25 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N26 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N27 | PASS | domain/table/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N28 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N29 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N30 | PASS | profiling.md section 3 P31 `n` |  |
| N31 | PASS | profiling.md section 3 P32 `n` | feeds no session counter |
| N32 | PASS | profiling.md section 3 P33 `n` |  |
| N33 | PASS | profiling.md section 3 P34 `n` | makes no rows at a point |
| N34 | FAIL | profiling.md section 3 row P35 (`tab` `·1`) | same as N7: no outcome point here (the one refusal, `Shape::column_number`, is private and counted at the caller's prepare point) |
| N35 | PASS (fixed) | domain/table/brief.md:79 | was no bench; now four benches at N and 4N with the three growth measures |
| N36 | PASS (fixed) | domain/table/brief.md:79, domain/table/moves.tsv:36 | the crate's own code (`Shape`, `WordMap`) benched; the contract's calls by the store's bench through `Stores` |
| N37 | PASS | profiling.md section 3 P38 `n` | compiles no rules |
| N38 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N39 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N40 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the clock slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N41 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the allocations slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N42 | PASS | domain/table/brief.md item 9 POINTS: none | no `<crate>_enters_every_point` owed with no points; profiling.py static silent |
| N43 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the trace slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N44 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the instructions slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N45 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the samples slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N46 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the heap slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N47 | PASS | domain/table/brief.md item 9 POINTS: none | no point drives the hardware slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N48 | PASS | domain/table/brief.md item 9 OWNS: none | reads no run counter |
| N49 | PASS | domain/table/api.txt:142-143 | no constructor; profiling.py static silent |
| N50 | PASS | profiling.py static | POINTS none: no `<Crate>Point` owed; no `PointName(` on the listing |
| N51 | PASS | domain/table/brief.md item 9 NOT MEASURED AT A POINT; domain/table/sheet.md PROFILING section | one line per per-cell, per-row, per-element or per-token place |
| N52 | PASS | domain/table/brief.md item 9 SWAPPABLE PARTS = profiling-beads/1-domain/table.md | matches the locked spec |
| N53 | PASS (fixed) | domain/table/moves.tsv:28, :32, domain/table/sheet.md:552-556 | the crate defined its own `CountingAllocator` in fixtures/allocations.rs, an allocator counter beside ryo_measure's (settlement 4). Dropped; tests/allocations.rs uses ryo_measure's as a dev-dependency |
| N54 | PASS | domain/table/brief.md item 9 | composes nothing; G1, G4 and G5 are the gate's over the images |
| N55 | PASS | domain/table/brief.md item 9 LANDING GATE: none | no per-step point |
| N56 | PASS | domain/table/brief.md item 9 | profiling.py static silent |
| N57 | PASS | profiling.py static | silent: the script asks it only of crates that take the kit. The checklist line's text asks it of every crate but measure and the tools. This crate's `[dependencies]` stay free of measure; it has a dev-dependency on measure for the CountingAllocator only (see shared-file changes) |
| N58 | PASS | profiling.py static | Script, silent |
| N59 | PASS | domain/table/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands |

## Fixes made (in domain/table, each tagged `[changed: RECHECK 29 Nov: ..]`)
- N53: `src/tables/fixtures/allocations.rs` (this crate's own `CountingAllocator`, `AllocationCount`) removed. The allocation
  binary counts through `ryo_measure::fixtures::allocation::service::CountingAllocator` (settlement 4), a dev-dependency.
  Changed: moves.tsv:28, :32 and :36; tests.tsv:15; brief.md items 1, 3 and 9 (MAY IMPORT gains); sheet.md 5t Files, 6e and
  the PROFILING section.
- N35, N36, I4: `benches/performance.rs` added (moves.tsv:36, in the removed row's place). It benches `shape/from`,
  `shape/columns`, `word_map/new` and `word_map/own` at N and 4N. The contract's calls are benched by the store. Changed:
  brief.md item 9 BENCH, summary.md "How it is measured", sheet.md PROFILING.
- J3: the `renumber` signature in summary.md:52 and sheet.md:85 now matches api.txt:75.
- H1: sheet.md:13 "its rows, and its cells" now reads "its rows, its cells".

## Shared-file changes needed (not edited here)
- profiling.md section 3, rows P7, P8, P9 and P35, column `tab`: `·1` should become `n`, with the note "table takes no kit
  (settlement 2): its contract calls are timed at the implementer's points (`StorePoint`, outbound/store)". This closes N7,
  N8, N9 and N34. The other fix would be for table to take a kit, but it has no service to take one (see the owner finding).
- REVIEW-CHECKLIST.md N57: the line says every crate but measure and the tools names `measure` in IMPORTS and MAY IMPORT.
  `checks/profiling.py` asks it only of crates whose TAKES INSTRUMENTS is not `none:`. One of the two should change. Suggested
  text: "(every crate that takes the kit; a crate that takes none names it only as a dev-dependency for `CountingAllocator`)".
- profiling-beads/1-table.md, "Removed profiling code", CONFLICT item: its pick puts the counter in tools/profile_tools.
  Settlement 4 supersedes that pick; the pages now use ryo_measure's fixture. Annotate the line.

## Owner finding: "takes no kit"
Agree. table has no service and no code that runs per file, step, worker or request. Its only code is two values, `Shape`
and `WordMap`. The struct that is injected is the store, which implements this contract: `Stores::new` takes the kit, and
`store.tables.*`, `store.writer.*` and `store.fill.*` points cover every contract call (outbound/store/brief.md POINTS).


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| N7 | PASS | profiling.md:242 (`tab` `n`), notes after :276 ("table takes no kit (settlement 2): its contract calls are timed at the implementer's points (`StorePoint`)") |
| N8 | PASS | profiling.md:243 (`tab` `n`) |
| N9 | PASS | profiling.md:244 (`tab` `n`) |
| N34 | PASS | profiling.md:269 (`tab` `n`) |
