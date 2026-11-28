# Review of the 22 contract sheets (bead ryo-fmx3.1.13.23.4.49)
Reviewer: an agent that wrote none of the sheets, 28 Nov 2026. Read: COMMON.md 5 and 10, PLAN.md 1-6 and 10.5, every
sheet.md and api.txt, perf-gains.tsv, ledger.tsv. Checks run: quotes 1,488 / 0 failures; graph 21 sheets / 0 failures;
types 521 / 3 defined twice (RuleEmit, RuleRefusal, StepCount); ledger 305 / 6 failures (the six "no-home" rows).
Counts below are `pub`/`impl` lines above `# NO LONGER PUBLIC` in each api.txt.
## A. Blocking (fix before the owner reads the sheets as agreed)
**B1. About 35 type names are used by one sheet and defined on no sheet.** check-types.py finds a name defined twice,
never a name defined nowhere; this is PLAN 10.5's `values` trap, still open. Each line: the name, who must add it.
- relations: `HostedRelation`, `RelationName`, `KindVocabularies`, `KindWord`, `LanguageName`, `HostKind`,
  `HostColumnName`, `HostRelationName` (named by plan api.txt:14-15, which says "not yet on the relations listing";
  also programs, ryoql, validate, lint, sdk, describe, language). ryoql: `ObservationName` (plan api.txt:13, ryoql
  sheet.md:370 recommends ryoql own it), `Production` (its own api.txt:69), `RyoQlQuery`, `QueryModuleCatalog`,
  `QueryModuleSource`, `QueryBundleError`, `CatalogContent` (sdk decision 5, sheet.md:340). plan: `RuleCut`,
  `KindVocabulary` (programs api.txt:62), `RuleIdSchemaError` (sdk). operators: `StepNumber` (plan), `Purpose`
  (describe). corpus: `GlobSchemaError`, `ExecutablePermission` (lint api.txt:66, sdk). language: `Symbols`,
  `KindSet`, `GivenProjectInventory` (corpus, languages). sdk names `ryo_lint::{Column, ExecutablePermission,
  ObservationProducer, RelativePath}`: lint has none of them (it maps `RelativePath` to `ryo_language::FilePath`,
  lint api.txt:44; `ObservationProducer` is plan's, plan api.txt:42) -> sdk api.txt corrects the four paths.
  Change: each owner sheet adds the lines; check-types.py gains a "named but defined nowhere" pass (same script).
**B2. `Symbol` / `NameText` / `TextHash` / `NO_SYMBOL`: four sheets, three answers.** relations api.txt:566-570 moves
  all four to `ryo_symbols`; symbols sheet.md:205-213 drops `NameText`, `TextHash`, `NO_SYMBOL` and says its `Symbol`
  is the run's number, a different concept from relations' per-file `Symbol` (decision 1, sheet.md:333, recommends
  renaming the crate's types to `TextId`/`Dictionary`); table api.txt:75 defines `NameText`; language sheet.md:458-461
  keeps them where they are "until the two agree". Resolution: take symbols decision 1 (run number = `ryo_symbols::TextId`);
  the per-file `Symbol` and `NO_SYMBOL` stay in relations (they are what the SDK re-exports to language authors);
  `NameText` is the table's (api.txt:75); `TextHash` stays in language (symbols sheet.md:208). relations api.txt section 3
  is rewritten accordingly; operators api.txt drops `ryo_symbols::FixedWords` from `Resources::Symbols` (symbols
  sheet.md:209 removed it; nothing defines it).
**B3. The three double definitions.** `StepCount`: one concept (a number of steps), plan api.txt:68 (`usize`) and
  execute api.txt:65 (`u64`): execute imports `ryo_plan::StepCount`, width `u64`. `RuleRefusal`: two concepts with one
  name, programs api.txt:47 (load time) and execute api.txt:73 (per file): rename execute's `FileRefusal`.
  `RuleEmit`: plan api.txt:58 (written or not) and programs api.txt:69 (bound node and columns): rename programs'
  `BoundEmit`.
**B4. One plan or two (rip and replace).** plan sheet.md:410-416 keeps `rule_plan` and `SharedSteps` "in this build"
  so each worker merges per-rule plans again; programs sheet.md:410-414 recommends one merged plan. A second shape kept
  for the move is the half-way state the owner ruled out, and parked row 13 needs one frozen plan. Change: plan
  decision 4 becomes "one pack plan; `rule_plan` and `SharedSteps` private or gone"; plan api.txt loses them.
**B5. `on_owner`.** scheduler sheet.md:303-309 keeps it (`[perf]`, api.txt:15) because lint's session is thread-local;
  lint sheet.md:447-455 removes the thread-local and never calls it. Kept with no caller "until later" is a half-way
  state. Change: drop `on_owner` from scheduler api.txt in this build; keep d2502dca4's "`run` from inside a job" rows
  as contract rows; lint sheet.md:495 (nested rayon jobs, unchecked) becomes a test, not an open note.
**B6. The warm-rerun cell regresses under the cache and project drafts as written.** cache sheet.md:429 drops the
  whole-session store (Django warm 32 ms at build 139, the bar) and K's findings-only store gives 87 ms (sheet.md:441);
  only cache decision 3 (replay cross-file answers on a full scope hit) can recover it, and it is unmeasured. project
  sheet.md:493 says the opposite ("cross-file rules run again every time"). Change: cache decision 3 is part of the
  draft, not optional; project decision 3 is reworded "no carried row crosses the cache; on a full scope hit the
  cross-file phase is not entered"; the warm and one-edit cells are measured on ba657e79b plus decision 3 before the
  owner agrees either sheet (aim 1: every cell at build 139 or better).
**B7. The SDK cannot compose lint as drafted.** lint api.txt:35 fixes `LintParts.corpus: Co` at construction; a corpus
  needs the request's root, listing and files (sdk sheet.md:321-327). Change: `corpus` becomes a factory
  `Fn(&RootPath, CorpusListing, Vec<CorpusFile>) -> Co`, as `stores` already is.
**B8. `query run`'s table is shaped in three places.** lint api.txt:26 answers `RowsReport` (a `LintReport` and a
  total); sdk api.txt:113 keeps `RunReport`/`Heading`/`Row` as "the edge's own"; cli sheet.md:327-337 asks lint for the
  finished table. With cli decision 1 (compose here) the 85 lines would exist twice. Resolution: lint's `rows` answers
  the finished table (column names, typed rows, total, shown); the SDK re-exports it under its names; the command line
  prints. Note ryoql sheet.md:340: the headings come from the older lowering, so this ties to ryoql decision 1.
**B9. Aim 1 and 2 cannot be judged with today's gate.** benchmarks sheet.md:386: `landing-gate.sh` always exits 0
  (G4). benchmarks sheet.md:301 carries three failing tests "as known, compared by name": against the owner's rule
  (no record-as-known; fix the code). benchmarks sheet.md:210-212: no Asymptote lock holds `ns-per-element` or
  `growth-percent`, yet table sheet.md:406, relations :293, language :360 and store :361 say Asymptote holds them.
  Change: benchmarks decision 5 is a precondition of the build; the three failures are fixed or the owner rules; the
  four sheets drop the false claim and name the lock to add.
**B10. The import directions the sheets use are wider than PLAN section 4.** check-graph.py's MAY lets outbound import
  outbound, languages import outbound and application import application; PLAN 4 allows none of these. The drafts rely
  on them: language -> store (FileTree), store -> scheduler (WorkerCount), corpus -> language, project -> execute,
  execute -> screen, languages -> store. Change: the owner ratifies "same-layer imports allowed when acyclic" and
  PLAN 4 says so, or each edge is removed. Also languages sheet.md:277 says IMPORTS: language, but languages api.txt
  names `ryo_store::FileTree` (92-98), `ryo_relations`, `ryo_symbols`, `ryo_table`: fix the line (or re-export through
  language, languages decision 4, and say so).

## B. Other conflicts between sheets (each: the two places; the resolution)
- Language port: describe sheet.md:423 keeps `LanguagePort` for `relations`/`supports`; relations sheet.md:358-367
  drops both wrapper ports; validate sheet.md:266 takes kinds as a value. Keep the port and its tested failure path
  (contracts are not dropped for having one caller); relations decision 3 withdraws "drop the wrapper ports".
- Join: operators api.txt:111 removes `Join`; validate sheet.md:282 needs the written name for byte identity. Keep
  `OperatorName::Join` as a written name with no kernel; describe decision 2 (a typed written name) is the same fix.
- RuleOrdinal: screen api.txt:16,22,51,52 use a placeholder `ryo_programs::SelectedRuleOrdinal`; every other sheet uses
  `ryo_operators::RuleOrdinal` (operators api.txt:68). Screen switches.
- FileTree vs Tree: settled as `ryo_store::FileTree`; store sheet.md:217 still says the language sheet writes `Tree`.
- Who builds a file's slice of the project population: settled. execute sheet.md:526-529 (b) and project sheet.md:17,
  312-322 agree: project builds once per request and implements execute's `ProjectTablesPort`.
- `Bytes`: relations api.txt:584 moves it to language (language api.txt:133); execute api.txt (`FileNotes`) still names
  `ryo_relations::Bytes`. Execute changes.
- `Demand`, `ColumnSet`, render types: owned by operators (api.txt:198-227); language sheet.md:425-432 asks to move them
  to relations. Keep them in operators (the plan writes demand; language already imports operators).
- Typed cells (`Value`, `to_bits`, `NodeId`, `FileId`): relations sheet.md:345-356 keeps them "until decision 2"; the
  table listing makes `Value` private. Decide with the table spike; until then relations api.txt:186 is a no-home group.
- Cross-file name (`Name`, `NamePlace`, `CROSS_FILE`...): relations sheet.md:378 proposes symbols; symbols has no line.
- validate sheet.md:288 keeps the SDK's own `ValidateReport`/`StepCount`; sdk api.txt:144,146 re-exports one. SDK wins.
- Lint's refused-rule wording: lint and validate agree the edge asks validate; cli composes `query run` itself, so the
  cli sheet must say it composes validate for an `Unrunnable` rule too.

## C. Per sheet (Owns; surface; layout or hot path; gains)
| Sheet | Owns one thing? | Live items | Findings |
|---|---|---|---|
| table | yes | 63 | no CROSSED line, non-template headings, sheet.md:486-492 stale ("checks do not exist"); `TableFill::row` is a `dyn` call per row (api.txt:38) -> drop `row`, keep `column`; `write(&Shape)` drops the row hint row 37 pools on (sheet.md:454): spike |
| symbols | yes | 20 | `intern`/`text` per cell, concrete types: fine; row 13 "no copy" assumes all languages' fixed names known before freezing (sheet.md:380) |
| relations | yes | 417 | about 320 are one generated family (80 relations x unit/Row/Column, api.txt:218-459, and 80 macros, :460-541): list them as one generated item, not hand surface; true hand surface about 100 |
| operators | yes (functions by owner) | 251 | about 115 are the program vocabulary plan writes (OperatorCall, 45 argument structs, expressions: api.txt:71-187), needed; `FileBuffers`, `NodeCounters`, `NodeWork` (api.txt:248-269) are one worker's internals: keep private to execute's use via `run` |
| ryoql | yes | 69 | decision 1 keeps a second lowering (5,625 lines) "for this build": a half-way state the owner must rule on |
| plan | yes | 56 | B4 |
| programs | yes | 46 | decision 5 makes it own `LinkedLanguage` beside language's `LanguageConnection`: two descriptions of a language |
| screen | yes | 42 | placeholder names (B, RuleOrdinal) |
| execute | argued yes | 43 | B3; fine otherwise (generic over the store, one call per file) |
| project | argued yes | 16 | B6; `usize` and bare `Vec<u64>` named in prose only |
| language | no: "the contract ... plus the one value a linked language is" | 344 | 143 are the author library "kept as it is" (api.txt section 6), sized by a word grep that over-counts (sheet.md:456): size it from the nine languages' real imports; `file_rows`/`project` take `&mut dyn RowWriter`, a `dyn` call per row (api.txt:54,123); bare `usize` in `file_rows` |
| store | argued yes | 53 | `CellWord` slices cross per set; tree reads per cell, generic: fine; decision 2 moves `MemoryPort` to lint (lint already has it, api.txt:29) |
| cache | yes | 35 | B6; decision 4 (bytes) fine |
| corpus | argued yes | 51 | decision 1 needs B10 |
| scheduler | yes | 20 | B5 |
| lint | yes | 114 | B7, B8; decision 3 drops part of live row 10 (the whole-call memo): make the Tastemaker-check measurement a done-when line |
| validate | yes | 13 | conflicts above |
| describe | yes | 40 | fine; off every timed path |
| sdk | argued yes | 113 | B1 paths; decision 2 keeps a rayon type in public API: owner call |
| cli | argued yes | 122 | smallest need is 3 items (cli decision 3); the spec templates force 122: cut with a new spec version |
| languages | yes (per language) | 128 | B10 IMPORTS |
| benchmarks | not a crate | - | B9; `EnginePort` belongs here, not on programs (ledger rows 27, 187) |
**Gains designed away or put at risk:** the warm cell (B6); row 13 (needs B4 and symbols decision 2); row 10's memo
(lint decision 3, unmeasured); row 37 (table's write without a row hint, spike); rows 3/12 (per-row `dyn` left in
`TableFill::row` and `RowWriter`). Row 18 (packed tables per rule) and rows 6, 14, 17, 19, 24 are kept by the drafts.
**Aim 3: recorded changes that would still cross several crates under the drafts.** Row 5 (language + nine languages,
by nature); row 12 (operators `PlanInputs::facts`, execute, screen `ScreenFilePort::facts`, language `FactSource::fill`);
row 13 (programs, symbols, operators, screen, store, scheduler); row 21 (operators, symbols, screen); row 22 (store,
table `matching`, operators, symbols); row 35 (plan, operators `StepSummary`, screen); row 10 (lint, cache, corpus);
row 53 (cache, lint, plan's cut); row 54 (store, scheduler `WorkerCount`, edges); rows 3/45 (languages, relations,
operators' `Demand`); row 33 (store, python walker). Sheets that do not state their aim-3 list (COMMON item 10):
execute, screen, project, plan, programs, operators, symbols, relations, ryoql, table.
## D. Ledger: fates proposed for the six "no-home" traits
| Row | Trait | Proposed fate |
|---|---|---|
| 71 | `SemanticLookup` (main, render batch) | replaced-by: `ryo_operators::Resources::render` (operators sheet) |
| 72 | `ProducerPartitions` (main, per-rule partition requirement) | replaced-by: `ryo_programs::Programs::reads` and plan's cut; programs sheet adds the line, or restores it inside programs if `reads` cannot say "request-invariant" |
| 84 | `TreeSource` (main, a fact source holding the tree) | replaced-by: `ryo_language::FileFacts.tree` / `ryo_operators::PlanInputs::tree` (language sheet) |
| 128 | `RepresentationsItem` (main, restricted, cell/row/bulk reads) | replaced-by: `ryo_table::TableRead` (table sheet) |
| 215 | `ReportSelection` (tip, one implementor `Vec<usize>`) | replaced-by: private code in inbound/lint's report split (a trait with one implementation is no contract) |
| 218 | `TokenOrder` (tip, the `token-link` relation's events) | replaced-by: each language's `token-link` fill in outbound/language (`&NodeTable` becomes `&FileTree`) |
**"Named ... to confirm" rows (86): misassigned by name, fix the sheet column.** Four syntax-adapter `Output` traits
(262, 267, 295, 305) -> languages, not lint; markdown `Tree` (272) -> languages, not relations; python `Shape` (275) and
rust `Cell` (286) -> languages, not table; `Sealed` (102, 117, 250) -> the crate it seals (operators, relations), not
symbols; rust fixture `Run` (124, 258) and `CacheKey` (123, 257) are fixture source text, not contracts -> languages,
fate "fixture"; `Observed` (127, test fixture) -> project's restated boundary tests; `RunDecisions` (126) -> describe
says it is not its concept: execute or "dropped" by the owner; `EnginePort` (27, 187) -> benchmarks; `JobSchedulingPort`
(152, 289) -> languages (scheduler decision 5 leaves it in rust); `LintStorePort` (53) -> replaced-by `CachePort`;
`OperatorsPort` (86) -> replaced-by `RunUseCase`; `DigestPort`, `ObserverPort` (79, 85) and derived's six (58-63)
need an explicit fate on execute and operators (operators decision 4 covers derived only in part).
## E. Sheets written before perf-gains.tsv existed, and the rows to re-check
- operators (sheet.md:467 says so): re-check 12, 20, 25, 37, 38 against the tsv, and 47 (lost) for room.
- relations (sheet.md:276): re-check 3, 7, 12, 31, 44 and add 4, 24, 45. ryoql (sheet.md:276): re-check 1, 8, 40.
- symbols (section 7 cites PLAN 10.3 and perf-history.md): re-check 13 (parked:89d13a19e; PLAN 10.6), 21, 22, 39.
- table (cites PLAN 10.3): re-check 18, 22, 25, 30, 32, 33, 37, 39, 54 (lent columns, pools, indexes); rewrite :486-492.
