# RECHECK 29 Nov: domain/tree (briefs/RECHECK-29NOV.md)

Beads: ryo-fmx3.1.13.23.4.166.2 (profiling-beads/2-tree.md) and the parent epic ryo-fmx3.1.13.23.4.
Read: REVIEW-CHECKLIST.md A to N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md, profiling-beads/2-tree.md, and this
crate's api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv.
Scripts run from the contracts folder after the fixes, each silent for this crate: check-plain, check-types, check-di,
check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage, leaks, dataflow, tests-coverage,
`profiling.py static domain/tree`; `stub-workspace.py` into a scratch workspace, then
`RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-tree --all-targets` and `-p idiomatic-sh-ryo-probe`: 0 errors, 0 warnings.

How the `profiling.py outputs` lines are judged here: nothing is built yet, so no `by-crate.json` exists. An out-of-process
measure needs no code in the crate. Such a line is PASS when the brief's PROFILE DONE WHEN carries the `benchmark-collector
profile` and `profiling.py outputs` commands for this crate. A bench-measured line also needs the crate to have the bench the
profile runs. The script runs after the build. A point-measured line is judged against profiling.md section 3's cell for this
crate: `n` passes, and a gap (`·1`) with no point in the crate fails.

**Verdict: FAIL (D4, N49 left).**

| # | Result | Where (file:line) | Note |
|---|---|---|---|
| A1 | PASS | domain/tree/api.txt (# USE CASES, # PORTS, # FACTORIES, # NO LONGER PUBLIC in that order) | Script, silent |
| A2 | PASS | domain/tree/api.txt:55, :79, :239 | three concepts, one trait each named for its directory: TreeRead, TreeWrite, Locate |
| A3 | PASS | domain/tree/api.txt:254-255 | no port |
| A4 | PASS | stub workspace | the crate's stub and the probe type-check, 0 errors 0 warnings |
| A5 | PASS | domain/tree/api.txt NO LONGER PUBLIC | every private line has its reason; stub compile |
| A6 | PASS | domain/tree/api.txt:257-262; checks/stub-workspace.py:1055-1056 | one factory (`LocateService`, by `Default`), composed at the edges (`ScanEnv::Locate`, cross_file) |
| A7 | PASS | domain/tree/brief.md item 7, first DONE WHEN line | `listing-diff.py` command present |
| B1 | PASS | checks/check-plain.py | Script, silent |
| B2 | PASS | checks/check-plain.py | Script, silent |
| B3 | PASS | checks/check-types.py | Script, silent |
| B4 | PASS | stub workspace | stub compile |
| B5 | PASS | domain/tree/sheet.md:365 | `kind_codes -> &[KindBits]` is the one raw column: typed, inherent, and named with its callers |
| C1 | PASS | application/execute/api.txt:141 | `Locate` is injected through execute's and cross_file's environments |
| C2 | PASS | checks/check-di.py | Script, silent |
| C3 | PASS | domain/tree/api.txt:55-101, :240-241 | each read takes the element it reads; `place_of` takes the bytes and the offset |
| C4 | PASS | domain/tree/api.txt | no service holds a collaborator |
| C5 | PASS | tm-entries.md `static-domain-interfaces` | no `dyn` on this crate's interfaces (only `TableFill`, allowed) |
| C6 | PASS | domain/tree/api.txt | names no concrete implementation of a collaborator |
| C7 | PASS | domain/tree/tests.tsv:19 | the recording TreeWrite fixture; FileTree is a cheap real value |
| D1 | PASS | tm-entries.md (crate- and domain- entries) | `idiomatic.arch/domain@0.1.0` |
| D2 | PASS | checks/check-files.py | Script, silent |
| D3 | PASS | domain/tree/sheet.md:272-310 | three concepts, each interface.rs plus service.rs; no I/O |
| D4 | FAIL | domain/tree/brief.md:55-60 (item 6), domain/tree/moves.tsv:18-19 | two file-length ignores (tree_read/service.rs, about 610 lines; tree_write/service.rs, about 740). The owner's rule is no check exemptions, ever. Not fixed: see below |
| D5 | PASS | domain/tree/sheet.md IMPORTS = domain/tree/brief.md item 3 | checks/check-graph.py silent |
| E1 | PASS | tm-violations.md | every row for this crate is FIXED |
| E2 | PASS | tm-entries.md:31-32 |  |
| E3 | PASS | domain/tree/brief.md item 6 | no rule of this crate hard-codes an old path, or its re-point is listed |
| E4 | PASS | domain/tree/brief.md item 6; tm-entries.md:389 | `no-cell-copies`, `test-only-features` (tree/fixtures), `static-domain-interfaces` drafted |
| F1 | PASS | domain/tree/sheet.md section 7 | rows 33 and 22 (tree half), both on the listing (`TreeWrite`, `starting_at`/`ending_at`) |
| F2 | PASS | domain/tree/sheet.md:357-363 | reads return Copy values or borrowed slices; static, never dyn |
| F3 | PASS (fixed) | domain/tree/tests.tsv:14, :24 | the crossing test was missing; `tree_reads_cross_no_owned_cell` added |
| F4 | PASS | domain/tree/brief.md:48-54 | gate cells, bar-cell rule, G1 +0.2%, "none of its own" |
| G1 | PASS | domain/tree/sheet.md section 8 | the images and python `fillers` (`FileTree::default`, `element_count`) keep measuring the same thing |
| G2 | PASS | domain/tree/brief.md item 9 OWNS: none | the crate produces no stderr key or tracing event the gate reads |
| H1 | PASS | domain/tree/sheet.md:18 | "One file's syntax tree." |
| H2 | PASS | domain/tree/sheet.md section 7, Aim 3 |  |
| I1 | PASS | checks/check-workorders.py | Script, silent |
| I2 | PASS | checks/coverage.py | 0 failures |
| I3 | PASS | domain/tree/tests.tsv; checks/tests-coverage.py | the tip's 11 case rows and main's allocation test carried; no port, so no adapter cases owed |
| I4 | PASS | domain/tree/brief.md:61-70, :92-95 | each line is a command with its expected result; `$GATE_TAG` defined in place |
| I5 | PASS | stub-workspace.py + cargo check | 0 errors, 0 warnings |
| J1 | PASS | checks/check-quotes.py | Script, silent |
| J2 | PASS | checks/check-ledger.py | Script, silent |
| J3 | PASS | domain/tree/summary.md:22-90 | matches the listing (spot-checked: FileTree calls, Locate, LocateService under FACTORIES) |
| K1 | PASS | dataflow.dot:333-339 |  |
| K2 | PASS | checks/dataflow.py | Script, silent |
| K3 | PASS | idiomatic-sh-ryo-probe | cold check with -D warnings, 0 errors 0 warnings |
| L1 | PASS | checks/leaks.py | Script, silent |
| L2 | PASS | checks/leaks.py | Script, silent |
| L3 | PASS | checks/leaks.py | names no relation |
| L4 | PASS | checks/leaks.py + check-graph.py | Script, silent |
| M1 | PASS | domain/tree/api.txt | a semantic relation is a catalog matter; the tree's shape is unchanged |
| M2 | PASS | domain/tree/api.txt:79 | `TreeWrite` is a sink any producer can fill |
| M3 | PASS | domain/tree/api.txt | per file by nature; nothing blocks repository-wide answers elsewhere |
| M4 | PASS | domain/tree/api.txt | no method assumes it runs only in the per-file phase |
| M5 | PASS | domain/tree/api.txt | nothing semantic folded or dropped |
| N1 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N2 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N3 | PASS | profiling.md section 3 P3 `n` | no phase clock in this crate |
| N4 | PASS | profiling.md section 3 P4 `n` | not a start-up owner |
| N5 | PASS | profiling.md section 3 P5 `n` |  |
| N6 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N7 | PASS | profiling.md section 3 P7 `n` (tree) | every interface crossed per element or per row; the note's reason holds |
| N8 | PASS | profiling.md section 3 P8 `n` | no points |
| N9 | PASS | profiling.md section 3 P9 `n` | no points |
| N10 | PASS | profiling.md section 3 P11 `n` | runs no workers |
| N11 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N12 | PASS | domain/tree/brief.md item 7, the PRICE_BY_CRATE=1 line | the command is carried; the +0.2% is the integrator's gate |
| N13 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N14 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N15 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N16 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N17 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N18 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N19 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N20 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N21 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N22 | PASS (fixed) | domain/tree/tests.tsv:14 | now states N and 4N elements (count 0 for a second file); was a single size |
| N23 | PASS (fixed) | domain/tree/tests.tsv:24 | P24 is `·6` for tree and profiling.md section 6.2 names `tree_reads_cross_no_owned_cell`: added |
| N24 | PASS | profiling.md section 3 P25 `n` | keeps no answers past the run |
| N25 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N26 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N27 | PASS | domain/tree/brief.md item 9 BENCH + DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; the crate's profile runs its bench |
| N28 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N29 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands; a domain crate, 0 expected (profiling.py NO_IO lists it) |
| N30 | PASS | profiling.md section 3 P31 `n` |  |
| N31 | PASS | profiling.md section 3 P32 `n` | feeds no session counter |
| N32 | PASS | profiling.md section 3 P33 `n` |  |
| N33 | PASS | profiling.md section 3 P34 `n` | makes no rows at a point |
| N34 | PASS | profiling.md section 3 P35 `n` |  |
| N35 | PASS | domain/tree/brief.md:88 | N and 4N, three growth measures |
| N36 | PASS (fixed) | domain/tree/brief.md:88 | was `tree/write`, `tree/read` only; now one bench per method of TreeRead (23), TreeWrite (12) and Locate (2), plus the two |
| N37 | PASS | profiling.md section 3 P38 `n` | compiles no rules |
| N38 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N39 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands (no point rows owed: no points) |
| N40 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the clock slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N41 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the allocations slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N42 | PASS | domain/tree/brief.md item 9 POINTS: none | no `<crate>_enters_every_point` owed with no points; profiling.py static silent |
| N43 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the trace slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N44 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the instructions slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N45 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the samples slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N46 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the heap slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N47 | PASS | domain/tree/brief.md item 9 POINTS: none | no point drives the hardware slot (settlement 2); `profiling.py outputs` skips a lib with no METER rows |
| N48 | PASS | domain/tree/brief.md item 9 OWNS: none | reads no run counter |
| N49 | FAIL | domain/tree/api.txt:240-241, :259-261; domain/tree/brief.md:75-85 | `Locate` is crossed per file (`next_file`), and `LocateService` does the per-file line-start fill. Its constructor (`Default`) takes no kit, and neither it nor `next_file` is named under NOT MEASURED AT A POINT. Needs shared files: see below |
| N50 | PASS | profiling.py static | POINTS none: no `<Crate>Point` owed; no `PointName(` on the listing |
| N51 | PASS | domain/tree/brief.md item 9 NOT MEASURED AT A POINT; domain/tree/sheet.md PROFILING section | one line per per-cell, per-row, per-element or per-token place |
| N52 | PASS | domain/tree/brief.md item 9 SWAPPABLE PARTS = profiling-beads/2-domain/tree.md | matches the locked spec |
| N53 | PASS (fixed) | domain/tree/brief.md:38-42, domain/tree/moves.tsv:43, :74, domain/tree/sheet.md:315-317, :358 | dev-dependency `dhat` (a heap profiler, an allocator counter outside the kit) replaced by ryo_measure's CountingAllocator (settlement 4); profiling-beads/2-tree.md's DONE WHEN greps for dhat |
| N54 | PASS | domain/tree/brief.md item 9 | composes nothing; G1, G4 and G5 are the gate's over the images |
| N55 | PASS | domain/tree/brief.md item 9 LANDING GATE: none | no per-step point |
| N56 | PASS | domain/tree/brief.md item 9 | profiling.py static silent |
| N57 | PASS | profiling.py static | silent: the script asks it only of crates that take the kit. The checklist line's text asks it of every crate but measure and the tools. This crate's `[dependencies]` stay free of measure; it has a dev-dependency on measure for the CountingAllocator only (see shared-file changes) |
| N58 | PASS | profiling.py static | Script, silent |
| N59 | PASS | domain/tree/brief.md item 9 DONE WHEN | post-build: brief PROFILE DONE WHEN carries the collector and `profiling.py outputs` commands |

## Fixes made (in domain/tree, each tagged `[changed: RECHECK 29 Nov: ..]`)
- N53: `dhat` left the dev-dependencies. The allocation binary counts through
  `ryo_measure::fixtures::allocation::service::CountingAllocator` (settlement 4). Changed: moves.tsv:43 and :74, tests.tsv:14,
  brief.md items 3 and 9, sheet.md 5t, 6 and 9.
- N22: main's restated allocation test now runs at N and 4N elements (tests.tsv:14).
- N23, F3: `tree_reads_cross_no_owned_cell` added (tests.tsv:24, a second trial of tests/allocations.rs). Changed: brief.md
  item 4 (22 rows) and sheet.md section 6.
- N36: brief.md item 9 BENCH now has one bench per method of TreeRead, TreeWrite and Locate.

## FAIL lines left, and what closes them
- D4, needs an owner-rule decision rather than a page edit. brief.md item 6 keeps two `idiomatic.arch/file-length` ignores,
  moved from the tip's node_table/service.rs:1. The rule text allows an ignore for a file that is legitimately long. The
  owner's rule ("no check exemptions") does not. Measured at the tip:
  - tree_write's range (node_table/service.rs:278-844) is 229 doc lines and 323 code lines; the writer's helpers
    (:112-276) are 165 more.
  - tree_read's ranges are 413 doc lines and 190 code lines.
  Fix without a public change: move the writer's numbering helpers (moves.tsv row 22, node_table/service.rs:112-276) into
  a crate-private concept `numbering/` (`pub(crate) trait Numbering`, `NumberingService`), as relations did with `form/`,
  and put each `TreeWrite` method's doc example on its trait declaration. That leaves tree_write/service.rs at about 360
  lines. tree_read/service.rs falls to about 260 lines once its examples sit on `TreeRead`, but tree_read/interface.rs then
  holds about 440 lines. Getting under 400 there means splitting `TreeRead`, which changes the public interface that
  screen and operators name. Not done here: it reshapes files beyond a recheck, and the TreeRead half needs other crates.
- N49, needs shared files. Change `pub struct LocateService` to `LocateService<I>` with
  `pub fn ryo_tree::locate::service::LocateService::new(I) -> Self where I: ryo_measure::instruments::interface::Instruments`
  in place of `impl Default`. Add `pub enum ryo_tree::locate::types::TreePoint { NextFile, LineStarts }` with
  `impl From<TreePoint> for ryo_measure::instruments::types::PointName` ("tree.locate.next_file", "tree.locate.line_starts").
  Add the row `tree_enters_every_point` to tests.tsv. The sheet's IMPORTS and the brief's MAY IMPORT gain `measure`.
  - Shared: checks/stub-workspace.py:1008, :1016, :1055 and :1056 change `ryo_tree::LocateService` to
    `ryo_tree::LocateService<Kit>` and `<ryo_tree::LocateService as Default>::default()` to `ryo_tree::LocateService::new(kit())`.
  - Shared: checks/dataflow_paths.py:78 adds "the kit" to `LocateService`.
  - Shared: edges/sdk's composition line for `ScanEnv::Locate` and the cross_file env; profiling-beads/2-tree.md (the locked
    spec says no kit).
  - Not done here: the probe would break on a tree-only edit.

## Shared-file changes needed
- The two above, D4 and N49.
- Callers' profiling beads: profiling-beads/2-tree.md assigns the per-file calls (`FileTree::default`, `writer`,
  `finished`, `classify_written_fields`, `next_file`) to points in their callers. Its own DONE WHEN greps the callers' beads
  for them, and none is named today (`next_file` and `FileTree::default` appear in no caller bead).
  - Name them in 10-execute.md, 11-project.md, 12-language.md and 17-languages.md, or record that `language.walk.tree`,
    `execute.open`, `execute.rule.locate` and `cross_file.locate` enclose them.
- REVIEW-CHECKLIST.md N57: the text and the script disagree (see domain-table.md).

## Owner finding: "takes no kit"
Not honest as it stands. `LocateService` should take the kit. It is a struct, it is already injected at the edges (through
`ScanEnv::Locate` and cross_file), and its interface is crossed per file (`next_file`, plus the line-start fill), so it is
exactly "a struct we inject in". `FileTree` and `FileTreeWriter` are values every language holds, and they can stay kit-free.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| D4 | PASS | domain/tree/brief.md:57 ("No ignore of any kind"), :69-70 (DONE WHEN: no file over 400 lines, no ignore line); sheet.md 5t (files split by concept: `tree_text/` with `TreeText`, `TreeRead`'s supertrait, api.txt:59, :78-84, :131-137; doc examples on the trait declarations; crate-private `numbering/`); moves.tsv rows retargeted (112 rows); screen and operators keep `Tree: TreeRead` (supertrait), tagged in their api.txt and sheets |
| N49 | PASS | domain/tree/api.txt:272-274 (`LocateService<I>`, `impl<I: Instruments> Locate`, `new(I)`), :256-260 (`TreePoint` and its `From`), :281 (`Default` under NO LONGER PUBLIC); brief.md:78-79 (TAKES INSTRUMENTS, POINTS); tests.tsv `tree_enters_every_point`; sheet IMPORTS `table, measure`; stub-workspace.py and dataflow_paths.py `LocateService<Kit>`, `LocateService::new(kit())`; `_LINT_PARTS` :29, dataflow.dot:338 |
