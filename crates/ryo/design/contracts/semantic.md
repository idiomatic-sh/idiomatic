# Semantic analysis is not boxed out: every crate against checklist section M (bead ryo-fmx3.1.13.23.4.163, 29 Nov)

Owner: "we will eventually also do semantic analysis we must support it all"; "the point is to not box us out of it".
REVIEW-CHECKLIST.md section M: M1 a new semantic relation family goes in through the catalog or a language's declarations
with no change to this crate's contract shape; M2 nothing assumes the parser fills a relation; M3 repository-wide answers
reach the rules that need them; M4 a phase before the per-file one could be added without breaking this crate's contract;
M5 nothing semantic is folded or dropped.

**Result: 22 crates, 110 checks, 3 FAIL, all 3 fixed with a wording change on a summary page (no signature changed, no
mechanism changed). No owner question.** `inbound/describe` is dropped (owner: "crate? delete both.") and not assessed.

Line references are to the crate's own folder (`api.txt:N`, `summary.md` promise N, `sheet.md:N`) unless named.

## 1. The table

| Crate | M1 new relations | M2 not parser-only | M3 repository-wide | M4 phase before | M5 nothing dropped |
|---|---|---|---|---|---|
| domain/table | PASS: a relation's columns use the kinds of `CellKind` (api.txt:106); a new kind would be one more variant | PASS: knows no relation and no source (promise 1) | PASS: `Tables::Packed: Send + Sync` crosses workers (api.txt:66) | PASS: no phase in the contract; the store is injected (promise 6) | PASS: logical words only |
| domain/tree | PASS: a relation is not a tree item; the tree is one file's syntax (api.txt:101) | PASS: the tree is the parser's by design; a relation the language fills is `TreeReading::Filled` (relations api.txt:103), not a tree read | PASS: facts across files are relations, not trees | PASS: cleared per file (promise 4); a pass before would walk into the same writer | PASS: `Locate` kept (api.txt:239) |
| domain/symbols | PASS: texts are texts (`TextId`, api.txt:69) | PASS | PASS: seeded dictionaries number the same words alike (promise 2) | PASS: a pass before seeds words as the fixed names are seeded | PASS |
| domain/relations | PASS: one item directory per relation, the listing's lines are generic (`Relation::<Variant>`, api.txt:117; items api.txt:158); a semantic family is already there (`binding_resolution`, `resolves`, `expression_type`, `static_call`, `lookup_scope`, api.txt:147-156) | PASS: `TreeReading::Filled` "the language fills it" (api.txt:103); `Provenance::Manifests` is "the manifests of the project and the links between its files" (api.txt:112, build 139's doc) | PASS: `RowScope::Project` (api.txt:136); `source_dependency` is scope Project, notes Needed (2a207464c) | PASS: a static catalog, no phase (promise 2) | PASS: 41 optional capabilities kept (api.txt:109); `indent-region` and `mention` moved to their languages, not dropped (api.txt:117) |
| domain/operators | PASS: steps take a `RelationInput`, never a named relation (api.txt:409-410) | PASS: `PlanInputs::fill(RelationInput, ..)` (api.txt:410): the implementer picks the source | PASS: `RunPhase::AfterLastFile` (api.txt:404), `StepScope::CrossFile` (api.txt:68), `PlanInputs::hosted` (api.txt:412) | PASS: phases are named enums (api.txt:403-404, :68-69); a phase before is one more variant | PASS: main's semantic render batch kept as `Resources::render` (api.txt:425; `SemanticLookup` replaced, api.txt:575) |
| domain/ryoql | PASS: relations are names checked against the catalog and the host's declarations (`CheckedQuery.hosted`, api.txt:215); leaks.py L3: 0 | PASS: text only | PASS | PASS: never plans (promise 1) | PASS |
| domain/plan | PASS: reads relations through `LowerEnv::Catalog: ryo_relations::Catalog` (api.txt:171) | PASS: knows no storage or source (promise 6) | PASS: `RuleSlice::Sliced`, project-held relations read as each file's rows (api.txt:89); `RuleCut::ProjectOnly` (api.txt:98) | PASS: `RuleCut` is a named enum (api.txt:96-99); facts a language makes before the files are project-held and need no new cut | PASS: a rule it cannot plan is named, not dropped (promise 3) |
| domain/programs | PASS: `RelationSupply { relation, supply }` per language (api.txt:58) | PASS: `Supply::Filled` (api.txt:55): the language fills it, whatever is behind it | PASS: `RuleRefusal::ProjectFacts` (api.txt:66) guards a project fact read per file without its slice | PASS: prepared once before the first file (promise 3) | PASS: one bad rule refuses only itself (promise 2) |
| application/screen | PASS: decides from the catalog (`Catalog::tree_reading`, relations api.txt:66) | PASS: anything it cannot read is "maybe" (promise 1; `ProjectionCoverage::Partial`, api.txt:112) | PASS: `Verdict::Absent` for a cross-file input (api.txt:52) | PASS: per worker, read only (promise 2) | PASS: never changes a finding (promise 1) |
| application/execute | PASS: `ProjectTables::file_tables(.., &[Relation], ..)` (api.txt:111) | PASS: three sources, the language's fill, the project's tables (api.txt:111) and the host's (`HostTables::fill`, api.txt:119) | PASS: `ScanFile.project_tables` (api.txt:71) | PASS: `CrossFileSink::notes` is "sent even when no rule runs on it" (api.txt:115), so a notes-only pass is a `scan` with no enabled rules | PASS |
| application/project | PASS: lends any project relation per file (api.txt:76) | PASS: rows come from `LanguagePort::project(.., &mut dyn RowWriter)` (language api.txt:631) | PASS: `cross_file` (api.txt:58) and `ProjectReach::PerFile` (api.txt:84) | PASS: `project_population` already runs "before the first file" (api.txt:53); reading files' notes there is one more field on `ProjectInputs` (api.txt:73) | PASS: a rule that cannot be lent per file is routed to `cross_file`, not dropped (`ProjectReach::WholeProject`, api.txt:85) |
| outbound/language | PASS: one `Fillers::<relation>` per catalog relation, generated (api.txt:56), and `named_declarations` (api.txt:47) | **FAIL, fixed**: promise 2 said "every relation is filled from that walk" (summary.md:221); now "every relation the language fills for that file is filled from that one walk's file state (`Fillers::File`)", which may hold a type checker's answer; the signatures always allowed it (`Fillers::File<'f>` is the language's own type, api.txt:55) | PASS: `ProjectRequest.notes`, "what the language wrote of each of those files" (api.txt:230; 2a207464c project/types.rs:34-35), and `file_rows` (api.txt:71) | PASS: `ProjectToRead` already carries `files` and `notes` (api.txt:637) | PASS: `Semantics<M>` folded into `Fillers` and `capabilities` with every optional relation kept (api.txt:798); `SemanticSession` is `FactSource::render` (api.txt:795) |
| outbound/store | PASS: one table type for everything (promise 5) | PASS | PASS: `pack`, `renumber`, `population` (api.txt:82-85) | PASS | PASS |
| outbound/cache | PASS: knows only bytes under keys (promise 5) | PASS | PASS: `KeptScope.whole`, the scope-wide record next to the per-file ones (api.txt:59) | PASS | PASS |
| outbound/corpus | PASS: knows no relation | **FAIL, fixed**: promise 1 said "nothing else in the run opens" a source file (summary.md:68-69), which ruled out a library that reads the repository itself and was not true of build 139 (a language's project reader reads below the root for a `Repository::Disk` request, 2a207464c language project/types.rs:21, and lists what it read in `Resolved.consulted`, :57-61); now "nothing else in the engine opens one", with that case stated | PASS: `observe_entry` (api.txt:36) | PASS: `inventory` lists every file before any is read (api.txt:35) | PASS |
| outbound/scheduler | PASS | PASS | PASS | PASS: generic jobs (`spread`, api.txt:30) | PASS |
| inbound/lint | PASS: host relations are declared, not named (`HostRelation`, api.txt:73) | PASS: a host may fill a relation with any library (api.txt:73) | PASS: `LintEnv::CrossFile` (api.txt:200) | **FAIL, fixed**: promise 4 said "Each file is read once per call" (summary.md:112), which forbids reading every file before the per-file pass; now "once per pass, and a call makes one pass over its files, as build 139 does", the same figure today; the pass itself reuses `LintEnv::Scan` (api.txt:198) | PASS |
| inbound/validate | PASS: checks against the catalog and `ValidateRequest.hosted` (api.txt:41) | PASS | PASS | PASS: one query, no state (promise 1) | PASS: the report lists the relations used (api.txt:40) |
| edges/sdk | PASS: a language linked with a type checker is one more `Languages` entry (`Linter::new`, api.txt:47) | PASS | PASS | PASS: composes once in `new` (promise 2) | PASS |
| edges/cli | PASS: `linked() -> Languages` (api.txt:60) | PASS | PASS | PASS: one command, one call (promise 1) | PASS |
| languages | PASS: a new catalog relation is one `NotYetRead` line in each language's `each_absent!` list (sheet.md:249), by design ("every relation has an answer"), no contract change | PASS: python's `expression_type` filler (parser-derived today) can change its body alone | PASS: the project readers write project relations from the files' notes (`source_dependency`) | PASS: `linked()` builds both values through `link!(name, walk: .., project: ..)` (api.txt:44) | PASS: the same facts and rows (promise 5) |
| benchmarks | PASS: measures parity and speed; no relation passes through it (sheet.md:26) | PASS | PASS | PASS | PASS |

## 2. Sketch: a phase before the per-file one, and a relation backed by a type checker

**What runs today (build 139, moved).** A lint call has three phases. (0) `project_population`, once per project before
the first file: the languages' project readers read the manifests and the layout (`LanguagePort::project`,
`ProjectToRead`) into project-scope relations; execute lends each file its slice (`ProjectTables::file_tables`) when
`ProjectPopulation::per_file` answers `PerFile` (plan: `RuleSlice::Sliced`). (1) `scan`, once per file: one walk, relations
filled on demand, the file's notes sent to `CrossFileSink::notes`. (2) `cross_file`, after the last file: the project
readers see every file's notes together (`ProjectToRead.notes`) and write relations such as `source_dependency`; the
`ProjectOnly` and `Split` rules run. So whole-program knowledge already reaches rules twice: from the manifests before the
files, and from every file's notes after them.

**A phase before the per-file one** (whole-program knowledge from the sources first, then per-file rules using it).
- *What it is:* a notes-only pass, then (0) with the notes, then (1) as today. The pass is execute's own `scan` with no
  enabled rules: notes are sent "even when no rule runs" on a file (execute api.txt:115). The notes are the language's own
  bytes, so a language may write any per-file summary there (python's notes already feed its `source_dependency`).
- *Which crates change:* **lint** orders the extra pass (an internal step over `LintEnv::Scan`; promise 4 now allows it);
  **project** takes the notes in `project_population` (one field on `ProjectInputs`, handed into `ProjectToRead.notes`,
  which exists). Nothing else: the language's `project` already reads "every file's notes together"; execute already
  lends project relations per file; plan already slices project-held relations per file.
- *Only if rules themselves make the whole-program facts* (a RyoQL rule whose output other rules read per file): plan's
  `RuleCut` and operators' `RunPhase` each gain a variant (before the first file). Both are named enums; nothing else moves.
- *What it costs:* each file is read twice and its notes held for the run (cross_file already holds them). It needs its own
  gate figures, so it is an owner decision when someone wants it; the contract does not block it.

**A relation backed by another library (a type checker).** Three routes, none needing a contract change:
- *Per file, in the language* (`expression_type`, scope File, column `resolution` = atom, union, unknown, type-error): python
  fills it from its parse today. A type checker goes behind `Fillers::expression_type`: the walk runs the checker over the
  file and keeps its answer in the language's own `Fillers::File`; coverage stays `Answers`, the supply `Filled`. Types
  that need other files need the checker's whole-program state at walk time: the language can share it between its two
  values (both made by `link!`, both `Send + Sync`), or a later field on `WalkRequest` (built only by the engine) can lend
  the project reader's `Resolved<Derived>`. That field is additive and has no user yet, so it is not drafted (no hollow artifacts).
- *Project scope, in the project reader* (say a new `call_target`, scope Project, notes Needed): one item in relations (and
  one `NotYetRead` line per language), filled by `ProjectUseCase::project` from every file's notes through
  `dyn RowWriter`; for a `Repository::Disk` request the checker may read below the root itself and lists what it read in
  `Resolved.consulted` (corpus promise 1 as fixed). Rules read it per file when it is sliced, else in `cross_file`.
- *From the host:* Tastemaker runs any checker and passes rows as a `HostRelation` (lint api.txt:73).

**What does not change in any route:** the walk, fill, screen, operators, store, symbols and table contracts; the
catalog's shape; the cache (the scope-wide record holds a scope's dependencies); the edges.

**Known limits, not FAILs (each would be a later additive change, none drafted now):**
- A host cell is only File, Number or Text (`HostKind`, relations api.txt:175-178), so a host-run checker cannot point at
  a node or span; a node or span host kind would be one more variant.
- A project relation with a node or span column is not lent per file (`per_file`, project api.txt:75), so per-file rules
  over node-keyed whole-program facts run in `cross_file`. That is a speed matter, not a closed door.

## 3. Checks after the fixes
All `checks/check-*.py`, `checks/leaks.py` and `checks/dataflow.py` print only the three known lines (operators
api.txt:121 `FileBuffers::store`; project brief BLOCKED ON OWNER 11.11; sdk brief BLOCKED ON OWNER 20.8). No api.txt
changed, so the stub workspace was not regenerated.
