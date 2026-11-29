# Shared vocabulary: the types most sheets name, one owner each (bead ryo-fmx3.1.13.23.4.47)

DRAFT, 28 Nov, for the owner to agree first: agreeing these once unblocks most sheets. REBUILT 28 Nov (bead
ryo-fmx3.1.13.23.4.75) from the CURRENT 21 `api.txt` listings, after the adversarial round: `check-types.py` reads
578 top-level types, none defined twice and none named without a definition. "Named in" now counts the OTHER listings
that name the type on a live line (the owner's own listing, the "NO LONGER PUBLIC" groups and the `--` note lines that
record where an old item went are not counted). Script: the scratchpad's `vocab/scan.py`; method and every finding in
[adversarial-review-shared-vocabulary.md](adversarial-review-shared-vocabulary.md).
STATUS: Adversarial review (28 Nov): all four tables rebuilt from today's listings; every owner checked against the
import directions (PLAN Appendix A section 2): no type's owner forces a forbidden import, and the clashes check-types
cannot see (a top-level name reused as an associated type) are now listed.

**Import directions, checked for every type named across listings.** For each live use of `ryo_<crate>::Name` outside
its owner, the user's folder and the domain/application order must allow importing the owner, and the user's
`IMPORTS:` line must name it. Result: 0 forbidden. Two apparent hits (`ryo_language::{Bytes, NameNote}` on the
relations listing, lines 320 and 322) are `--` notes saying those names left relations. The nine languages name seven
types by their defining crate (`ryo_relations::{Relation, Column}`, `ryo_table::{Count, CellKind}`,
`ryo_store::{FileTree, KindSet}`, `ryo_symbols::Dictionary`); each is re-exported by the language listing (section 4b),
so `IMPORTS: language` holds. One gap in the rule itself: PLAN's edges row says "inbound, plus the factories of the
crates they compose", but the SDK re-exports 35 domain, application and outbound types (for example
`ryo_execute::ProviderFault`, `ryo_table::{CellKind, ColumnName, RowCount}`, twelve ryoql types). check-graph.py allows
it. The owner needs to settle that row (see the review, N1).

## System review (28 Nov, bead ryo-fmx3.1.13.23.4.76): owners settled and renames applied

Applied in every listing that names them (lines tagged "SYS 28 Nov"); `check-types.py` passes (597 types, none defined
twice, none named without a definition).

| Name | Owner now | Was | Why |
|---|---|---|---|
| `TableRead::Cursor<'c>` | domain/table | `TableRead::Column<'c>` | B2: `Column` stays the catalog's word |
| `PlanInputs::Input<'a>` | domain/operators | `PlanInputs::Rows<'a>` | B2: `Rows` stays the relations trait |
| `ScanInputs<'p>` | application/execute | `Prepared<'p>` | B2: `Prepared` names only the table's prepared shape |
| `Corpus::Disk(CorpusListing)` | inbound/lint (enum), outbound/corpus (`CorpusListing`) | `Corpus::{Listed, Walked}` | B2: one `Listed`/`Walked` |
| `ParameterName` | domain/operators | domain/programs | ryoql (below plan and programs) names it; one definition |
| `ObservationBindingName`, `ObservationColumn` | domain/ryoql | inbound/lint | `BoundObservationInput`'s fields; lint and the SDK import |
| `QuerySpan { start, end }`, `ByteOffset` | domain/ryoql | listed without fields | validate builds `RefusedQuery` from them |
| `Tables::Packed`, `pack`, `lend` | domain/table (store: `PackedTable`) | no line | the one `Send` form of a table (store S4, lint L7, project V2; perf row 18) |
| `TableFill::take` | domain/table | pending on the store | the pooled column (rows 24, 25, 37) |
| `Implied`, `KindsPresent`, `EmbeddedSpan`, `EmbeddedText`, `EmbeddedRoot`, `SyntaxAcceptance`, `DiagnosticCode`, `DiagnosticMetadata`, `DiagnosticPhase`, `TreeImpact`, `Diagnostic` | domain/tree (Made 28 Nov; was the table's tree half) | the language, unlisted | the store's tree needed them: the language<->store cycle |
| `InputSource`, `Programs::input` | domain/programs | no line | the input -> relation map execute reads |
| `RunPhase`, `RunCounts` | domain/operators | no line | the cross-file frame; counts outside `profile` |
| `ScanClocks`, `ThreadSeconds`, `RequestPlace` | application/execute | no line | phase clocks for the benchmarks; per-request host tables |

`ChildOrdinal`, `EmbeddedMapping`, `NO_FIELD` stay relations'; the store now imports relations. The edges row (N1) is an
owner decision on the SDK sheet (decision 7).

## Owned once, already

Every type here is named by 3 or more other listings, plus the types the adversarial round added or renamed. "Every
user may import it" was checked against the directions and each user's IMPORTS line.

| Type | Owner | Named in | Users | Every user may import it | What it is |
|---|---|---|---|---|---|
| `Relation` | domain/relations | 7 | screen, execute, plan, programs, ryoql, language, languages (re-export) | yes | one table of the catalog |
| `RelationName` | domain/relations | 7 | execute, plan, programs, ryoql, validate, describe, sdk | yes | the name of a relation Ryo owns or a host declares |
| `HostedRelation` | domain/relations | 6 | plan, programs, ryoql, lint, validate, sdk | yes | a relation a host declares: name and columns |
| `LanguageName` | domain/relations | 5 | plan, language, lint, describe, sdk | yes | a language's name; in relations so plan (domain) can name it |
| `FileId` | domain/relations | 3 | execute, project, language | yes | a file's number in a run |
| `UnknownName` | domain/relations | 3 | project, language, describe | yes | a name a language could not resolve |
| `CellKind` | domain/table | 6 | relations, store, language, languages (re-export), lint, sdk | yes | what a column holds: node, symbol, file, span, number, flag |
| `CellWord` | domain/table | 5 | relations, operators, screen, language, store | yes | one cell, a 64-bit word whose meaning its column's kind gives |
| `ColumnNumber` | domain/table | 5 | operators, plan, programs, screen, store | yes | a column's position (main's `ColumnIndex` folded in) |
| `Position` | domain/table | 5 | relations, operators, screen, language, store | yes | a node's or token's position in a file's tree |
| `Tables` (was `TablePort`, DOMAIN 28 Nov) | domain/table | 5 | operators, execute, project, store, lint | yes | the store's contract: `Table`, `Reader<'t>`, `Prepared`, `Writer` (UNPROVEN) |
| `ByteSpan` | domain/table | 4 | relations, language, store, lint | yes | a stretch of a file's bytes (main's `Span`, renamed) |
| `ColumnName` | domain/table | 4 | plan, lint, describe, sdk | yes | a column's written name |
| `Count` | domain/table | 4 | relations, store, language, languages (re-export) | yes | a count of items |
| `NameText` | domain/table | 4 | relations, screen, language, store | yes | a name's text, borrowed |
| `Shape` | domain/table | 4 | operators, plan, programs, store | yes | a table's column names and kinds |
| `TreeRead` | domain/tree | 4 | operators, screen, language, execute | yes | reading a file's tree; `ryo_tree::FileTree` implements it |
| `FieldCode` | domain/tree | 3 | relations, language, tree | yes | a tree field's number (main's `FieldId`) |
| `RowCount` | domain/table | 3 | store, lint, sdk | yes | how many rows |
| `TableFill` | domain/table | 3 | language, store, lint | yes | a writer a language fills once per column |
| `ColumnRead` | domain/table | 1 | store | yes | NEW in the adversarial round: the column cursor, `Copy`, read per cell statically |
| `TextId` | domain/symbols | 4 | operators, programs, screen, language | yes | the run's text number (renamed from the symbols sheet's `Symbol`) |
| `Dictionary` | domain/symbols | 5 | operators, screen, execute, language, languages (re-export) | yes | a frozen base plus a worker's additions |
| `FrozenDictionary` | domain/symbols | 3 | programs, screen, project | yes | the run's shared, read-only base |
| `RuleOrdinal` | domain/operators | 5 | plan, programs, screen, execute, project | yes | a rule's position in a load |
| `OperatorName` | domain/operators | 4 | ryoql, validate, describe, sdk | yes | an operator's written name (35) |
| `StepNumber` | domain/operators | 1 | plan | yes | a step's number in a plan (operators, not plan as this draft first said) |
| `ColumnReference` | domain/operators | 0 | none | n/a | NEW name: an expression's source and column (the tip's `ColumnRead`, renamed) |
| `ObservationName` | domain/ryoql | 3 | plan, lint, sdk | yes | an observation's name |
| `RefusedQuery` | domain/ryoql | 3 | lint, validate, sdk | yes | a query the checker refused |
| `RyoQlQuery` | domain/ryoql | 3 | lint, validate, sdk | yes | a query's root text |
| `RuleId` | domain/plan | 3 | programs, lint, sdk | yes | a rule's name |
| `StepCount` | domain/plan | 3 | execute, validate, sdk | yes | how many steps a plan has, `u64` |
| `Programs` | domain/programs | 3 | screen, execute, project | yes | a request's rules prepared to run, shared by every worker |
| `FilePath` | outbound/language | 4 | corpus, project, lint, sdk | yes | a file's path relative to the root |
| `LanguageConnection` | outbound/language | 3 | execute, languages, sdk | yes | one linked language |
| `LanguagePort` | outbound/language | 3 | project, validate, describe | yes | what the run asks of the languages |
| `Languages` | outbound/language | 3 | lint, sdk, cli | yes | the linked languages |
| `RootPath` | outbound/language | 3 | corpus, lint, cli | yes | a project's root |
| `SourcePath` | outbound/language | 3 | screen, execute, corpus | yes | a file's path, borrowed |
| `FileTree` | domain/tree | 2 | language, languages (re-export) | yes | a file's tree during a run (the one name: settles `Tree`/`FileTree`) |
| `Prepared` (associated) | domain/table (`Tables::Prepared`) | through `Tables` | store implements it as `PreparedShape` | yes | NEW: a step's shape in the store's form, made once per step |
| `WorkerCount` | outbound/scheduler | 3 | store, lint, cli | yes | how many workers |

## Named but owned by no sheet yet (a finding: each needs one home)

None today: check-types.py's second pass finds every `ryo_<crate>::Name` a listing names defined by some listing. The
six this table held before the adversarial round, and where each went:

| Type | Named in | Proposed owner | Why |
|---|---|---|---|
| `RelationName` | 7 | domain/relations (taken) | defined there, one copy (values' and the SDK's fold in) |
| `HostedRelation` | 6 | domain/relations (taken) | defined there; lint keeps its own `HostRelation` (with rows) |
| `KindVocabularies`, `KindVocabulary` | 2 and 1 | domain/relations (taken) | used by plan and language (`KindVocabularies`) and programs (`KindVocabulary`) |
| `Key` | 0 | gone: outbound/cache's `KeptKey` and `KeyWriter` | no other listing names either; only cache makes keys (lint's digest goes through `KeyWriter`) |
| `ColumnIndex` | 0 | gone: `ryo_table::ColumnNumber` | one name for one thing |
| `StepNumber` | 1 | domain/operators (taken; review B1) | plan names it from operators, which comes before plan in the order |

Names that only sheet prose uses, defined by no listing (13; all are options, history or move notes, none is a live
signature): `ryo_language::{KindSet, LanguageName, X}`, `ryo_lint::{Column, ObservationProducer}`,
`ryo_plan::KindVocabulary`, `ryo_programs::SelectedRuleOrdinal`, `ryo_project::ProjectUseCase`,
`ryo_relations::{Bytes, Words}`, `ryo_scheduler::RayonScheduler`, `ryo_symbols::{FixedWords, SymbolsUseCase}`.

## Owned twice (from `check-types.py`; the review settles each)

None at the top level: check-types.py prints `578 types, 0 defined twice`. The six the first draft listed are each
defined once now: `Column` (relations; lint's copy gone), `ExecutablePermission` (outbound/corpus; used by lint and
the SDK), `ObservationProducer` (plan; lint uses its own `ProducerSelection`), `RuleEmit` (plan), `RuleRefusal`
(programs), `StepCount` (plan; execute names it from plan).

check-types.py counts only `crate::Name`, so it misses a top-level name that is also an associated type, and one
concept that two listings define under two names. These are the "defined twice" cases left:

| Name | Definition 1 | Definition 2 | Fix proposed (other sheets; see the review) |
|---|---|---|---|
| `Corpus` | `ryo_lint::Corpus { Given(Vec<CaseSource>), Listed(Vec<FilePath>), Walked }` | `ryo_corpus::CorpusListing { Listed(Vec<FilePath>), Walked }`: two of the three variants are the same concept; also the variant `ryo_lint::Port::Corpus` | lint: `Corpus { Given(Vec<CaseSource>), Disk(ryo_corpus::CorpusListing) }` |
| `Prepared` | `ryo_execute::Prepared<'p>` (a scan's inputs: programs, languages, screens, paths) | `ryo_table::Tables::Prepared` (a step's shape in the store's form) | execute: rename to `ScanInputs` |

## Names that clash (one word, two meanings)

| Word | Meaning 1 | Meaning 2 | Proposal on the sheets |
|---|---|---|---|
| `Symbol` | `ryo_relations::Symbol(u32)`: one file's name number (main, the SDK; the language names it) | the run's text number | settled: symbols owns `ryo_symbols::TextId`; the crate keeps the name `symbols` |
| `ProjectUseCase` | `ryo_language::ProjectUseCase`: a language's project facts | the cross-file phase | settled: `ryo_cross_file::CrossFileUseCase` [changed: PICKS 29 Nov: was `ryo_project::CrossFileUseCase` (the crate stays `project`); the crate is renamed `cross_file`, DECISIONS.md 11.1 accepted] |
| `PlanUseCase::plan` | `ryo_operators::Prepare::prepare` (Made 28 Nov: renamed from `PlanUseCase::plan`, `PrepareUseCase` until DOMAIN 28 Nov; `PhysicalPlan` is `PreparedProgram`) | the crate `plan` (`ryo_plan::Lower`, was `LowerUseCase`) | settled 28 Nov (operators decision 3, owner: make it now): the operators contract is `PrepareUseCase::prepare`, `RunUseCase::run` |
| `Tree` / `FileTree` | `ryo_screen::ScreenFilePort::Tree` and `ryo_operators::PlanInputs::Tree` (associated types, bound to `TreeRead`) | `ryo_tree::FileTree` (domain/tree) | settled: the concept is `ryo_tree::TreeRead`, the one implementation `ryo_tree::FileTree`; the two associated `Tree` types name it |
| `Column` | `ryo_relations::Column` (a catalog column) and `RelationsItem::Column` | `ryo_table::TableRead::Column<'c>` (the column cursor, a `ColumnRead`) | NEW: rename the table's associated type to `Cursor<'c>` (table sheet) |
| `ColumnRead` | the tip's `finish_plans::expressions::ColumnRead` (an expression's column) | `ryo_table::ColumnRead` (the cursor) | settled: operators renamed its type to `ColumnReference` |
| `Rows` | `ryo_relations::Rows` (the trait a filler writes rows through) | `ryo_operators::PlanInputs::Rows<'a>: TableRead` (a lent table's reader) | NEW: rename the operators associated type to `Input<'a>` (operators sheet) |
| `Row` | `ryo_lint::Row` (a reported row, re-exported by the SDK) | `ryo_relations::RelationsItem::Row` | accept: an associated type behind a catalog trait, never written next to lint's |
| `Relation` | `ryo_relations::Relation` (the enum) | `ryo_language::FillItem::Relation: RelationsItem` (associated) | accept: the associated type is bound to the same concept |
