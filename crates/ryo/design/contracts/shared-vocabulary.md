# Shared vocabulary: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.47 | One owner for every type several crates name | closed |
| ryo-fmx3.1.13.23.4.75 | The tables rebuilt from the listings, with the import-direction check | closed |
| ryo-fmx3.1.13.23.4.76 | The system review that settled owners and renames | closed |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Many crates name the same types. Each such type has exactly one owning crate, every user may import that owner under
the layer rules, and one word never means two things. This page lists those owners and how each clash of words is
resolved.

## 2. Scope

| In | Out |
|---|---|
| Types named by three or more other listings, and every type whose owner or name the system review settled | Types used by one crate only (its own `api.txt`) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Listing | A crate's `api.txt`. |
| Owner | The one crate whose listing defines the type. |
| Named in | How many other listings name the type on a live line (the owner's own listing, the `NO LONGER PUBLIC` group and `--` move notes not counted). |
| Import direction | The layer rule for which crate may import which (PLAN Appendix A section 2), plus the user's `IMPORTS:` line. |
| Associated type | A type declared inside a trait (`Tables::Prepared`), which `check-types.py` does not see as a top-level name. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: this page is a rule over all listings. | None. | Every crate's listing and review (checklist B3) | n/a |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The shared types and their owners are in 6.1 and 6.2.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-VOCAB-01 | Every top-level type MUST be defined by exactly one listing. | `python3 checks/check-types.py`: 893 types, 0 defined twice |
| REQ-VOCAB-02 | Every `ryo_<crate>::Name` a listing names MUST be defined by some listing. | `checks/check-types.py` second pass: 0 undefined |
| REQ-VOCAB-03 | Every live use of a type outside its owner MUST be allowed by the import directions and named on the user's `IMPORTS:` line. | `python3 checks/check-graph.py`: 0 forbidden |
| REQ-VOCAB-04 | One word MUST NOT name two concepts, including a top-level name reused as an associated type (6.3). | Review (checklist B3) |
| REQ-VOCAB-05 | A language MUST reach the shared types through `ryo_language`'s re-exports, so its `IMPORTS:` line is `language`. | `checks/check-graph.py` |

The nine languages name seven shared types by their defining crate (`ryo_relations::{Relation, Column}`,
`ryo_table::{Count, CellKind}`, `ryo_tree::{FileTree, KindSet}`, `ryo_symbols::Dictionary`); each is re-exported by the
language listing (its section 4b). The SDK re-exports domain, application and outbound types (for example
`ryo_execute::ProviderFault`, `ryo_table::{CellKind, ColumnName, RowCount}`, twelve ryoql types); edges/sdk decision 7
widens the edges row of the import directions: an edge may also re-export the types an inbound request or report names.

### 6.1 Owned once

| Type | Owner | Named in (other listings) | Users | Every user may import it | What it is |
|---|---|---|---|---|---|
| `Relation` | domain/relations | 7 | screen, execute, plan, programs, ryoql, language, languages (re-export) | yes | one table of the catalog |
| `RelationName` | domain/relations | 7 | execute, plan, programs, ryoql, validate, sdk | yes | the name of a relation Ryo owns or a host declares |
| `HostedRelation` | domain/relations | 6 | plan, programs, ryoql, lint, validate, sdk | yes | a relation a host declares: name and columns |
| `LanguageName` | domain/relations | 5 | plan, language, lint, sdk | yes | a language's name; in relations so plan (domain) can name it |
| `FileId` | domain/relations | 3 | execute, project, language | yes | a file's number in a run |
| `UnknownName` | domain/relations | 3 | project, language | yes | a name a language could not resolve |
| `CellKind` | domain/table | 6 | relations, store, language, languages (re-export), lint, sdk | yes | what a column holds: node, symbol, file, span, number, flag |
| `CellWord` | domain/table | 5 | relations, operators, screen, language, store | yes | one cell, a 64-bit word whose meaning its column's kind gives |
| `ColumnNumber` | domain/table | 5 | operators, plan, programs, screen, store | yes | a column's position |
| `Position` | domain/table | 5 | relations, operators, screen, language, store | yes | a node's or token's position in a file's tree |
| `Tables` | domain/table | 5 | operators, execute, project, store, lint | yes | the store's contract: `Table`, `Reader<'t>`, `Prepared`, `Writer` |
| `ByteSpan` | domain/table | 4 | relations, language, store, lint | yes | a stretch of a file's bytes |
| `ColumnName` | domain/table | 4 | plan, lint, sdk | yes | a column's written name |
| `Count` | domain/table | 4 | relations, store, language, languages (re-export) | yes | a count of items |
| `NameText` | domain/table | 4 | relations, screen, language, store | yes | a name's text, borrowed |
| `Shape` | domain/table | 4 | operators, plan, programs, store | yes | a table's column names and kinds |
| `TreeRead` | domain/tree | 4 | operators, screen, language, execute | yes | reading a file's tree; `ryo_tree::FileTree` implements it |
| `FieldCode` | domain/tree | 3 | relations, language, tree | yes | a tree field's number |
| `RowCount` | domain/table | 3 | store, lint, sdk | yes | how many rows |
| `TableFill` | domain/table | 3 | language, store, lint | yes | a writer a language fills once per column |
| `ColumnRead` | domain/table | 1 | store | yes | the column cursor, `Copy`, read per cell statically |
| `TextId` | domain/symbols | 4 | operators, programs, screen, language | yes | the run's text number |
| `Dictionary` | domain/symbols | 5 | operators, screen, execute, language, languages (re-export) | yes | a frozen base plus a worker's additions |
| `FrozenDictionary` | domain/symbols | 3 | programs, screen, project | yes | the run's shared, read-only base |
| `RuleOrdinal` | domain/operators | 5 | plan, programs, screen, execute, project | yes | a rule's position in a load |
| `OperatorName` | domain/operators | 4 | ryoql, validate, sdk | yes | an operator's written name (35) |
| `StepNumber` | domain/operators | 1 | plan | yes | a step's number in a plan |
| `ColumnReference` | domain/operators | 0 | none | n/a | an expression's source and column |
| `ObservationName` | domain/ryoql | 3 | plan, lint, sdk | yes | an observation's name |
| `RefusedQuery` | domain/ryoql | 3 | lint, validate, sdk | yes | a query the checker refused |
| `RyoQlQuery` | domain/ryoql | 3 | lint, validate, sdk | yes | a query's root text |
| `RuleId` | domain/plan | 3 | programs, lint, sdk | yes | a rule's name |
| `StepCount` | domain/plan | 3 | execute, validate, sdk | yes | how many steps a plan has, `u64` |
| `Programs` | domain/programs | 3 | screen, execute, project | yes | a request's rules prepared to run, shared by every worker |
| `FilePath` | outbound/language | 4 | corpus, project, lint, sdk | yes | a file's path relative to the root |
| `LanguageConnection` | outbound/language | 3 | execute, languages, sdk | yes | one linked language |
| `LanguagePort` | outbound/language | 3 | project, validate | yes | what the run asks of the languages |
| `Languages` | outbound/language | 3 | lint, sdk, cli | yes | the linked languages |
| `RootPath` | outbound/language | 3 | corpus, lint, cli | yes | a project's root |
| `SourcePath` | outbound/language | 3 | screen, execute, corpus | yes | a file's path, borrowed |
| `FileTree` | domain/tree | 2 | language, languages (re-export) | yes | a file's tree during a run |
| `Prepared` (associated) | domain/table (`Tables::Prepared`) | through `Tables` | store implements it as `PreparedShape` | yes | a step's shape in the store's form, made once per step |
| `WorkerCount` | outbound/scheduler | 3 | store, lint, cli | yes | how many workers |

### 6.2 Owners settled by the system review

| Name | Owner | Why |
|---|---|---|
| `TableRead::Cursor<'c>` | domain/table | `Column` stays the catalog's word |
| `PlanInputs::Input<'a>` | domain/operators | `Rows` stays the relations trait |
| `ScanInputs<'p>` | application/execute | `Prepared` names only the table's prepared shape |
| `Corpus::Disk(CorpusListing)` | inbound/lint (enum), outbound/corpus (`CorpusListing`) | one `Listed`/`Walked` |
| `ParameterName` | domain/operators | ryoql (below plan and programs) names it; one definition |
| `ObservationBindingName`, `ObservationColumn` | domain/ryoql | `BoundObservationInput`'s fields; lint and the SDK import |
| `QuerySpan { start, end }`, `ByteOffset` | domain/ryoql | validate builds `RefusedQuery` from them |
| `Tables::Packed`, `pack`, `lend` | domain/table (store: `PackedTable`) | the one `Send` form of a table (store S4, lint L7, project V2; perf row 18) |
| `TableFill::take` | domain/table | the pooled column (rows 24, 25, 37) |
| `Implied`, `KindsPresent`, `EmbeddedSpan`, `EmbeddedText`, `EmbeddedRoot`, `SyntaxAcceptance`, `DiagnosticCode`, `DiagnosticMetadata`, `DiagnosticPhase`, `TreeImpact`, `Diagnostic` | domain/tree | the store's tree needed them: the language<->store cycle |
| `InputSource`, `Programs::input` | domain/programs | the input -> relation map execute reads |
| `RunPhase`, `RunCounts` | domain/operators | the cross-file frame; counts outside `profile` |
| `ScanClocks`, `ThreadSeconds`, `RequestPlace` | application/execute | phase clocks for the benchmarks; per-request host tables |

`ChildOrdinal`, `EmbeddedMapping` and `NO_FIELD` are owned by domain/relations; the store imports relations.

### 6.3 Words with one meaning each

| Word | The one meaning | The other use, and how it is resolved |
|---|---|---|
| `Symbol` | (not used for the run's text number) | The run's text number is `ryo_symbols::TextId`; the crate keeps the name `symbols` |
| `CrossFileUseCase` | The cross-file phase (`ryo_cross_file::CrossFileUseCase`) | A language's project facts stay `ryo_language`'s |
| `Prepare` / `Lower` | The operators contract is `Prepare::prepare` and `Run::run` (its output `PreparedProgram`) | The crate `plan` lowers (`ryo_plan::Lower`) |
| `TreeRead` / `FileTree` | The concept is `ryo_tree::TreeRead`, its one implementation `ryo_tree::FileTree` | `ScreenFilePort::Tree` and `PlanInputs::Tree` are associated types bound to `TreeRead` |
| `Column` | `ryo_relations::Column`, a catalog column (and `RelationsItem::Column`) | The table's column cursor is `TableRead::Cursor<'c>`, a `ColumnRead` |
| `ColumnRead` | `ryo_table::ColumnRead`, the cursor | An expression's column is `ryo_operators::ColumnReference` |
| `Rows` | `ryo_relations::Rows`, the trait a filler writes rows through | A lent table's reader is `PlanInputs::Input<'a>: TableRead` |
| `Prepared` | `ryo_table::Tables::Prepared`, a step's shape in the store's form | A scan's inputs are `ryo_execute::ScanInputs<'p>` |
| `Corpus` | `ryo_lint::Corpus { Given(Vec<CaseSource>), Disk(ryo_corpus::CorpusListing) }` | `ryo_corpus::CorpusListing { Listed(Vec<FilePath>), Walked }` is the one disk listing |
| `Row` | `ryo_lint::Row`, a reported row (re-exported by the SDK) | `RelationsItem::Row` is an associated type behind a catalog trait, never written next to lint's: accepted |
| `Relation` | `ryo_relations::Relation`, the enum | `FillItem::Relation: RelationsItem` is bound to the same concept: accepted |

Other single owners: `Column`, `ObservationProducer` (plan; lint uses `ProducerSelection`), `RuleEmit` (plan),
`RuleRefusal` (programs), `StepCount` (plan; execute names it from plan), `ExecutablePermission` (outbound/corpus; used by
lint and the SDK), `KindVocabularies` and `KindVocabulary` (relations), `KeptKey` and `KeyWriter` (outbound/cache: only
the cache makes keys; lint's digest goes through `KeyWriter`). `ColumnNumber` is the one name for a column's position.

## 7. Behaviour

```gherkin
Feature: one owner per type

  Scenario: a type defined twice
    Given domain/plan and inbound/lint both define "StepCount"
    When python3 checks/check-types.py runs
    Then it reports StepCount as defined twice

  Scenario: a forbidden import
    Given a domain crate names "ryo_store::Stores" on a live line
    When python3 checks/check-graph.py runs
    Then it reports the import against the layer directions
```

## 8. Performance

None.

## 9. Dependency injection and measurement

None.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | May an edge re-export lower types? | Yes: an edge may also re-export the types an inbound request or report names (edges/sdk decision 7) | Accepted | A user cannot build a `LintRequest` without names such as `RuleId` |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |

Method and findings: [adversarial-review-shared-vocabulary.md](adversarial-review-shared-vocabulary.md).
