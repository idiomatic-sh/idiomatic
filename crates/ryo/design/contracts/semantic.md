# Semantic analysis is not boxed out

## Purpose

Ryo does not do semantic analysis yet, but its contracts must not prevent it. Owner: "the point is to not box us out of
it". This page records the assessment of every crate against REVIEW-CHECKLIST.md section M, the three wording fixes that
assessment produced, and a sketch of how a whole-program phase and a type-checker-backed relation would be added later.

## Scope

- **In:** the 22 crates of the rebuild, each assessed against checks M1 to M5 (110 checks); the sketch of two future
  extensions; known limits.
- **Out:** `inbound/describe` (dropped by the owner: "crate? delete both."). Building any semantic analysis now.

Line references are to the crate's own folder (`api.txt:N`, `summary.md` promise N, `sheet.md:N`) unless a crate is named.

## Definitions

| Term | Meaning |
|---|---|
| Relation | A named table of facts (rows) the rules query, declared in the catalog (`domain/relations`). |
| Catalog | The static list of relations, their columns and scopes (`ryo_relations::Catalog`). |
| Scope | Whether a relation's rows belong to one file (`RowScope::File`) or to the whole project (`RowScope::Project`). |
| Notes | Bytes a language writes about each file during the per-file pass, read later by its project reader. |
| Project reader | The language's code that reads manifests, layout and every file's notes into project-scope relations (`LanguagePort::project`). |
| Phase | One stage of a lint call: project population (0), per-file scan (1), cross-file (2). |
| Host relation | A relation whose rows the host (for example Tastemaker) supplies (`HostRelation`). |
| Build 139 | The frozen reference build, commit 2a207464c. |

## Requirements

| Id | Requirement | Verified by |
|---|---|---|
| REQ-SEM-1 (M1) | A new semantic relation family MUST enter through the catalog or a language's declarations, with no change to any crate's contract shape. | Table, column M1 |
| REQ-SEM-2 (M2) | No crate MUST assume the parser fills a relation. | Table, column M2 |
| REQ-SEM-3 (M3) | Repository-wide answers MUST reach the rules that need them. | Table, column M3 |
| REQ-SEM-4 (M4) | A phase before the per-file phase MUST be addable without breaking any crate's contract. | Table, column M4; section 2 |
| REQ-SEM-5 (M5) | No crate MUST fold or drop anything semantic. | Table, column M5 |

## Result

22 crates, 110 checks: 107 PASS, 3 FAIL. All three were fixed by a wording change on a summary page; no signature and no
mechanism changed, and no owner question was needed.

```gherkin
Feature: Section M review of a crate
  Scenario: A crate passes every M check
    Given a crate's api.txt, sheet.md and summary.md
    When each of M1 to M5 is checked against them
    Then every cell of its row reads PASS

  Scenario: A summary promise is narrower than the signatures
    Given a summary promise that forbids a semantic extension the signatures already allow
    When the M check reads the promise
    Then the cell is FAIL
    And the promise is reworded to match the signatures, with no signature changed
```

## 1. The table

| Crate | M1 new relations | M2 not parser-only | M3 repository-wide | M4 phase before | M5 nothing dropped |
|---|---|---|---|---|---|
| domain/table | PASS: a relation's columns use the kinds of `CellKind` (api.txt:106); a new kind is one more variant | PASS: knows no relation and no source (promise 1) | PASS: `Tables::Packed: Send + Sync` crosses workers (api.txt:66) | PASS: no phase in the contract; the store is injected (promise 6) | PASS: logical words only |
| domain/tree | PASS: a relation is not a tree item; the tree is one file's syntax (api.txt:101) | PASS: the tree is the parser's by design; a relation the language fills is `TreeReading::Filled` (relations api.txt:103), not a tree read | PASS: facts across files are relations, not trees | PASS: cleared per file (promise 4); a pass before would walk into the same writer | PASS: `Locate` kept (api.txt:239) |
| domain/symbols | PASS: texts are texts (`TextId`, api.txt:69) | PASS | PASS: seeded dictionaries number the same words alike (promise 2) | PASS: a pass before seeds words as the fixed names are seeded | PASS |
| domain/relations | PASS: one item directory per relation; the listing's lines are generic (`Relation::<Variant>`, api.txt:117; items api.txt:158); a semantic family already exists (`binding_resolution`, `resolves`, `expression_type`, `static_call`, `lookup_scope`, api.txt:147-156) | PASS: `TreeReading::Filled` "the language fills it" (api.txt:103); `Provenance::Manifests` is "the manifests of the project and the links between its files" (api.txt:112) | PASS: `RowScope::Project` (api.txt:136); `source_dependency` is scope Project, notes Needed | PASS: a static catalog, no phase (promise 2) | PASS: 41 optional capabilities kept (api.txt:109); `indent-region` and `mention` live in their languages (api.txt:117) |
| domain/operators | PASS: steps take a `RelationInput`, never a named relation (api.txt:409-410) | PASS: `PlanInputs::fill(RelationInput, ..)` (api.txt:410): the implementer picks the source | PASS: `RunPhase::AfterLastFile` (api.txt:404), `StepScope::CrossFile` (api.txt:68), `PlanInputs::hosted` (api.txt:412) | PASS: phases are named enums (api.txt:403-404, :68-69); a phase before is one more variant | PASS: the semantic render batch is `Resources::render` (api.txt:425; replaces `SemanticLookup`, api.txt:575) |
| domain/ryoql | PASS: relations are names checked against the catalog and the host's declarations (`CheckedQuery.hosted`, api.txt:215); leaks.py L3: 0 | PASS: text only | PASS | PASS: never plans (promise 1) | PASS |
| domain/plan | PASS: reads relations through `LowerEnv::Catalog: ryo_relations::Catalog` (api.txt:171) | PASS: knows no storage or source (promise 6) | PASS: `RuleSlice::Sliced` reads project-held relations as each file's rows (api.txt:89); `RuleCut::ProjectOnly` (api.txt:98) | PASS: `RuleCut` is a named enum (api.txt:96-99); facts a language makes before the files are project-held and need no new cut | PASS: a rule it cannot plan is named, not dropped (promise 3) |
| domain/programs | PASS: `RelationSupply { relation, supply }` per language (api.txt:58) | PASS: `Supply::Filled` (api.txt:55): the language fills it, whatever is behind it | PASS: `RuleRefusal::ProjectFacts` (api.txt:66) guards a project fact read per file without its slice | PASS: prepared once before the first file (promise 3) | PASS: one bad rule refuses only itself (promise 2) |
| application/screen | PASS: decides from the catalog (`Catalog::tree_reading`, relations api.txt:66) | PASS: anything it cannot read is "maybe" (promise 1; `ProjectionCoverage::Partial`, api.txt:112) | PASS: `Verdict::Absent` for a cross-file input (api.txt:52) | PASS: per worker, read only (promise 2) | PASS: never changes a finding (promise 1) |
| application/execute | PASS: `ProjectTables::file_tables(.., &[Relation], ..)` (api.txt:111) | PASS: three sources: the language's fill, the project's tables (api.txt:111) and the host's (`HostTables::fill`, api.txt:119) | PASS: `ScanFile.project_tables` (api.txt:71) | PASS: `CrossFileSink::notes` is "sent even when no rule runs on it" (api.txt:115), so a notes-only pass is a `scan` with no enabled rules | PASS |
| application/project | PASS: lends any project relation per file (api.txt:76) | PASS: rows come from `LanguagePort::project(.., &mut dyn RowWriter)` (language api.txt:631) | PASS: `cross_file` (api.txt:58) and `ProjectReach::PerFile` (api.txt:84) | PASS: `project_population` already runs "before the first file" (api.txt:53); reading files' notes there is one more field on `ProjectInputs` (api.txt:73) | PASS: a rule that cannot be lent per file is routed to `cross_file`, not dropped (`ProjectReach::WholeProject`, api.txt:85) |
| outbound/language | PASS: one `Fillers::<relation>` per catalog relation, generated (api.txt:56), and `named_declarations` (api.txt:47) | **FAIL, fixed**: promise 2 now reads "every relation the language fills for that file is filled from that one walk's file state (`Fillers::File`)", which may hold a type checker's answer; the signatures always allowed it (`Fillers::File<'f>` is the language's own type, api.txt:55) | PASS: `ProjectRequest.notes`, "what the language wrote of each of those files" (api.txt:230; 2a207464c project/types.rs:34-35), and `file_rows` (api.txt:71) | PASS: `ProjectToRead` already carries `files` and `notes` (api.txt:637) | PASS: `Semantics<M>` is folded into `Fillers` and `capabilities` with every optional relation kept (api.txt:798); `SemanticSession` is `FactSource::render` (api.txt:795) |
| outbound/store | PASS: one table type for everything (promise 5) | PASS | PASS: `pack`, `renumber`, `population` (api.txt:82-85) | PASS | PASS |
| outbound/cache | PASS: knows only bytes under keys (promise 5) | PASS | PASS: `KeptScope.whole`, the scope-wide record next to the per-file ones (api.txt:59) | PASS | PASS |
| outbound/corpus | PASS: knows no relation | **FAIL, fixed**: promise 1 now reads "nothing else in the engine opens one" and states the exception: a language's project reader reads below the root for a `Repository::Disk` request (2a207464c language project/types.rs:21) and lists what it read in `Resolved.consulted` (:57-61) | PASS: `observe_entry` (api.txt:36) | PASS: `inventory` lists every file before any is read (api.txt:35) | PASS |
| outbound/scheduler | PASS | PASS | PASS | PASS: generic jobs (`spread`, api.txt:30) | PASS |
| inbound/lint | PASS: host relations are declared, not named (`HostRelation`, api.txt:73) | PASS: a host may fill a relation with any library (api.txt:73) | PASS: `LintEnv::CrossFile` (api.txt:200) | **FAIL, fixed**: promise 4 now reads "each file is read once per pass, and a call makes one pass over its files, as build 139 does", which allows a pass before the per-file one; the pass itself reuses `LintEnv::Scan` (api.txt:198) | PASS |
| inbound/validate | PASS: checks against the catalog and `ValidateRequest.hosted` (api.txt:41) | PASS | PASS | PASS: one query, no state (promise 1) | PASS: the report lists the relations used (api.txt:40) |
| edges/sdk | PASS: a language linked with a type checker is one more `Languages` entry (`Linter::new`, api.txt:47) | PASS | PASS | PASS: composes once in `new` (promise 2) | PASS |
| edges/cli | PASS: `linked() -> Languages` (api.txt:60) | PASS | PASS | PASS: one command, one call (promise 1) | PASS |
| languages | PASS: a new catalog relation is one `NotYetRead` line in each language's `each_absent!` list (sheet.md:249), by design ("every relation has an answer"), no contract change | PASS: python's `expression_type` filler (parser-derived today) can change its body alone | PASS: the project readers write project relations from the files' notes (`source_dependency`) | PASS: `linked()` builds both values through `link!(name, walk: .., project: ..)` (api.txt:44) | PASS: the same facts and rows (promise 5) |
| benchmarks | PASS: measures parity and speed; no relation passes through it (sheet.md:26) | PASS | PASS | PASS | PASS |

## 2. Sketch: a phase before the per-file one, and a relation backed by a type checker

### 2.1 What runs today

The phases a lint call runs, as moved from build 139:

```rust
// the phase a plan step runs in (domain/operators)
pub enum ryo_operators::run::types::RunPhase<'a> {
    File(ryo_table::CellWord),
    AfterLastFile(ryo_operators::AdmittedSubjects<'a>),
}
// how a rule is cut across the phases (domain/plan)
pub enum ryo_plan::partition::types::RuleCut { FileLocal, ProjectOnly, Split(ryo_plan::Cut) }
// what the engine reads a relation from (domain/relations)
pub enum ryo_relations::catalog::types::TreeReading { Nodes, Edges, Places, TokenLinks, Filled }
// a language's notes for a file, sent even when no rule runs on it (application/execute)
pub fn ryo_execute::CrossFileSink::notes(&mut self, ryo_relations::FileId, ryo_language::Bytes);
```

0. **`project_population`**, once per project before the first file: the languages' project readers read the manifests
   and the layout (`LanguagePort::project`, `ProjectToRead`) into project-scope relations. Execute lends each file its
   slice (`ProjectTables::file_tables`) when `ProjectPopulation::per_file` answers `PerFile` (plan: `RuleSlice::Sliced`).
1. **`scan`**, once per file: one walk; relations filled on demand; the file's notes sent to `CrossFileSink::notes`.
2. **`cross_file`**, after the last file: the project readers see every file's notes together (`ProjectToRead.notes`) and
   write relations such as `source_dependency`; the `ProjectOnly` and `Split` rules run.

Whole-program knowledge therefore already reaches rules twice: from the manifests before the files, and from every
file's notes after them.

### 2.2 A phase before the per-file one

Whole-program knowledge from the sources first, then per-file rules that use it. Steps:

1. A notes-only pass: execute's own `scan` with no enabled rules (notes are sent "even when no rule runs" on a file,
   execute api.txt:115). Notes are the language's own bytes, so a language may write any per-file summary there (python's
   notes already feed its `source_dependency`).
2. Phase 0 with those notes.
3. Phase 1 as today.

| Crate | Change |
|---|---|
| inbound/lint | Orders the extra pass: an internal step over `LintEnv::Scan` (promise 4 allows it). |
| application/project | Takes the notes in `project_population`: one field on `ProjectInputs`, handed into `ProjectToRead.notes`, which exists. |
| domain/plan, domain/operators | Only if rules themselves make the whole-program facts (a RyoQL rule whose output other rules read per file): `RuleCut` and `RunPhase` each gain a variant (before the first file). Both are named enums. |
| every other crate | Nothing: the language's `project` already reads every file's notes together; execute already lends project relations per file; plan already slices project-held relations per file. |

Cost: each file is read twice and its notes are held for the run (cross_file already holds them). It needs its own gate
figures, so adding it is an owner decision; the contracts do not block it.

```gherkin
Feature: A pass before the per-file phase
  Scenario: Notes are collected without running rules
    Given a lint call with a notes-only pass ordered before phase 0
    When execute scans each file with no enabled rules
    Then CrossFileSink::notes receives every file's notes
    And project_population reads them through ProjectToRead.notes
    And no contract signature outside lint and project changes
```

### 2.3 A relation backed by another library (a type checker)

Three routes; none needs a contract change.

| Route | How |
|---|---|
| Per file, in the language | `expression_type` (scope File; column `resolution` = atom, union, unknown, type-error) is filled from python's parse today. A type checker goes behind `Fillers::expression_type`: the walk runs the checker over the file and keeps its answer in the language's own `Fillers::File`; coverage stays `Answers`, supply stays `Filled`. Types that need other files need the checker's whole-program state at walk time: the language can share it between its two values (both made by `link!`, both `Send + Sync`), or a later field on `WalkRequest` (built only by the engine) can lend the project reader's `Resolved<Derived>`. That field is additive and has no user yet, so it is not drafted. |
| Project scope, in the project reader | A new relation (for example `call_target`, scope Project, notes Needed) is one item in relations and one `NotYetRead` line per language, filled by `ProjectUseCase::project` from every file's notes through `dyn RowWriter`. For a `Repository::Disk` request the checker may read below the root itself and lists what it read in `Resolved.consulted` (corpus promise 1). Rules read it per file when it is sliced, else in `cross_file`. |
| From the host | Tastemaker runs any checker and passes rows as a `HostRelation` (lint api.txt:73). |

In every route the walk, fill, screen, operators, store, symbols and table contracts, the catalog's shape, the cache (the
scope-wide record holds a scope's dependencies) and the edges stay unchanged.

```gherkin
Feature: A type-checker-backed relation
  Scenario: The language fills expression_type from a type checker
    Given python's Fillers::expression_type runs a type checker over the file
    When a rule reads expression_type
    Then the rows come from Fillers::File
    And the catalog reports supply Filled and coverage Answers
    And no engine crate's contract changes
```

### 2.4 Known limits

These are not failures; each would be a later additive change, none drafted now.

| Limit | Consequence | Later change |
|---|---|---|
| A host cell is only File, Number or Text (`HostKind`, relations api.txt:175-178). | A host-run checker cannot point at a node or span. | One more `HostKind` variant. |
| A project relation with a node or span column is not lent per file (`per_file`, project api.txt:75). | Per-file rules over node-keyed whole-program facts run in `cross_file`. | A speed matter, not a closed door. |

## 3. Checks after the fixes

1. Run every `checks/check-*.py`, `checks/leaks.py` and `checks/dataflow.py`.
2. They print only the three known lines: operators api.txt:121 `FileBuffers::store`; project brief BLOCKED ON OWNER
   11.11; sdk brief BLOCKED ON OWNER 20.8.
3. No api.txt changed, so the stub workspace was not regenerated.
