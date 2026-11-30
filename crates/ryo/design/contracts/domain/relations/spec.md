# domain/relations: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.8 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.7 | the crate's build | open |

## 1. Purpose

`domain/relations` (package `idiomatic-sh-ryo-relations`, library `ryo_relations`) owns the relation catalog: what each
relation declares, down to the words and typed cells its rows are written in. It says which relations exist (78), their
columns, what each column holds, and how each relation's rows come about (form, extent, size, keys, scope). It is pure
data and compile-time code and runs nothing. It is its own crate because every layer reads the catalog (the languages,
outbound/language, operators, plan, programs, ryoql, screen, execute, project, lint, validate) and the catalog needs
nothing but the table's cell words and the tree's node words. Four concepts sit behind interfaces (`Catalog`,
`Description`, `Terms`, `Cells`) and one contract (`RowWriter`, the typed row sink a language writes); a crate-private
concept, `form/`, holds the form, key and extent code so no file passes 400 lines.

## 2. Scope

| In | Out |
|---|---|
| the 78 relations, each a sealed `RelationsItem` with its row struct, column enum and declaration macro | the two relations one language fills alone (`indent-region`, `mention`): declared by that language through `WalkUseCase::named_declarations()` |
| lookups by relation, column and name (`Catalog`), all total | cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, `Offset`, `Count`, `NameText`, `Half`): domain/table |
| form, extent, size, keys, scope, notes, tree reading of each relation | tree words (`NodeColumn`, `ChildOrdinal`, `KindBits`, `FieldCode`, `PropertyId`, `Extent`, `Flags`, `TOKEN`, `NO_FIELD`, `IMPLIED`, `KIND_LIMIT`): domain/tree |
| what is said of a relation (`Description`): class, folder, provenance, promise, notes, vocabulary | `kinds!`, `Bytes`, `NameNote`: outbound/language |
| the shared names (`RelationName`, `LanguageName`, `KindWord`, `KindVocabulary`, `KindVocabularies`, `FieldWord`, `FixedName`, `HostedRelation`, `HostedColumn`, `HostKind`, `HostRelationName`, `HostColumnName`) | storing rows (the store; `Words` is the store's private packed form) |
| what a `Symbol` cell stands for (`Terms`) and the closed word sets | the run's name dictionary (`TextId`, domain/symbols) |
| the typed cells and node ids (`Cells`, `Value`, `NodeId`, `FileId`, the cross-file `Name`) | a request's identity (the kept cache's `KeyWriter`) |
| the `RowWriter` contract and its contract cases | writing rows: outbound/language implements `RowWriter` |
| `Description::summary`, `Holds` and each item's `summary()` are not built | their one reader, the describe crate, is dropped |

## 3. Definitions

| Term | Meaning |
|---|---|
| relation | a named table the engine and rules read (`Relation`, one variant per catalog item). |
| item | the sealed `RelationsItem` implementation that declares one relation: its class, scope, notes, form, keys, node columns, columns and kinds. |
| form | `FactForm`: a relation is a `NodeTable(NodeExtent)`, read in place from the tree, or `Filled { key, size }`, filled by a language. |
| extent | `NodeExtent`: a node table covers the file's own tree (`Own`) or its embedded segments too (`Embedded`). |
| size | `RelationSize`: rows per element, per file or per pair. |
| key | `is_key` answers `ColumnKeyness::Key` when no two rows share the column; `KEYS` is the different fact "promised a fill by key". |
| tree reading | `TreeReading`: what the engine reads from the tree itself for a relation (`Nodes`, `Edges`, `Places`, `TokenLinks`) or `Filled`. |
| `Symbol` | one file's name number in a cell; below the closed words it is a name the file wrote. |
| term | a word of a closed set (declaration kinds, parameter kinds, value kinds, mapping kinds, dependency kinds and origins, absence reasons). |
| unit service | a field-less `Clone + Copy + Default` struct implementing one concept's trait (`CatalogService`, `DescriptionService`, `TermsService`, `CellsService`). |
| seal | `RelationsItem: sealed::Sealed`, so only this crate defines a relation. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against; main is f4ae3bd802. |
| G1, G3 | gate rows (gate-nocopy.md): instructions per crate and total +0.2% or less; allocator calls +0.5% or less. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree (dev: measure for `CountingAllocator`) | strum =0.27.2 (`derive`); dev: divan =0.1.21 | every language, outbound/language, operators, plan, programs, ryoql, screen, execute, project, lint, validate, the command line (`Cells::location`), the SDK (re-exports) | element: per relation or column at load and binding, per cell for `symbol_meaning`, `is_term`, `to_bits`, per row for `Rows::write` |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_relations::catalog::interface: what a query and a plan read of each relation (19 methods)
pub trait Catalog {
    fn all(&self) -> &'static [Relation];
    fn name(&self, r: Relation) -> NameRef<'static>;
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup;          // Found(Relation) | NotARelation
    fn relation_of(&self, c: Column) -> Relation;
    fn number_of(&self, r: Relation) -> ryo_table::Count;
    fn columns(&self, r: Relation) -> &'static [Column];                    // a static slice: no allocation
    fn column_name(&self, c: Column) -> NameRef<'static>;
    fn column_named(&self, r: Relation, text: NameRef<'_>) -> ColumnLookup; // Found(Column) | NotAColumn
    fn kind(&self, c: Column) -> ryo_table::CellKind;
    fn kinds(&self, r: Relation) -> &'static [ryo_table::CellKind];
    fn kind_column(&self, r: Relation) -> KindColumn;                       // Kinded(Column) | Unkinded
    fn fact_form(&self, r: Relation) -> FactForm;
    fn scope_of(&self, r: Relation) -> RowScope;
    fn key_columns(&self, r: Relation) -> &'static [Column];
    fn is_key(&self, c: Column) -> ColumnKeyness;                           // derived from the form, never from KEYS
    fn effective_extent(&self, e: NodeExtent, x: Expansions) -> NodeExtent;
    fn covers_own_tree_for(&self, r: Relation, x: Expansions) -> TreeCoverage;
    fn tree_reading(&self, r: Relation) -> TreeReading;
    fn host_cell_kind(&self, k: HostKind) -> ryo_table::CellKind;
}
// macro ryo_relations::each_relation! (#[macro_export], defined in catalog/service.rs)

// ryo_relations::description::interface: what is said of a relation (9 methods)
pub trait Description {
    fn class_of(&self, r: Relation) -> Class;
    fn folder_of(&self, r: Relation) -> Folder;
    fn provenance_of(&self, r: Relation) -> Provenance;
    fn promise_of(&self, r: Relation) -> RelationPromise;                   // Baseline | Optional(OptionalCapability)
    fn capability_relation(&self, c: OptionalCapability) -> Relation;      // restored from main
    fn is_declaring(&self, r: Relation) -> RelationDeclaring;              // restored from main
    fn needs_notes(&self, r: Relation) -> RelationNotes;
    fn vocabulary_of(&self, c: Column) -> Vocabulary;                       // Open | Closed(WordBlock)
    fn kind_name(&self, k: ryo_table::CellKind) -> NameRef<'static>;
}

// ryo_relations::terms::interface: what a Symbol cell stands for (8 methods)
pub trait Terms {
    fn symbol_meaning(&self, s: Symbol) -> SymbolMeaning;                   // Name | Word(text) | Unknown(reason) | Unassigned
    fn is_term(&self, s: Symbol) -> Wordness;                               // Term | Name
    fn term_symbol<T: Term>(&self, term: T) -> Symbol;
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol;
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm>;
    fn words_of(&self, block: WordBlock) -> Vec<ryo_table::NameText<'static>>;
    fn owner_of(&self, block: WordBlock) -> ryo_table::NameText<'static>;
    fn reason_name(&self, cause: AbsenceCause) -> ryo_table::NameText<'static>;
}

// ryo_relations::cells::interface: a typed cell as a table word, and node ids (7 methods)
pub trait Cells {
    fn to_bits(&self, v: Value) -> ryo_table::CellWord;
    fn from_bits(&self, k: ryo_table::CellKind, w: ryo_table::CellWord) -> Value;
    fn node_id(&self, f: FileId, at: ryo_table::Position) -> NodeId;
    fn node_file(&self, n: NodeId) -> FileId;
    fn node_position(&self, n: NodeId) -> ryo_table::Position;
    fn diagnostic_id(&self, f: FileId, o: ryo_tree::ChildOrdinal) -> NodeId;
    fn location(&self, s: ryo_table::ByteSpan) -> Locatedness;             // Located | Absent
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
// ryo_relations::catalog::collections::relations::interface: one sealed item per relation;
// a language is generic over it, never dyn
pub trait RelationsItem: sealed::Sealed + 'static {
    type Row;
    type Column: Copy;
    type Words: AsRef<[ryo_table::tables::types::CellWord]>;
    const CLASS: Class;
    const SCOPE: RowScope;
    const NOTES: RelationNotes;
    const FORM: FactForm;                                   // carries the extent or the size
    const KEYS: &'static [Column];                          // promised a fill by key
    const NODE_COLUMNS: &'static [TreeColumn<Self::Column>];
    fn words(row: Self::Row) -> Self::Words;                // once per row a language writes
    fn relation() -> Relation;
    fn columns() -> &'static [Self::Column];
    fn kinds() -> &'static [ryo_table::tables::types::CellKind];
    fn kind(column: Self::Column) -> ryo_table::tables::types::CellKind;
}
pub struct TreeColumn<C> { pub column: C, pub node: ryo_tree::NodeColumn }

// ryo_relations::terms::interface: the handle the closed word sets implement
pub trait Term: Copy { /* .. */ }

// ryo_relations::row_writer::interface: the contract a language's filler writes to;
// outbound/language implements it, so this crate has no service for it
pub trait Rows<Row> {
    fn write(&mut self, row: Row);
    fn partial(&mut self, report: ReportText<'_>, missing: Missing);
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing);
}
pub trait RowWriter: /* Rows<Row> for every row type of the catalog */ {}
pub enum Missing { Any, Kind(RowKind) }
pub struct RowKind(pub &'static str);
```

### 5.3 Factories (how an edge builds it)

```rust
// each a field-less unit struct, Clone + Copy + Default, built by Default or by name
pub struct CatalogService;      impl Catalog for CatalogService { /* .. */ }
pub struct DescriptionService;  impl Description for DescriptionService { /* .. */ }
pub struct TermsService;        impl Terms for TermsService { /* .. */ }
pub struct CellsService;        impl Cells for CellsService { /* .. */ }
```

`CatalogService` answers `fact_form`, `scope_of`, `key_columns`, `is_key`, `effective_extent`, `covers_own_tree_for` and
`tree_reading` by calling the crate-private `form::service::FormService` (`#[inline]`, static). The `const fn` forms of
`number_of`, `capability_relation`, `provenance_of`, `owner_of` and `unknown_symbol` stay private in service.rs (a trait
method cannot be `const`; no caller builds a constant from them). This crate implements, privately, `RowWriter` (the
blanket impl over every writer of all the catalog's rows), `Term` (each terms set) and `RelationsItem` (each item).
Every filler writes typed rows once per row, statically (`W: RowWriter`); no caller names `dyn Catalog`
(Tastemaker `static-domain-interfaces`). `tree_reading` is one `match` over `Relation` in the crate-private
`form/service.rs`, replacing build 139's matches on the six relation names (pair_summary.rs:546-563,
pair_summary/exact.rs:66-81, first.rs:4-5, finish.rs:606-609); no item's `relation_row!` call changes. Private constants
keep build 139's values: `DIAGNOSTIC_BASE: ryo_tree::ChildOrdinal` is 0x8000_0000 (the first ordinal `diagnostic_id`
gives a diagnostic) and `CROSS_PLACE: PlaceNumber` is 1 << 31 (the place bit of a name that left its file);
`ChildOrdinal` is what the tree's `ordinal_of` answers.
Callers reach the services as methods: outbound/language re-exports `Catalog`, `CatalogService`, `Cells`,
`CellsService`, `Terms`, `TermsService`; the command line calls `Cells::location`; plan calls `Catalog::scope_of`; the
SDK's `ryo::languages` re-exports follow.

### 5.4 Key types

```rust
// catalog/types.rs
pub enum Relation { /* 78 variants, one per item */ }   // Clone + Copy: a RelationOffer, a FilledRead or a fill call takes one out of WalkEngine::projections() -> &'static [Relation] and Screens::asked_first()
pub enum Column { /* one variant per relation: <Relation>(<Relation>Column) */ }
pub enum FactForm { NodeTable(NodeExtent), Filled { key: FilledKey, size: RelationSize } }
pub enum FilledKey { Unique(Column), Many(Column), Whole }
pub enum NodeExtent { Own, Embedded }
pub enum RelationSize { PerElement, PerFile, PerPair }
pub enum RowScope { File, Project }
pub enum RelationNotes { Needed, Unneeded }
pub enum ColumnKeyness { Key, Plain }
pub enum TreeReading { Nodes, Edges, Places, TokenLinks, Filled }
pub enum Expansions { Included, Excluded }
pub enum TreeCoverage { OwnTree, NotOwnTree }
pub enum RelationLookup { Found(Relation), NotARelation }
pub enum ColumnLookup { Found(Column), NotAColumn }
pub enum KindColumn { Kinded(Column), Unkinded }
pub enum RelationPromise { Baseline, Optional(OptionalCapability) }
pub enum OptionalCapability { /* 41 variants, one per relation declared optional */ }
pub enum Class { Code, Document, Engine, Keyed, Lexical, Literal, Manifest, Structure }
pub enum Provenance { Engine, Manifests, Trees }
pub enum RelationDeclaring { Declares, Silent }
pub struct Folder(pub &'static str);
pub struct NameRef<'a>(pub &'a str);

// description/types.rs: the names a relation and its kinds are known by beyond the catalog
pub struct RelationName(pub Box<str>);
pub struct LanguageName(pub Box<str>);
pub struct KindWord(pub Box<str>);
pub struct KindVocabulary { pub language: LanguageName, pub kinds: Vec<KindWord>, pub fields: Vec<FieldWord>, pub fixed: Vec<FixedName> }
pub struct KindVocabularies(pub Vec<KindVocabulary>);
pub struct HostedRelation { pub name: HostRelationName, pub columns: Vec<HostedColumn> }   // Clone: the edges' refusal adapter lends them to validate (ValidateRequest.hosted: Vec<HostedRelation>)
pub struct HostedColumn { pub name: HostColumnName, pub kind: HostKind }                  // Clone
pub enum HostKind { File, Number, Text }

// terms/types.rs
pub struct Symbol(pub u32);
pub const NO_SYMBOL: Symbol;
pub enum SymbolMeaning { Name, Word(ryo_table::NameText<'static>), Unknown(UnknownReason), Unassigned }
pub struct UnknownReason(pub u8);
pub struct DeclaredTerm { pub symbol: Symbol, pub text: ryo_table::NameText<'static> }
pub enum WordBlock { Declaration, Parameter, Value, Mapping, Dependency, Unknown, Origin }

// cells/types.rs: the typed cells
pub enum Value { Node(NodeId), Symbol(Symbol), Name(Name), File(FileId), Span(ryo_table::ByteSpan), Number(Integer), Flag(Flag) }
pub struct FileId(pub u32);
pub struct NodeId(pub u64);                 // file and position, 32/32
pub struct Integer(pub i64);
pub enum Flag { Lowered, Raised }
pub struct Name { pub hash: TextHash, pub place: PlaceNumber }   // a name that left its file
pub struct NamePlace { pub origin: Origin, pub file: FileId, pub start: ryo_table::Offset, pub end: ryo_table::Offset }
pub enum Origin { Source, Derived(WorkerNumber) }
```

Every `ryo_relations::Name` path a caller writes keeps working: `src/lib.rs` re-exports each listed item flat and each
item module as `<module>` (`ryo_relations::syntax_error::SyntaxErrorRow`).

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-RELATIONS-1 | Every lookup MUST be total: it answers for every relation, column or symbol, and a case with nothing to give MUST be a named variant, never an `Option`. | tests `a_name_no_relation_has_finds_nothing`, `a_number_past_the_last_word_is_no_word`, `symbol_meaning_names_every_corner`; listing check |
| REQ-RELATIONS-2 | Nothing MUST cost anything at run time: every method is a `match` over a closed enum or a static slice on a unit service, called statically; no heap, no state, no port, no `dyn`, no disk. | test `columns_answer_a_static_slice`; `grep -rn 'dyn ' src` prints nothing; G1, G3 |
| REQ-RELATIONS-3 | Only this crate MUST define a relation: `RelationsItem` is sealed, and a language that tries MUST fail to compile. | test `fail_relation_defined_by_a_language` (tests/ui) |
| REQ-RELATIONS-4 | One definition per fact: `is_key` MUST be derived from each item's form, never restated by hand and never read from `KEYS`; the extent and size MUST live inside the form, once. | tests `is_key_equals_the_thirteen_columns_it_replaces`, `every_form_names_its_one_extra_fact` |
| REQ-RELATIONS-5 | Optional relations and optional capabilities MUST be one set, proved by a round trip both ways. | test `optional capability identities round trip without weakening baseline` |

## 7. Behaviour

```gherkin
Feature: total lookups

  Scenario: a relation found by its name
    Given the catalog
    When relation_named is called with the name of each relation in all()
    Then each answer is RelationLookup::Found with that relation

  Scenario: a name no relation has
    Given the catalog
    When relation_named is called with a name no item declares
    Then the answer is RelationLookup::NotARelation

  Scenario: every corner of a Symbol
    Given a Symbol below the closed words, a declared word, an unknown reason's symbol and an unassigned number in the words' range
    When symbol_meaning is called on each
    Then the answers are Name, Word with its text, Unknown with its reason, and Unassigned

Feature: keys come from the form

  Scenario: the derived keys equal build 139's list
    Given every item's FORM and NODE_COLUMNS
    When is_key is asked for every column
    Then exactly build 139's 13 key columns answer Key

  Scenario: a column only in KEYS is plain
    Given scope's Child column and token_link's Source column, each in KEYS and neither unique
    When is_key is asked for them
    Then both answer Plain

  Scenario: each form carries its one extra fact
    Given the catalog
    When fact_form is asked for every relation
    Then the 4 node tables each carry an extent and the filled relations each carry a size

Feature: tree reading

  Scenario: the six relations the engine reads from the tree
    Given the catalog
    When tree_reading is asked for every relation
    Then syntax_tree and semantic_syntax answer Nodes, syntax_child and semantic_child answer Edges, source_location answers Places, token_link answers TokenLinks
    And every other relation answers Filled

Feature: the seal

  Scenario: a language defines a relation
    Given a crate outside ryo_relations that implements RelationsItem for its own type
    When it compiles
    Then compilation fails on the sealed bound

Feature: optional capabilities

  Scenario: the round trip
    Given every OptionalCapability
    When capability_relation is applied and then promise_of
    Then each answer is Optional with the same capability, and no Baseline relation is reached

Feature: no allocation per lookup

  Scenario: columns answers a static slice
    Given CountingAllocator as the global allocator in a process of its own
    When columns is called for every relation
    Then the allocation count does not change

Feature: the RowWriter contract

  Scenario: a written row reads back
    Given Written, a RowWriter over the table's fixture CountingStore
    When a relation's row is written through Rows::write
    Then Written::read lends the store's reader and each cell reads back equal to the row's field
```

## 8. Performance

No perf gain's code lives here; the catalog holds the declarations these perf-gains.tsv rows depend on.

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 3 (a live regression, open ryo-fmx3.1.16.13): relations made general | each relation's columns, the general relations | `columns`, `Column`; the fix (fill only the read columns) is the language's and the plan's |
| row 4: project relations only where needed | `RowScope::Project` | `scope_of` |
| row 7: the plan's cut by partition | `SCOPE` | `scope_of` |
| row 12: node tables never filled, filled relations at first read | `FactForm` | `fact_form` |
| row 24: one provider call per file | `FactForm`, `NodeExtent` | `fact_form` |
| row 31: a language publishes a fact as a relation | the `binding_resolution`, `lookup_scope` items | `RelationsItem` |
| row 39: tree relations read in place as columns | `FactForm::NodeTable`, `NodeColumn` | `fact_form`, `NODE_COLUMNS` |
| row 44: facts written as columns of a catalog relation | `FactForm::Filled` with `FilledKey` | `fact_form`, `key_columns` |
| row 56: rule text over `token_link`, `annotation_evaluation` | those two items, declared once | their items, `columns`, `FactForm::Filled` |
| no allocation per project row | `catalog/service.rs` | `columns` answers `&'static [Column]` (build 139 allocates twice per call) |

| Mechanism it must not change | Why |
|---|---|
| M8: `Relation` values resolved at each worker's binding (execute's `open`), as build 139's `Run::catalog` caches them per run | the binding cost build 139 pays; resolving once at load is a later perf iteration |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_relations` on fastapi, dagster, hono, ripgrep, root | measured beside the new tree | +0.2% or less when the crate is at least 1% of build 139's total; below that floor it is judged inside the total |
| G1 program total, same five workloads | measured beside the new tree | +0.2% or less |
| G3 allocator calls, same five workloads | measured beside the new tree | +0.5% or less |
| peak heap at one and ten workers on the eight benches | brief.md section 2 (from gate-outcome.md) | `median(new) <= median(build 139) x (1 + NF)` |
| findings on the 12 workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `CatalogService::default()` | nothing (field-less unit) | the edges; callers hold `R: Catalog` |
| `DescriptionService::default()` | nothing | the edges; callers hold `D: Description` (screen's `class_of`, project's `needs_notes`) |
| `TermsService::default()` | nothing | the edges; callers hold `T: Terms` (execute, screen, the languages) |
| `CellsService::default()` | nothing | the edges; callers hold `C: Cells` (the languages, outbound/language, execute) |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a scheduler, a clock, another crate's service, a global or `static` mutable, a singleton, an allocation on a row path | rows go out only through the `RowWriter` a caller lends |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `includes_expansions: bool` argument | `Expansions { Included, Excluded }` |
| `covers_own_tree_for(..) -> bool` | `TreeCoverage { OwnTree, NotOwnTree }` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate takes no `I: Instruments`: every method answers one element of the closed catalog with one `match` arm, a shift or a static slice that inlines into the caller | no |

Places with deliberately no point: every `Catalog`, `Description`, `Terms` and `Cells` method (per element or per cell),
`RowWriter` and `Rows<Row>` (per row), `RelationsItem` and `Term` (per element). The two calls that walk a list
(`declared_terms`, `words_of`) run once per run or per word block, inside a caller that holds the instruments and places
the point. `ryo_relations` is measured out of process by crate (Callgrind `CRATE ryo_relations`) and by its bench.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three places: where do they live? | The 12 move down to `table` (`KindBits`, `FieldCode`, `PropertyId` to `tree`); `Symbol`, `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` stay here | Accepted | one definition each, and this crate imports `table`, below it |
| 2 | How rows come about (form, extent, size, keys) is catalog knowledge a plan needs when rules load: where does it live, and what is a key? | All of it stays here; `is_key` is derived from the form, never from `KEYS` (that would mark 11 shared columns unique); the typed cells and the cross-file name stay here | Accepted | the plan reads them at load without importing an outbound crate; one definition for each of the two key concepts |
| 3 | One sealed trait plus `all()`, or a second way in for each caller? | The three ways callers use today (the sealed item, the by-value lookups, the generated macros) are the contract; the engine resolves `Relation` values at each worker's binding, as build 139 (mechanisms.md M8) | Accepted | the static ways cost nothing at run time; the language port and `CatalogPort` are kept, a contract is not dropped for having one caller |
| 4 | `capability_relation` and `is_declaring` were deleted at the tip because nothing called them: restore? | Restore both from main, with the round-trip test | Accepted | the check that capabilities and optional relations are one set; no orphan public type |
| 5 | Sixteen tree words and macros sat in this crate with no home: where do they go? | The tree words to `domain/tree`; `Half` to the table; `kinds!`, `Bytes`, `NameNote` to outbound/language; `Words` is the store's private form | Made | a catalog that owns one thing; owner: "make it now" |
| 6 | A test of a catalog refusal that cannot happen with a static catalog (the catalog adapter's `fails`)? | The compiler proves it: the row stays restated as out of reach by type | Accepted | the static `Catalog` cannot fail |
| 7 | `Description` lost its only caller with describe: keep it? | Keep it; it has callers again (screen's `class_of`, project's `needs_notes`) | Accepted | a designed contract is not removed on dead-code evidence |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| How many times per file `Collect::rows` and `packet.rs:127` call `columns` on dagster or fastapi | outbound/language | not counted; the static slice removes the allocation whatever the count |
| Row 3's fix (fill only the demanded columns) | the languages, plan, operators | `Rows::write` takes a whole typed row; the filler is handed the `Demand` and may leave an undemanded field at its default |
| The `&mut dyn RowWriter` call per row and the row copy in `Collect::rows` | outbound/language | not this crate's call site |
