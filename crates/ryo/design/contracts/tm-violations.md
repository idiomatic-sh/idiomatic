# Tastemaker violations: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.106 | enumerate every Tastemaker rule and spec that applies to Ryo, then list every violation in the drafted contracts | closed |
| ryo-fmx3.1.13.23.4.104 | the drafted contracts obey every Tastemaker rule: fix the 92 violations | closed |
| ryo-fmx3.1.13.23.4.107 | logic-only crates use a small set of design primitives (the domain pattern), which settled the remaining rows | closed |

## 1. Purpose

Every drafted crate must pass every Tastemaker rule that applies to Ryo. This page records the audit of the 23 drafted
listings against the rules enumerated in tm-rules.md: the 92 violations found, how each was resolved, whether every crate
has its Tastemaker entries, and the bare primitives the rules allow but the owner's rule still removes. Every row is
resolved: none is pending.

## 2. Scope

| In | Out |
|---|---|
| The 23 drafted `api.txt` listings (the 22 sheets plus `domain/tree`) and the sheets' placement notes | Enumerating the rules (tm-rules.md) |
| The 92 violations and their outcomes | Writing the entries (tm-entries.md) |
| Whether each crate has its `crate-` and `nu-hex-` entries | Running Tastemaker: each rule's text and query were applied to the listings by hand and by script |
| Bare primitives in allowed paths | |

## 3. Definitions

| Term | Meaning |
|---|---|
| Tastemaker (`tm`) | The rule checker whose rules and specs the Ryo crates must pass. |
| Entry | A line of `crates/ryo/tastemaker.toml` that applies a spec or rule to a path (for example `crate-<name>`, `nu-hex-<name>`). |
| Listing | A crate's `api.txt`: its public items, with flat `ryo_<crate>::Item` paths. |
| Allowed paths | Where the `no-bare-*` rules allow bare primitives: errors, schemas, constants, tests, fixtures, the command line. |
| Behaviour value | A type with inherent methods, placed at `types/<name>/value.rs` with its implementation and proof. |
| FIXED | The listing or sheet was changed so the rule passes; the cell says where. |
| DECISION | The shape is kept deliberately, recorded as a decision in the crate's sheet section 10. |
| Domain pattern | `PATTERN.md` and `domain-interfaces.md` section 9: logic-only crates expose concept interfaces, values and services, not use cases. |

Two limits of the audit: (1) a listing shows public items only, with flat paths, so rules keyed on files
(`interface.rs`, `types.rs`, `schemas.rs`) were judged from the sheets' placement notes, and 28 rows were conditional on
a placement not yet drafted; each sheet's section 5t "Files" list settles them; (2) the item's file decides the
`no-bare-*` allowed paths, so an enum named `*Error` was taken as `errors.rs`.

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| every drafted crate's api.txt and sheet | Tastemaker's rules and specs (tm-rules.md) | contract reviewers; tm-entries.md | rule, crate |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

None.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-TMV-01 | Every drafted crate MUST pass every Tastemaker rule tm-rules.md lists for it. | section 6.2; the tree-built `tm` on the new tree |
| REQ-TMV-02 | No signature or field MUST carry a bare bool, `str`, `String` or integer, even in a path Tastemaker allows (the owner's rule, stricter than Tastemaker's). | `checks/check-plain.py` prints nothing |
| REQ-TMV-03 | Every crate MUST have its `crate-<name>` and `nu-hex-<name>` entries at its new path. | tm-entries.md section 2; section 6.3 |
| REQ-TMV-04 | A crate root MUST NOT re-export a use-case trait. | G2 rows; the `import-directions` rule |
| REQ-TMV-05 | A kept exception to a rule MUST be a decision in the crate's sheet section 10. | section 10 |

### 6.1 Counts

92 violations (bare primitives grouped one row per crate): 64 firm, 28 conditional on a placement. Outcome: 90 FIXED,
2 DECISION (execute 7, describe 4); none pending; none withdrawn. The entries of section 6.3 are not counted here.

| rule | findings | crates |
|---|---|---|
| no-bare-bool | 24 | 6 |
| no-bare-tuples | 14 | 8 |
| import-directions (a crate root names a use-case trait) | 13 | 13 |
| no-bare-integers | 12 | 5 |
| no-bare-text | 12 | 6 |
| use-case-methods | 11 | 8 |
| no-inherent-impls / value-companions | 11 | 11 |
| use-case-ports | 10 | 7 |
| extension-point-ports | 5 | 4 |
| import-directions (domain code names a use-case trait) | 3 | 3 |
| use-case-declares | 3 | 2 |
| kind-suffix / interface-shape | 3 | 3 |
| no-sync-in-public-api | 3 | 3 |
| validation-at-edges | 3 | 3 |
| language rules that name the SDK (`language-depends-on-ryo-only`, line 22, `provider-imports`, `no-library-types-at-boundary`, `collection-members`, the `language`/`contract` specs) | 3 | 1 |
| adapter-name | 2 | 2 |
| factory-name | 2 | 2 |
| factory-calls | 1 | 1 |
| no-callable-domain-fields | 1 | 1 |
| hex-cohesion | 1 | 1 |
| no-bare-keys | 1 | 1 |
| direction table (PLAN section 4) and the SDK allowlist | 1 | 1 |
| no-language-names | 1 | 1 |

Bare primitives in full: 105 lines of the listings carried a bare bool, integer, text or tuple. 57 are Tastemaker
findings (counted above by rule; one line can break two rules). 48 sit in paths the rules allow (errors.rs 31, fixtures
and tests 11, schemas.rs 1, the command line 5; the command line is allowed only once `allowed-paths` names its new
folder, today `cli/src/**`). The owner's rule takes all 105 (section 6.5).

| crate | findings |
|---|---|
| outbound/language | 19 |
| application/screen | 12 |
| domain/operators | 12 |
| application/execute | 11 |
| domain/ryoql | 11 |
| domain/plan | 8 |
| domain/symbols | 8 |
| outbound/corpus | 8 |
| inbound/describe | 7 |
| application/project | 6 |
| outbound/cache | 6 |
| domain/programs | 4 |
| domain/relations | 4 |
| languages | 4 |
| domain/table | 3 |
| inbound/lint | 2 |
| inbound/validate | 2 |
| domain/tree | 2 |
| outbound/store | 2 |
| edges/sdk | 2 |
| outbound/scheduler | 1 |
| (5 crates) | 1 |

### 6.2 Violations

Rows sharing a reason and a fix name a group:

| Group | rule | why it violates | the fix |
|---|---|---|---|
| G1 | no-bare-bool, no-bare-integers, no-bare-text, no-bare-tuples | a bare bool, integer, text or tuple in a field, parameter, return or generic argument outside the allowed paths (errors, schemas, constants, tests, fixtures, the command line) | a two-variant enum for each bool, a newtype for each number and text, a named struct for each tuple |
| G2 | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | every path in the listing is `ryo_<crate>::<Item>`, a `pub use` in `src/lib.rs`; a crate root may name no use-case trait (a domain reaches its own crate root, so the trait would reach the domain unseen) | keep use-case traits at `inbound::use_cases::<name>::interface::<Name>UseCase`; flatten only types, errors and factories, or let callers name the full path |
| G3 | use-case/use-case-methods | a use case declares exactly one method named like its directory unless it has a `fixtures/contract.rs` (SDK-facing contract); none is drafted here | split into one use case per method, or rename the method to the directory, or give it a `fixtures/contract.rs` (lint does) |
| G4 | use-case/use-case-ports | a use-case struct generic over what it holds: a field typed by the struct's own type parameter is a finding (ports are `Arc<dyn <Name>Port>` fields) | hold each collaborator as `Arc<dyn ..>`, or record a deliberate exception as a new version of the rule (the drafts chose generics for monomorphised hot paths) |
| G5 | use-case/use-case-declares (and kind-suffix template) | a use case is implemented by `<Name>UseCaseImpl` in `use_case.rs`; here a data type implements the use-case trait | name the implementer `<Name>UseCaseImpl` or make the trait a value trait (see V28) |
| G6 | idiomatic.arch/extension-point-ports (crate spec, `exposed = []`) | a port with no adapter in its own crate passes only when the SDK re-exports it and the entry lists it in `exposed` (and then its trait drops `Port`) | add an adapter under `src/outbound/<port>/adapters/`, or list the port in `exposed` with an SDK re-export, or keep the trait out of `src/outbound/` (a domain contract) and say so in a new rule version |
| G7 | validation-at-edges | a `TryFrom` or fallible constructor is written only in a `schemas.rs` | place them in the part's `schemas.rs` (which also makes their bare `&str` allowed) |
| G8 | no-inherent-impls (types.rs); value-companions | a type with inherent methods cannot sit in a part's `types.rs`; it must be a behaviour value (`types/<name>/value.rs` with its implementation and proof) or an adapter | place each as a behaviour value, or move the method to a service function |


| # | crate | where (listing line at the audit) | the item | rule | why and fix | outcome |
|---|---|---|---|---|---|---|
| V1 | application/execute | api.txt 39, 58, 64, 69, 78 | `ProjectTablesPort::file_tables` (tuple); `EnabledRule` (bool); `ScanFile` (bool); `ScanScratch::parts` (tuple); `FileAnswers` (tuple) | no-bare-bool x2, no-bare-tuples x3 | G1 | FIXED: execute api.txt (`RelationTable<S>`, `SyntaxGate`, `RowKeeping`, `naming: ryo_language::LanguageNaming`, `ScratchParts`, `RuleOutcome<S>`); sheet 5t |
| V2 | application/project | api.txt 47, 58 | `CrossFileRun` (bool); `ProjectPopulation::per_file` (bool) | no-bare-bool x2 | G1 | FIXED: project api.txt (`BudgetCheck`, `ProjectReach`); sheet 5t |
| V3 | application/screen | api.txt 38, 59, 62, 63, 72, 83, 84 | `ScreenFilePort::any_word` (bool); `NodeSet::is_empty` (bool); `ScreenScratch::absent` (bool); `ScreenScratch::located` (tuple); `Completeness` (bool); `Offered` (bool); `ScreenLanguage` (tuple) | no-bare-bool x5, no-bare-tuples x2 | G1 | FIXED: screen api.txt (`WordMatch`, `Occupancy`, `Presence`, `LocatedNodes`, `ProjectionCoverage`, `Numbering`/`Expansions`/`Availability`, `RelationOffer`); sheet 5t |
| V4 | domain/operators | api.txt 84, 131, 132, 277, 280, 281 | `RunCounts` (integer); `OperatorName::word` (text); `OperatorName::find` (text); `PhysicalPlan::demands` (tuple); `PhysicalPlan::refused` (tuple); `PhysicalPlan::rule_demands` (tuple) | no-bare-integers x1, no-bare-text x2, no-bare-tuples x3 | G1 | FIXED: operators api.txt (`StepCount` moved here, `OperatorWord`, `InputDemand`, `RuleFault`); sheet 5t |
| V5 | domain/plan | api.txt 41, 47, 76 | `ContextTable` (text); `RuleContext` (text); `CrossingKey` (integer) | no-bare-integers x1, no-bare-text x2 | G1 | FIXED: plan api.txt (`ContextCell`, `ParameterName` key, `KeyBytes`, `TryFrom<WrittenText>`); sheet 5t |
| V6 | domain/programs | api.txt 34 | `LinkedLanguage` (tuple) | no-bare-tuples x1 | G1 | FIXED: programs api.txt (`RelationSupply`); sheet 5t |
| V7 | domain/relations | api.txt 46, 47, 156, 227 | `covers_own_tree_for` (bool); `effective_extent` (bool); `declared_terms` (tuple); `kind_name` (text) | no-bare-bool x2, no-bare-text x1, no-bare-tuples x1 | G1 | FIXED: relations api.txt (`Expansions`, `TreeCoverage`, `DeclaredTerm`, `TreeColumn<C>`, typed constants); sheet 5t |
| V8 | domain/ryoql | api.txt 53, 114, 115, 117, 119 | `Checked::Lowered` (integer/text); `QueryModuleCatalog::identity` (integer); `QueryModuleCatalog::sources` (text/tuple); `QueryModuleSource::try_new` (text); `RyoQlQuery::with_modules` (text) | no-bare-integers x2, no-bare-text x4, no-bare-tuples x1 | G1 | FIXED: ryoql api.txt (`ColumnName`/`StepCount` in `Lowered`, `CatalogIdentity`, `QuerySource`, `QueryView` inputs, `RefusalMessage`); sheet 5t |
| V9 | domain/symbols | api.txt 31 | `FrozenDictionary::same` (bool) | no-bare-bool x1 | G1 | FIXED: symbols api.txt (`BodyMatch`); sheet 5t |
| V10 | domain/table | api.txt 85 | `Shape` (tuple) | no-bare-tuples x1 | G1 | FIXED: table api.txt (`ShapeColumn`); sheet 5t |
| V11 | inbound/describe | api.txt 65 | `DescribeOperatorRequest` (text) | no-bare-text x1 | G1 | FIXED: describe api.txt (`OperatorText`); sheet 5t |
| V12 | outbound/cache | api.txt 46, 52, 54, 57, 59 | `KeyWriter::field` (integer); `RecordReader::bytes` (integer); `RecordReader::number` (integer); `RecordWriter::bytes` (integer); `RecordWriter::number` (integer) | no-bare-integers x5 | G1 | FIXED: cache api.txt (`KeyField`, `RecordBytes`, `RecordNumber`); sheet 5t |
| V13 | outbound/corpus | api.txt 46, 60, 65 | `CorpusFile` (integer); `FileIdentity` (integer); `FileVersion` (integer) | no-bare-integers x3 | G1 | FIXED: corpus api.txt (`FileBytes`, `DeviceNumber`, `InodeNumber`); sheet 5t |
| V14 | outbound/language | api.txt 33, 35, 39, 46, 50, 105, 110, 113, 115, 123, 153, 167, 192 | `WalkUseCase::includes_expansions` (bool); `WalkUseCase::recognizes` (bool); `WalkUseCase::uses_project` (bool); `Fillers::fills_are_complete` (bool); `Fillers::spells` (bool); `WalkEngine::includes_expansions` (bool); `WalkEngine::recognizes` (bool); `WalkEngine::spells` (bool); `WalkEngine::uses_project` (bool); `FactSource::fills_are_complete` (bool); `FileRelation` (text/tuple); `WalkRequest` (bool); `SourceWords::Declared` (bool/text/tuple) | no-bare-bool x12, no-bare-text x2, no-bare-tuples x2 | G1 | FIXED: language api.txt (`Expansions`, `LanguageNaming`, `ProjectUse`, `FillCompleteness`, `TextCarriage`, `FileColumn`, `DeclaredColumn`, `IdentifierTest`/`WordForm`); sheet 5t |
| V15 | application/execute | api.txt 32 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | ScanUseCase (32) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: execute api.txt, `ryo_execute::inbound::use_cases::scan::interface::ScanUseCase` |
| V16 | application/project | api.txt 36 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | CrossFileUseCase (36) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: project api.txt, three use cases at `ryo_project::inbound::use_cases::*` |
| V17 | application/screen | api.txt 30 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | ScreenUseCase (30) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: screen api.txt, `ryo_screen::inbound::use_cases::{prepare_screens,screen}::*` |
| V18 | domain/operators | api.txt 23, 25, 29, 33 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | PlanUseCase (23), RunUseCase (25), CatalogUseCase (29), CompareUseCase (33) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: operators api.txt (`prepare/`, `run/`, `operator_catalog/`, `compare/` interfaces `Prepare`, `Run`, `OperatorCatalog`, `Compare`, re-exported at the root as domain interfaces, no `*UseCase`); operators sheet 5u |
| V19 | domain/plan | api.txt 29 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | LowerUseCase (29) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: plan api.txt (`Lower` in `lower/interface.rs`, re-exported at the root); plan sheet 5g |
| V20 | domain/programs | api.txt 23 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | LoadUseCase (23) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: programs api.txt (`Load` in `load/interface.rs`, re-exported at the root); programs sheet 5h |
| V21 | domain/ryoql | api.txt 21, 24, 26 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | CheckUseCase (21), DescribeUseCase (24), ParseUseCase (26) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: ryoql api.txt (`Check`, `Describe`, `Parse`, `Syntax`, each in its concept's `interface.rs`); ryoql sheet 5p |
| V22 | domain/symbols | api.txt 20, 23 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | InternUseCase (20), DictionaryUseCase (23) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: symbols api.txt (`Intern`, `Lookup`, re-exported at the root); symbols sheet 5d |
| V23 | inbound/describe | api.txt 30, 32, 34, 36 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | DescribeOperatorUseCase (30), DescribeRelationUseCase (32), ListOperatorsUseCase (34), ListRelationsUseCase (36) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: describe api.txt, four use cases at `ryo_describe::inbound::use_cases::*` |
| V24 | inbound/lint | api.txt 31 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | LintUseCase (31) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: lint api.txt, `ryo_lint::inbound::use_cases::lint::*` |
| V25 | inbound/validate | api.txt 24 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | ValidateUseCase (24) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: validate api.txt, `ryo_validate::inbound::use_cases::validate::*` |
| V26 | outbound/corpus | api.txt 29 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | PathGlobsUseCase (29) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED: corpus api.txt, path globs are the port `PathGlobsPort` (no use case) |
| V27 | outbound/language | api.txt 28, 60, 307-308 (flat `ryo_<crate>::` paths; scheduler sheet 5: "`lib.rs` re-exports flat") | WalkUseCase (28), ProjectUseCase (60); and `pub use ryo_symbols::{DictionaryUseCase, InternUseCase}` (307-308) | idiomatic-rust/import-directions on `**/src/*.rs` (forbidden `*UseCase`) | G2 | FIXED for `WalkUseCase`/`ProjectUseCase` (language api.txt, full paths); the rest FIXED: language api.txt `pub use ryo_symbols::{Intern, Lookup}` (no longer sealed); language sheet 5u |
| V28 | domain/symbols | api.txt 20-26, 38-40 | `InternUseCase`, `DictionaryUseCase` implemented by the data types `Dictionary`, `FrozenDictionary` | idiomatic-rust/import-directions on `**/src/domain/**` (forbidden `*UseCase`), at every caller | why: interning and lookup are called from domain code (operators' kernels, languages' readers and fillers); to call `intern`/`find`/`text` that code must import a `*UseCase` trait, which a domain may not name; fix: make the dictionary a domain value with service functions or a value trait in `types.rs` (`ryo_symbols::intern(&mut Dictionary, TextBytes)`), keep `UseCase` for orchestration only | FIXED: symbols api.txt and sheet 5d: domain code imports `Intern`/`Lookup`; `Dictionary` and `FrozenDictionary` are values implementing them |
| V29 | domain/operators | api.txt 24 (`PlanUseCase::plan(.., &mut impl InternUseCase)`), 227, 253 (`&mut Dictionary`) | kernels under `src/domain/operators/<name>/` that intern or compare text | idiomatic-rust/import-directions (`**/src/domain/**`, `*UseCase`) | why: the per-operator directories are domain (sheet 5f); they reach the run dictionary only through symbols' use-case traits; fix: follows the symbols fix; no change in operators beyond the import | FIXED: operators api.txt (`Prepare::prepare(.., &mut impl ryo_symbols::Intern)`, kernels import `Intern`); operators sheet 5u |
| V30 | outbound/language | api.txt 307-308, 43 (`Fillers::<relation>(.., &mut Dictionary, ..)`), 55 (`FillItem::fill`) | re-export of the two symbols use-case traits to language authors | idiomatic-rust/import-directions (`**/src/domain/**`, `*UseCase`) in every language | why: a language's fill items live in `src/domain/{relations,manifests,links}/collections/*/*/item.rs` (readers-in-items) and must import `InternUseCase` to write names; fix: follows the symbols fix; re-export the value or functions instead | FIXED: language api.txt (fill items import `ryo_symbols::Intern` through the language's re-export); language sheet 5u |
| V31 | application/execute | api.txt 32-35 | ScanUseCase: close, open, scan | use-case/use-case-methods | G3: three methods | FIXED: execute api.txt, `ScanUseCase::scan` only; `open`/`close` on the `ScanScratch` behaviour value |
| V32 | application/project | api.txt 36-39 | CrossFileUseCase: project_population, receive, run | use-case/use-case-methods | G3: three methods, none named `cross_file` | FIXED: project api.txt, `ProjectPopulationUseCase`, `ReceiveUseCase`, `CrossFileUseCase::cross_file` |
| V33 | application/screen | api.txt 30-33 | ScreenUseCase: prepare, prepare_unclaimed, screen | use-case/use-case-methods | G3: three methods | FIXED: screen api.txt, `PrepareScreensUseCase` (with `ScreenTarget`) and `ScreenUseCase` |
| V34 | domain/operators | api.txt 29-32 | CatalogUseCase: describe, operators, shape | use-case/use-case-methods | G3: three methods, none named `catalog` | FIXED: operators: `OperatorCatalog` is a concept interface, several methods allowed (use-case-methods does not reach a domain crate); operators sheet 5u |
| V35 | domain/operators | api.txt 33-34 | CompareUseCase: bind | use-case/use-case-methods | G3: the one method is not named `compare` | FIXED: operators: `Compare` likewise (`bind` kept); operators sheet 5u |
| V36 | domain/plan | api.txt 29-32 | LowerUseCase: judge, logical, lower | use-case/use-case-methods | G3: three methods | FIXED: plan: `Lower` likewise (`lower`, `logical`, `judge` kept); plan sheet 5g |
| V37 | domain/ryoql | api.txt 21-23 | CheckUseCase: check, locate | use-case/use-case-methods | G3: two methods | FIXED: ryoql: `Check` likewise (`check`, `locate` kept); ryoql sheet 5p |
| V38 | domain/ryoql | api.txt 26-28 | ParseUseCase: modules, rules | use-case/use-case-methods | G3: two methods, none named `parse` | FIXED: ryoql: `Parse` likewise (`modules`, `rules` kept); ryoql sheet 5p |
| V39 | domain/symbols | api.txt 20-22 | InternUseCase: intern, reserve | use-case/use-case-methods | G3: two methods | FIXED: symbols: `Intern` likewise (`intern`, `reserve` kept); symbols sheet 5d |
| V40 | domain/symbols | api.txt 23-26 | DictionaryUseCase: count, find, text | use-case/use-case-methods | G3: three methods, none named `dictionary` | FIXED: symbols: `Lookup` likewise (`count`, `find`, `text` kept); symbols sheet 5d |
| V41 | outbound/corpus | api.txt 29-33, 90 | PathGlobsUseCase: compile, parse, select | use-case/use-case-methods | why: three methods; its contract is drafted as `ryo_corpus::fixtures::globs::check`, not `use_cases/path_globs/fixtures/contract.rs` beside the use case; fix: put the contract at `src/inbound/use_cases/path_globs/fixtures/contract.rs` | FIXED: corpus api.txt, `PathGlobsPort` with its contract at `src/outbound/path_globs/fixtures/contract.rs` (a port may offer several calls) |
| V42 | application/execute | api.txt 51 | `ScanUseCaseImpl<Sc, R>` | use-case/use-case-ports | G4 | DECISION: application/execute 7 (keep `ScanUseCaseImpl<Sc, R>`: per-file, store-generic, perf row 39) |
| V43 | application/project | api.txt 63 | `CrossFileUseCaseImpl<L: LanguagePort, W: SchedulerPort>` | use-case/use-case-ports | G4 | FIXED: project api.txt, `Arc<dyn LanguagePort>`, `Arc<dyn SchedulerPort>` |
| V44 | domain/plan | api.txt 36 | `LowerUseCaseImpl<C: CompareUseCase>` | use-case/use-case-ports | G4 | FIXED: plan api.txt `LowerService<C: Compare, R: Catalog, O: OperatorCatalog>`: collaborators as type parameters are concept 0.2.0's `service-shape`; plan sheet 5g |
| V45 | domain/programs | api.txt 29 | `LoadUseCaseImpl<P, L, O>` | use-case/use-case-ports | G4 | FIXED: programs api.txt `LoadService<P: Parse, L: Lower, O: Prepare>`, same rule; programs sheet 5h |
| V46 | inbound/describe | api.txt 49 | `DescribeOperatorUseCaseImpl<C: CatalogUseCase>` | use-case/use-case-ports | G4 | FIXED: describe api.txt, `Arc<dyn OperatorCatalogPort>` (adapter `operators`) |
| V47 | inbound/describe | api.txt 50 | `DescribeRelationUseCaseImpl<L: LanguagePort>` | use-case/use-case-ports | G4 | FIXED: describe api.txt, `Arc<dyn LanguagePort>` |
| V48 | inbound/describe | api.txt 51 | `ListOperatorsUseCaseImpl<C: CatalogUseCase>` | use-case/use-case-ports | G4 | FIXED: describe api.txt, `Arc<dyn OperatorCatalogPort>` |
| V49 | inbound/describe | api.txt 52 | `ListRelationsUseCaseImpl<L: LanguagePort>` | use-case/use-case-ports | G4 | FIXED: describe api.txt, `Arc<dyn LanguagePort>` |
| V50 | inbound/lint | api.txt 43 | `LintUseCaseImpl<Ld, Sc, Ex, Pj, Cd, Cg, Gl, Ca, Sd, St>` | use-case/use-case-ports | G4 | FIXED: lint api.txt: `LintUseCaseImpl<E: LintEnv>` (form B: `Scan`, `Receive`, `CrossFile`, `Spread`, `Instruments`), every other collaborator `Arc<dyn ..Port>`; decision 7 settled by DI (PATTERN.md section 7) |
| V51 | inbound/validate | api.txt 28 | `ValidateUseCaseImpl<C: CheckUseCase, L: LowerUseCase, G: LanguagePort>` | use-case/use-case-ports | G4 | FIXED: validate api.txt, `ValidatePorts { check, judge, language }` with `CheckPort`/`JudgePort` adapters here |
| V52 | application/screen | api.txt 93 | `impl ScreenUseCase for Screen` | use-case/use-case-declares (and kind-suffix template) | G5 | FIXED: screen api.txt, `PrepareScreensUseCaseImpl`, `ScreenUseCaseImpl` (no data type implements a use case) |
| V53 | domain/symbols | api.txt 38, 40 | `impl InternUseCase for Dictionary`, `impl DictionaryUseCase for Dictionary` | use-case/use-case-declares (and kind-suffix template) | G5 | FIXED: symbols api.txt `impl Intern for Dictionary`, `impl Lookup for Dictionary` in their concepts' `service.rs` (a value implementing its concept's interface) |
| V54 | domain/symbols | api.txt 39 | `impl DictionaryUseCase for FrozenDictionary` | use-case/use-case-declares (and kind-suffix template) | G5 | FIXED: symbols api.txt `impl Lookup for FrozenDictionary` in `lookup/service.rs` |
| V55 | domain/table | api.txt 21 | `TablePort` | idiomatic.arch/extension-point-ports (crate spec, `exposed = []`) | G6: implemented by outbound/store (`impl TablePort for Store`, store api 39) | FIXED: table api.txt: `TablePort` -> `Tables`, the interface of the contract concept `tables/` (no port, no adapter owed); every caller follows (execute, project, screen, lint, store, cli, operators; check-types clean) |
| V56 | application/execute | api.txt 38 | `ProjectTablesPort` | idiomatic.arch/extension-point-ports (crate spec, `exposed = []`) | G6: implemented by application/project (project api 59) | FIXED: execute api.txt, `ProjectTables`, a value trait in the scan use case's types.rs (not a port) |
| V57 | application/execute | api.txt 42 | `CrossFilePort` | idiomatic.arch/extension-point-ports (crate spec, `exposed = []`) | G6: implemented by application/project (project api 45) | FIXED: execute api.txt, `CrossFileSink`, a value trait in the scan use case's types.rs (not a port) |
| V58 | application/screen | api.txt 36 | `ScreenFilePort` | idiomatic.arch/extension-point-ports (crate spec, `exposed = []`) | G6: implemented by application/execute, privately (execute api 118-119) | FIXED: screen api.txt, `ScreenFile`, a value trait in the screen use case's types.rs (not a port) |
| V59 | outbound/language | api.txt 135 | `LanguagePort` | idiomatic.arch/extension-point-ports (crate spec, `exposed = []`) | G6: implemented by `Languages` in the same crate (api 95), not as an adapter under `adapters/` | FIXED: language api.txt, adapter `linked` (`factory::linked(Languages) -> impl LanguagePort`) |
| V60 | domain/table | api.txt 36, 44, 48, 57 | `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` | kind-suffix + interface-shape | why: beside `TablePort` they are second traits; only a trait a method of the port *returns* is a handle, and `TablePort` returns `Self::Reader`/`Self::Writer` (associated types), never the trait, while `TableFill` is returned by nothing; fix: place them in `types.rs` as value traits (as the tip did with `FactSource`), or return them as `impl`/`dyn` handles | FIXED: table api.txt: `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` are handles of `Tables` (`Writer` gains `+ TableFill`; kind-suffix 0.2.0 counts associated-type bounds) |
| V61 | domain/tree | api.txt 23, 48 | `TreeRead` (22 methods), `TreeWrite` (12) | kind-suffix + interface-shape | why: a handed-in contract (the store's `FileTree` implements both) with no `Port` suffix and no port to hang from; fix: as table; and give domain/tree its sheet (none yet) | FIXED: tree api.txt: `TreeRead`, `TreeWrite`, each the interface of its concept (`tree_read/`, `tree_write/`), implemented in its `service.rs` |
| V62 | domain/operators | api.txt 223, 249 | `PlanInputs`, `Resources` | kind-suffix (port) / nu-hex shape | why: handed-in contracts implemented by execute and project (execute api 118); sheet 5f says "no outbound", so they sit in domain types; fix: keep in `types.rs` (passes today's rules) or make them ports `PlanInputsPort`, `ResourcesPort` | FIXED: operators api.txt: `PlanInputs`, `Resources` are handles of `Run` in `run/interface.rs`; execute and project implement them |
| V63 | outbound/corpus | api.txt 39-40, 85-86 | `CorpusAdapter`, `factory::{ignore, memory} -> CorpusAdapter` | adapter/adapter-name; adapter-at-root | why: one public struct serves two adapter directories; an adapter is `<Port><Dir>Adapter` (`CorpusIgnoreAdapter`, `CorpusMemoryAdapter`), `pub(crate)`, and a factory returns `impl CorpusPort`; fix: one adapter struct per directory, factories return `impl CorpusPort` | FIXED: corpus api.txt, `CorpusIgnoreAdapter`/`CorpusMemoryAdapter` pub(crate), factories return `impl CorpusPort` |
| V64 | outbound/corpus | api.txt 84 | `factory::globset() -> impl PathGlobsUseCase` | port/factory-name; use-case shape | why: a factory builds an adapter of a port; here it builds a use case, and the `factory` module sits at the crate root, not at `src/outbound/<port>/factory.rs`; fix: make path globs a port (`PathGlobsPort`, adapter `globset`) or build the use case with `PathGlobsUseCaseImpl::new` | FIXED: corpus api.txt, `ryo_corpus::outbound::path_globs::factory::globset() -> impl PathGlobsPort` |
| V65 | outbound/scheduler | api.txt 41 | `rayon_over<P: AsRef<ThreadPool>>` | port/factory-name | why: a factory function is named for the adapter directory it builds; there is no `rayon_over` adapter (the adapters are `rayon`, `sequential`); fix: an adapter directory `rayon_over`, or one `rayon` factory taking the pool | FIXED: scheduler api.txt, adapter directory `rayon_over` with its factory |
| V66 | outbound/store | api.txt 33-84 | `Store`, `WorkerTable`, `WorkerReader`, `WorkerColumn`, `WorkerWriter`, `PackedTable` (public, crate root) | adapter/adapter-name, adapter-binding | why: the store is an adapter of another crate's port (`ryo_table::TablePort`); an adapter lives at `src/outbound/<port>/adapters/<dir>/adapter.rs`, is named `<Port><Dir>Adapter`, binds `core`/`port` in its placement, and its other structs are handles the port returns; fix: place it as `src/outbound/table/adapters/columns/` with the `adapter` spec's `core = "ryo_table"`; name it `TableColumnsAdapter` | FIXED: not an adapter: `ryo_table::Tables` is a domain contract, so the store implements it in its own domain concept `src/domain/tables/` (`service.rs`: `impl ryo_table::Tables for Store`; values per type; `nu-hex-store` lists it in `implements`); store api.txt impl line and sheet 5u |
| V67 | (5 crates) | scheduler 40-42, cache 74-76, lint 39, ryoql 44-45 | factories re-exported flat (`ryo_scheduler::rayon`, `ryo_cache::file`, `ryo_lint::memory::sysinfo`, `ryo_ryoql::syntax::winnow`) | factory-calls (made blind) | why: only an edge's composition may name a `factory` module; a root re-export removes the word `factory` from every caller's path, so the rule cannot see a non-edge caller; fix: callers name `<crate>::outbound::<port>::factory::<adapter>`; no flat factory | FIXED for scheduler, cache, lint, corpus (factories at `<crate>::outbound::<port>::factory::*`); the rest FIXED: ryoql `SyntaxService::new()` (no factory), `catalog::language()` removed with `CatalogPort`; ryoql api.txt, cli and sdk compositions |
| V68 | domain/ryoql | api.txt 115 | `QueryModuleCatalog::sources -> Iterator<Item = (&QuerySourceId, &Arc<str>)>` | no-sync-in-public-api (also no-bare-text, no-bare-tuples) | why: a public signature names `Arc`; fix: return a named `QuerySource<'_>` view | FIXED: ryoql api.txt, `sources -> impl Iterator<Item = QuerySource<'_>>`; and the other public `Arc`s behind private fields |
| V69 | edges/sdk | api.txt 39 | `impl From<Arc<rayon_core::ThreadPool>> for WorkerPool` | no-sync-in-public-api; client-at-adapter (`libraries` includes `rayon::*`) | why: a public signature names `Arc` and a client library outside an adapter, factory or composition (already SDK decision 2 in DECISIONS.md); fix: drop it; Tastemaker hands `Workers` or uses `ryo_scheduler::rayon_over` in its composition | FIXED: sdk api.txt, `From<Arc<ThreadPool>>` dropped, `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`; SDK decision 2 updated |
| V70 | outbound/language | api.txt 83 | `link(.., Arc<dyn WalkEngine>, Arc<dyn ProjectEngine>)` | no-sync-in-public-api | why: names `Arc`; the rule exempts `Arc<dyn Port>`, and these are not `Port`s; fix: check against the rule's query; else take `Box<dyn ..>` or the engines by value | FIXED: language api.txt, `link<W, P>(.., W, P)` takes the engines by value |
| V71 | outbound/language | api.txt 192 | `SourceWords::Declared { identifier: fn(&str) -> bool, .. }` | no-callable-domain-fields (and no-bare-bool/text/tuples) | why: a domain value holds a function pointer; fix: an enum of identifier rules the screen matches on, or a method of `WalkUseCase` | FIXED: language api.txt, `identifier: &'static dyn IdentifierTest` (`classify -> WordForm`) |
| V72 | inbound/describe | api.txt 30-37, 49-52 | the operator pair (over `CatalogUseCase`) and the relation pair (over `LanguagePort`) | idiomatic-rust/hex-cohesion | why: the four use cases form two groups that share no port, concept or service: more than one hex in one crate; fix: a shared domain concept (the description vocabulary) both pairs use, or two crates | DECISION: inbound/describe 4 (one crate; a shared `description` concept both pairs name) |
| V73 | domain/plan | api.txt 49 | `impl TryFrom<&str> for RuleId` | validation-at-edges | G7 | FIXED in part: `TryFrom<WrittenText>` (no bare text); the rest FIXED: written in `lower/rule_id/value.rs` with `RuleIdSchemaError` beside it (plan api.txt) |
| V74 | domain/ryoql | api.txt 104, 117, 119 | `impl TryFrom<&str> for RyoQlQuery`, `QueryModuleSource::try_new`, `RyoQlQuery::with_modules` (fallible constructors) | validation-at-edges | G7 | FIXED in part: typed inputs (`QueryView`, `QueryText`); the rest FIXED: `TryFrom<QueryText> for RyoQlQuery`, `QueryModuleSource::try_new`, `RyoQlQuery::with_modules`, `QueryModuleCatalog::try_new` in their `value.rs` (ryoql api.txt) |
| V75 | outbound/corpus | api.txt 72 | `impl TryFrom<&str> for Glob` | validation-at-edges | G7 | FIXED: corpus api.txt, `TryFrom<GlobText> for Glob` in `src/outbound/path_globs/schemas.rs` |
| V76 | domain/plan | api.txt 47 | `RuleContext.parameters: BTreeMap<RuleId, BTreeMap<Box<str>, PlanConstant>>` | no-bare-keys | why: a map keyed by bare text; fix: key by `ParameterName` (operators already has it) | FIXED: plan api.txt, keyed by `ryo_operators::ParameterName` |
| V77 | application/execute | api.txt `pub fn <Type>::<method>` lines | FileAnswers, ScanScratch | no-inherent-impls (types.rs); value-companions | G8 | FIXED: execute sheet 5t Files (`ScanScratch`, `FileAnswers` behaviour values) |
| V78 | application/project | api.txt `pub fn <Type>::<method>` lines | Handover, ProjectPopulation | no-inherent-impls (types.rs); value-companions | G8 | FIXED: project sheet 5t Files (`ProjectPopulation`, `Handover` behaviour values) |
| V79 | application/screen | api.txt `pub fn <Type>::<method>` lines | NodeSet, ScreenScratch, Screens | no-inherent-impls (types.rs); value-companions | G8 | FIXED: screen sheet 5t Files (`NodeSet`, `ScreenScratch`, `Screens` behaviour values) |
| V80 | domain/operators | api.txt `pub fn <Type>::<method>` lines | BoundComparison, FileBuffers, LogicalProgram, OperatorCall, OperatorName, PhysicalPlan | no-inherent-impls (types.rs); value-companions | G8 | FIXED: operators api.txt: `BoundComparison`, `FileBuffers`, `LogicalProgram`, `PreparedProgram`, `SharedRows` are values; `OperatorCall::name`, `OperatorName::{word, find}` are `OperatorCatalog` methods (callers: describe's port `word`, the SDK re-export, ryoql's parser) |
| V81 | domain/programs | api.txt `pub fn <Type>::<method>` lines | Programs | no-inherent-impls (types.rs); value-companions | G8 | FIXED: programs api.txt: `Programs` a value (`load/programs/value.rs`) |
| V82 | domain/ryoql | api.txt `pub fn <Type>::<method>` lines | QueryModuleCatalog, QueryModuleSource, RyoQlQuery | no-inherent-impls (types.rs); value-companions | G8 | FIXED: ryoql api.txt: `QueryModuleCatalog`, `QueryModuleSource`, `RyoQlQuery` (and `QuerySourceId`, `ParsedModules`, `SharedProgram`) are values |
| V83 | domain/symbols | api.txt `pub fn <Type>::<method>` lines | Dictionary, FrozenDictionary | no-inherent-impls (types.rs); value-companions | G8 | FIXED: symbols api.txt: `Dictionary`, `FrozenDictionary` are values |
| V84 | domain/tree | api.txt `pub fn <Type>::<method>` lines | FileTree, FileTreeWriter | no-inherent-impls (types.rs); value-companions | G8 | FIXED: tree api.txt: `FileTree`, `FileTreeWriter` (and `KindsPresent`) are values |
| V85 | outbound/cache | api.txt `pub fn <Type>::<method>` lines | Kept, KeyWriter, RecordReader, RecordWriter | no-inherent-impls (types.rs); value-companions | G8 | FIXED: cache sheet 5t Files (`Kept`, `KeyWriter`, `RecordReader`, `RecordWriter` behaviour values) |
| V86 | outbound/language | api.txt `pub fn <Type>::<method>` lines | LanguageConnection, NumberedWalk | no-inherent-impls (types.rs); value-companions | G8 | FIXED: language sheet 5t Files (`LanguageConnection`, `NumberedWalk`, `Languages` behaviour values) |
| V87 | outbound/store | api.txt `pub fn <Type>::<method>` lines | Store, Stores, WorkerColumn, WorkerReader, WorkerTable, WorkerWriter | no-inherent-impls (types.rs); value-companions | G8 | FIXED: store api.txt and sheet 5t Files (seven behaviour values) |
| V88 | edges/sdk | api.txt 64-139 (`pub use` of ryo_execute, ryo_operators, ryo_plan, ryo_ryoql, ryo_table items) | the SDK depends on five non-inbound crates | PLAN section 4 direction table (edges: inbound + factories); internal-package-allowlist for the SDK (line 12, to be re-written) | why: the SDK re-exports domain and application vocabulary straight from its owners; fix: either widen the edge row of the direction table to "and the vocabulary it re-exports", or have lint and validate re-export it | FIXED: tm-entries.md (the SDK's allowlist names the re-exported crates); sdk sheet 5t |
| V89 | languages | sheet "IMPORTS: language"; api.txt 94-105 (fixtures name `ryo_relations::`, `ryo_symbols::`, `ryo_table::`) | nine language crates | idiomatic.ryo/language-depends-on-ryo-only (language spec, hard-codes the SDK); internal-package-allowlist line 22 (`allowed-packages = ["idiomatic-sh-ryo-sdk"]`) | why: the draft has languages depend on `idiomatic-sh-ryo-language`, not the SDK; both rules require the SDK and nothing else; fix: new version of `language-depends-on-ryo-only` and of line 22 naming the language crate; write the fixture lines as `ryo_language::` paths | FIXED: languages api.txt (fixtures through `ryo_language::`); tm-entries.md (allowlist line 22, `language` 0.5.0) |
| V90 | languages | tastemaker.toml line 185; each `languages/<lang>/tastemaker.toml` | provider import allow list (`ryo::languages::*`, `ryo::link`, `ryo::reads`, `ryo::fills`, `ryo::linter::*`); `no-library-types-at-boundary contracts = ["ryo::*"]` | idiomatic.ryo/provider-imports (deny by default); no-library-types-at-boundary | why: every `use ryo_language::...` a language writes is denied, and its contract types are not recognised as contracts; fix: re-write the allow list and `contracts` to `ryo_language::*` | FIXED: tm-entries.md (provider-imports allow list and `contracts = ["ryo_language::*"]`) |
| V91 | languages | tastemaker.toml lines 59-60; language spec 0.4.18 (`contract` at `src/inbound/contracts/{parse,project}`, `trait = ryo::languages::Parse/Project`, `semantics-in-parse`) | `collection-members` item-trait `ryo::languages::ReadItem`; the parse contract | collection-members, interface-present-unless-item-trait; ryo contract/contract-implements | why: the draft replaces `ReadItem` by `FillItem`/`ManifestItem` and merges Parse into `WalkUseCase` (contract dir `walk`, languages sheet); fix: new `language`/`contract` versions with `walk` and `project` contracts and the new item traits; new params on lines 59-60 | FIXED: tm-entries.md (`collection-members` item traits `FillItem`/`ManifestItem`; `language` 0.5.0, `contract` 0.8.0) |
| V92 | languages | tastemaker.toml line 45 | `no-language-names` over `crates/**`, `cli/**` except `cli/src/languages.rs` | idiomatic.arch/no-language-names | why: the nine language crates move under `crates/languages/`, inside `crates/**`, and each names its language; the one excepted file moves to the command line's new folder; fix: exclude `crates/languages/**`; re-point the exception to the command line's `src/languages.rs` | FIXED: tm-entries.md (`no-language-names` excludes `crates/languages/**`, re-points the command line's `languages.rs`) |

### 6.3 Tastemaker entries per crate

The trunk's `crates/ryo/tastemaker.toml` is frozen at build 139 and names only the old crates: on the new tree every old
entry matches nothing and passes silently. The new tree needs the entries below; all are written in tm-entries.md
(section 2 per crate, section 3 for re-pointed lines).

| crate | what its sheet claims | what the trunk has (build 139) | entries the new tree needs |
|---|---|---|---|
| domain/table | none | none | new: `crate-table`, `nu-hex-table`; extend `no-default-trait-methods` to it (the store implements its traits) |
| domain/tree | no sheet yet | none | new: `crate-tree`, `nu-hex-tree`, and the `no-default-trait-methods` line |
| domain/symbols | none ("no entry names a run dictionary") | none | new: `crate-symbols`, `nu-hex-symbols` |
| domain/relations | the allowlist (tip line 27) must list `table` | `crate-relations` 121, `nu-hex-relations` 182, allowlists 27-28, `no-default-trait-methods` 42, `catalog-lists-every-item` 72, `grammar-lists-every-parser` 73 | RE-POINT all to `crates/domain/idiomatic-sh-ryo-relations`; allowlists add `table`, `tree` |
| domain/operators | "no new entries drafted"; `operator-meaning-once` needs new params naming `OperatorCall` | none (the crate was deleted at c46607e439 with its 6 entries) | new: `crate-operators`, `nu-hex-operators`; RE-POINT `operator-meaning-once` (69) |
| domain/ryoql | entries that must follow the move (sheet 9) | `crate-query-language` 119, `nu-hex-query-language` 180, allowlist 20, `grammar-lists-every-parser` 73, `relation-columns-by-name` 74 | RE-POINT and rename to `crate-ryoql`, `nu-hex-ryoql` |
| domain/plan | `crate-plan`, `nu-hex-plan` new; `fact-reads-through-lookup` follows `plan_lowering`; `layer-order` names plan | none (only `fact-reads-through-lookup` 70 at `crates/query_language/src/domain/plan_lowering/**`) | new; RE-POINT line 70 |
| domain/programs | none | none (`entry-traits-witnessed` 71 names execution's interfaces) | new: `crate-programs`, `nu-hex-programs`; a new `entry-traits-witnessed` over `LoadUseCase` |
| application/screen | none ("no entry names screening") | covered only by `crate-executor` 105 | new: `crate-screen`, `nu-hex-screen` |
| application/execute | `crate-execute`, `nu-hex-execute`, a `fact-reads-through-lookup` (not drafted) | `crate-executor` 105, allowlists 31-32, no `nu-hex-executor` | new: `crate-<name>`, `nu-hex-<name>` |
| application/project | none (cites `crate-core`, `nu-hex-core`) | `crate-core` 118, `nu-hex-core` 178 | new: `crate-project`, `nu-hex-project` |
| outbound/language | `crate-language`, `nu-hex-language` carried; allowlists 29-30 add table, symbols, operators, store; line 22 names it | `crate-language` 120, `nu-hex-language` 181, templates 79-83 | RE-POINT to `crates/outbound/idiomatic-sh-ryo-language` |
| outbound/store | none | none | new: `crate-store`, `nu-hex-store`, and an `adapter` placement binding `core = "ryo_table"` |
| outbound/cache | `crate-cache`, `nu-hex-cache` new | none | new: `crate-<name>`, `nu-hex-<name>` |
| outbound/corpus | `crate-corpus`, `nu-hex-corpus` proposed | none | new: `crate-corpus`, `nu-hex-corpus` |
| outbound/scheduler | `crate-scheduler`, `nu-hex-scheduler` new | none | new: `crate-<name>`, `nu-hex-<name>` |
| inbound/lint | `crate-lint`, `nu-hex-lint`; `pipeline` (113) and the allocation template (88) re-pointed | `pipeline` 113 at `crates/core/src/inbound/use_cases/lint`, `lint-allocation-test` 88 | new; RE-POINT 88, 113 |
| inbound/validate | "as main" (the `sdk` spec, 124) | none | new: `crate-validate`, `nu-hex-validate` |
| inbound/describe | none by name | none | new: `crate-describe`, `nu-hex-describe` |
| edges/sdk | `crate-sdk` 123 and the `sdk` spec 124 | both, at `crates/sdk`; the spec's 463 `reexports` name old paths | RE-POINT; regenerate `reexports` (list-matches-source compares it with the `pub use` lines) |
| edges/cli | `cli-crate` 114, `cli` 115, `edges-apart` 36, `distribution-wiring` 37 | all at `cli` | RE-POINT; and the 7 shared rows that hard-code `cli/` need new versions (tm-rules.md, summary 10) |
| languages | line 22 names the language crate instead of the SDK; `collection-members` item traits change | `language` 186, `provider-imports` 185, allowlist 22, `extension-point-ports` 38, `item-contract` 61, `item-fixtures` 62, `absence-cites-the-standard` 68, the nine local manifests | RE-POINT to `crates/languages/*`; new versions of the `language` and `contract` specs |
| benchmarks (tools/) | `crate-benchmark`, `nu-hex-benchmark`, `benchmark-collector`, `crate-benchmark-contracts`, `nu-hex-benchmark-contracts`, `benchmark-doc-page` | all at `crates/benchmark*` | moving to the repository's top-level `tools/` puts them outside the product (`workspace-membership`); their entries move to the top-level manifest |

Also re-written before the new tree is checked at all (tm-entries.md sections 1 and 3): `workspace.members` (line 9); the
`internal-packages` variable (line 8: drop core, execution, execution-domain, executor, matching, query_language, values;
add the new packages); the two `layer-order` entries (35-36: layers are ranked by manifest directory name, and no new
directory name is in any set); the 14 internal-package and 5 local-dependency allowlists; `library-surface` (16-17, the
execution seam is gone); `no-negated-feature-cfg` (43); `idiomatic-rust` `internal-crates` (only `ryo_execution_domain`
today: without the engine crates listed, `no-sync-in-public-api`, `no-public-options` and `no-reexports` read every
crate's public items as public API); and `allowed-paths` (`cli/src/**`).

### 6.4 Drafted shapes against the rules

| Shape | State |
|---|---|
| Default trait methods | None drafted. The language listing has none of the tip's 13 default bodies; the scheduler keeps `on_owner` without a default body (M19). `no-default-trait-methods` (line 42) must cover `table` and `tree` as well, whose traits the store implements. |
| `UseCase` naming | The suffix stays on every use case. The four breaking shapes (flat root re-exports, several methods without a contract, use-case structs generic over what they hold, data types implementing use-case traits) are resolved in rows V15 to V54. |
| `Port` naming | The suffix stays. The five ports without an adapter in their own crate are resolved in rows V55 to V59. Some ports are handed per call (`LintUseCase::rows(.., &dyn MemoryPort)`, `ScanFile.project_tables`, `ScreenUseCase::screen<F: ScreenFile>`) rather than held as fields: no rule reads parameters, so this passes, but it is not the nu-hex shape. |
| Adapters and factories | Resolved in rows V63 to V67: one adapter struct per directory, factories at `<crate>::outbound::<port>::factory::*`, the store implementing `ryo_table::Tables` in its own domain concept. |

### 6.5 Bare primitives in allowed paths

Not Tastemaker findings; the owner's rule still removes them (REQ-TMV-02).

| crate | api.txt lines | items | allowed by |
|---|---|---|---|
| domain/ryoql | 112, 127, 129, 130, 132, 133, 134, 135, 138, 139 | `QueryBundleError::DuplicateSourceId`; `CatalogError::Unavailable`; `CheckError::Catalog`; `CheckError::Invalid`; `CheckError::ObservationInputs`; `CheckError::Syntax`; `CheckError::Type`; `CheckError::UnknownRelation`; `SyntaxError::Located`; `SyntaxError::Unreadable` | errors.rs |
| edges/cli | 32, 36, 86, 123, 147 | `resources::run`; `edge::Edge`; `outcome::Outcome::code`; `output::dry_run::DryRunSwitch::dry_run`; `timings::install_with_events` | cli/src/** (after re-point) |
| edges/cli | 165 | `cases::selects` | fixtures/tests |
| inbound/describe | 77, 79, 80 | `DescribeOperatorError::UnknownOperator`; `DescribeRelationError::Language`; `DescribeRelationError::UnknownRelation` | errors.rs |
| inbound/lint | 132, 134, 135, 136, 138, 139, 144, 145, 146, 148, 150 | `LintError::Execution`; `LintError::HostRowWidth`; `LintError::Io`; `LintError::MemoryBudgetExceeded`; `LintError::ObservationBindings`; `LintError::ObservationExecution`; `LintError::SourceLanguage`; `LintError::TooLarge`; `LintError::Unrunnable`; `MemoryError::MoreThanAvailable`; `MemoryError::Unreadable` | errors.rs |
| inbound/validate | 41 | `ValidateError::UnknownKind` | errors.rs |
| languages | 81, 94, 97, 98, 99, 101, 104, 105 | `fixtures::configuration::select`; `fixtures::grown::grown_source`; `fixtures::walking::declared_keys`; `fixtures::walking::walk_words`; `fixtures::walking::walked`; `fixtures::walking::walked_own_count`; `fixtures::walking::walked_rows`; `fixtures::walking::walked_structured` | fixtures/tests |
| outbound/cache | 70, 71 | `CacheError::Unreadable`; `CacheError::Unwritable` | errors.rs |
| outbound/corpus | 42, 43, 44, 45 | `CorpusError::Missing`; `CorpusError::TooLarge`; `CorpusError::Unreadable`; `CorpusError::Unstable` | errors.rs |
| outbound/corpus | 67 | `GlobSchemaError` | schemas.rs |
| outbound/scheduler | 46, 48 | `fixtures::fake::CountingSchedulerFake::blocks`; `fixtures::fake::SchedulerFake::fails` | fixtures/tests |

## 7. Behaviour

```gherkin
Feature: A Tastemaker rule over a drafted crate

  Scenario: A bare primitive in a public signature
    Given a field, parameter, return or generic argument typed bool, integer, text or tuple
    And the item is outside errors, schemas, constants, tests, fixtures and the command line
    When the no-bare-* rules run
    Then the item is a finding
    And the fix is a two-variant enum, a newtype or a named struct

  Scenario: A crate root re-exports a use-case trait
    Given lib.rs re-exports a trait named *UseCase
    When import-directions runs
    Then the re-export is a finding, because domain code reaches its own crate root

  Scenario: A bare primitive in errors.rs
    Given an error variant carrying a bare text
    When the no-bare-* rules run
    Then Tastemaker passes it
    And check-plain.py still reports it under the owner's rule

  Scenario: A crate with no entries on the new tree
    Given a new crate with no crate-<name> or nu-hex-<name> entry
    When tm runs over the new tree
    Then nothing checks the crate, so the entries in tm-entries.md are required before landing
```

## 8. Performance

None.

## 9. Dependency injection and measurement

None.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | application/execute 7 (V42) | keep `ScanUseCaseImpl<Sc, R>` generic | Accepted | per-file and store-generic on the hot path (perf row 39) |
| 2 | inbound/describe 4 (V72) | one crate, with a shared `description` concept both pairs name | Accepted | the operator pair and the relation pair share the description vocabulary |
| 3 | inbound/lint 7 (V50) | `LintUseCaseImpl<E: LintEnv>` (`Scan`, `Receive`, `CrossFile`, `Spread`, `Instruments`), every other collaborator `Arc<dyn ..Port>` | Settled | DI (PATTERN.md section 7) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |
