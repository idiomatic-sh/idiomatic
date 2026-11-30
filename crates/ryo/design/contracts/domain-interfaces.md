# The eight domain crates on the one pattern: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.107 | The one pattern of design primitives, applied to the domain crates | closed |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Shows how PATTERN.md applies to each of the eight domain crates (table, tree, symbols, relations, operators, ryoql,
plan, programs): each crate's concept directories, its interfaces as Rust, why each interface has its shape (the five
interface tests), and the names callers use instead of build 139's. Each crate's `api.txt` gives every signature
exactly, including each service's constructor and the `Instruments` it takes; this page shows the layout and the
interface shape.

## 2. Scope

| In | Out |
|---|---|
| The eight domain crates: concepts, interfaces, values, renames | Application, outbound, inbound and edge crates (they rename their imports and bounds only) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Concept | A directory with one interface (`interface.rs`) and its implementation (`service.rs`) (PATTERN.md 6.1). |
| Contract concept | A concept whose interface another crate implements; it has no `service.rs`. |
| Handle | A trait named only by another interface's associated types or bounds (`TableRead`, `ColumnRead`); it needs no directory. |
| Value | A struct with private fields and its checked construction, in `value.rs`. |
| V<n> | A row of `tm-violations.md`: a Tastemaker finding on build 139 that a rename or move here resolves. |
| Build 139 | The reference build, commit `2a207464c`. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| Each crate's `IMPORTS:` line (domain crates import only domain crates) | As each sheet lists | Every crate above the domain layer | as each interface states |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None: a domain crate has concepts, not use cases (6.1 to 6.8 show each crate's interfaces).

### 5.2 Ports (what the crate needs or implements)

None: a domain crate declares no port. The contract concepts other crates implement are `ryo_table::Tables`,
`ryo_table::StoreFactory` (6.1) and `ryo_relations::RowWriter` (6.4).

### 5.3 Factories (how an edge builds it)

Each service's `new`, as its crate's `api.txt` lists it.

### 5.4 Key types

As 6.1 to 6.8 list per crate.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-DOMAIN-01 | A domain crate MUST NOT name a `*UseCase` or a `*Port`: a domain interface is the UpperCamelCase of its concept directory with no kind suffix. | Tastemaker `import-directions` (V28), `extension-point-ports` (V55), `kind-suffix` 0.2.0 |
| REQ-DOMAIN-02 | A public free function or an inherent method on a `types.rs` type MUST move into an interface (as a method of the same name) or into a value. | Tastemaker concept 0.2.0 |
| REQ-DOMAIN-03 | A `*UseCaseImpl` struct MUST become `<Dir>Service`, holding its collaborators as type parameters bounded by domain interfaces. | Tastemaker `service-shape` |
| REQ-DOMAIN-04 | Every type on the listings MUST be kept; a rename happens only where a rule forces one. | `python3 checks/check-types.py` |

A trait name that is neither a use case nor a port (`TreeRead`, `TableRead`, `RelationsItem`) is kept: its concept
directory is its snake_case (`tree_read/`), or it is a handle of another interface and needs no directory.

### 6.0 What every caller follows

| Build 139 name | Name in the new tree | Crate |
|---|---|---|
| `TablePort` | `Tables` (+ `Writer: .. + TableFill`) | table |
| `column_number(&Shape, NameText)`; `Shape { pub columns }` | `Shape::column_number(&self, NameText)`; `Shape::columns()`, `From<Vec<ShapeColumn>>` (Shape a value) | table |
| `InternUseCase`, `DictionaryUseCase` | `Intern`, `Lookup` | symbols |
| 28 catalog free functions (`all`, `columns`, `fact_form`, ...) | methods of `Catalog` (18) and `Description` (10), same names, on `CatalogService`, `DescriptionService` | relations |
| 8 term free functions; 7 cell free functions | methods of `Terms`, `Cells`, same names, on `TermsService`, `CellsService` | relations |
| `PrepareUseCase`, `RunUseCase`, `CatalogUseCase`, `CompareUseCase` | `Prepare`, `Run`, `OperatorCatalog`, `Compare` | operators |
| `PlanUseCaseImpl`, `RunUseCaseImpl`, `CatalogUseCaseImpl`, `CompareUseCaseImpl` | `PrepareService`, `RunService`, `OperatorCatalogService`, `CompareService` (each `new()`) | operators |
| `OperatorCall::name`, `OperatorName::word`, `OperatorName::find` | `OperatorCatalog::name`, `::word`, `::find` | operators |
| `CheckUseCase`, `ParseUseCase`, `SyntaxPort` | `Check`, `Parse` (`Send + Sync`), `Syntax` | ryoql |
| `CheckUseCaseImpl::new(Arc<dyn SyntaxPort>, Arc<dyn CatalogPort>)` etc.; `syntax::winnow()` | `CheckService::new(S, C)`, `ParseService::new(S)`; `SyntaxService::new(O)`  | ryoql |
| `CatalogPort`, `catalog::language()`, `Relations`, `CatalogError`, `CheckError::Catalog` | removed: `CheckService<S, C: ryo_relations::Catalog>` reads the catalog through relations' interface | ryoql |
| `LowerUseCase`, `LowerUseCaseImpl<C>::new(C)` | `Lower`, `LowerService<E: LowerEnv>` | plan |
| `LoadUseCase`, `LoadUseCaseImpl<P, L, O>` | `Load`, `LoadService<E: LoadEnv>` | programs |

Callers outside the eight (store, language, languages, screen, execute, project, lint, validate, sdk, cli) rename their
imports and bounds only; no signature of theirs changes shape. Two re-exports follow: language's `pub use
ryo_symbols::{DictionaryUseCase, InternUseCase}` becomes `pub use ryo_symbols::{Intern, Lookup}` (V27, V30), and the
SDK's `reexports` list is regenerated from the edited listings.

### 6.1 domain/table (two contract concepts: `tables` and `store_factory`)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── tables.rs  # module file: `mod` lines only
├── store_factory/  # contract (PATTERN.md section 7): `StoreFactory` (`type Store: Tables`, `worker(WorkerShare)`), implemented by outbound/store's Stores; no service.rs
└── tables/  # contract: implemented by outbound/store's Store; no service.rs
    ├── interface.rs  # Tables; handles TableRead, ColumnRead, TableWrite, TableFill
    ├── types.rs  # ByteSpan, CellKind, CellWord, ColumnName, ColumnNumber, Count, Half, NameText, Offset,
    │                             # Position, RowCount, RowNumber, ShapeColumn
    ├── errors.rs  # TableError
    ├── shape.rs  # module file: `mod` lines only
    ├── shape/  # a concept, value or collection directory
    │   ├── value.rs  # Shape
    │   └── value_test.rs  # the value's tests, beside it
    ├── fixtures.rs  # module file of the test-only fixtures
    └── fixtures/  # fixtures of the interface, under the `fixtures` feature
        └── contract.rs  # the port contract every store runs (summary: 12 calls, 5 carried cases, gather/append/matching)
```

```rust
/// The store's contract: how tables are prepared, written, read, packed and released, in logical words only, so the store can be swapped.
pub trait Tables {
    /// A table handle; `Clone` shares the cells, never copies them.
    type Table: Clone;
    /// A borrowed, `Copy` reader of one table, read per cell statically.
    type Reader<'t>: TableRead + Copy where Self: 't;
    /// A step's shape in the store's own form, made once per step.
    type Prepared;
    /// The writer a step or a language fills; also a `TableFill`, so a language fills columns through it.
    type Writer: TableWrite<Table = Self::Table> + TableFill;
    /// The one `Send` form of a table, for handing a file's rows across threads.
    type Packed: TableRead + Send + Sync + 'static;
    /// A file's packed answer rows, handed up once per file.
    type Answers: TableRead + Send + Sync + 'static;
    /// Turns a shape into the store's prepared form, once per step.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Lends a reader of a table without copying it.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;
    /// Opens a writer with room for the given rows.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a writer whose table is kept past the file, for cross-file inputs.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a writer that maps words through a word map as it fills, as build 139 fills host tables.
    fn write_filled(&mut self, shape: &Self::Prepared, room: RowCount, words: &WordMap) -> Self::Writer;
    /// Removes duplicate rows, the table's own set operation.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;
    /// Gives a table's memory back to the store.
    fn release(&mut self, table: Self::Table);
    /// Packs a table into its `Send` form, once per file per crossing.
    fn pack(&mut self, table: &Self::Table) -> Self::Packed;
    /// Re-numbers a packed table's files and words into the run's numbering, once per block.
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self::Packed;
    /// Joins packed tables from many files into one cross-file input.
    fn population(&mut self, packed: &[&Self::Packed]) -> Self::Table;
    /// Packs a file's answer rows to hand up.
    fn answers(&mut self, table: &Self::Table) -> Self::Answers;
}
// Handles (named by the associated types above), exactly as listed today:
/// Reading one table: its columns, kinds, rows and cells; a handle of `Tables`.
pub trait TableRead {
    /// A `Copy` cursor over one column.
    type Cursor<'c>: ColumnRead where Self: 'c;
    /// Opens a cursor on a column.
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;
    /// What a column holds.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// How many rows the table has.
    fn rows(&self) -> RowCount;
    /// One cell, read in place.
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    // no column is copied out of the store: no `column_into`
    /// The rows whose column equals a key, written into the caller's list; the keyed path reads by cursor, no column copy.
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
}
/// A column cursor, `Copy`, read per cell through static dispatch.
pub trait ColumnRead: Copy {
    /// The cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;
}
/// Writing one table; a handle of `Tables`.
pub trait TableWrite {
    /// The table the writer finishes into.
    type Table;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Appends one whole column.
    fn column(&mut self, cells: &[CellWord]);
    /// Copies the chosen rows and columns of another table, inside the store.
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table, inside the store.
    fn append(&mut self, from: &impl TableRead);
    /// Closes the writer and returns its table.
    fn finish(self) -> Self::Table;
}
/// The language's fill sink: one column at a time through the store's own spare list.
pub trait TableFill {
    /// Lends the store's spare cell list, the one owned cell list outside the store.
    fn take(&mut self) -> Vec<CellWord>;
    /// Hands a filled column back to the store.
    fn column(&mut self, cells: Vec<CellWord>);
}

// shape/value.rs
/// A table's columns and their kinds, a value with private fields.
pub struct Shape {
    /// The columns in order; private, read through `columns()`.
    columns: Vec<ShapeColumn>,
}
impl From<Vec<ShapeColumn>> for Shape { .. }
impl Shape {
    /// The shape's columns, read only.
    pub fn columns(&self) -> &[ShapeColumn];
}
// crate-private: fn column_number(&self, name: NameText<'_>) -> Result<ColumnNumber, TableError>
```

**Why `Tables`.** Callers: operators' kernels and `FileBuffers`, execute, project, lint (the store implements it).
Crossed once per step (`prepare`) and once per table (`write`, `distinct`, `pack`, `renumber`, `population`, `answers`,
`release`); per cell only through the `Copy` handles, statically (spike C: -0.07% fastapi, -0.29% dagster). Fixture: the
contract's reference store over `Vec<Vec<CellWord>>`, which `fixtures/contract.rs` runs beside the real one. Second
backend: the pooled columnar `Store` or a packed read-only store (the `Packed` form already is one). No `Option`, no
bare primitive, no layout word. **Why `Shape` is a value.** `column_number` is the shape's own behaviour (the one
refusal, once per step at prep), and a `types.rs` type has no inherent method.

Changes from build 139: `TablePort` -> `Tables` (V55); `Writer` gains `+ TableFill`, the bound perf row 12 states
(execute's fill sink is the store's writer, sheet 5s S1), so all four handles hang from `Tables` (V60);
`ryo_table::column_number` -> `Shape::column_number`; `Shape.columns` private, `Shape::columns()` and
`From<Vec<ShapeColumn>>` added.

### 6.2 domain/tree (three concepts)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── tree_read.rs  # module file: `mod` lines only
├── tree_read/  # a concept, value or collection directory
│   ├── interface.rs  # TreeRead
│   ├── service.rs  # impl TreeRead for FileTree
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, ElementForm,
│   │                             # ElementOrigin, EmbeddedMapping, EmbeddedRoot, EmbeddedSource, EmbeddedSpan, EmbeddedText,
│   │                             # Expanded, ExpansionId, Extent, FieldCode, Flags, Implied, KindBits, KindSet, NodeColumn,
│   │                             # PropertyId, PropertyText, SyntaxAcceptance, TokenText, TreeImpact
│   ├── constants.rs  # IMPLIED, KIND_LIMIT, NO_FIELD, TOKEN
│   ├── file_tree.rs  # module file: `mod` lines only
│   ├── file_tree/{value.rs, value_test.rs}  # FileTree: Default, writer, structured_writer, kind_codes
│   ├── kinds_present.rs  # module file: `mod` lines only
│   └── kinds_present/{value.rs, value_test.rs}  # KindsPresent
├── locate.rs  # module file: `mod` lines only
├── locate/  # a concept, value or collection directory
│   ├── interface.rs  # Locate
│   ├── service.rs  # impl Locate for LocateService
│   ├── service_test.rs  # the service's tests, beside it
│   └── types.rs  # Line, LineColumn, Place, PlaceBytes
├── tree_write.rs  # module file: `mod` lines only
└── tree_write/  # a concept, value or collection directory
    ├── interface.rs  # TreeWrite
    ├── service.rs  # impl TreeWrite for FileTreeWriter<'_>
    ├── service_test.rs  # the service's tests, beside it
    ├── fixtures.rs  # a recording TreeWrite for a walk's test
    ├── file_tree_writer.rs  # module file: `mod` lines only
    └── file_tree_writer/{value.rs, value_test.rs}  # FileTreeWriter: finished, classify_written_fields
```

```rust
/// Reading one file's syntax tree by position; generic everywhere, so per-node reads inline.
pub trait TreeRead {
    /// Whether the parser accepted the file's syntax.
    fn acceptance_of(&self) -> SyntaxAcceptance;
    /// How many nodes the tree has.
    fn node_count(&self) -> Count;
    /// How many elements (nodes and tokens) the tree has.
    fn element_count(&self) -> Count;
    /// The position after the file's last own element.
    fn own_end(&self) -> Position;
    /// How many syntax errors the parser recorded.
    fn syntax_error_count(&self) -> Count;
    /// The set of kinds in the file, so the screen can skip rules quickly.
    fn kinds_present(&self) -> &KindsPresent;
    /// An element's kind.
    fn kind_of(&self, at: Position) -> KindBits;
    /// The field an element fills in its parent.
    fn field_of(&self, at: Position) -> FieldCode;
    /// Whether an element is a node or a token, and its form.
    fn form_of(&self, at: Position) -> ElementForm;
    /// Whether an element is implied (not written in the source).
    fn implied_of(&self, at: Position) -> Implied;
    /// An element's parent.
    fn parent_of(&self, at: Position) -> Position;
    /// The position after an element's last descendant.
    fn subtree_end_of(&self, at: Position) -> Position;
    /// The bytes an element covers.
    fn span_of(&self, at: Position) -> ByteSpan;
    /// An element's children, in order.
    fn children_of(&self, at: Position) -> &[Position];
    /// Every element of a kind, for indexed reads.
    fn ids_of_kind(&self, kind: KindBits) -> &[Position];
    /// Every element in a field, for indexed reads.
    fn ids_of_field(&self, field: FieldCode) -> &[Position];
    /// The elements that start at a byte offset.
    fn starting_at(&self, offset: Offset) -> &[Position];
    /// The elements that end at a byte offset.
    fn ending_at(&self, offset: Offset) -> &[Position];
    /// A token's decoded text, or a named case when it has none.
    fn decoded_of(&self, at: Position) -> TokenText<'_>;
    /// A recorded property's text of an element.
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_>;
    /// An element's position among its parent's children.
    fn ordinal_of(&self, at: Position) -> ChildOrdinal;               // 23 reads
    /// The parser's diagnostics, in order.
    fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_;
    /// The embedded segments (one language inside another) the file holds.
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_;
}
/// The one-pass writer a language's walk fills the tree with; generic, so every call is static.
pub trait TreeWrite {
    /// Opens a node at an offset.
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    /// Opens a node the source implies but does not write.
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);
    /// Opens a node with no place in the source.
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode);
    /// Closes the open node at an offset.
    fn leave_node(&mut self, end: Offset);
    /// Records a token.
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    /// Records a token with its decoded text.
    fn decoded_token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset, text: NameText<'_>);
    /// Records a property of the open node.
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>);
    /// Records a formatted property of the open node, without an intermediate string.
    fn node_property_fmt(&mut self, property: PropertyId, text: std::fmt::Arguments<'_>) -> std::fmt::Result;
    /// Records a diagnostic over a span.
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>);
    /// Records a diagnostic with its code, phase and impact.
    fn diagnose_with_metadata(&mut self, start: Offset, end: Offset, message: NameText<'_>, metadata: DiagnosticMetadata);
    /// Starts an embedded segment under a host element.
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot;
    /// Records whether the parser accepted the file.
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance);
}
```

**Why `TreeRead`.** Callers: operators' kernels through `PlanInputs::Tree` (parent, children, kind, span, ids of a
kind), execute (acceptance, implied, own end, starting/ending at), screen (kinds present, embedded segments), the
languages' fillers (diagnostics, error count, decoded text, properties). Crossed per set for every slice answer; the
per-element reads inline, because `PlanInputs::Tree` is an associated type, never `dyn`. Fixture: the real `FileTree`,
written by a few `TreeWrite` calls (pure, no fake needed). Second backend: a tree read in place from the bytes a run
kept (no re-walk on a warm run) beside today's columns. `TokenText` and `PropertyText` replace `Option`; positions are
`Position`/`Offset`. **Why `TreeWrite`.** Callers: the nine languages' walks, one pass per file. Crossed once per node,
token or diagnostic, statically (a walk is generic over its writer). Fixture: a recorder that pushes each call into a
list (`tree_write/fixtures.rs`, a dozen lines) so a walk's test asserts the calls, not the columns. Second backend: a
writer that keeps only the kinds present, for a screen that needs nothing else. Only newtypes cross.

Changes from build 139: none to the trait lines; `FileTree`'s and `FileTreeWriter`'s inherent-only calls stay inherent,
now in their `value.rs` (V84); the trait-method lines on both are the impls in `service.rs` (V61).

### 6.3 domain/symbols (two concepts)

The tree is PATTERN.md section 3's example.

```rust
/// Reading the run's dictionary: a text's number, or a number's text.
pub trait Lookup {
    /// How many texts the dictionary holds.
    fn count(&self) -> TextCount;
    /// A text's number when present, as a named case, never `Option`.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// The text a number stands for.
    fn text(&self, id: TextId) -> TextBytes<'_>;
}
/// Gives a text its run-wide number, adding it when new, so every crate compares texts by number.
pub trait Intern: Lookup {
    /// Returns the text's number, adding the text when it is new.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// Adds a text before the run starts, so the frozen base holds the words every worker needs.
    fn reserve(&mut self, text: TextBytes<'_>) -> TextId;
}
// values, unchanged: FrozenDictionary { layer, same } (lookup/frozen_dictionary/), Dictionary { base, clear, freeze } (intern/dictionary/)
```

**Why `Lookup`.** Callers: screen (find a literal), operators' kernels (a cell's text, find), lint (the findings' texts
from the frozen answer dictionary), the languages (text). Crossed per probe, statically (`&impl Lookup`). Fixture:
`FrozenDictionary::default().layer()` and two interns. Second backend, the owner's example: frozen (`FrozenDictionary`,
shared read-only by every worker) or layered (`Dictionary`, a worker's additions over a frozen base); both implement it
now. `TextLookup` replaces `Option`. **Why `Intern`.** Callers: operators' `Prepare` (literals bound once at load, rows
21 and 22), the languages' fillers (names, row 39), execute (`reserve`, the link words), programs' load. Crossed once
per new text. Fixture: as above. Second backend: a per-file arena that forgets its additions per file (the language's
`FileWords` form) beside the worker's layer.

Changes from build 139: `InternUseCase` -> `Intern`, `DictionaryUseCase` -> `Lookup` (the read trait cannot take the
value's name `Dictionary`); the three `impl` lines follow (V22, V28, V39, V40, V53, V54); the values keep their methods
(V83).

### 6.4 domain/relations (four concepts and one contract)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── catalog.rs  # module file: `mod` lines only
├── catalog/  # a concept, value or collection directory
│   ├── interface.rs  # Catalog
│   ├── service.rs  # CatalogService, impl Catalog; each_relation!, baseline_relations!, kept_relations!,
│   │                             # optional_relations!, relation_names!, relation_row! (catalog-lists-every-item's catalog)
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # Relation, Column, Class, ColumnKeyness, ColumnLookup, FactForm, FilledKey, KindColumn, NodeExtent,
│   │                             # OptionalCapability, Provenance, RelationDeclaring, RelationLookup, RelationNotes, RelationPromise,
│   │                             # RelationSize, RowScope, Expansions, TreeCoverage, TreeColumn<C>, Folder, Holds, NameRef, HostKind,
│   │                             # HostColumnName, HostRelationName, HostedColumn, HostedRelation, KindVocabularies, KindVocabulary,
│   │                             # KindWord, FieldWord, FixedName, LanguageName, RelationName
│   ├── constants.rs  # BOOLEAN .. UNPARSED (the 20 words)
│   ├── collections.rs  # module file of the concept's collections
│   ├── collections/relations.rs  # one `mod` per item (catalog-lists-every-item's collection)
│   └── collections/relations/  # one item directory per relation (the 80 generated families)
│       ├── interface.rs  # RelationsItem (sealed)
│       ├── syntax_child.rs  # .. 80 item module files
│       └── syntax_child/{item.rs, item_test.rs, constants.rs}  # .. 80 item directories
├── description.rs  # module file: `mod` lines only
├── description/{interface.rs, service.rs, service_test.rs}  # Description
├── terms.rs  # module file: `mod` lines only
├── terms/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}  # Terms (handle Term); types Symbol, AbsenceCause,
│                                 # DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, Optionality, ParameterKind,
│                                 # SymbolMeaning, ValueKind, Vocabulary, WordBlock, Wordness, ReasonName, UnknownName,
│                                 # UnknownReason, DeclaredTerm; constant NO_SYMBOL
├── cells.rs  # module file: `mod` lines only
├── cells/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}  # Cells; types Value, Flag, Locatedness, FileId,
│                                 # Integer, NodeId, Origin, Name, NamePlace, PlaceNumber, TextHash, WorkerNumber; constants
│                                 # NO_FILE, NO_SPAN, DIAGNOSTIC_BASE, CROSS_FILE, CROSS_PLACE
├── row_writer.rs  # module file: `mod` lines only
└── row_writer/{interface.rs, types.rs, constants.rs, fixtures.rs, fixtures/contract.rs}  # contract: RowWriter (handle Rows<Row>);
                                  # types Missing, ReportText, RowKind; constant UNLOCATED; implemented by outbound/language's fillers
```

```rust
/// What a query and a plan read of the catalog: names, columns, kinds, keys and row forms.
pub trait Catalog {                                   // what a query and a plan read: names, shape, keys, form, scope
    /// Every relation Ryo owns.
    fn all(&self) -> &'static [Relation];
    /// Finds a relation by its written name.
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup;
    /// Finds a column of a relation by its written name.
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup;
    /// A relation's written name.
    fn name(&self, relation: Relation) -> NameRef<'static>;
    /// A column's written name.
    fn column_name(&self, column: Column) -> NameRef<'static>;
    /// A relation's columns.
    fn columns(&self, relation: Relation) -> &'static [Column];
    /// What each of a relation's columns holds.
    fn kinds(&self, relation: Relation) -> &'static [CellKind];
    /// What one column holds.
    fn kind(&self, column: Column) -> CellKind;
    /// A relation's key columns.
    fn key_columns(&self, relation: Relation) -> &'static [Column];
    /// Whether a column is a key.
    fn is_key(&self, column: Column) -> ColumnKeyness;
    /// The column that holds a relation's node kinds, if it has one, as a named case.
    fn kind_column(&self, relation: Relation) -> KindColumn;
    /// The relation a column belongs to.
    fn relation_of(&self, column: Column) -> Relation;
    /// How a relation's rows come about (filled by a language, derived, hosted).
    fn fact_form(&self, relation: Relation) -> FactForm;
    /// Whether a relation's rows are per file or cross the project.
    fn scope_of(&self, relation: Relation) -> RowScope;
    /// A relation's number in the catalog.
    fn number_of(&self, relation: Relation) -> Count;
    /// The node extent a relation covers once expansions apply.
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent;
    /// Whether a relation covers its file's own tree under the expansions.
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage;
    /// The cell kind a host's declared column kind maps to.
    fn host_cell_kind(&self, kind: HostKind) -> CellKind;
}
/// What is said of a relation: its words, origin and promise.
pub trait Description {                               // what is said of a relation: its words, origin and promise
    /// The folder a relation is listed under.
    fn folder_of(&self, relation: Relation) -> Folder;
    /// A relation's class.
    fn class_of(&self, relation: Relation) -> Class;
    /// Where a relation's facts come from.
    fn provenance_of(&self, relation: Relation) -> Provenance;
    /// What a relation promises about its rows.
    fn promise_of(&self, relation: Relation) -> RelationPromise;
    /// The relation an optional capability provides.
    fn capability_relation(&self, capability: OptionalCapability) -> Relation;
    /// Whether a relation needs notes carried from other files.
    fn needs_notes(&self, relation: Relation) -> RelationNotes;
    /// Whether a relation declares names.
    fn is_declaring(&self, relation: Relation) -> RelationDeclaring;
    /// The closed word set a column's values come from.
    fn vocabulary_of(&self, column: Column) -> Vocabulary;
    /// A cell kind's written name.
    fn kind_name(&self, kind: CellKind) -> NameRef<'static>;
}
/// A word of a closed word set; the sets implement it.
pub trait Term: Copy { .. }                           // handle, unchanged: the closed word sets implement it
/// The closed word sets and their symbols, shared by languages, operators and lint.
pub trait Terms {
    /// A term's symbol number.
    fn term_symbol<T: Term>(&self, term: T) -> Symbol;
    /// What a symbol means, as a named case, never two `Option` calls.
    fn symbol_meaning(&self, symbol: Symbol) -> SymbolMeaning;
    /// Whether a symbol is a term.
    fn is_term(&self, symbol: Symbol) -> Wordness;
    /// Every declared term.
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm>;
    /// The words of a word block.
    fn words_of(&self, block: WordBlock) -> Vec<NameText<'static>>;
    /// The block that owns a word.
    fn owner_of(&self, block: WordBlock) -> NameText<'static>;
    /// The written name of an absence cause.
    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static>;
    /// The symbol written for an unknown name, by reason.
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol;
}
/// Encoding typed values into cell words and back, and the ids built from them.
pub trait Cells {
    /// Encodes a typed value as a cell word.
    fn to_bits(&self, value: Value) -> CellWord;
    /// Decodes a cell word of a kind into a typed value.
    fn from_bits(&self, kind: CellKind, word: CellWord) -> Value;
    /// The run-wide id of a node in a file.
    fn node_id(&self, file: FileId, at: Position) -> NodeId;
    /// The file a node id belongs to.
    fn node_file(&self, node: NodeId) -> FileId;
    /// A node id's position in its file.
    fn node_position(&self, node: NodeId) -> Position;
    /// The run-wide id of a diagnostic in a file.
    fn diagnostic_id(&self, file: FileId, ordinal: ChildOrdinal) -> NodeId;
    /// Where a span sits, as a named case.
    fn location(&self, span: ByteSpan) -> Locatedness;
}
/// The sink a filler writes a relation's rows through.
pub trait Rows<Row> {                                 // handle, unchanged
    /// Writes one row.
    fn write(&mut self, row: Row);
    /// Reports that the rows are partial, with what is missing.
    fn partial(&mut self, report: ReportText<'_>, missing: Missing);
    /// Reports partial rows for one file.
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing);
}
// pub trait RowWriter: Rows<..Row> for every row type of the catalog {}   (expanded by each_relation!, unchanged)
// pub trait RelationsItem: sealed::Sealed + 'static { .. }                 (collection item, unchanged)
```

**Why `Catalog`.** Callers: ryoql (names to variants, columns, kinds), plan (form, scope, keys, extent, coverage, host
kinds), programs (number, form), validate. Crossed once per relation per load, or per file per bound relation; each
method is a `match` on a unit `CatalogService` and inlines (no allocation, as adv P1 made it). Fixture: a two-relation
catalog of eighteen one-line arms for plan's and ryoql's tests, so they no longer need the 80. Second backend: a catalog
that adds the relations a request hosts (`HostedRelation`) to the compiled 80. Lookups answer named cases, never
`Option`. **Why `Description`.** Callers: language and programs (promise, capability, notes, declaring); the folder,
class, vocabulary and provenance calls have no caller and stay, flagged (domain/relations decision 7). Crossed per
request or per language at link. Fixture: the real service (static words). Second backend: a localised description, same
facts, other words. Named answers only. **Why `Terms`.** Callers: the languages (term symbols, unknown symbols),
operators and lint (a symbol cell's meaning). Crossed per symbol written or read, inlined. Fixture: the real service.
Second backend: a term set a language extends with its own closed words above the shared blocks. `SymbolMeaning`
replaces two `Option` calls. **Why `Cells`.** Callers: the languages and operators' kernels (to and from words, node
ids), execute (locations). Per cell, but a unit service's `match`/shift inlines (PATTERN.md section 5, test 2). Fixture:
the real service. Second backend: a node id with a wider position half for files over 4 Gi elements, beside today's
32/32 split. Newtypes only. **Why the `RowWriter` contract.** Callers: every language's filler writes typed rows;
outbound/language implements it over `TableFill`. Crossed once per row, statically (a filler is generic over `W:
RowWriter`). Fixture: a sink that keeps the rows in a list, with `fixtures/contract.rs` the cases every writer runs.
Second backend: the store's column writer, or the list sink. `Missing` and `ReportText`, no bare text.

Changes from build 139: the 43 free functions become the methods above, same names and argument order with `&self`
first; `CatalogService`, `DescriptionService`, `TermsService`, `CellsService` are added (unit structs, `Clone + Copy +
Default`). Five of them are `const fn` today (`capability_relation`, `number_of`, `provenance_of`, `owner_of`,
`unknown_symbol`): a trait method cannot be `const`, so their const forms stay private in `service.rs`, and each
constant a caller builds from them becomes a named constant in the owning concept's `constants.rs` (each caller names
it). Macros and the 80 generated families are unchanged.

### 6.5 domain/operators (four concepts)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── prepare.rs  # module file: `mod` lines only
├── prepare/  # a concept, value or collection directory
│   ├── interface.rs  # Prepare
│   ├── service.rs  # PrepareService, impl Prepare (calls each item's shape, needs, gate, summary, prepare once per node)
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # PlanInput, StepScope, TreeForm, LogicalNode, PlanInputList, TreeInput, BoundObservationPlace,
│   │                             # FrontierPlace, HostedNumber, InputNumber, ObservationBindingId, PlanNodeId, RelationInput,
│   │                             # RuleOrdinal, StepNumber, Demand, ColumnSet, InputDemand, RuleFault, Gate, RowFailure,
│   │                             # ColumnOrigin, StepTest, StepSummary, SubjectScope, InputSet, NodeTotal
│   ├── logical_program.rs  # module file: `mod` lines only
│   ├── logical_program/{value.rs, value_test.rs}  # LogicalProgram: new, node, input, emit, hold, nodes
│   ├── prepared_program.rs  # module file: `mod` lines only
│   └── prepared_program/{value.rs, value_test.rs}  # PreparedProgram: call, inputs, gate, shape, summary, demands, ..
├── run.rs  # module file: `mod` lines only
├── run/  # a concept, value or collection directory
│   ├── interface.rs  # Run; handles PlanInputs, Resources
│   ├── service.rs  # RunService, impl Run (the one match over OperatorCall, generated from the collection)
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # NodeRows, RunPhase, AdmittedSubjects, RunCounts, StepCount, FactRows, HeldRows, WithheldInput,
│   │                             # RenderOutcome, RenderOutcomes, RenderContext, RenderRequest, RenderRequests, OpenFileBytes
│   ├── fixtures.rs  # a PlanInputs and a Resources over fixture rows (the kernels' item tests use them)
│   ├── file_buffers.rs  # module file: `mod` lines only
│   └── file_buffers/{value.rs, value_test.rs}  # FileBuffers<S>: new, rows, counts, ended, store, into_store
├── operator_catalog.rs  # module file: `mod` lines only
├── operator_catalog/  # a concept, value or collection directory
│   ├── interface.rs  # OperatorCatalog
│   ├── service.rs  # OperatorCatalogService, impl OperatorCatalog
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # OperatorCall, the 34 `*Arguments`, OperatorName, OperatorLookup, OperatorWord, ParameterName,
│   │                             # OperatorFault, RenderRefusal
│   ├── shared_rows.rs  # module file: `mod` lines only
│   ├── shared_rows/{value.rs, value_test.rs}  # SharedRows: arguments
│   ├── collections.rs  # module file of the concept's collections
│   ├── collections/operators.rs  # module file of the operator collection
│   └── collections/operators/  # one item directory per operator kernel
│       ├── interface.rs  # OperatorsItem (crate-private; sheet 5c's shape)
│       ├── select.rs  # .. 34 item module files
│       └── select/{item.rs, item_test.rs, constants.rs}  # .. 34 item directories (operator-meaning-once, item-fixtures)
└── compare.rs  # module file: `mod` lines only
    # compare/
    ├── interface.rs  # Compare
    ├── service.rs  # CompareService, impl Compare
    ├── service_test.rs  # the service's tests, beside it
    ├── types.rs  # Comparator, Expression, ExpressionPair, Function, FunctionCall, ColumnReference, LiteralText,
    │                             # RowComparison, PlanConstant, PlanNumber, PredicateOutcome
    ├── bound_comparison.rs  # module file: `mod` lines only
    ├── bound_comparison/{value.rs, value_test.rs}  # BoundComparison: holds
    ├── collections.rs  # module file of the concept's collections
    ├── collections/functions.rs  # module file of the function collection
    └── collections/functions/{interface.rs, lower.rs, lower/{item.rs, item_test.rs}, ..}  # FunctionsItem, 14 items
```

```rust
/// Turns a rule's logical program into a prepared plan, once per load.
pub trait Prepare: Sync {
    /// Prepares a program, interning its words into the lent dictionary.
    fn prepare(&self, program: &LogicalProgram<'_>, words: &mut impl Intern) -> Result<PreparedProgram, OperatorFault>;
}
/// Runs a prepared plan's steps on one file.
pub trait Run: Sync {
    /// Runs one plan node over the file's buffers, inputs and resources.
    fn run<S: Tables>(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs, resources: &mut impl Resources) -> Result<(), OperatorFault>;
}
// Handles of `Run` (bounds of its method), implemented by application/execute for a file and application/project
// after the last file; members exactly as listed today:
/// What a run reads besides its own steps: facts, held rows, the tree; execute and project implement it.
pub trait PlanInputs {
    /// A `Copy` reader of a lent table.
    type Input<'a>: TableRead + Copy where Self: 'a;
    /// The file's tree, bound to `TreeRead`.
    type Tree: TreeRead;
    /// A relation's fact rows for the file.
    fn facts(&self, relation: RelationInput) -> FactRows<Self::Input<'_>>;
    /// Fills a relation on first use, interning into the lent dictionary.
    fn fill(&mut self, relation: RelationInput, demand: &Demand, dictionary: &mut Dictionary);
    /// Rows held from other files at a frontier.
    fn frontier(&self, place: FrontierPlace) -> HeldRows<Self::Input<'_>>;
    /// A host's rows by number.
    fn hosted(&self, number: HostedNumber) -> HeldRows<Self::Input<'_>>;
    /// Bound observation rows.
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<Self::Input<'_>>;
    /// The file's tree.
    fn tree(&self) -> &Self::Tree;
    /// Which phase the run is in (per file or cross-file).
    fn phase(&self) -> RunPhase<'_>;
}
/// What a run may reach outside its tables: paths, the source, rendering, the dictionary.
pub trait Resources {
    /// A file's path text.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// The open file's bytes.
    fn source(&self) -> OpenFileBytes<'_>;
    /// Renders requested texts, or refuses with a fault.
    fn render(&mut self, requests: RenderRequests<'_>) -> Result<RenderOutcomes, OperatorFault>;
    /// The worker's dictionary, lent for the call.
    fn symbols(&mut self) -> &mut Dictionary;
}
/// What every operator means: names, words and output shapes.
pub trait OperatorCatalog {
    /// Every operator's name.
    fn operators(&self) -> &'static [OperatorName];
    /// The output shape of an operator call over its input shapes.
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// The operator a call names.
    fn name(&self, call: &OperatorCall) -> OperatorName;
    /// An operator's written word.
    fn word(&self, name: OperatorName) -> OperatorWord<'static>;
    /// Finds an operator by its word, as a named case.
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup;
}
/// Binds a comparison function to a literal once, at load.
pub trait Compare {
    /// Binds a comparison to its literal, or refuses with a fault.
    fn bind(&self, function: Function, literal: TextBytes<'_>) -> Result<BoundComparison, OperatorFault>;
}
```

**Why `Prepare`.** Caller: programs' load, once per load over the whole logical program (rows 21, 22, 25, 30, 32, 41,
42, 43 are all bound here). Fixture: a two-node `LogicalProgram` built with `node` and `emit`, and a real `Dictionary`.
Second backend: a preparation that binds no literal caches, for the reference run below, giving the same
`PreparedProgram`. No `Option`: a rule's fault is a `RuleFault`, not a missing node. **Why `Run`.** Callers: execute
(once per emitted node per file), project (after the last file). Crossed once per node per file; store, inputs and
resources are generics, so the kernels make no indirect call (a `dyn` reader: +0.7% dagster). Fixture:
`run/fixtures.rs`'s `PlanInputs` over fixture rows, about twenty lines. Second backend: a row-at-a-time reference
interpreter over the same `PreparedProgram`, an oracle for the kernels. `NodeRows` and `RunPhase` replace `Option` and
`bool`. **Why `OperatorCatalog`.** Callers: ryoql's syntax (`find`, `word` while reading), plan's typing (`shape`,
`name`), the SDK and Tastemaker (`operators`). Crossed once per operator use at load or per request. Fixture: the real
service (static tables). Second backend: a catalog with an operator collection behind an additive feature.
`OperatorLookup` replaces `Option`. **Why `Compare`.** Caller: plan's kind check, once per distinct comparison and kind
word per load. Fixture: a Compare that answers equality only, three lines. Second backend: a literal-and-glob matcher
without a regex engine, for a build that leaves `regex` out. `PredicateOutcome` replaces `bool`.

Changes from build 139: the four traits and four structs renamed (section 0; V18, V34, V35); `OperatorCall::name`,
`OperatorName::word`, `OperatorName::find` become `OperatorCatalog` methods (V80); `&mut impl InternUseCase` -> `&mut
impl Intern` (V29); `S: TablePort` -> `S: Tables`; `PlanInputs`, `Resources` stay handed-in traits, named as handles of
`Run` (V62); `BoundComparison`, `FileBuffers`, `LogicalProgram`, `PreparedProgram`, `SharedRows` keep their methods in
`value.rs` (V80).

### 6.6 domain/ryoql (three concepts; design-ryoql-lowering.md applied)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── syntax.rs  # module file: `mod` lines only
├── syntax/  # a concept, value or collection directory
│   ├── interface.rs  # Syntax
│   ├── service.rs  # SyntaxService<O: OperatorCatalog> (the winnow parsers: grammar-lists-every-parser's `parsers`; operator words through O)
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # WrittenProgram, FragmentProgram, ParsedQueryBundle, QuerySpan, ByteOffset, QueryText, QueryView, QueryOrigin, QuerySource,
│   │                             # CatalogContent, CatalogIdentity, ParameterDeclaration, DeclaredType, ParameterType
│   ├── errors.rs  # SyntaxError
│   ├── ryo_ql_query.rs  # module file: `mod` lines only
│   ├── ryo_ql_query/{value.rs, value_test.rs, errors.rs}  # RyoQlQuery: TryFrom<QueryText>, Display, modules, with_modules;
│   │                                                         # QueryBundleError
│   ├── query_module_catalog.rs  # module file: `mod` lines only
│   ├── query_module_catalog/{value.rs, value_test.rs}  # QueryModuleCatalog: try_new, content, identity, sources, Eq
│   ├── query_module_source.rs  # module file: `mod` lines only
│   ├── query_module_source/{value.rs, value_test.rs}  # QueryModuleSource: try_new
│   ├── query_source_id.rs  # module file: `mod` lines only
│   └── query_source_id/{value.rs, value_test.rs}  # QuerySourceId: text
├── parse.rs  # module file: `mod` lines only
├── parse/  # a concept, value or collection directory
│   ├── interface.rs  # Parse
│   ├── service.rs  # ParseService<S: Syntax>
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # RuleProgram, RuleText, UnreadFragment, UnreadQuery, FragmentText
│   ├── parsed_modules.rs  # module file: `mod` lines only
│   ├── parsed_modules/{value.rs, value_test.rs}  # ParsedModules: fragments
│   ├── shared_program.rs  # module file: `mod` lines only
│   └── shared_program/{value.rs, value_test.rs}  # SharedProgram: program
├── check.rs  # module file: `mod` lines only
└── check/  # a concept, value or collection directory
│   ├── interface.rs  # Check
│   ├── service.rs  # CheckService<S: Syntax, C: ryo_relations::Catalog>: syntax, names, links, declarations,
│   │                             # parameter types (the front checks)
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # QueryRequest, CheckedQuery, Attribution, BoundObservationInput, ObservationBindingName,
│   │                             # ObservationColumn, ObservationName, PlanParameter, RefusedKind, RefusalMessage, RefusedQuery
│   │                             # (+ From<CheckError>)
    └── errors.rs  # CheckError
```

```rust
/// Reading RyoQL text into written programs; errors carry their place in the text.
pub trait Syntax: Send + Sync {
    /// Reads one text.
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;
    /// Reads a query and its modules.
    fn read_bundle(&self, query: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError>;
    /// Reads one module fragment.
    fn read_fragment(&self, id: &QuerySourceId, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError>;
    /// Reads a query's root text.
    fn read_root(&self, query: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError>;
}
/// Parses a load's rules and module catalogs once.
pub trait Parse: Send + Sync {
    /// Parses a module catalog once per catalog.
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;
    /// Parses a load's rules once.
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;
}
/// Checks a query's names, links, declarations and parameter types.
pub trait Check: Send + Sync {
    /// Checks one query, or refuses with a readable error.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;
    /// Where a word of a checked query came from.
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;
}
```

**Why `Syntax`.** Callers: `ParseService` and `CheckService` (and through them programs, validate, the SDK). Crossed
once per text (rule, fragment, query), never per token. Fixture: a Syntax answering one canned `WrittenProgram`, so
Check's tests need no grammar. Second backend: a hand-written recursive-descent parser (or an editor's incremental
grammar) beside winnow, same `WrittenProgram`. Errors carry `QuerySpan`, no bare offsets. **Why `Parse`.** Caller:
programs' load (`modules` once per catalog per round, `rules` once per load, row 8). Fixture: rules answered from a map.
Second backend: a parse that reuses a session's already parsed modules (`QueryRequest.modules`, ryoql decision 4).
`RuleProgram::Unread` and `RuleText::Missing` replace `Option`. `Send + Sync` is stated here, so programs' service needs
no extra bound (programs sheet 5a [ADV]). **Why `Check`.** Callers: inbound/validate, the SDK's `query run`. Crossed
once per query. Fixture: a Check answering a fixed `CheckedQuery` or `CheckError` for validate's tests. Second backend:
an incremental checker that re-checks one changed statement (an editor), same answers. `Attribution` replaces
`Option<QueryOrigin>`.

Changes from build 139: the renames of section 0 (V21, V37, V38, V67); `CatalogPort` and its adapter, `Relations`,
`CatalogError` and `CheckError::Catalog` are removed (a domain crate has no port; the adapter only ever answered
relations' `all()`, sheet 5c; `C: ryo_relations::Catalog` takes its place). The values keep their checked construction
in `value.rs` (V74, V82): a value owns its checked construction, and concept 0.2.0 places `validation-at-edges` on the
concept's own files only (`*.rs`), never on a value's `value.rs`, as 0.1.3 never reached `types/{value}/value.rs`. From
design-ryoql-lowering.md section 2, verbatim: `CheckedQuery` drops `outcome` and gains `source: QuerySourceId` and
`hosted: Vec<HostedRelation>`; `DeclaredType::{Known(ParameterType), Unknown(TypeName)}` is new (`check` refuses
`Unknown` at the declaration, row 26); `ParameterDeclaration.kind: DeclaredType`; `Checked` and its two variants are
removed, with the 18 older-lowering modules (section 4 of that page). ryoql owns the syntax, the parse and the front
checks (names, links, declarations, parameter types); the typed checks are plan's (its decision B).

### 6.7 domain/plan (one public concept, five crate-private ones; design-ryoql-lowering.md applied)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── lower.rs  # module file: `mod` lines only
├── lower/  # a concept, value or collection directory
│   ├── interface.rs  # Lower
│   ├── service.rs  # LowerService<E: LowerEnv> (compare, catalog, operators, passes, partition, instruments): expansion, typing, passes, kind check,
│   │                             # partition, in that order
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs  # LowerRequest, PackPrograms, PackRule, RuleContext, ContextObservation, ContextTable, ContextCell,
│   │                             # DeclaredShape, ObservationProducer, RuleRole, Plan, PlannedRule, UnplannedRule, RuleEmit,
│   │                             # PlanEmit, EmitSubject, JudgedQuery, UnknownKind, WrittenText, PlanLoweringError
│   ├── errors.rs  # PlanError
│   ├── rule_id.rs  # module file: `mod` lines only
│   └── rule_id/{value.rs, value_test.rs, errors.rs}  # RuleId: TryFrom<WrittenText>, Display; RuleIdSchemaError
├── expansion.rs  # module file: `mod` lines only
├── expansion/{interface.rs, service.rs, service_test.rs, types.rs}  # pub(crate) Expansion
├── typing.rs  # module file: `mod` lines only
├── typing/{interface.rs, service.rs, service_test.rs, types.rs, errors.rs}  # pub(crate) Typing
├── passes.rs  # module file: `mod` lines only
├── passes/{interface.rs, service.rs, service_test.rs}  # pub(crate) Passes
├── kind_check.rs  # module file: `mod` lines only
├── kind_check/{interface.rs, service.rs, service_test.rs}  # pub(crate) KindCheck
├── partition.rs  # module file: `mod` lines only
└── partition/{interface.rs, service.rs, service_test.rs, types.rs}  # pub(crate) Partition; public types RuleCut, Cut, Crossing,
                                  # CrossingRows, CrossingKey, KeyBytes, NodeDemand, RuleSlice, FileSlice
```

```rust
/// Lowers a request's checked programs into one plan of shared steps.
pub trait Lower: Send + Sync {
    /// Lowers one request.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Lends a plan's logical program to a callback, so no copy is made.
    fn logical<R>(&self, plan: &Plan, then: impl FnOnce(&LogicalProgram<'_>) -> R) -> R;
    /// Judges a query's kind words against the linked languages.
    fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError>;
}
// Crate-private, each in its own concept (the tip's plan_lowering modules, by responsibility):
/// Expands written programs into numbered, shared steps.
pub(crate) trait Expansion {    // written programs to numbered, hash-consed steps; the arguments read once (given, operators,
                                // filters) with their faults; the SourceFrame each fragment instance pushes (lowering page 2)
    /// Expands every pack's programs; a refused rule is recorded in the steps.
    fn expand(&self, packs: &[PackPrograms], hosted: &[HostedRelation], declared: &[DeclaredShape]) -> Steps;   // a refused rule is recorded in Steps
}
/// Types each step's columns.
pub(crate) trait Typing {       // lowering page section 2, renamed per error-name
    /// Types one written step from its inputs.
    fn typed(&self, written: WrittenStep<'_>, inputs: &[&StepColumns], frame: &SourceFrame) -> Result<StepColumns, TypingError>;
    /// Checks a contract side against the step's columns.
    fn contracted(&self, side: ContractSide<'_>, columns: &StepColumns) -> Result<(), TypingError>;
    /// Checks an emit against the step's columns.
    fn emitted(&self, emit: &WrittenEmit, columns: &StepColumns) -> Result<(), TypingError>;
}
/// The pushdown and axis marks, one pass each over the steps.
pub(crate) trait Passes {       // the pushdown (row 16) and the axis marks, one pass each over the numbered steps
    /// Marks the steps in place.
    fn mark(&self, steps: &mut Steps);
}
/// Finds a rule's first kind word no linked language names.
pub(crate) trait KindCheck {    // a rule's first kind word no linked language names; each (comparison, word) decided once
    /// The verdict on a rule's kind words.
    fn unknown(&self, steps: &Steps, rule: RuleOrdinal, kinds: &KindVocabularies) -> KindVerdict;
}
/// Cuts each rule's steps into its per-file and cross-file parts.
pub(crate) trait Partition {    // each rule's cut and slice, one pass over the closed readers (rows 1, 7)
    /// The cut and slice of one rule.
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule;   // { cut: RuleCut, slice: RuleSlice }
}
```

**Why `Lower`.** Callers: programs (`lower` once per load over every pack, `logical` once), inbound/validate and the
SDK's `query run` (`judge` once per query). Crossed per load or per query. Fixture: a Lower whose `lower` answers a
fixed `Plan` for programs' tests, or the real service over the fixture catalog of section 4. Second backend: a lowering
that keeps each rule's plan apart (no step sharing), as an oracle that shared steps change no finding (row 20). Named
enums (`RuleEmit`, `RuleCut`, `RuleSlice`, `CrossingRows`) replace every `Option`. **Why the private five.** Each is one
responsibility of the one lowering, crossed once per load per rule or per step; each gets its fixture in
`service_test.rs` from a hand-built `Steps`. `Steps`, `StepColumns`, `KindVerdict`, `PartitionedRule` are crate-private
types in their concept's `types.rs`; `Steps` is the numbered, hash-consed step space with each step's `StepColumns`
stored beside it, so a shared step is typed once.

From design-ryoql-lowering.md, applied: `judge` answers `JudgedQuery { steps: StepCount, headings: Vec<ColumnName> }`;
`PlanError::Refused(ryo_ryoql::CheckError)` is new (always `Located { origin, error: Type | Invalid }`); `PackRule`
gains `source: QuerySourceId`; typing runs on the lint path too, so start-up stays at build 139 or better beyond its
noise floor (gate-outcome.md) or the fix is in typing's cost, never a second path. Three corrections to that page,
forced by rules: its `TypedFault` and `ArgumentFault` in one `errors.rs` become one `TypingError` (error-name), with
`ArgumentFault` (25 reasons, texts verbatim) a payload type in `typing/types.rs`; `TypingService<'c, S: CatalogUseCase>`
becomes `TypingService<'c, O: OperatorCatalog>`; and its `impl From<(QueryOrigin, TypedFault)> for CheckError` cannot
compile (a foreign trait for a foreign type over a tuple) and names a bare tuple, so it is `impl From<LocatedFault> for
CheckError` with `LocatedFault { origin: QueryOrigin, error: TypingError }` in `typing/types.rs`. Argument reading stays
in plan (`expansion`), not operators (that page's decision C).

Changes from build 139: `LowerUseCase` -> `Lower` (V19, V36: a concept's interface may declare several methods; the
one-method rule is a use case's); `LowerUseCaseImpl<C>` -> `LowerService<E: LowerEnv>`, its collaborators named by the
environment trait `LowerEnv` (form B) (V44: generics are the domain spec's rule, not a finding); `RuleId`'s `TryFrom`
lives in its `value.rs` (V73).

### 6.8 domain/programs (one concept)

```text
src/
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── load.rs  # module file: `mod` lines only
└── load/  # a concept, value or collection directory
    ├── interface.rs  # Load
    ├── service.rs  # LoadService<E: LoadEnv>
    ├── service_test.rs  # the service's tests, beside it
    ├── types.rs  # LoadRequest, PackSource, RuleSource, Parameter, LinkedLanguage, RelationSupply, Supply,
    │                             # DeclaredRelation, LanguageNumber, LoadedRules, RefusedRule, RuleRefusal, BoundCrossing,
    │                             # BoundEmit, BoundKey, CrossingOutput, FilledRead, RuleReads, InputSource, TreeNeed
    ├── programs.rs  # module file: `mod` lines only
    └── programs/{value.rs, value_test.rs}  # Programs: accepted, emit, cut, crossings, reads, reads_unclaimed, input,
                                  # input_unclaimed, plan, symbols (Clone shares, Send + Sync, built only by load)
```

```rust
/// Prepares a lint call's rules once before the first file and freezes them for every worker.
pub trait Load: Send + Sync {
    /// Loads one request's rules.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
```

**Why `Load`.** Callers: inbound/lint (once per lint call, every request in one `LoadRequest`, row 6) and the SDK.
Crossed once per call. Fixture: `LoadService` over the real Parse, Lower and Prepare with one rule's text (pure,
milliseconds), or a three-line wrapper that refuses a named rule to test lint's refusal path. Second backend: a load
that hands back the previous call's `Programs` when the texts and the linked languages are unchanged (a warm re-lint in
watch mode). No `Option`: a refusal is a `RefusedRule`, a missing source an `InputSource::Absent`. **Why `Programs` is a
value, not an interface.** It is the aggregate the load builds and every worker borrows (execute, screen, project, lint
read it per file through borrowed accessors, row 13). A second implementation would be a cached or shipped prepared set,
which the owner rejected ("we aren't precompiling"); callers' tests get the real one from `Load`.

Changes from build 139: `LoadUseCase` -> `Load` (V20); `LoadUseCaseImpl<P, L, O>` -> `LoadService<E: LoadEnv>`, its
collaborators named by `LoadEnv` (form B; V45); `Programs` keeps its methods in `value.rs` (V81).

### 6.9 The Tastemaker violations this page resolves

| Row (`tm-violations.md`) | Crate | Resolution |
|---|---|---|
| V18 | operators | no `*UseCase` left; the root re-exports `Prepare`, `Run`, `OperatorCatalog`, `Compare` (domain interfaces, not use cases) |
| V19 | plan | `LowerUseCase` -> `Lower`, re-exported at the root |
| V20 | programs | `LoadUseCase` -> `Load`, re-exported at the root |
| V21 | ryoql | `Check`, `Parse` (and `Syntax`), re-exported at the root |
| V22 | symbols | `Intern`, `Lookup`, re-exported at the root |
| V27 (rest) | outbound/language | its re-export becomes `pub use ryo_symbols::{Intern, Lookup}` |
| V28 | symbols | domain code imports `Intern`/`Lookup` (no `*UseCase`); the dictionary is two values implementing them |
| V29 | operators | `prepare(.., &mut impl Intern)`; kernels import `ryo_symbols::Intern` |
| V30 | outbound/language | fill items import `ryo_symbols::Intern` (or the language's re-export); no `*UseCase` in their domain |
| V34 | operators | `OperatorCatalog` is a concept interface: several methods are allowed (use-case-methods does not reach a domain crate) |
| V35 | operators | `Compare` likewise; `bind` keeps its name |
| V36 | plan | `Lower` likewise; `lower`, `logical`, `judge` kept |
| V37 | ryoql | `Check` likewise; `check`, `locate` kept |
| V38 | ryoql | `Parse` likewise; `modules`, `rules` kept |
| V39 | symbols | `Intern` likewise; `intern`, `reserve` kept |
| V40 | symbols | `Lookup` likewise; `count`, `find`, `text` kept |
| V44 | plan | `LowerService<E: LowerEnv>`: collaborators as type parameters (through one environment trait) are the domain spec's rule (concept 0.2.0 `service-shape`) |
| V45 | programs | `LoadService<E: LoadEnv>`, same rule |
| V53 | symbols | `impl Intern for Dictionary` and `impl Lookup for Dictionary` in their concepts' `service.rs`: a value implementing its concept's interface is the pattern |
| V54 | symbols | `impl Lookup for FrozenDictionary`, same |
| V55 | table | `TablePort` -> `Tables`, the interface of the contract concept `tables/`: no port, so no adapter is owed in table |
| V60 | table | `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` are handles of `Tables` (associated-type bounds; `Writer` gains `+ TableFill`); kind-suffix 0.2.0 counts an associated-type bound as a handle |
| V61 | tree | `TreeRead`, `TreeWrite`: each the interface of its own concept (`tree_read/`, `tree_write/`), implemented in its `service.rs` |
| V62 | operators | `PlanInputs`, `Resources`: handles of `Run` (its method's bounds), in `run/interface.rs`; execute and project implement them |
| V66 | outbound/store | not an adapter: `ryo_table::Tables` is a domain contract, so the store implements it as a concept of its own domain (`src/domain/tables/` with `value.rs` = `Store` and the handles' values, `service.rs` = `impl ryo_table::Tables for Store`); names kept; the store's phase applies it |
| V67 (rest) | ryoql | no factory: `syntax::winnow()` -> `SyntaxService::new(O)` ; `catalog::language()` removed with `CatalogPort` |
| V73 (rest) | plan | `RuleId`'s `TryFrom<WrittenText>` in `lower/rule_id/value.rs` (with `RuleIdSchemaError` beside it) |
| V74 (rest) | ryoql | `TryFrom<QueryText> for RyoQlQuery`, `QueryModuleSource::try_new`, `RyoQlQuery::with_modules`, `QueryModuleCatalog::try_new` in their `value.rs` |
| V80 | operators | `BoundComparison`, `FileBuffers`, `LogicalProgram`, `PreparedProgram` (PhysicalPlan), `SharedRows`: values; `OperatorCall::name`, `OperatorName::{word, find}`: `OperatorCatalog` methods |
| V81 | programs | `Programs`: a value (`load/programs/value.rs`) |
| V82 | ryoql | `QueryModuleCatalog`, `QueryModuleSource`, `RyoQlQuery` (and `QuerySourceId`, `ParsedModules`, `SharedProgram`): values |
| V83 | symbols | `Dictionary`, `FrozenDictionary`: values |
| V84 | tree | `FileTree`, `FileTreeWriter` (and `KindsPresent`): values |

33 rows, all resolved (5 of them the rest of a row resolved in part elsewhere). Rows that change a crate outside the
eight (V27, V30, V66) are applied on that crate's own sheet.

### 6.10 Counts

Interfaces (public, excluding handles and collection item traits): table 2, tree 3, symbols 2, relations 5 (one a
contract), operators 4, ryoql 3, plan 1 (and 5 crate-private), programs 1: **20**. Handles: 8 (`TableRead`,
`ColumnRead`, `TableWrite`, `TableFill`, `Rows`, `Term`, `PlanInputs`, `Resources`). Item traits: `RelationsItem`
(public), `OperatorsItem`, `FunctionsItem` (crate-private). Values: 19 (`Shape`, `FileTree`, `FileTreeWriter`,
`KindsPresent`, `Dictionary`, `FrozenDictionary`, `LogicalProgram`, `PreparedProgram`, `FileBuffers`, `SharedRows`,
`BoundComparison`, `RyoQlQuery`, `QueryModuleCatalog`, `QueryModuleSource`, `QuerySourceId`, `ParsedModules`,
`SharedProgram`, `RuleId`, `Programs`, and none in relations).

## 7. Behaviour

```gherkin
Feature: domain crates are only concepts

  Scenario: a use case in a domain crate
    Given domain/plan declares "pub trait LowerUseCase"
    When Tastemaker checks the crate
    Then kind-suffix reports the suffix
    And import-directions reports a domain crate naming a use case

  Scenario: a free function in a domain crate
    Given domain/relations exports "pub fn columns(relation: Relation)"
    When Tastemaker checks the crate
    Then concept 0.2.0 reports a public free function outside an interface
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| Per-cell reads inlined | `TableRead::cell`, `ColumnRead::at`, `TreeRead::kind_of` | Generic handles, `Copy` readers (variant C: -0.07% fastapi, -0.29% dagster) |

## 9. Dependency injection and measurement

Each service takes its collaborators and `I: Instruments` through `new` (PATTERN.md sections 7 and 9); each crate's
`api.txt` lists the constructors.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| None. | | | | |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |
