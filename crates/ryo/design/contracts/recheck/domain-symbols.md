# RECHECK 29 Nov: domain/symbols (briefs/RECHECK-29NOV.md)

Beads: ryo-fmx3.1.13.23.4.166.3 (profiling-beads/3-symbols.md) and the parent epic ryo-fmx3.1.13.23.4.
Read: REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md, profiling-beads/3-symbols.md, and this
crate's api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv.
Scripts run from the contracts folder after the fixes, each silent for this crate: check-plain, check-types, check-di,
check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage, leaks, dataflow, tests-coverage,
`profiling.py static domain/symbols`; `stub-workspace.py` into a scratch workspace, then
`RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-symbols --all-targets` and `-p idiomatic-sh-ryo-probe`: 0 errors, 0 warnings.

How the `profiling.py outputs` lines are judged here: nothing is built yet, so no `by-crate.json` exists. An out-of-process
measure needs no code in the crate. Such a line is PASS when the brief's PROFILE DONE WHEN carries the `benchmark-collector
profile` and `profiling.py outputs` commands for this crate. A bench-measured line also needs the crate to have the bench the
profile runs. The script runs after the build. A point-measured line is judged against profiling.md section 3's cell for this
crate: `n` passes, and a gap (`·1`) with no point in the crate fails.

**Verdict: PASS (every line; the callers' point names are a shared-file item).**

| # | Result | Where (file:line) | Note |
|---|---|---|---|
| A1 | PASS | domain/symbols/api.txt (# USE CASES, # PORTS, # FACTORIES, # NO LONGER PUBLIC in that order) | Script, silent |
| A2 | PASS | domain/symbols/api.txt:45, :48 | two concepts, Intern and Lookup, each named for its directory |
| A3 | PASS | domain/symbols/api.txt:88-90 | no port |
| A4 | PASS | stub workspace | the crate's stub and the probe type-check, 0 errors 0 warnings |
| A5 | PASS | domain/symbols/api.txt NO LONGER PUBLIC | every private line has its reason; stub compile |
| A6 | PASS | domain/symbols/api.txt:91-98 | no factory |
| A7 | PASS | domain/symbols/brief.md item 7, first DONE WHEN line | `listing-diff.py` command present |
| B1 | PASS | checks/check-plain.py | Script, silent |
| B2 | PASS | checks/check-plain.py | Script, silent |
| B3 | PASS | checks/check-types.py | Script, silent |
| B4 | PASS | stub workspace | stub compile |
| B5 | PASS | domain/symbols/sheet.md:487 | no layout word |
| C1 | PASS | domain/symbols/api.txt | no service; values are lent per call (PATTERN.md section 7, the lend) |
| C2 | PASS | checks/check-di.py | Script, silent |
| C3 | PASS | domain/symbols/api.txt:46-60 | each call takes the text or id it acts on |
| C4 | PASS | domain/symbols/api.txt | no service holds a collaborator |
| C5 | PASS | tm-entries.md `static-domain-interfaces` | no `dyn` on this crate's interfaces (only `TableFill`, allowed) |
| C6 | PASS | domain/symbols/api.txt | names no concrete implementation of a collaborator |
| C7 | PASS | domain/symbols/sheet.md:415-417 | the fixture is the real value, built in a few calls (PATTERN.md section 5, test 3) |
| D1 | PASS | tm-entries.md (crate- and domain- entries) | `idiomatic.arch/domain@0.1.0` |
| D2 | PASS | checks/check-files.py | Script, silent |
| D3 | PASS | domain/symbols/sheet.md:391-414 | two concepts, interface.rs plus service.rs on the values; no I/O |
| D4 | PASS | domain/symbols/sheet.md:391-414 | no ignore |
| D5 | PASS | domain/symbols/sheet.md IMPORTS = domain/symbols/brief.md item 3 | checks/check-graph.py silent |
| E1 | PASS | tm-violations.md | every row for this crate is FIXED |
| E2 | PASS | tm-entries.md:39-40 |  |
| E3 | PASS | domain/symbols/brief.md item 6 | no rule of this crate hard-codes an old path, or its re-point is listed |
| E4 | PASS | domain/symbols/brief.md item 6 | `static-domain-interfaces`, `no-cell-copies` drafted (no fixtures feature here) |
| F1 | PASS | domain/symbols/brief.md:37-51; domain/symbols/sheet.md section 7 | rows 13, 21, 22 and 39 (perf-gains.tsv names symbols) each kept or explained |
| F2 | PASS | domain/symbols/api.txt:66 | FrozenDictionary's Clone shares; nothing owned crosses |
| F3 | PASS (fixed) | domain/symbols/tests.tsv:20 | the crate is on the per-file path and had no allocation test |
| F4 | PASS | domain/symbols/brief.md:37-51 | gate cells, bar-cell rule, G1 +0.2%, row 13's line explained, nothing OWED |
| G1 | PASS | domain/symbols/sheet.md section 8 |  |
| G2 | PASS | domain/symbols/brief.md item 9 OWNS: none | the crate produces no stderr key or tracing event the gate reads |
| H1 | PASS | domain/symbols/sheet.md:17 | "The text dictionary: one dense number per distinct text, read both ways." |
| H2 | PASS | domain/symbols/sheet.md section 7, Aim 3 |  |
| I1 | PASS | checks/check-workorders.py | Script, silent |
| I2 | PASS | checks/coverage.py | 0 failures |
| I3 | PASS | domain/symbols/tests.tsv; checks/tests-coverage.py | no port, so no adapter cases owed |
| I4 | PASS | domain/symbols/brief.md:54-63, :83-86 | `$TAG`, `$E` defined beside them |
| I5 | PASS | stub-workspace.py + cargo check | 0 errors, 0 warnings |
| J1 | PASS | checks/check-quotes.py | Script, silent |
| J2 | PASS | checks/check-ledger.py | Script, silent |
| J3 | PASS | domain/symbols/summary.md:26-80 | matches the listing |
| K1 | PASS | dataflow.dot:341-345 |  |
| K2 | PASS | checks/dataflow.py | Script, silent |
| K3 | PASS | idiomatic-sh-ryo-probe | cold check with -D warnings, 0 errors 0 warnings |
| L1 | PASS | checks/leaks.py | Script, silent |
| L2 | PASS | checks/leaks.py | Script, silent |
| L3 | PASS | checks/leaks.py |  |
| L4 | PASS | checks/leaks.py + check-graph.py | Script, silent |
| M1 | PASS | domain/symbols/api.txt | texts of any family intern alike |
| M2 | PASS | domain/symbols/api.txt | nothing assumes the parser |
| M3 | PASS | domain/symbols/api.txt:59-60 | `share`/`seeded` carry the run's words across workers |
| M4 | PASS | domain/symbols/api.txt | no method assumes it runs only in the per-file phase |
| M5 | PASS | domain/symbols/api.txt | nothing semantic folded or dropped |
| N1 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N2 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N3 | PASS | profiling.md section 3 P3 `n` | no phase clock in this crate |
| N4 | PASS | profiling.md section 3 P4 `n` | not a start-up owner |
| N5 | PASS | profiling.md section 3 P5 `n` |  |
| N6 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N7 | PASS | profiling.md section 3 P7 `n` (sym) | crossed per token; the note's reason holds |
| N8 | PASS | profiling.md section 3 P8 `n` |  |
| N9 | PASS | profiling.md section 3 P9 `n` |  |
| N10 | PASS | profiling.md section 3 P11 `n` | runs no workers |
| N11 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N12 | PASS | domain/symbols/brief.md item 7, the PRICE_BY_CRATE=1 line | the command is carried; the +0.2% is the integrator's gate |
| N13 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N14 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N15 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N16 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N17 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N18 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N19 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N20 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N21 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N22 | PASS (fixed) | domain/symbols/tests.tsv:20 | `intern_allocations_independent_of_n` added (P23 `·6`, section 6.2), alone in tests/allocations.rs |
| N23 | PASS | profiling.md section 3 P24 `n` | touches no cell |
| N24 | PASS | profiling.md section 3 P25 `n` | keeps no answers past the run |
| N25 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N26 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N27 | PASS | domain/symbols/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N28 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N29 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N30 | PASS | profiling.md section 3 P31 `n` |  |
| N31 | PASS | profiling.md section 3 P32 `n` | feeds no session counter |
| N32 | PASS | profiling.md section 3 P33 `n` |  |
| N33 | PASS | profiling.md section 3 P34 `n` | makes no rows at a point |
| N34 | PASS | profiling.md section 3 P35 `n` |  |
| N35 | PASS | domain/symbols/brief.md:79 |  |
| N36 | PASS (fixed) | domain/symbols/brief.md:79 | was `intern`, `find`, `freeze`, `seeded`; now every method of Intern and Lookup and every value call |
| N37 | PASS | profiling.md section 3 P38 `n` | compiles no rules |
| N38 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N39 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N40 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the clock slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N41 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the allocations slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N42 | PASS | domain/symbols/brief.md item 9 POINTS: none | no `<crate>_enters_every_point` owed with no points; profiling.py static silent |
| N43 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the trace slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N44 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the instructions slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N45 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the samples slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N46 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the heap slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N47 | PASS | domain/symbols/brief.md item 9 POINTS: none | no point drives the hardware slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N48 | PASS | domain/symbols/brief.md item 9 OWNS: none | reads no run counter |
| N49 | PASS | domain/symbols/api.txt:91-98 | no service and no constructor of one |
| N50 | PASS | profiling.py static | POINTS none: no `<Crate>Point` owed; no `PointName(` on the listing |
| N51 | PASS | domain/symbols/brief.md item 9 NOT MEASURED AT A POINT; domain/symbols/sheet.md PROFILING section | one line per per-cell, per-row, per-element or per-token place |
| N52 | PASS | domain/symbols/brief.md item 9 SWAPPABLE PARTS = profiling-beads/3-domain/symbols.md | matches the locked spec |
| N53 | PASS | domain/symbols/brief.md:28-30 | names no tool; the new allocation test uses ryo_measure's counter |
| N54 | PASS | domain/symbols/brief.md item 9 | composes nothing; G1, G4 and G5 are the gate's over the images |
| N55 | PASS | domain/symbols/brief.md item 9 LANDING GATE: none | no per-step point |
| N56 | PASS | domain/symbols/brief.md item 9 | profiling.py static silent |
| N57 | PASS | profiling.py static | silent: the script asks it only of crates that take the kit. The checklist line's text asks it of every crate but measure and the tools. This crate's `[dependencies]` stay free of measure; it has a dev-dependency on measure for the CountingAllocator only (see shared-file changes) |
| N58 | PASS | profiling.py static | Script, silent |
| N59 | PASS | domain/symbols/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands |

## Fixes made (in domain/symbols, each tagged `[changed: RECHECK 29 Nov: ..]`)
- N22, F3: `intern_allocations_independent_of_n` added (tests.tsv:20). It runs in `tests/allocations.rs` (moves.tsv:41, the
  last row) under ryo_measure's `CountingAllocator` (settlement 4). Changed: brief.md items 1 (39 rows), 3 and 4 (18 rows),
  moves.tsv:32 (Cargo.toml dev-dependencies), sheet.md 5t, 6, 9 and PROFILING.
- N36: brief.md item 9 BENCH now covers every method of `Intern` and `Lookup` and every value call.

## Shared-file changes needed (not edited here)
- Callers' profiling beads: profiling-beads/3-symbols.md assigns `seeded`, `layer`, `clear`, `share` and `freeze` to their
  callers' points, and its DONE WHEN greps the callers' beads for them. `seeded`, `freeze`, `clear` and `layer` appear in no
  caller bead.
  - Name each in 10-execute.md (`seeded` at `execute.open`), 12-language.md (`freeze`, `layer`, `clear`) and 11-project.md
    (`share`), or record which enclosing point covers it.
- REVIEW-CHECKLIST.md N57: the text and the script disagree (see domain-table.md).

## Owner finding: "takes no kit"
Agree. symbols has no service struct. `Dictionary` is lent per call as `&mut Dictionary` to every language, operators'
`prepare`, programs' `bind` and the screen, so a kit there would be a type parameter on all of them, which is a redesign.
One part of the stated reason is not yet true: "a point at the call site measures exactly that span". No caller bead names a
point at `seeded`, `share` or `freeze`; they sit inside broader points. The fix belongs in the callers.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| (none) | PASS | no line was FAIL; the callers now name a point at `seeded` (execute.open.seeded), `layer` (language.open.layer), `clear` (execute.scan.clear, language.walk.clear), `share` (cross_file.share), `freeze` (execute.share.freeze, language.vocabulary.freeze): profiling-beads/10-execute.md, 11-project.md, 12-language.md Parts tables; the three briefs POINTS; N57 stated as the rule (REVIEW-CHECKLIST.md:185) |
