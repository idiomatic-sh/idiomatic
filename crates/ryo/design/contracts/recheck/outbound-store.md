# RECHECK 29 Nov: outbound/store

Beads: ryo-fmx3.1.13.23.4.166.13 (profiling-beads/13-store.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md,
summary.md, brief.md, moves.tsv, tests.tsv, the locked spec, and the shared pages each line names. Scripts run from the
contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, coverage (0 failures), leaks, dataflow, `profiling.py static outbound/store`: none prints a line
for this crate. Stub compile after the fixes: `stub-workspace.py` regenerated (30 crates, 1064 definitions, 467 impls; the
store's `write_filled` now written from its own line), then `RUSTFLAGS='-D warnings' cargo check` of the 31 packages
(with `idiomatic-sh-ryo-probe`) `--all-targets --offline`: 0 errors, 0 warnings.

"At build": the line's script reads the collector's output or a gate run; it passes when the work order carries the command
with its expected result and the points or bench it reads are on the listing and brief. "(n)": profiling.md section 3 gives
`n` for `store` and its note holds.

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS (fixed) | api.txt:58, :93, :160, :163; brief.md:33 | three sections then NO LONGER PUBLIC; counts restated (96: 30, 65, 1) |
| A2 | PASS | api.txt:59, :62-91 | no use case; `StorePoint` is N50's point type; PORTS is the table contract it implements |
| A3 | PASS | api.txt:7-11 | declares no port; implements `ryo_table`'s |
| A4 | PASS (fixed) | api.txt:114 | `write_filled` (table api.txt:71, pick 6) was missing; stub compile 0/0 |
| A5 | PASS | api.txt:163-211 | each private item with its reason |
| A6 | PASS | api.txt:161 | one factory, `Stores::new` |
| A7 | PASS (fixed) | brief.md:61; api.txt:114 | the listing now carries every `Tables` method the built crate will |
| B1 | PASS | check-plain.py | |
| B2 | PASS | check-plain.py | |
| B3 | PASS (fixed) | check-types.py; tests.tsv:28 | the counting allocator is measure's one definition (was "the table fixtures'") |
| B4 | PASS | stub compile | |
| B5 | PASS | api.txt:12-18; sheet.md:572-573 | the slices are the table listing's trait signatures |
| C1 | PASS | api.txt:161; sheet.md:462-471 | `Stores::new(I)` once; `Stores` injected at scan's and cross-file's `new` |
| C2 | PASS | check-di.py | |
| C3 | PASS | api.txt:108-121 | each call takes the table, shape or packed block it acts on |
| C4 | PASS | api.txt:94-100 | `I` generic, one collaborator |
| C5 | PASS | sheet.md:586-587 | no `dyn` |
| C6 | PASS | api.txt:161 | only the two edges call `Stores::new` |
| C7 | PASS | tests.tsv:3, :35, :36 | the table's contract cases over `Stores`; the store over `RecordingKit` |
| D1 | PASS | tm-entries.md:122 | `nu-hex` for outbound |
| D2 | PASS (fixed) | check-files.py; sheet.md:389, :458-461 | `tables/types.rs` (`StorePoint`) and `tests/points.rs` added to 5t |
| D3 | PASS | sheet.md:373-378 | contract concept `tables/` (interface is `ryo_table::Tables`), `kept_room/`, `poolable/` |
| D4 | PASS | sheet.md:377 | 400-line rule; no catch-all name |
| D5 | PASS (fixed) | check-graph.py; sheet.md:564, :570; brief.md:36 | IMPORTS table, measure; the Directions line restated |
| E1 | FAIL (shared) | tm-violations.md:192 | V66, V87 FIXED (:146, :167), but section 3's row reads "missing" though tm-entries.md:121-123 holds the entries |
| E2 | FAIL (shared) | tm-entries.md:121-123 | entries at the new path; the allowlist (:123) allows `idiomatic-sh-ryo-table` only, which refuses the `measure` import (sheet.md:564) |
| E3 | PASS | tm-violations.md:192 | no old-path entry (new crate) |
| E4 | PASS | tm-entries.md:388-389, :646-650 | `no-cell-copies` (excludes the store), `test-only-features`, the three profiling rules |
| F1 | PASS | sheet.md:523-547 | rows 9, 13, 18, 22, 23, 25, 32, 37, 39, 54 each with what keeps it |
| F2 | PASS | api.txt:133-134, :142-146 | readers and cursors Copy; the store is where cells live |
| F3 | PASS | tests.tsv:27-30, :32 | allocation, crossing, translation tests |
| F4 | PASS | brief.md:42-55 | gate cells, bar-cell rule, G1 +0.2%, improvements each with its cell |
| G1 | PASS | benchmarks/sheet.md:374; sheet.md:549-560 | `facts` restored to the store |
| G2 | PASS | sheet.md:562-563 | the store prints nothing the gate reads |
| H1 | PASS | sheet.md:13-18 | "The run's tables in memory" |
| H2 | PASS | levers.md (L25, L31-L35 ONE-CRATE, store) | L39 (CROSSES-CONTRACT) waits on the owner (levers.md:232, :248), not carried |
| I1 | PASS | check-workorders.py | |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS (fixed) | tests.tsv:3-36; brief.md:39 | count restated (34) |
| I4 | PASS (fixed) | brief.md:60-71 | `--no-run` line states its result; :62 count; paths relative to the stated base (brief.md:60) |
| I5 | PASS | stub compile | 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py | |
| J2 | PASS | check-ledger.py | |
| J3 | PASS (fixed) | summary.md:33-72, :92, :94, :141 | the kit, `write_filled`, named renumbering maps, `StorePoint`, imports, count |
| K1 | PASS | dataflow.dot:121-130 | the store's adapters and its factory |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | |
| L1 | PASS | leaks.py | |
| L2 | PASS | leaks.py | |
| L3 | PASS | api.txt:52-53 | no relation, kind or word named |
| L4 | PASS | leaks.py, check-graph.py | |
| M1 | PASS | api.txt:7-11 | a new relation family is a new table of the same contract |
| M2 | PASS | sheet.md:16-18 | it holds cells, not where they come from |
| M3 | PASS | api.txt:118 | `population` reads every file's packed pieces as one table |
| M4 | PASS | api.txt:116-118 | pack, renumber, population serve any phase order |
| M5 | PASS | api.txt:121-122 | packed forms keep every word (tests.tsv:10) |
| N1 | PASS (at build) | brief.md:46-47, :69, :97-99 | lint path: bar-cell rule over every cell |
| N2 | PASS (at build) | brief.md:46-47, :97-99 | |
| N3 | PASS (n) | profiling.md:231 | |
| N4 | PASS (n) | profiling.md:232 | |
| N5 | PASS (n) | profiling.md:233 | |
| N6 | PASS (at build) | brief.md:98-99 | |
| N7 | PASS (at build) | brief.md:77, :99 | |
| N8 | PASS (at build) | brief.md:77, :99 | |
| N9 | PASS (at build) | brief.md:77, :99 | |
| N10 | PASS (n) | profiling.md:238 | |
| N11 | PASS (at build) | brief.md:98-99 | |
| N12 | PASS | brief.md:67 | `PRICE_BY_CRATE=1` |
| N13 | PASS (at build) | brief.md:98-99 | |
| N14 | PASS (at build) | brief.md:98-99 | |
| N15 | PASS (at build) | brief.md:98-99 | |
| N16 | PASS (at build) | brief.md:98-99 | |
| N17 | PASS (at build) | brief.md:98-99 | |
| N18 | PASS (at build) | brief.md:48-50, :69 | G2 heap and peak cells |
| N19 | PASS (at build) | brief.md:98-99 | |
| N20 | PASS (at build) | brief.md:68 | G3 |
| N21 | PASS (at build) | brief.md:98-99 | |
| N22 | PASS (fixed) | tests.tsv:27 | N and 4N named |
| N23 | PASS | tests.tsv:28-29 | owned cells 0, crossings by point enters |
| N24 | PASS (n) | profiling.md:252; brief.md:42 | P25 is execute's (store `n`); row 18's retained bar is held in PERF TO HOLD |
| N25 | PASS (at build) | brief.md:98-99 | |
| N26 | PASS (at build) | brief.md:98-99 | |
| N27 | PASS (at build) | brief.md:98-99 | |
| N28 | PASS (at build) | brief.md:98-99 | |
| N29 | PASS (at build) | brief.md:98-99 | |
| N30 | PASS (n) | profiling.md:258 | |
| N31 | PASS (n) | profiling.md:259 | |
| N32 | PASS (n) | profiling.md:260 | |
| N33 | PASS (at build) | profiling-beads/13-store.md:10-41; brief.md:77 | rows in and out per point |
| N34 | PASS | profiling-beads/13-store.md:39 | the one answer, a pool hit or miss, is `store.pool.take`'s rows out |
| N35 | PASS | brief.md:90, :97 | |
| N36 | PASS | brief.md:90 | `facts`, `tables/*`, `store_factory/worker` |
| N37 | PASS (n) | profiling.md:265 | |
| N38 | PASS (at build) | brief.md:98-99 | |
| N39 | PASS (at build) | brief.md:98-99 | |
| N40 | PASS (at build) | brief.md:77, :99 | |
| N41 | PASS (at build) | brief.md:77, :99 | |
| N42 | PASS | tests.tsv:36 | `store_enters_every_point` |
| N43 | PASS (at build) | brief.md:77, :99 | |
| N44 | PASS (at build) | brief.md:77, :99 | |
| N45 | PASS (at build) | brief.md:77, :99 | |
| N46 | PASS (at build) | brief.md:77, :99 | |
| N47 | PASS (at build) | brief.md:77, :99 | |
| N48 | PASS (n) | sheet.md:562-563 | reads none of build 139's run counters |
| N49 | PASS | api.txt:161; brief.md:76 | `Stores::new(I)` |
| N50 | PASS (fixed) | api.txt:62, :85; brief.md:77 | `StorePoint`, `From<StorePoint> for PointName` (tag said `MeterPoint(`) |
| N51 | PASS | brief.md:78-86 | |
| N52 | FAIL (shared) | profiling-beads/13-store.md:46; brief.md:87-88 | the column pool (PATTERN.md section 9 rule 5 names "a pool") stays private as the locked spec decides, for "thread-local today, levers inside the crate", not a per-cell/row/element/token reason; the brief now says so on one line |
| N53 | PASS | brief.md:64, :94-95 | |
| N54 | PASS (fixed) | brief.md:50-52, :70 | G5's names and the release `ryo` |
| N55 | PASS (fixed) | brief.md:77, :91-93 | `store.tables.prepare` (per step) and the locked spec's landing-gate lines |
| N56 | PASS | brief.md:75-99 | |
| N57 | PASS | sheet.md:564; brief.md:36, :94 | |
| N58 | PASS | profiling.py static | |
| N59 | PASS (at build) | brief.md:99 | |

Result: FAIL (E1, E2, N52: each needs a shared file; every other line PASS).

## Fixes made

- api.txt:62 tag `PointName(` (N50); api.txt:114 `Store::write_filled` added (A4, A7).
- brief.md:33 count (A1); :39 tests count (I3); :50-52 and :70 G4/G5 names and the release `ryo` (N54); :56-59 allowlist names
  measure (E2); :62 count, :63 expected result (I4); :77 `(per step)` on `store.tables.prepare`, :91-93 landing-gate lines (N55);
  :87-88 the cut SWAPPABLE PARTS line finished and the pool's line (N52, N56).
- summary.md: the PORTS and FACTORIES blocks with the kit, `write_filled`, named maps and `StorePoint`; imports; count (J3).
- sheet.md:220 count; :389 `tables/types.rs`; :458-461 `tests/points.rs`, the types.rs note (D2); :570 Directions (D5, J3).
- tests.tsv:27 N and 4N (N22); :28 measure's `CountingAllocator` (B3).

## Shared-file changes needed

1. tm-entries.md:123: `allowed-packages = ["idiomatic-sh-ryo-table"]` -> `["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"]` (E2).
2. tm-violations.md:192: append "[RECHECK 29 Nov: present: tm-entries.md:121-123; was "missing", stale]" (E1).
3. N52: either profiling-beads/13-store.md:46 injects the column pool through `Stores::new` (a `P: ColumnPool` generic beside
   `I`), or PATTERN.md section 9 rule 5 and REVIEW-CHECKLIST N52 admit "a part whose levers land inside the crate (levers.md
   ONE-CRATE) and whose second policy is a second implementation of the crate's own contract" as a reason to stay private.
4. REVIEW-CHECKLIST.md N24 names the store ("execute, store") while profiling.md:252 gives the store `n` for P25 and no work
   order holds a retained-bytes command for it; one of the two should change (my read: N24 should say "execute").


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E1 | PASS | tm-violations.md:192 (annotated present: tm-entries.md:123-125) |
| E2 | PASS | tm-entries.md:125 (allowlist gains `idiomatic-sh-ryo-measure`) |
| N52 | PASS | outbound/store/api.txt:100-103 (`ColumnPool` contract), :165-169 (`ColumnPoolService`, `Stores::new(P, I)`); brief.md:89 (SWAPPABLE PARTS: the pool injected), NOT MEASURED line for `ColumnPoolService`; profiling-beads/13-store.md:46 superseded; compositions and stubs on `Stores<Pool, Kit>`; `_LINT_PARTS` :28, dataflow.dot:132 |
