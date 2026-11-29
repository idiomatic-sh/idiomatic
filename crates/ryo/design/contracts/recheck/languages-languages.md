# RECHECK 29 Nov: languages (the nine language crates, one folder)

Beads: ryo-fmx3.1.13.23.4.166.17 (profiling-beads/17-languages.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md
(sections 1, 5t, 7, 8, 9, PROFILING), summary.md, brief.md, tests.tsv, moves.tsv (by script and grep), the locked spec, and
the shared pages each line names. Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di,
check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage (0 failures), leaks, dataflow,
`profiling.py static languages`: none prints a line for this folder. Stub compile (`stub-workspace.py`, then
`RUSTFLAGS='-D warnings' cargo check` of the 31 packages with `idiomatic-sh-ryo-probe`, `--all-targets --offline`): 0 errors,
0 warnings; this folder's api.txt was not changed by the fixes.

"At build": the line's script reads the collector's output or a gate run; it passes when the work order carries the command
with its expected result. "(n)": profiling.md section 3 gives `n` for `L9` and its note holds.

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS (fixed) | api.txt:37, :40, :43, :124; brief.md:41 | USE CASES none, PORTS none, FACTORIES, NO LONGER PUBLIC; private count restated (184) |
| A2 | PASS | api.txt:37-38 | no use case of its own; it implements outbound/language's two, privately |
| A3 | PASS | api.txt:40-41 | needs no port |
| A4 | PASS | stub compile | |
| A5 | PASS | api.txt:124-316 | each private item with its reason |
| A6 | PASS | api.txt:44-70; sheet.md:213-214 | `linked` per crate; python's `linked_with_settings` builds the same connection with the Ruff benchmark's parser setting (main's surface) |
| A7 | FAIL (coordinated) | api.txt:88, :101, :121-122 | the listing holds both forms: the nine `fixtures::walk()` and five python `fixtures::contracts::*()` lines without the kit, and two PROFILING lines that are not items (`ryo_<language>::fixtures::walk<I>(I)`, `contracts::{pep621, ..}<I>(I)`); the locked spec (:67-69) gives the fixtures the kit; the listing half alone breaks the composition probe (checks/dataflow_paths.py:409 calls `walk()` and `pip()`), so it is not applied here |
| B1 | PASS | check-plain.py | |
| B2 | PASS | check-plain.py | |
| B3 | PASS | check-types.py | |
| B4 | PASS | stub compile | |
| B5 | PASS | sheet.md:518-519 | |
| C1 | PASS | api.txt:44-70 | the kit through `linked`; each language composes its own adapters there |
| C2 | PASS | check-di.py | |
| C3 | PASS | api.txt:43-122 | factories only |
| C4 | PASS | api.txt:44-70 | `I` generic |
| C5 | PASS | sheet.md:520-525 | one `dyn` per file (decision 5), none per row once `Rows` is generic |
| C6 | PASS | api.txt:44-70 | `linked` called by the edges, benchmarks and Tastemaker only |
| C7 | PASS | tests.tsv (the walk contract cases per language); tests.tsv:96 | |
| D1 | PASS | tm-entries.md:201 | `idiomatic.ryo/language@0.5.0` |
| D2 | PASS | check-files.py | |
| D3 | PASS | sheet.md:336-363 | |
| D4 | PASS | brief.md:21-23 | R2 splits the six files over 400 lines |
| D5 | PASS | check-graph.py; sheet.md:502; brief.md:47 | IMPORTS language = MAY IMPORT ryo_language |
| E1 | PASS | tm-violations.md:169-172 | V89, V90, V91, V92 FIXED |
| E2 | PASS | tm-entries.md:570-591, :201 | `crate-<lang>`, `nu-hex-<lang>`, the language spec at `crates/languages/` (see shared item 3 on the measure dev-dependency) |
| E3 | PASS | tm-violations.md:172 | `no-language-names` re-pointed |
| E4 | PASS | tm-entries.md:646-650 | |
| F1 | PASS | sheet.md:458-471 | rows 3, 4, 5, 12, 24, 31, 33, 39, 44, 45 |
| F2 | PASS | sheet.md:520-525 | columns cross whole |
| F3 | PASS | tests.tsv:84, :95-96 (per language) | allocation, steady fill, per-column crossing |
| F4 | PASS | brief.md:60-72 | gate cells, bar-cell rule, G1 +0.2% per language crate, "none of their own" |
| G1 | PASS | benchmarks/sheet.md:368, :373; sheet.md:482-496 | |
| G2 | PASS (fixed) | sheet.md:497-499 | stated: no stderr key or tracing event |
| H1 | PASS | sheet.md:17-19 | one language per crate |
| H2 | PASS | levers.md (L26, L27: languages/<one language>, ONE-CRATE) | |
| I1 | PASS | check-workorders.py | |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS (fixed) | tests.tsv:3-387; brief.md:54 | nine points rows, count 385 |
| I4 | PASS | brief.md:77-90, :122 | `$C`, `$E`, `$TREE`, `$IMAGES`, `$TAG` defined |
| I5 | PASS | stub compile | |
| J1 | PASS | check-quotes.py | |
| J2 | PASS | check-ledger.py | |
| J3 | PASS (fixed) | summary.md:13, :38-61, :131 | the kit on `linked`, the points a language places, sizes; `fixtures::walk` marked pending with A7 |
| K1 | PASS | dataflow.dot:209-241 | each language's `linked` and fixtures factories |
| K2 | PASS | dataflow.py | |
| K3 | PASS | stub compile | (holds only while A7's listing half is not applied alone) |
| L1 | PASS | leaks.py | a language crate may name its language |
| L2 | PASS | leaks.py; brief.md:69-70 | `indent-region`, `mention` moved whole into python and rust |
| L3 | PASS | leaks.py | |
| L4 | PASS | leaks.py, check-graph.py | packs under `languages/*/benchmarks/` |
| M1 | PASS | sheet.md:468 (row 31) | a new fact is a catalog relation and a fill item |
| M2 | PASS | brief.md:49-50 | fills may use any library (typescript's `oxc_semantic`) |
| M3 | PASS | api.txt:96-102 | the project readers answer repository-wide |
| M4 | PASS | outbound/language summary.md:43-45 | `resolve` runs before the files |
| M5 | PASS | sheet.md:471 (row 44) | python's name resolution stays its fill |
| N1 | PASS (at build) | brief.md:63-67, :86 | lint path: CPU, peak, ten-worker wall |
| N2 | PASS (at build) | brief.md:63-67, :86 | |
| N3 | PASS (n) | profiling.md:231 | |
| N4 | PASS (n) | profiling.md:232 | |
| N5 | PASS (n) | profiling.md:233 | |
| N6 | PASS (fixed) | brief.md:114-116 | the nine libs, not python alone |
| N7 | PASS (at build) | brief.md:96, :116 | |
| N8 | PASS (at build) | brief.md:96, :116 | |
| N9 | PASS (at build) | brief.md:96, :116 | |
| N10 | PASS (n) | profiling.md:238 | |
| N11 | PASS (at build) | brief.md:115-116 | |
| N12 | PASS | brief.md:88 | `PRICE_BY_CRATE=1` |
| N13 | PASS (at build) | brief.md:115-116 | |
| N14 | PASS (at build) | brief.md:115-116 | |
| N15 | PASS (at build) | brief.md:115-116 | |
| N16 | PASS (at build) | brief.md:115-116 | |
| N17 | PASS (at build) | brief.md:115-116 | |
| N18 | PASS (at build) | brief.md:65-67, :115-116 | |
| N19 | PASS (at build) | brief.md:115-116 | |
| N20 | PASS (at build) | brief.md:89 | G3 |
| N21 | PASS (at build) | brief.md:115-116 | |
| N22 | PASS (fixed) | tests.tsv:95 (and its eight siblings) | N and 4N files named |
| N23 | PASS | tests.tsv:96 (and siblings) | C take and C column calls, nothing per row |
| N24 | PASS (n) | profiling.md:252 | |
| N25 | PASS (at build) | brief.md:115-116 | |
| N26 | PASS (at build) | brief.md:115-116 | |
| N27 | PASS (at build) | brief.md:115-116 | |
| N28 | PASS (at build) | brief.md:115-116 | |
| N29 | PASS (at build) | brief.md:115-116 | |
| N30 | PASS (n) | profiling.md:258 | |
| N31 | PASS (n) | profiling.md:259 | |
| N32 | PASS (n) | profiling.md:260 | |
| N33 | PASS (at build) | profiling-beads/17-languages.md:30-41 | elements written at the walk points |
| N34 | PASS | outbound/language/brief.md:88 | the walk's and fill's answers are counted by ryo_language for all nine |
| N35 | PASS | brief.md:105, :114 | |
| N36 | PASS (fixed) | brief.md:105 | the `provider` bench file the moves place |
| N37 | PASS (n) | profiling.md:265 | |
| N38 | PASS (at build) | brief.md:115-116 | |
| N39 | PASS (at build) | brief.md:115-116 | |
| N40 | PASS (at build) | brief.md:96, :116 | |
| N41 | PASS (at build) | brief.md:96, :116 | |
| N42 | PASS (fixed) | tests.tsv:379-387 | `<language>_enters_every_point`, nine rows |
| N43 | PASS (at build) | brief.md:96, :116 | |
| N44 | PASS (at build) | brief.md:96, :116 | |
| N45 | PASS (at build) | brief.md:96, :116 | |
| N46 | PASS (at build) | brief.md:96, :116 | |
| N47 | PASS (at build) | brief.md:96, :116 | |
| N48 | PASS (n) | sheet.md:497-499 | |
| N49 | PASS | api.txt:44-70; brief.md:95 | every `linked` takes `I: ryo_language::Instruments` |
| N50 | PASS (fixed) | brief.md:96; outbound/language/api.txt:634, :662 | no point type of its own; the variants it enters named |
| N51 | PASS | brief.md:97-102 | |
| N52 | PASS (fixed) | brief.md:103 | the cut line restored from the locked spec |
| N53 | PASS | brief.md:82, :111-112 | |
| N54 | PASS (fixed) | brief.md:68, :90 | G5's names and the release `ryo` |
| N55 | PASS | brief.md:96, :106-110 | each per-file point has its landing-gate line |
| N56 | PASS | brief.md:94-116 | |
| N57 | PASS | profiling.py static (languages exempt); brief.md:47, :111 | the kit comes through `ryo_language`'s re-export (decision 8); see shared item 2 |
| N58 | PASS | profiling.py static | |
| N59 | PASS (fixed) | brief.md:114-116 | every lib's outputs checked |

Result: FAIL (A7, a coordinated change of this listing and checks/dataflow_paths.py; every other line PASS).

## Fixes made

- brief.md:41 private count and the A7 note (A1); :54 tests count (I3, N42); :68, :90 G4/G5 (N54); :96 POINTS names the
  `LanguagePoint` variants each language enters (N34, N50, N56); :103 SWAPPABLE PARTS restored (N52, N56); :105 the bench file
  (N36); :114-116 the nine libs in the PROFILE DONE WHEN (N6, N59).
- summary.md:13 the points a language places; FACTORIES with the kit on `linked`, `linked_with_settings`,
  `walk_with_settings`, rust's `project`; `fixtures::walk` marked pending; :131 sizes (J3).
- sheet.md section 8 G2 line (G2); PROFILING points (N50).
- tests.tsv: the nine `a_second_files_fill_allocates_no_column` rows name N and 4N (N22); nine `<language>_enters_every_point`
  rows (N42; locked spec Done when :127).

## Shared-file changes needed

1. A7, one landing with this folder: in languages/api.txt replace the nine `pub fn ryo_<lang>::fixtures::walk() -> impl ..WalkUseCase`
   lines with `pub fn ryo_<lang>::fixtures::walk<I: ryo_language::Instruments>(I) -> impl ..WalkUseCase`, and python's five
   `fixtures::contracts::{pep621, pip, pipenv, poetry, uv}()` with the same `<I: ryo_language::Instruments>(I)` form (old forms
   under NO LONGER PUBLIC), drop the two template lines (api.txt:121-122); and in checks/dataflow_paths.py:409 write
   `ryo_python::fixtures::walk(kit())` and `ryo_python::fixtures::contracts::pip(kit())`. Applied alone, the listing half
   breaks `idiomatic-sh-ryo-probe` for every crate's K3 and I5.
2. REVIEW-CHECKLIST.md N57 reads "every crate but measure itself and the tools"; checks/profiling.py exempts `languages`
   (decision 8: the kit through `ryo_language::Instruments`). N57 should name the languages' exception.
3. Confirm that the languages' allowlist (`allowed-packages = ["idiomatic-sh-ryo-language"]`) and
   `language-depends-on-ryo-only` 0.3.0 admit the dev-dependency `idiomatic-sh-ryo-measure` with `fixtures` (brief.md:47, :111);
   if either reads dev-dependencies, add it there.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| A7 | PASS | languages/api.txt:73-101 (the nine `fixtures::walk<I: ryo_language::Instruments>(I)` and the five python `fixtures::contracts::*<I>(I)`; the old forms under NO LONGER PUBLIC; the two template lines :121-122 now comments); checks/dataflow_paths.py:428 (`walk(kit())`, `pip(kit())`); stub compile 0/0; derive rule one for every listing (REVIEW-CHECKLIST.md:18, listing-diff.py:183, :380) |
