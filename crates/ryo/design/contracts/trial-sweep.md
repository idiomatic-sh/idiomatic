# Trial sweep: the 24 fixes of the operators trial, applied and swept (HANDOFF 29 Nov)

Source: `domain/operators/trial.md` (bead ryo-fmx3.1.13.23.4.169), 24 `FIX n:` lines. Each was applied to the file it names
and tagged `[changed: HANDOFF 29 Nov: trial FIX n]`. moves.tsv, tests.tsv and api.txt were unchanged since the trial
(same sha256 as its INPUT lines), so their line numbers held; sheet.md had changed since, so FIX 4, 5 and 10 were placed by
their text. Scripts: the scratch copies of `apply_fixes.py`, `derive_sweep.py`, `sweeps.py`, `counts.py` (session scratchpad).

## Classification

| FIX | file | kind | pattern | sweep |
|---|---|---|---|---|
| 1 | operators api.txt | PATTERN P7 | an enum listed without its variants (the tag says 35, one line listed) | every listing scripted (`pub enum` with no variant line; collection templates and the languages listing's indented variants excepted): 0 more |
| 2 | operators api.txt | PATTERN P1 | derive tags missing on listing lines | every listing scripted (below) |
| 3 | operators moves.tsv | PATTERN P2 | a row calls an item crate-private that a public signature needs | every moves.tsv scripted (an item a row calls crate-private but the listing lists public): 0 more; the stub compile (E0446, `private_interfaces` under -D warnings) holds the rest |
| 4 | operators sheet.md | one-off | the crate-internal `OperatorsItem` trait's text behind the listing | - |
| 5 | operators sheet.md | one-off | a file the sheet's tree promised every item but moves.tsv names for two | - |
| 6 | operators moves.tsv | PATTERN P4 | two live rows write one Cargo.toml, one superseded | every moves.tsv scripted: 1 more, domain/ryoql (row 31 marked superseded by row 3) |
| 7 | operators moves.tsv | PATTERN P5 | a stale count (of concepts; of public lines) | every moves.tsv, brief.md and sheet.md scripted for "the N concepts": 0 more; every brief's item-2 public-line count against its listing: 6 recounted where this pass changed the listing (operators, execute, scheduler, language, measure, profile) |
| 8 | table api.txt | PATTERN P1 | as FIX 2 (`ColumnName`, `Shape`) | with P1; `Shape` keeps its hand-written `Clone` (a reference count), so its derives are `Debug, PartialEq, Eq` |
| 9 | operators moves.tsv | one-off | a function family's meaning named | - |
| 10 | operators sheet.md | one-off | `FunctionsItem`'s shape | - |
| 11 | operators api.txt | one-off | `bind` refuses a text maker | - |
| 12 | operators moves.tsv | one-off | build 139's `E`/`V` named as crate-private types | - |
| 13 | operators moves.tsv | one-off | the glob interpreter's `compile` does not move | - |
| 14 | operators moves.tsv | one-off | a missed neutral-fixture line (L189) | leaks.py re-run: 0 leaks |
| 15 | operators tests.tsv | one-off | a test row's sides | - |
| 16 | operators api.txt | one-off | an open question tagged (`RegexReason`) | left for the PM (see below) |
| 17 | operators tests.tsv | one-off | a restated row; two rows to plan | - |
| 18 | operators moves.tsv | one-off | the memo's new home named | - |
| 19 | operators tests.tsv | one-off | three rows placed by what they prove | - |
| 20 | operators tests.tsv | one-off | a second destination | - |
| 21 | operators tests.tsv | one-off | ordinary-order rows to the comparator's test | - |
| 22 | operators tests.tsv | one-off | `cases.rs` at the crate root | - |
| 23 | operators moves.tsv | one-off | the glob translation's destination | - |
| 24 | operators tests.tsv | one-off | test files in `service_test/<topic>/test.rs` | - |

FIX 19 to 24 place test rows by what each test proves; that is a reading of each test, not a mechanical class. A scripted
check (a tests.tsv destination outside every moves.tsv directory) gave 358 hits, all companion test files that moves.tsv
does not list by design (`use_case_test/<topic>/test.rs`), so it does not find this defect and was not used.

## P1: derive tags (FIX 2, FIX 8)

Rule applied to the public part of every listing (inbound/describe dropped): an integer newtype and a fieldless enum get
`[derives: Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord]`; a `Box<str>` newtype gets
`[derives: Clone, Debug, PartialEq, Eq, Hash]` (table's `ColumnName` also `PartialOrd, Ord`, FIX 8); in operators every
type reachable from `OperatorCall` and `PlanExpression` by fields and payloads (71 types; the one outside type they reach
is `ryo_table::ColumnName`) gets `[derives: Clone, Debug, PartialEq, Eq, Hash]` where no leaf rule applies. Skipped: a line
already tagged, a generic type, and a type whose listing already writes one of those impls by hand.

| crate | lines tagged |
|---|---|
| domain/operators | 86 (13 integer newtypes, 7 fieldless enums, 5 `Box<str>` newtypes, 61 of the call closure) |
| domain/relations | 38 |
| outbound/language | 37 |
| domain/ryoql | 22 |
| inbound/lint | 18 |
| domain/tree | 15 |
| domain/table | 11 (`ColumnName` and `Shape` among them, FIX 8) |
| application/screen | 10 |
| application/execute | 7 |
| domain/plan, outbound/corpus | 6 each |
| domain/programs, application/project, outbound/cache | 4 each |
| domain/symbols | 3 |
| languages | 1 (`PythonTargetVersion`, build 139's derives) |
| **total** | **272 lines in 16 listings** (scheduler, store, validate and measure: every candidate already tagged or written by hand) |

The stub workspace turns each tag into `#[derive(..)]`; the cold compile of this pass (31 packages, -D warnings) holds them.

## Left for the PM

- FIX 16 tags a question in operators api.txt:271 ("decide whether a RegexReason field is needed"): it is the trial
  builder's text, applied verbatim; a builder must not decide it, so the PM rules before bead .8 reaches that line.
