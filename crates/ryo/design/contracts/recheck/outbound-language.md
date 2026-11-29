# RECHECK 29 Nov: outbound/language

Beads: ryo-fmx3.1.13.23.4.166.12 (profiling-beads/12-language.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt (sections,
the PROFILING lines and every changed line in FACTORIES), sheet.md (sections 1, 5f, 7, 8, 9, PROFILING), summary.md,
brief.md, moves.tsv (by script), tests.tsv, the locked spec, and the shared pages each line names. Scripts run from the
contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, coverage (0 failures), leaks, dataflow, `profiling.py static outbound/language`: none prints a
line for this crate. Stub compile after the fixes: `stub-workspace.py` regenerated, then `RUSTFLAGS='-D warnings' cargo check`
of the 31 packages (with `idiomatic-sh-ryo-probe`, whose `link_python` already builds `LinkedProject::new`) `--all-targets
--offline`: 0 errors, 0 warnings.

"At build": the line's script reads the collector's output or a gate run; it passes when the work order carries the command
with its expected result and the points or bench it reads are on the listing and brief. "(n)": profiling.md section 3 gives
`n` for `lang` and its note holds.

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS (fixed) | api.txt:40, :665, :829, :924; brief.md:39 | three sections then NO LONGER PUBLIC; count restated (846: 598, 161, 87) |
| A2 | PASS | api.txt:40-662; brief.md:108 (decision 12.8) | `WalkUseCase`, `ProjectUseCase` by full path; the author library and re-exports are public by the owner's 12.8 |
| A3 | PASS | api.txt:666; summary.md:171 | `LanguagePort` declared here, used by project, lint and validate (named) |
| A4 | PASS | stub compile | |
| A5 | PASS | api.txt:924-1031 | each private item with its reason |
| A6 | PASS | api.txt:840 | one adapter, one factory (`factory::linked`) |
| A7 | PASS | brief.md:67 | `listing-diff.py ryo_language` prints nothing |
| B1 | PASS | check-plain.py | |
| B2 | PASS | check-plain.py | |
| B3 | PASS | check-types.py | |
| B4 | PASS | stub compile | |
| B5 | PASS | api.txt:16; sheet.md:647-650 | no NodeTable, FilledColumns, FactColumn |
| C1 | PASS | api.txt:836, :838, :840, :917 | engines into `LanguageConnection::new`, the kit into the three constructors, `Languages` into `linked` |
| C2 | PASS | check-di.py | |
| C3 | PASS | summary.md:56-58 | `visit` takes the request, the tree and the lent words (PICKS pick 1) |
| C4 | PASS | api.txt:837, :916 | `NumberedWalk<W, I>`, `LinkedProject<P, I>`, generic |
| C5 | PASS | sheet.md:651-661 | one `dyn` per file and per fill (decision 5); none on a domain trait |
| C6 | PASS | api.txt:836 | `LanguageConnection::new` called by `link!` alone |
| C7 | PASS | tests.tsv:55-57 | the port contract over `linked` and the fake |
| D1 | PASS | tm-entries.md:114 | `nu-hex` for outbound |
| D2 | PASS | check-files.py | |
| D3 | PASS | sheet.md:458-472 | concepts with interface + service |
| D4 | PASS | sheet.md:473-528 | |
| D5 | PASS | check-graph.py; sheet.md:637; brief.md:44 | |
| E1 | FAIL (shared) | tm-violations.md:191 | V14, V27, V30, V59, V70, V71, V86 FIXED; section 3's row still reads "RE-POINT to crates/outbound/idiomatic-sh-ryo-language", done at tm-entries.md:113-114 |
| E2 | FAIL (shared) | tm-entries.md (language allowlist) | entries at the new path; the allowlist names table, tree, symbols, relations, operators, not measure (sheet.md:637) |
| E3 | PASS | tm-entries.md:234 | `no-default-trait-methods` re-pointed; collection-members, ui templates per brief.md:62-65 |
| E4 | PASS | tm-entries.md:646-650, :389 | |
| F1 | PASS | sheet.md:601-616 | rows 3, 4, 5, 12, 24, 31, 33, 39, 44, 45 |
| F2 | PASS | sheet.md:651-661 | columns cross whole through `TableFill`; nothing per cell |
| F3 | PASS | tests.tsv:50-51, :54 | allocation and crossing |
| F4 | PASS (fixed) | brief.md:51-61 | bar-cell rule, G1 +0.2%, "none of its own"; Django cells now nf139 (brief.md:57-58) |
| G1 | PASS | sheet.md:621-631; benchmarks/sheet.md:373 | provider benches are the languages'; lint images untouched |
| G2 | PASS (fixed) | sheet.md:632-635 | stated: no stderr key or tracing event |
| H1 | PASS | sheet.md:16-17 | "The language contract" |
| H2 | PASS | levers.md (L26, L27 ONE-CRATE in a language; L9, L10, L19, L41 other crates') | L28 is additive by design (levers.md:219), no contract change now |
| I1 | PASS | check-workorders.py | |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS (fixed) | tests.tsv:3-97; brief.md:47 | count restated (95) |
| I4 | PASS (fixed) | brief.md:67-80 | results stated (:68-69), absolute paths (:73-78), one count per image (:76) |
| I5 | PASS | stub compile | |
| J1 | PASS | check-quotes.py | |
| J2 | PASS | check-ledger.py | |
| J3 | PASS (fixed) | summary.md:16, :48, :202-229, :288 | the kit's constructors, `LanguagePoint`, sizes |
| K1 | PASS | dataflow.dot:138-197 | port, engines, `LinkedProject`, `NumberedWalk`, their factories, `factory::linked` |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | |
| L1 | PASS | leaks.py | |
| L2 | PASS | leaks.py | |
| L3 | PASS | sheet.md:608 (row 31) | relations come from the catalog (`Fillers` generated per `Filled` relation) |
| L4 | PASS | leaks.py, check-graph.py | |
| M1 | PASS | sheet.md:608; levers.md:219 | a new relation is a catalog item and a generated fill, no contract shape change |
| M2 | PASS | summary.md:224 | SEMANTIC 29 Nov: a relation need not come from the walk |
| M3 | PASS | summary.md:171-180; sheet.md:659-661 | the project path answers repository-wide |
| M4 | PASS | summary.md:43-45 | `ProjectUseCase::resolve` runs once per run before the files |
| M5 | PASS | sheet.md:395-396 | `SemanticSession` folded into batch render on `FactSource`, nothing dropped |
| N1 | PASS (fixed) | brief.md:55-60, :77, :107-109 | cold window command for wall, cpu, peak cells |
| N2 | PASS (fixed) | brief.md:57-60, :77 | |
| N3 | PASS (n) | profiling.md:231 | |
| N4 | PASS (n) | profiling.md:232 | |
| N5 | PASS (n) | profiling.md:233 | warm cells also held (brief.md:78) |
| N6 | PASS (at build) | brief.md:108-109 | |
| N7 | PASS (at build) | brief.md:87, :109 | |
| N8 | PASS (at build) | brief.md:87, :109 | |
| N9 | PASS (at build) | brief.md:87, :109 | |
| N10 | PASS (n) | profiling.md:238 | |
| N11 | PASS (at build) | brief.md:108-109 | |
| N12 | PASS | brief.md:74 | `PRICE_BY_CRATE=1` |
| N13 | PASS (at build) | brief.md:108-109 | |
| N14 | PASS (at build) | brief.md:108-109 | |
| N15 | PASS (at build) | brief.md:108-109 | |
| N16 | PASS (at build) | brief.md:108-109 | |
| N17 | PASS (at build) | brief.md:108-109 | |
| N18 | PASS (at build) | brief.md:77, :108-109 | |
| N19 | PASS (at build) | brief.md:108-109 | |
| N20 | PASS (at build) | brief.md:75 | G3 |
| N21 | PASS (at build) | brief.md:108-109 | |
| N22 | PASS (fixed) | tests.tsv:51 | N and 4N files named |
| N23 | PASS | tests.tsv:54 | C take and C column calls, nothing per row |
| N24 | PASS (n) | profiling.md:252 | |
| N25 | PASS (at build) | brief.md:108-109 | |
| N26 | PASS (at build) | brief.md:108-109 | |
| N27 | PASS (at build) | brief.md:108-109 | |
| N28 | PASS (at build) | brief.md:108-109 | |
| N29 | PASS (at build) | brief.md:108-109 | |
| N30 | PASS (n) | profiling.md:258 | |
| N31 | PASS (n) | profiling.md:259 | |
| N32 | PASS (n) | profiling.md:260 | |
| N33 | PASS (at build) | brief.md:97; profiling-beads/12-language.md:24, :29, :34 | rows out at walk, fill, projection |
| N34 | PASS (fixed) | brief.md:88 | walk and fill answers counted |
| N35 | PASS | brief.md:98, :107 | |
| N36 | PASS (fixed) | brief.md:98 | every use case and port method named |
| N37 | PASS (n) | profiling.md:265 | |
| N38 | PASS (at build) | brief.md:108-109 | |
| N39 | PASS (at build) | brief.md:108-109 | |
| N40 | PASS (at build) | brief.md:87, :109 | |
| N41 | PASS (at build) | brief.md:87, :109 | |
| N42 | PASS | tests.tsv:97 | `language_enters_every_point` |
| N43 | PASS (at build) | brief.md:87, :109 | |
| N44 | PASS (at build) | brief.md:87, :109 | |
| N45 | PASS (at build) | brief.md:87, :109 | |
| N46 | PASS (at build) | brief.md:87, :109 | |
| N47 | PASS (at build) | brief.md:87, :109 | |
| N48 | PASS (n) | sheet.md:632-635 | reads none of build 139's run counters |
| N49 | PASS (fixed) | api.txt:838, :840, :917, :925; brief.md:86 | the blanket `ProjectEngine for P` (no kit) moved to NO LONGER PUBLIC, as the locked spec says (:54, :133); TAKES INSTRUMENTS names all three |
| N50 | PASS (fixed) | api.txt:634, :662; brief.md:87 | `<relation>` closed in two names (brief, sheet) |
| N51 | PASS | brief.md:89-95 | |
| N52 | PASS (fixed) | brief.md:96 | whole languages through the engines; the cut line finished |
| N53 | PASS | brief.md:70, :105 | |
| N54 | PASS (fixed) | brief.md:60, :76 | G5's names and the release `ryo` |
| N55 | PASS | brief.md:87, :99-103 | each (per step) point has its line |
| N56 | PASS | brief.md:85-109 | |
| N57 | PASS | sheet.md:637; brief.md:44, :104 | |
| N58 | PASS | profiling.py static | |
| N59 | PASS (at build) | brief.md:109 | |

Result: FAIL (E1, E2: each needs a shared file; every other line PASS).

## Fixes made

- api.txt: `impl<P: ProjectUseCase> ProjectEngine for P` moved from FACTORIES to NO LONGER PUBLIC (api.txt:925) with its
  reason (N49, N52; locked spec :54, :133). dataflow.py and the stub compile pass without it.
- brief.md:39 count (A1); :47 tests count (I3); :57-58 Django cells at nf139 (F4); :60, :76 G4/G5 (N54); :62-65 allowlist
  names measure (E2); :68-69 results (I4); :73-78 absolute paths (I4); :77 cold window command (N1, N2); :86 TAKES INSTRUMENTS
  (N49); :87 `<relation>` closed (N50); :88 OUTCOMES (N34); :96 SWAPPABLE PARTS finished (N52, N56); :98 BENCH names (N36).
- summary.md:16, :48, the FACTORIES block (the kit's constructors, re-exports, `LanguagePoint`), :288 sizes (J3).
- sheet.md: 5f "How it is built" (`LinkedProject`); section 8 G2 line (G2); section 9 imports (J3); PROFILING "Takes the kit"
  and the two `<relation>` names (N49, N50).
- tests.tsv:51 N and 4N (N22).

## Shared-file changes needed

1. tm-entries.md, the `crates/outbound/idiomatic-sh-ryo-language/Cargo.toml` allowlist: add `"idiomatic-sh-ryo-measure"` to
   `allowed-packages` (E2).
2. tm-violations.md:191: append "[RECHECK 29 Nov: done: tm-entries.md:113-114 point at crates/outbound/idiomatic-sh-ryo-language]" (E1).
3. checks/dataflow_paths.py:241 (D11) names the blanket `impl<P: ProjectUseCase> ProjectEngine for P` as the applied fix; it is
   now under NO LONGER PUBLIC, replaced by `LinkedProject` (the probe already uses `LinkedProject::new`): restate D11's fix text.
4. REVIEW-CHECKLIST.md N34 wording (as in recheck/outbound-cache.md item 4): answers are counted with `Instruments::outcome`.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E1 | PASS | tm-violations.md:191 (annotated done: tm-entries.md:115-117) |
| E2 | PASS | tm-entries.md:117 (allowlist gains `idiomatic-sh-ryo-measure`) |
