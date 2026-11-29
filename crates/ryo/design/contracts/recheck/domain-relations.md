# RECHECK 29 Nov: domain/relations (briefs/RECHECK-29NOV.md)

Beads: ryo-fmx3.1.13.23.4.166.4 (profiling-beads/4-relations.md) and the parent epic ryo-fmx3.1.13.23.4.
Read: REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md, profiling-beads/4-relations.md, and this
crate's api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv.
Scripts run from the contracts folder after the fixes, each silent for this crate: check-plain, check-types, check-di,
check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage, leaks, dataflow, tests-coverage,
`profiling.py static domain/relations`; `stub-workspace.py` into a scratch workspace, then
`RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-relations --all-targets` and `-p idiomatic-sh-ryo-probe`: 0 errors, 0 warnings.

How the `profiling.py outputs` lines are judged here: nothing is built yet, so no `by-crate.json` exists. An out-of-process
measure needs no code in the crate. Such a line is PASS when the brief's PROFILE DONE WHEN carries the `benchmark-collector
profile` and `profiling.py outputs` commands for this crate. A bench-measured line also needs the crate to have the bench the
profile runs. The script runs after the build. A point-measured line is judged against profiling.md section 3's cell for this
crate: `n` passes, and a gap (`·1`) with no point in the crate fails.

**Verdict: FAIL (N7, N8, N9, N34 left; each needs the shared profiling.md fix below).**

| # | Result | Where (file:line) | Note |
|---|---|---|---|
| A1 | PASS | domain/relations/api.txt (# USE CASES, # PORTS, # FACTORIES, # NO LONGER PUBLIC in that order) | Script, silent |
| A2 | PASS | domain/relations/api.txt:47, :165, :192, :297, :430 | one trait per concept named for its directory: Catalog, Description, Terms, Cells, RowWriter (with its handles Term, Rows; the collection trait RelationsItem) |
| A3 | PASS | domain/relations/api.txt:407-452 | RelationsItem, Term, RowWriter, Rows: implemented by the languages and the language crate, used by several crates, declared here |
| A4 | PASS | stub workspace | the crate's stub and the probe type-check, 0 errors 0 warnings |
| A5 | PASS | domain/relations/api.txt NO LONGER PUBLIC | every private line has its reason; stub compile |
| A6 | PASS | domain/relations/api.txt:453-477; checks/stub-workspace.py:977, :1042 | one factory per unit service (`Default`), composed at the edges |
| A7 | PASS | domain/relations/brief.md item 7, first DONE WHEN line | `listing-diff.py` command present |
| B1 | PASS | checks/check-plain.py | Script, silent |
| B2 | PASS | checks/check-plain.py | Script, silent |
| B3 | PASS | checks/check-types.py | Script, silent |
| B4 | PASS | stub workspace | stub compile |
| B5 | PASS | domain/relations/sheet.md:644 | `FactColumn`, `ColumnsView`, `Bits` removed; `columns()` names logical columns |
| C1 | PASS | domain/relations/api.txt:475-480 (comment) | callers hold `R: Catalog` (and the others) as type parameters, built at the edge |
| C2 | PASS | checks/check-di.py | Script, silent |
| C3 | PASS | domain/relations/api.txt:47-300 | each call takes the relation, column, term or cell it answers |
| C4 | PASS | domain/relations/api.txt | unit services, no collaborators |
| C5 | PASS | tm-entries.md `static-domain-interfaces` | no `dyn` on this crate's interfaces (only `TableFill`, allowed) |
| C6 | PASS | domain/relations/api.txt | names no concrete implementation of a collaborator |
| C7 | PASS | domain/relations/tests.tsv:122 | row_writer fixture sink and its contract cases |
| D1 | PASS | tm-entries.md (crate- and domain- entries) | `idiomatic.arch/domain@0.1.0` |
| D2 | PASS | checks/check-files.py | Script, silent |
| D3 | PASS | domain/relations/sheet.md:461-521 | concepts each interface.rs plus service.rs; form/ crate-private; no I/O |
| D4 | PASS | domain/relations/sheet.md:515-518 | kept under 400 by `form/` and `description/types.rs`; no ignore |
| D5 | PASS | domain/relations/sheet.md IMPORTS = domain/relations/brief.md item 3 | checks/check-graph.py silent |
| E1 | PASS | tm-violations.md | every row for this crate is FIXED |
| E2 | PASS | tm-entries.md:47-48 |  |
| E3 | PASS | domain/relations/brief.md item 6 | no rule of this crate hard-codes an old path, or its re-point is listed |
| E4 | PASS | domain/relations/brief.md:65-72; tm-entries.md:389 | `catalog-lists-every-item` re-pointed, `test-only-features` lists relations/fixtures |
| F1 | PASS (fixed) | domain/relations/sheet.md section 7 row 56; domain/relations/brief.md:56-57 | perf-gains.tsv row 56 names domain/relations and the sheet had no line for it |
| F2 | PASS | domain/relations/brief.md:58-59 | every lookup a compile-time match; `columns` a static slice |
| F3 | PASS | domain/relations/tests.tsv:118 | `columns_answer_a_static_slice` (now alone in tests/allocations.rs, N53) |
| F4 | PASS | domain/relations/brief.md:56-64 | gate cells, bar-cell rule, G1 +0.2%, "none of its own" |
| G1 | PASS | domain/relations/sheet.md section 8 | python `fillers` and the growth harness keep their names |
| G2 | PASS | domain/relations/brief.md item 9 OWNS: none | the crate produces no stderr key or tracing event the gate reads |
| H1 | PASS (fixed) | domain/relations/sheet.md:21 | was "down to the words and typed cells" |
| H2 | PASS | domain/relations/sheet.md section 7, Aim 3 |  |
| I1 | PASS | checks/check-workorders.py | Script, silent |
| I2 | PASS | checks/coverage.py | 0 failures |
| I3 | PASS | domain/relations/tests.tsv; checks/tests-coverage.py | RowWriter contract cases for outbound/language's writer (tests.tsv:122) |
| I4 | PASS | domain/relations/brief.md:73-83, :114-117 |  |
| I5 | PASS | stub-workspace.py + cargo check | 0 errors, 0 warnings |
| J1 | PASS | checks/check-quotes.py | Script, silent |
| J2 | PASS | checks/check-ledger.py | Script, silent |
| J3 | PASS | domain/relations/summary.md:28-108 | matches the listing (Description without `summary`, tree_reading, Cells) |
| K1 | PASS | dataflow.dot:347-360 |  |
| K2 | PASS | checks/dataflow.py | Script, silent |
| K3 | PASS | idiomatic-sh-ryo-probe | cold check with -D warnings, 0 errors 0 warnings |
| L1 | PASS | checks/leaks.py | Script, silent |
| L2 | PASS | checks/leaks.py | Script, silent |
| L3 | PASS | domain/relations/sheet.md:529-543 (5L) | one-language relations left for their languages; `tree_reading` replaces name matches; leaks.py silent |
| L4 | PASS | checks/leaks.py + check-graph.py | Script, silent |
| M1 | PASS | domain/relations/sheet.md section 7, Aim 3 | a semantic family is additive catalog items (L28); no contract shape change |
| M2 | PASS | domain/relations/api.txt (FactForm::Filled) | a filled relation can come from any filler, a type checker included |
| M3 | PASS | domain/relations/api.txt (RowScope) | `scope_of` declares project-wide relations |
| M4 | PASS | domain/relations/api.txt | no method assumes it runs only in the per-file phase |
| M5 | PASS | domain/relations/api.txt | nothing semantic folded or dropped |
| N1 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N2 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N3 | PASS | profiling.md section 3 P3 `n` | no phase clock in this crate |
| N4 | PASS | profiling.md section 3 P4 `n` | not a start-up owner |
| N5 | PASS | profiling.md section 3 P5 `n` |  |
| N6 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N7 | FAIL | profiling.md section 3 row P7 (`rel` `·1`) | section 3 gives relations a gap closed by points (M1), and O7 still says its catalog is measured through the kit. The locked spec places no point (every call per element). Shared fix below |
| N8 | FAIL | profiling.md section 3 row P8 (`rel` `·1`) | same as N7 |
| N9 | FAIL | profiling.md section 3 row P9 (`rel` `·1`) | same as N7 |
| N10 | PASS | profiling.md section 3 P11 `n` | runs no workers |
| N11 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N12 | PASS | domain/relations/brief.md item 7, the PRICE_BY_CRATE=1 line | the command is carried; the +0.2% is the integrator's gate |
| N13 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N14 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N15 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N16 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N17 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N18 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N19 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N20 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N21 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N22 | PASS | profiling.md section 3 P23 `n` | not on the per-file path |
| N23 | PASS | profiling.md section 3 P24 `n` |  |
| N24 | PASS | profiling.md section 3 P25 `n` | keeps no answers past the run |
| N25 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N26 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N27 | PASS | domain/relations/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N28 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N29 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N30 | PASS | profiling.md section 3 P31 `n` |  |
| N31 | PASS | profiling.md section 3 P32 `n` | feeds no session counter |
| N32 | PASS | profiling.md section 3 P33 `n` |  |
| N33 | PASS | profiling.md section 3 P34 `n` | makes no rows at a point |
| N34 | FAIL | profiling.md section 3 row P35 (`rel` `·1`) | same as N7 (`relation_named` Found/NotARelation is per name at load, under rule 3) |
| N35 | PASS | domain/relations/brief.md:110 |  |
| N36 | PASS (fixed) | domain/relations/brief.md:110 | `Cells` was missing; every method of the four services now has a bench |
| N37 | PASS | profiling.md section 3 P38 `n` | compiles no rules |
| N38 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N39 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N40 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the clock slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N41 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the allocations slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N42 | PASS | domain/relations/brief.md item 9 POINTS: none | no `<crate>_enters_every_point` owed with no points; profiling.py static silent |
| N43 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the trace slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N44 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the instructions slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N45 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the samples slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N46 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the heap slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N47 | PASS | domain/relations/brief.md item 9 POINTS: none | no point drives the hardware slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N48 | PASS | domain/relations/brief.md item 9 OWNS: none | reads no run counter |
| N49 | PASS | domain/relations/api.txt:453-477 | four field-less unit services, each interface crossed per element (settlement 3's scope) |
| N50 | PASS | profiling.py static | POINTS none: no `<Crate>Point` owed; no `PointName(` on the listing |
| N51 | PASS | domain/relations/brief.md item 9 NOT MEASURED AT A POINT; domain/relations/sheet.md PROFILING section | one line per per-cell, per-row, per-element or per-token place |
| N52 | PASS | domain/relations/brief.md item 9 SWAPPABLE PARTS = profiling-beads/4-domain/relations.md | matches the locked spec |
| N53 | PASS (fixed) | domain/relations/tests.tsv:118, domain/relations/moves.tsv:469 | the test counted with an unnamed allocator inside catalog/service_test.rs. Now ryo_measure's CountingAllocator (settlement 4), alone in tests/allocations.rs |
| N54 | PASS | domain/relations/brief.md item 9 | composes nothing; G1, G4 and G5 are the gate's over the images |
| N55 | PASS | domain/relations/brief.md item 9 LANDING GATE: none | no per-step point |
| N56 | PASS | domain/relations/brief.md item 9 | profiling.py static silent |
| N57 | PASS | profiling.py static | silent: the script asks it only of crates that take the kit. The checklist line's text asks it of every crate but measure and the tools. This crate's `[dependencies]` stay free of measure; it has a dev-dependency on measure for the CountingAllocator only (see shared-file changes) |
| N58 | PASS | profiling.py static | Script, silent |
| N59 | PASS | domain/relations/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands |

## Fixes made (in domain/relations, each tagged `[changed: RECHECK 29 Nov: ..]`)
- N53, F3: `columns_answer_a_static_slice` moved to `tests/allocations.rs` (moves.tsv:469, the last row), counted by
  ryo_measure's `CountingAllocator` (settlement 4). It was in catalog/service_test.rs, where a global allocator counts every
  unit test beside it. Changed: tests.tsv:118, moves.tsv:439 (Cargo.toml), brief.md items 1 (467 rows) and 3, sheet.md 5t,
  9 and PROFILING.
- N36: brief.md item 9 BENCH gains `Cells`.
- F1: perf-gains.tsv row 56 added to sheet.md section 7 and to brief.md item 5.
- H1: sheet.md:21 "down to the words and typed cells" now reads "down to the typed cells".

## Shared-file changes needed (not edited here)
- profiling.md section 3, rows P7, P8, P9 and P35, column `rel`: `·1` should become `n`, with the note "every catalog call
  answers one element (settlement 2)". Section 7 O7's pick ("relations' catalog .. through the kit's points") should be
  annotated "relations: none, settlement 2". This closes N7, N8, N9 and N34.
- Callers' profiling beads: profiling-beads/4-relations.md assigns `declared_terms` and `words_of` to their callers' points,
  and its DONE WHEN greps for them. Neither appears in any caller bead. Name them in 10-execute.md, 12-language.md and
  8-programs.md.
- REVIEW-CHECKLIST.md N57: the text and the script disagree (see domain-table.md).

## Owner finding: "takes no kit"
Agree. The four services (`CatalogService`, `DescriptionService`, `TermsService`, `CellsService`) are field-less
`Copy + Default` units, already injected at the edges. Every call answers one catalog element with a match arm or a static
slice. Rule 3 forbids a point inside such a call, so a kit held there would never be called: a hollow field. Two loose ends:
profiling.md O7 still says the catalog is measured through the kit, and the two list walks (`declared_terms`, `words_of`)
have no named point in any caller yet.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| N7 | PASS | profiling.md:242 (`rel` `n`), notes after :276 ("every catalog call answers one element (settlement 2)"); O7 annotated "relations: none, settlement 2" (profiling.md section 7) |
| N8 | PASS | profiling.md:243 (`rel` `n`) |
| N9 | PASS | profiling.md:244 (`rel` `n`) |
| N34 | PASS | profiling.md:269 (`rel` `n`); callers name `declared_terms`, `words_of` (profiling-beads/10-execute.md, 12-language.md Parts tables; execute and language briefs POINTS) |
