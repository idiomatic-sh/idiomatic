# Recheck 29 Nov: domain/measure

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Bead ryo-fmx3.1.13.23.4.166.22 (locked spec profiling-beads/22-measure.md), epic ryo-fmx3.1.13.23.4. Brief: briefs/RECHECK-29NOV.md.
Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph (22 sheets,
measure among them), check-workorders, check-quotes, check-ledger, leaks, dataflow, coverage (0 failures),
`profiling.py static domain/measure` (nothing printed). Stub workspace (`checks/stub-workspace.py`, 30 crates and the probe)
with `RUSTFLAGS='-D warnings' cargo check` of all 31 packages `--all-targets`: 0 errors, 0 warnings. Measure is not an engine
crate for section N (it defines the kit: profiling.md section 8): a line about a crate's own points or services is `n` with
that reason. "build-time" = runs on the built crate; PASS means the brief carries the command with its expected result.

**Verdict: FAIL** (K1 needs a shared-file change; every line inside the crate's folder passes).

| # | Result | Decides it |
|---|---|---|
| A1 | PASS | api.txt:22 USE CASES, :89 PORTS, :143 FACTORIES, :283 NO LONGER PUBLIC |
| A2 | PASS | api.txt:23 `Instruments`, the one concept trait, named for `instruments/`; the tool traits are contract concepts (PORTS), as table's `Tables` |
| A3 | PASS | api.txt:89-136: the nine tool contracts, used by every crate through the kit (sheet.md:171) |
| A4 | PASS | stub compile 0/0: a tool adapter needs only the listed trait, `PointName`, `RowsIn`, `RowsOut`, `MeterLines` |
| A5 | PASS | api.txt:283-285: a new crate; the withdrawn drafts named |
| A6 | PASS | api.txt:144-206: one `new` per Off; `Kit::all_off` (:221) composed by the edges (`GateKit`) and tests |
| A7 | PASS | brief.md:25 listing-diff with `--features fixtures` |
| B1 | PASS | check-plain 0; sheet.md:116 (`leave` takes rows, no `Option`) |
| B2 | PASS | check-plain 0; every number and text a named newtype (`RowsIn(pub u64)`, `PointName(pub &'static str)`, `ThreadCpu(pub f64)`) |
| B3 | PASS | check-types 0 defined twice |
| B4 | PASS | stub compile |
| B5 | PASS | no layout word in a signature |
| C1 | PASS | no service with collaborators; the slots go into `Kit` through `with_<tool>` (api.txt:222-230) |
| C2 | PASS | check-di: nothing printed |
| C3 | PASS | `enter`/`leave`/`outcome` take only the point and the rows (api.txt:43-45) |
| C4 | PASS | `Kit`'s nine slots are its value's parameters, named once as `Instruments`' associated types (api.txt:24-33), the owner's one kit (sheet.md:179-180) |
| C5 | PASS | no `dyn`; sheet.md:115 |
| C6 | PASS | no concrete tool named; the real ones are in tools/profile_tools and scheduler |
| C7 | PASS | an Off is a unit struct with empty methods; tests.tsv:6 drives the kit through recording tools |
| D1 | PASS | tm-entries.md:639 `domain-measure` (`idiomatic.arch/domain`) |
| D2 | PASS | check-files: nothing printed |
| D3 | PASS | sheet.md:123-132: one trait per concept, its Off in service.rs, no I/O |
| D4 | PASS | small files, no catch-all name |
| D5 | PASS | check-graph 0; sheet.md:168 `IMPORTS: none` = brief.md:13 |
| E1 | PASS | no tm-violations.md row (a new crate) |
| E2 | PASS | tm-entries.md:638-640 at the new path (see shared change 2 for the other domain crates) |
| E3 | PASS | no old path |
| E4 | PASS | tm-entries.md 10b: `measure-is-pure`, `every-tool-has-off` and the three service rules drafted with intent and globs |
| F1 | PASS | no perf-gains row names it (sheet.md section 7) |
| F2 | PASS | n: holds no hot data |
| F3 | PASS | n: touches no hot data |
| F4 | PASS (fixed) | brief.md:17-21: G1, G4, "none"; was FAIL: no bar-cell rule; brief.md:19 added |
| G1 | PASS | every image links it through `GateKit`; no benchmark changes what it measures |
| G2 | PASS | the RunCounters slot keeps `CHECK_SESSION` as build 139 (api.txt:131-136) |
| H1 | PASS (fixed) | api.txt:8 said "the injected measuring kit and its typed points"; now one thing, as sheet.md:15-21 |
| H2 | PASS | no lever |
| I1 | PASS | check-workorders: nothing printed |
| I2 | PASS | coverage.py 0 failures; moves.tsv all new |
| I3 | PASS (fixed) | no old test; `tool_contract` (api.txt:259) had no row run by the crate's own adapters: tests.tsv:15 `all_off_passes_the_tool_contract` |
| I4 | PASS (fixed) | brief.md:25-30, :42-44: commands with results; brief.md:26's result now after the command |
| I5 | PASS | stub compile 0/0 |
| J1 | PASS | check-quotes 0 (sheet.md:37) |
| J2 | PASS | check-ledger 0 |
| J3 | PASS (fixed) | summary.md said `Kit::all_off()` is the product's kit (it is `GateKit`), 9 test rows, and that `service-takes-instruments` holds it; api.txt's header called `GateKit` the edges' and the SDK's; corrected |
| K1 | FAIL (shared) | dataflow.dot holds the kit, the nine ports and their Offs, but no edge `builds` `Kit::all_off` (n175): checks/dataflow_paths.py `_LINT_PARTS` omits it though the probe composes it (:266-269) |
| K2 | PASS | dataflow.py 0 failures |
| K3 | PASS | probe `cargo check -D warnings` 0/0 |
| L1 | PASS | leaks.py 0; point names are `<crate>.<concept>.<point>`, never a language word (api.txt:47) |
| L2 | PASS | leaks.py 0 |
| L3 | PASS | leaks.py 0 |
| L4 | PASS | leaks.py 0 |
| M1 | PASS | a semantic phase is measured by a new point of its crate; no shape here changes |
| M2 | PASS | nothing about relations |
| M3 | PASS | nothing per file |
| M4 | PASS | points are per call, file, job or step, any phase |
| M5 | PASS | nothing folded |
| N1 | PASS (fixed) | build-time: brief.md:43-44 (the crate's profile and `outputs` were missing) |
| N2 | PASS (fixed) | build-time: as N1 |
| N3 | PASS | n: produces no phase clock; defines the RunCounters contract they read (api.txt:131-136) |
| N4 | PASS | n |
| N5 | PASS | n |
| N6 | PASS (fixed) | build-time: brief.md:44 |
| N7 | PASS | n: no point of its own; the clock contract carries off-CPU (api.txt:90) |
| N8 | PASS (fixed) | n for points; was FAIL: the METER row this crate defines was `METER\t<tool>\t<point>\t..` (api.txt:76, sheet.md:104), but profiling.md 1.4 and checks/profiling.py:295-307 read `METER\t<point>\t<crate>\t<tool>\t..`; corrected |
| N9 | PASS | n: no point of its own |
| N10 | PASS | n |
| N11 | PASS (fixed) | build-time: brief.md:44 |
| N12 | PASS (fixed) | brief.md:30 the `PRICE_BY_CRATE=1` loop over every crate (G1 with the gate kit) |
| N13 | PASS (fixed) | build-time: brief.md:44 |
| N14 | PASS (fixed) | build-time |
| N15 | PASS (fixed) | build-time |
| N16 | PASS (fixed) | build-time; the hardware contract writes `unsupported` (api.txt:126) |
| N17 | PASS (fixed) | build-time |
| N18 | PASS (fixed) | build-time |
| N19 | PASS (fixed) | build-time |
| N20 | PASS (fixed) | build-time |
| N21 | PASS (fixed) | build-time |
| N22 | PASS | n: not on the per-file path; tests.tsv:7 (Off lines allocate nothing) |
| N23 | PASS | n: touches no cell |
| N24 | PASS | n |
| N25 | PASS (fixed) | build-time: brief.md:43-44 |
| N26 | PASS (fixed) | build-time |
| N27 | PASS (fixed) | build-time |
| N28 | PASS (fixed) | build-time; a domain crate with no I/O: 0 |
| N29 | PASS (fixed) | build-time; 0 |
| N30 | PASS | n |
| N31 | PASS | n: feeds no counter; RunCounters is the contract |
| N32 | PASS | n |
| N33 | PASS | n: no point; `leave` carries rows in and out for every crate (api.txt:44) |
| N34 | PASS | n: no point; `outcome` (api.txt:45) is how every crate counts its answers |
| N35 | PASS | profiling.py static; brief.md:39-40 at N and 4N |
| N36 | PASS (fixed) | brief.md:39 adds `all_off_outcome`, `all_off_lines` (the use case's other methods) beside the enter/leave probes |
| N37 | PASS | n |
| N38 | PASS (fixed) | build-time |
| N39 | PASS (fixed) | build-time |
| N40 | PASS (fixed) | the clock slot exists with its Off (api.txt:90-94, :144-150); the row format it prints is corrected (N8) |
| N41 | PASS | the allocations slot and Off (api.txt:95-99, :151-157) |
| N42 | PASS | n: POINTS none (brief.md:35); `RecordingCounts`, `RecordingKit` and `reports_every_point` that every crate's test uses are here (api.txt:232-258) |
| N43 | PASS | the trace slot and Off (api.txt:106-110, :165-171) |
| N44 | PASS | the instructions slot and Off (api.txt:111-115, :172-178) |
| N45 | PASS | the samples slot and Off (api.txt:116-120, :179-185) |
| N46 | PASS | the heap slot and Off (api.txt:121-125, :186-192) |
| N47 | PASS | the hardware slot and Off (api.txt:126-130, :193-199) |
| N48 | PASS | the RunCounters slot with `thread_cpu` (api.txt:131-136, :200-206) |
| N49 | PASS | n: defines the kit (profiling.py excludes it; tm-entries.md:646 excludes it from `service-takes-instruments`) |
| N50 | PASS | n: POINTS none |
| N51 | PASS | n |
| N52 | PASS | SWAPPABLE none (brief.md:37): the slots are the swappable parts, each chosen by `with_<tool>` |
| N53 | PASS | names no real tool; the counting allocator and recorder are under `fixtures` (api.txt:231-281, settlement 4) |
| N54 | PASS (fixed) | brief.md:29 now includes the release `ryo` (G5 lists it); :30 G1 |
| N55 | PASS | n: no per-step point |
| N56 | PASS | brief.md:33-44 |
| N57 | PASS | profiling.py static check 10: api.txt names no other `ryo_` library, IMPORTS none |
| N58 | PASS | profiling.py static; the withdrawn designs only in api.txt:284-285's comment |
| N59 | PASS (fixed) | build-time: brief.md:44 |

## Fixes made (all tagged `[changed: RECHECK 29 Nov: <id>: ..]` or `[new: RECHECK 29 Nov: ..]`)

- api.txt: Owns in one thing (H1); `ryo_scheduler::GateKit` named where the header said the edges' or the SDK's (J3); cross_file
  among the `run_counters().thread_cpu()` readers (J3); the METER row `METER\t<point>\t<crate>\t<tool>\t..` (N8, N40).
- brief.md: the bar-cell rule (F4); 13 tests and the result after the test command (I3, I4); the release `ryo` in the nm line
  (N54); the `PRICE_BY_CRATE` loop (N12); the crate's profile and `outputs` commands (N1, N2, N6-N29, N59); two benches (N36).
- tests.tsv: `all_off_passes_the_tool_contract` (I3).
- sheet.md: the METER row (N8) and the benches (N36).
- summary.md: `Kit::all_off` against `GateKit`, the test count, the rules that hold the crate (J3).

## Shared-file changes needed (not edited)

1. checks/dataflow_paths.py `_LINT_PARTS`: add `"ryo_measure::instruments::kit::value::Kit::all_off"` (and the scheduler's
   `GateKit` factory the probe calls) so the edges' `builds` edge reaches the kit (K1).
2. tm-entries.md:12: `domain-packages` lacks `"idiomatic-sh-ryo-measure"` though `domain-libraries` and `internal-packages`
   have it; every other domain crate imports measure, so its `domain` spec (which reads `domain-packages`) may refuse it.
3. profiling-beads/22-measure.md:75 still writes the METER row as `METER\t<tool>\t<point>\t..`; change to profiling.md 1.4's
   `METER\t<point>\t<crate>\t<tool>\t..`, the form `checks/profiling.py` reads.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| K1 | PASS | checks/dataflow_paths.py:16-17 (`_LINT_PARTS`); dataflow.dot:307 (3 `builds` edges, from `ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`) for `Kit::all_off`; `thread_cpu` (GateKit's factory) dataflow.dot:114 |
