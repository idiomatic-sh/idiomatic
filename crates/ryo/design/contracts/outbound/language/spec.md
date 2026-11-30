# outbound/language: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.16 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.15 | the crate's build | open |

## 1. Purpose

`outbound/language` (package `idiomatic-sh-ryo-language`, library `ryo_language`) owns the language contract: the one
interface between a language and the engine. A language links two engines, the per-file walk (`WalkUseCase` with its
`Fillers`) and the project read (`ProjectUseCase`); the crate wraps the walk once in `NumberedWalk`, so every file is
one numbered visit that writes the caller's `ryo_tree::FileTree` and lends a `FactSource` whose `fill` writes whole
columns into the store's `TableFill`. It also holds the author library the nine languages call (14 concepts), the
macros (`link!`, `fills!`, `reads!`), the conformance kit `ryo_language::contract` (behind `fixtures`) and the outbound
port `LanguagePort` with its one adapter, built by `factory::linked(Languages, I)`. At build 139 the contract is spread
over four homes (the language crate, core's `LanguagePort` and `LanguageConnection`, the SDK's `Language` and macros,
the executor's `Linked`), and the engine reads each walk through a second copy. It is its own crate because the nine
languages, the engine and the conformance kit must read one contract and one linked value.

## 2. Scope

| In | Out |
|---|---|
| the two traits a language implements (`WalkUseCase` with `Fillers`, `ProjectUseCase`) and their erased twins (`WalkEngine`, `ProjectEngine`) | the nine language crates themselves (languages/) |
| `NumberedWalk`: one numbered visit per file, one `FactSource` lent for the visit | the tree's layout and type (domain/tree, `ryo_tree::FileTree`) |
| `LanguageConnection` (made by `link!` through `LanguageConnection::new`) and `Languages` | the run's words and interning (domain/symbols) |
| the outbound port `LanguagePort` and its one adapter `factory::linked` | the catalog of relations, columns, kinds (domain/relations) |
| the author library (14 concepts, made by `Default`) and the `Connection` service | `Demand` and the render types (domain/operators; named here, never redefined) |
| the macros `link!`, `fills!`, `reads!` | the store and its columns (outbound/store, behind `ryo_table::TableFill`) |
| the conformance kit `ryo_language::contract`, behind the test-only `fixtures` feature | the disk: the project is seen through `FileProject` (outbound/corpus implements it) |
| its measuring points | the tools that read them (outbound/profile, chosen at the edge) |

## 3. Definitions

| Term | Meaning |
|---|---|
| walk | a language's one pass over a file: parse it, write its tree through `ryo_tree::FileTreeWriter`, lend the file to `visit`. |
| fill | writing one relation's columns for one file into a `TableFill`, at most once per relation per file, when a rule first reads it. |
| `Fillers` | the per-relation fill functions a language provides, one per catalog relation, generated. |
| `NumberedWalk` | the crate's one wrapper of a `WalkUseCase`, which is the `WalkEngine` the engine calls. |
| `NumberedReader` | what `WalkEngine::open` makes once per worker; `visit` walks one file. |
| `FactSource` | the lent per-file view whose `fill`, `named`, `render` and `notes` answer the engine. |
| `Demand` | the plan's statement of which columns of a relation a rule reads (operators'). |
| `Coverage` | whether a language answers a relation (`Answers`), never (`Absent(cause)`), or another part does (`Elsewhere`). |
| file's own words | the reader's per-file `Dictionary` (`NumberedFile.fact_words`), cleared per file and lent with the file (mechanisms.md M13). |
| fixed name | a word every file of a language has; its id is its place after the empty text in the file's own words (`Connection::fixed`). |
| author library | the 14 concepts the nine languages call to build trees and read elements (`Builders`, `ElementReads`, `Keys`, `Shapes`, ...). |
| conformance kit | `ryo_language::contract`, the shared cases every language runs (routes against frozen rows, the growth harness). |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, measure | thiserror =2.0.20, hashbrown =0.17.1, rustc-hash =2.1.3, sha2 =0.10.9 (`fixtures` only) | the nine languages (through 78 re-exports; they import this crate alone); application/project, inbound/lint, inbound/validate (through `LanguagePort`); the edges compose `factory::linked` | file |

No `store` import: the tree is a domain crate (decision 2), so this crate has no outbound-to-outbound edge (decision 7).
Callers read: inbound/lint maps `coverage` (`Absent(_)` absent, `Absent(NotYetRead)` not available) and `SourceWords`;
outbound/corpus implements `FileProject::search_scope -> &ProjectSearchScope`; the languages whose walks declare no words
answer `SourceWords::Undeclared`. The author library's values get build 139's producers: `Default` for `Elements`,
`RetainedKeyIndex` and `ShapeIndex`, and `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` on `TreesService`.
The crate re-exports `ryo_symbols::{Intern, Lookup}` and `ryo_relations::{Catalog, CatalogService, Cells, CellsService,
Terms, TermsService}` for the nine.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// What a language implements per file, linked through `link!`; named by its full path
/// (`ryo_language::inbound::use_cases::walk::interface`), with a fixtures/contract.rs beside it.
pub trait WalkUseCase: Fillers {
    /// The walk's own scratch, made once per worker and reused across files so a walk allocates as its parser does.
    type Scratch: Default + Send + 'static;
    /// Answers whether this language reads `path` (by name or by detection). Asked once per path at load.
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition;
    /// The words the language declares (`Declared`, with its identifier test and columns) or `Undeclared`.
    fn source_words(&self) -> SourceWords;
    /// The directories the language never walks.
    fn skips(&self) -> &'static [SkippedDirectory];
    /// The optional capabilities it answers; no default body, so no promise is made silently.
    fn capabilities(&self) -> &'static [ryo_relations::OptionalCapability];
    /// Whether the language reads the project (perf row 4: the environment only for languages that use it).
    fn uses_project(&self) -> ProjectUse;
    /// The file-scope relations it declares by name ("named" relations, kept as a designed contract).
    fn named_declarations(&self) -> &'static [FileRelation];
    /// Whether a relation includes macro or template expansions.
    fn includes_expansions(&self, relation: ryo_relations::Relation) -> ryo_relations::Expansions;
    /// The reasons it may give for a name it cannot resolve.
    fn unknown_reasons(&self) -> &'static [ryo_relations::UnknownName];
    /// What identifies the parser's configuration, so a cached walk is reused only under the same one.
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_>;
    /// Parses one file, writes its tree into `tree` in one pass and lends the walked file to `visit`. Returns
    /// `WalkError::Library { reason }` when the parser fails, `Unsupported` when it cannot read the file.
    /// Called once per file.
    fn walk(&self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, tree: &mut ryo_tree::FileTreeWriter<'_>, scratch: &mut Self::Scratch, visit: &mut dyn FileVisit) -> Result<(), WalkError>;
}
/// The per-relation fills of a language: one function per catalog relation, generated, so a fact the language
/// holds is a relation it fills and nothing language-specific enters the contract.
pub trait Fillers: Send + Sync + 'static {
    /// The language's per-file state, built by the walk and lent for the visit; every fill reads it.
    type File<'f>: Send where Self: 'f;
    /// Writes one relation's rows for the file, only the columns `demand` names, into `rows` (generic, so a row
    /// costs no indirect call); returns `Written(extent)` or `Absent(cause)`. At most once per relation per file.
    fn <relation>(file: &mut Self::File<'_>, words: &mut ryo_symbols::Dictionary, demand: &ryo_operators::Demand, rows: &mut impl ryo_relations::Rows<Row>) -> Fill;
    /// Answers, before any file, whether the language fills `relation`, never does, or another part does.
    fn coverage(relation: ryo_relations::Relation) -> Coverage;
    /// The kinds and fields the language's trees use.
    fn vocabulary() -> WalkVocabulary;
    /// Whether a kind's tokens carry their text.
    fn spells(kind: ryo_tree::KindBits) -> TextCarriage;
    /// Whether the walk read the whole file.
    fn completeness(file: &Self::File<'_>) -> FileCompleteness;
    /// Whether every fill of this file was complete.
    fn fills_are_complete(file: &mut Self::File<'_>) -> FillCompleteness;
    /// Writes a named file-scope relation into `out`; returns `Complete` or `Partial(message)`, or a walk error.
    fn named(file: &mut Self::File<'_>, request: NamedRequest<'_, '_>, out: &mut dyn ryo_table::TableFill) -> Result<FileRows, WalkError>;
    /// Writes the file's notes (what other files need of it) into `out`.
    fn notes(file: &mut Self::File<'_>, tree: &ryo_tree::FileTree, bytes: ByteSlice<'_>, out: &mut Bytes);
    /// Renders the requested texts for findings; returns the outcomes or a walk error.
    fn render(file: &mut Self::File<'_>, requests: ryo_operators::RenderRequests<'_>, words: &mut ryo_symbols::Dictionary) -> Result<ryo_operators::RenderOutcomes, WalkError>;
}
/// What a language with manifests implements: reading the repository's project files.
/// At `ryo_language::inbound::use_cases::project::interface`, with a fixtures/contract.rs beside it.
pub trait ProjectUseCase: Send + Sync {
    /// What the language derives from its manifests, kept for the run.
    type Derived: Send + Sync + 'static;
    /// The manifest file names it reads.
    fn manifests(&self) -> &'static [ManifestName];
    /// A file's primary role (source, test, ...), from its path.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;
    /// Resolves the project once per request; returns what it derived or a `ProjectError`.
    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError>;
    /// Writes the project's entries (what the disk must be asked) into `out`.
    fn project_entries(&self, request: &ProjectRequest, out: &mut ProjectEntries);
    /// Writes one project file's entries into `out`.
    fn file_entries(&self, request: &ProjectRequest, file: FileId, bytes: &Bytes, out: &mut ProjectEntries);
    /// Writes one project file's rows through `rows` (`dyn`, decision 6); returns what it resolved or an error.
    /// Called once per project file.
    fn file_rows(&self, request: &ProjectRequest, file: FileId, bytes: &Bytes, observed: &ObservedEntries, symbols: &mut Symbols, rows: &mut dyn ryo_relations::RowWriter) -> Result<Resolved, ProjectError>;
    /// One per manifest relation, generated: the reader of that manifest, or that the language has none.
    fn <manifest relation>(&self) -> Support<ManifestReader<Item, Self::Derived>>;
}
/// What the engine calls: the erased twin of the walk, so nine languages sit in one run-time list.
pub trait WalkEngine: Send + Sync {
    /// The language's answer for `relation`, known before any file.
    fn coverage(&self, relation: ryo_relations::Relation) -> Coverage;
    /// The kinds and fields its trees use.
    fn vocabulary(&self) -> WalkVocabulary;
    /// Makes one reader per worker, whose per-file words sit over the language's base of fixed names.
    fn open(&self) -> Box<dyn NumberedReader + '_>;
    // and, as on WalkUseCase: recognizes, source_words, skips, capabilities, uses_project, named_declarations,
    // projections, includes_expansions, unknown_reasons, configuration_identity, spells, kind_count
}
/// One worker's reader of a language.
pub trait NumberedReader {
    /// Walks one file into the caller's `tree`, then lends the walked file (`NumberedFile`, with its own words and
    /// its `FactSource`) to `consume`. Returns a `WalkError` when the walk fails. Called once per file, one `dyn` call.
    fn visit(&mut self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, named: &[&FileRelation], project: &dyn FileProject, tree: &mut ryo_tree::FileTree, symbols: &mut Symbols, consume: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols)) -> Result<(), WalkError>;
}
/// The lent per-file view the engine fills from, for the whole visit (perf row 12: fill on first use).
pub trait FactSource {
    /// Fills one relation: each column handed whole to `out` from its pooled spare, only the demanded ones
    /// written; returns `Answered(extent)`, `Partial(rows)` or `Refused(cause)`. At most once per relation per file.
    fn fill(&mut self, relation: ryo_relations::Relation, demand: &ryo_operators::Demand, words: &mut ryo_symbols::Dictionary, out: &mut dyn ryo_table::TableFill) -> FactAnswer;
    /// Writes a named file-scope relation into `out`.
    fn named(&mut self, request: NamedRequest<'_, '_>, out: &mut dyn ryo_table::TableFill) -> Result<FileRows, WalkError>;
    /// Renders the requested texts for findings.
    fn render(&mut self, requests: ryo_operators::RenderRequests<'_>, words: &mut ryo_symbols::Dictionary) -> Result<ryo_operators::RenderOutcomes, WalkError>;
    /// Writes the file's notes into `out`.
    fn notes(&mut self, tree: &ryo_tree::FileTree, bytes: ByteSlice<'_>, out: &mut Bytes);
    /// Whether the walk read the whole file.
    fn completeness(&self) -> FileCompleteness;
    /// Whether every fill of this file was complete.
    fn fills_are_complete(&mut self) -> FillCompleteness;
}
/// The erased twin of the project read; `LinkedProject` is its one implementation.
pub trait ProjectEngine: Send + Sync {
    // coverage, manifest_names, primary_role, project, project_entries, file_entries, file_rows (api.txt)
}
```

The author library's 14 concept traits (`Builders`, `Decoded`, `ElementReads`, `ExpansionMarks`, `Files`, `Flow`,
`Keys`, `Names`, `Notes`, `ProjectContext`, `Shapes`, `SymbolTable`, `Targets`, `Trees`) are listed method by method
in api.txt; each is implemented by its unit service, made by `Default`.

### 5.2 Ports (what the crate needs or implements)

```rust
/// The outbound port application/project, inbound/lint and inbound/validate hold; its one adapter is
/// `factory::linked`.
pub trait LanguagePort: Send + Sync {
    /// Every linked language.
    fn connections(&self) -> &[LanguageConnection];
    /// The node kinds every linked language declares, for the plan's kind check.
    fn kind_vocabularies(&self) -> ryo_relations::KindVocabularies;
    /// The linked languages' names.
    fn linked(&self) -> LinkedNames;
    /// Reads one project through the languages that use it, writing rows through `rows`; returns the answer or a
    /// `LanguageError`. Called once per project.
    fn project(&self, project: &ProjectToRead<'_>, symbols: &mut Symbols, rows: &mut dyn ryo_relations::RowWriter) -> Result<ProjectAnswer, LanguageError>;
    /// The project's entries every language asks of the disk.
    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries;
    /// Whether some language reads `path` as a manifest.
    fn reads_manifest(&self, path: &FilePath) -> ManifestReading;
    /// The reasons the languages may give for an unresolved name.
    fn unknown_reasons(&self) -> UnknownReasons;
}
/// A relation a language fills, as a collection member (`collection-members`).
pub trait FillItem {
    /// The catalog relation it fills.
    type Relation: ryo_relations::RelationsItem;
    /// The walk whose per-file state it reads.
    type Walk: Fillers;
    /// Writes the relation's rows for one file, honouring `demand`.
    fn fill(file: &mut <Self::Walk as Fillers>::File<'_>, words: &mut ryo_symbols::Dictionary, demand: &ryo_operators::Demand, rows: &mut impl ryo_relations::Rows<<Self::Relation as RelationsItem>::Row>);
}
/// A relation a language can also fill for one key; key bodies are not required (decision 3).
pub trait KeyedFillItem: FillItem {
    // fill_key(file, words, Column, CellWord, rows): the rows whose key column equals the cell
}
/// A manifest a language reads, as a collection member.
pub trait ManifestItem: declared::Manifest {
    /// The relation the manifest's rows fill.
    type Relation: ryo_relations::RelationsItem;
    /// What the language derives from it.
    type Derived: Send + Sync + 'static;
    // const READER: ManifestReader<Self::Relation, Self::Derived>: the manifest's reader
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// Builds the one `LanguagePort` adapter over the linked languages and the kit. Called once by the edge.
pub fn factory::linked<I: Instruments>(languages: Languages, instruments: I) -> impl LanguagePort;
impl<W: WalkUseCase, I: Instruments> NumberedWalk<W, I> {
    /// Wraps a language's walk as the `WalkEngine` the engine calls; `link!` hands it the kit.
    pub fn new(walk: W, instruments: I) -> Self;
}
impl<P: ProjectUseCase, I: Instruments> LinkedProject<P, I> {
    /// Wraps a language's project read as the one `ProjectEngine`; `link!` hands it the kit.
    pub fn new(project: P, instruments: I) -> Self;
}
impl LanguageConnection {
    /// Builds the one value a linked language is, from its name, build and two engines; `link!` calls it.
    pub fn new<W: WalkEngine + 'static, P: ProjectEngine + 'static>(name: ryo_relations::LanguageName, build: LanguageBuild, walk: W, project: P) -> LanguageConnection;
}
/// The calls the nine languages and the `fills!` expansion make; `ConnectionService` (made by `Default`).
pub trait Connection {
    /// A fixed name's id: its place after the empty text in the file's own words (M13).
    fn fixed(&self, words: &ryo_symbols::Dictionary, word: FixedWord) -> ryo_symbols::TextId;
    /// Writes the tree's syntax errors as rows of the syntax-error relation.
    fn syntax_error_rows(&self, tree: &ryo_tree::FileTree, file: FileId, words: &mut ryo_symbols::Dictionary, rows: &mut impl ryo_relations::Rows<SyntaxErrorRow>);
    /// Runs one `FillItem` and answers its `Fill`.
    fn filled<I: FillItem>(&self /* , file, words, demand, rows */) -> Fill;
    /// Runs one `KeyedFillItem` for a key and answers its `Fill`.
    fn filled_keyed<I: KeyedFillItem>(&self /* , file, words, demand, rows */) -> Fill;
}
// Re-exported so the nine import this crate alone: ryo_measure's `Instruments` and `InstrumentsOff`.
```

### 5.4 Key types

```rust
/// The linked languages, plain data the factory takes.
pub struct Languages(pub Vec<LanguageConnection>);
impl LanguageConnection {
    /// The language's name.
    pub fn name(&self) -> &ryo_relations::LanguageName;
    /// The language crate's build.
    pub fn build(&self) -> &LanguageBuild;
    /// The walk engine; a clone shares it.
    pub fn walk(&self) -> &dyn WalkEngine;
    /// The project engine; a clone shares it.
    pub fn project(&self) -> &dyn ProjectEngine;
}
/// One walked file, lent to `consume`.
pub struct NumberedFile<'a> {
    /// The file's tree, written by the walk.
    pub tree: &'a ryo_tree::FileTree,
    /// The file's symbols.
    pub words: &'a [ryo_relations::Symbol],
    /// The file's own words, cleared per file by the reader (M13); handed to `fill`, `named` and `render`.
    pub fact_words: &'a mut ryo_symbols::Dictionary,
    /// The field names of its tree.
    pub fields: &'a FieldNames,
    /// Whether the walk read the whole file.
    pub completeness: FileCompleteness,
    // notes and facts (`&'a mut dyn FactSource`) as api.txt lists them
}
/// Whether a language answers a relation.
pub enum Coverage {
    /// It fills the relation.
    Answers,
    /// It never does, and why.
    Absent(ryo_relations::AbsenceCause),
    /// Another part answers it (the project read, the host).
    Elsewhere,
}
/// What one generated fill function did.
pub enum Fill {
    /// It wrote rows, asked columns or the whole relation.
    Written(FillExtent),
    /// It wrote nothing, and why.
    Absent(ryo_relations::AbsenceCause),
}
/// How much of a relation a fill wrote.
pub enum FillExtent {
    /// The demanded columns only.
    Asked,
    /// Every column.
    Whole,
}
/// What `FactSource::fill` answers the engine.
pub enum FactAnswer {
    /// Filled, with its extent.
    Answered(FillExtent),
    /// Filled in part, with the rows that are known.
    Partial(PartialRows),
    /// Refused, and why.
    Refused(ryo_relations::AbsenceCause),
}
/// What a named fill says of a file-scope relation.
pub enum FileRows {
    /// Every row is there.
    Complete,
    /// Some rows are missing; the tool's message says why.
    Partial(ToolMessage),
}
/// The words a language declares.
pub enum SourceWords {
    /// Declared: the identifier test (a value trait) and the declared columns.
    Declared {
        /// Tells an identifier from other text.
        identifier: &'static dyn IdentifierTest,
        /// The columns whose cells are source words.
        columns: &'static [DeclaredColumn],
    },
    /// The language declares none.
    Undeclared,
}
/// Whether every fill of a file was complete.
pub enum FillCompleteness {
    /// All fills complete.
    Complete,
    /// At least one was not.
    Incomplete,
}
/// Why a walk failed.
pub enum WalkError {
    /// The parser library failed; its reason is kept.
    Library {
        /// The library's message.
        reason: ToolMessage,
    },
    /// The language cannot read this file.
    Unsupported,
}
/// The crate's 22 measuring points, each with a stable name through `From<LanguagePoint> for PointName`.
pub enum LanguagePoint {
    /// `language.walk`: one file's walk.
    Walk,
    /// `language.fill.<relation>`: one relation's fill.
    Fill(Relation),
    // and Vocabulary, Open, WalkSyntax, WalkTree, WalkModel, WalkRecognize, Consume, TokenWords, Notes, Named,
    // Render, Projection(Relation), Project, ProjectEntries, ProjectResolve, ProjectFileRows, ProjectFileEntries,
    // ProjectContext, ProjectManifest, ProjectSpread
}
```

Every two-way answer is a two-variant enum (`Expansions`, `LanguageNaming`, `ProjectUse`, `FillCompleteness`,
`TextCarriage`, `WordForm`); no public line carries `Option`. The author library's former `Option` answers are named
enums (`DecodedText`, `FirstToken`, `KeyWordPush`, `ShapeClass`, `PreparedShapes`, `PlaceLookup`, `SymbolText`).
The conformance kit is listed whole behind `fixtures`, every primitive and `Option` given a named type (`NodePlace`,
`ExpectedName`, `ExpectedReason`, `ExpectedPath`, `ExpectedSpan`, `ExpectedFlag`, `WalkSource`, `FixtureShape`,
`FixtureOracle`, ...); the kit holds no cells: `contract::Collect` writes through ryo_table's fixture `CountingStore`
and reads back through `Collect::read` (`CollectedReader`: `TableRead`, `ColumnRead`), and `TableRead`, `ColumnRead`,
`RowNumber`, `ColumnNumber` are re-exported for the nine.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LANGUAGE-1 | The crate MUST offer one contract and one value: two traits and one `link!`; the engine and the conformance kit MUST read the same `LanguageConnection`. | tests `a_connection_clones_and_answers_both_engines`, `the_language_port_contract` |
| REQ-LANGUAGE-2 | `visit` MUST walk a file once into the caller's tree, and every relation the language fills for that file MUST be filled from that one walk's file state (`Fillers::File`). | test `visit_parses_once_per_file` |
| REQ-LANGUAGE-3 | Columns, never rows, MUST cross: at most one fill per relation per file, each column whole, its buffer pooled (`TableFill::take`). | tests `a_fill_crosses_once_per_column`, `a_second_files_fill_allocates_no_column` |
| REQ-LANGUAGE-4 | A fill MUST receive the plan's `Demand` and MAY skip a column no rule reads. | test `a_fill_writes_only_the_demanded_columns` |
| REQ-LANGUAGE-5 | Every relation MUST have an answer: `coverage` is known before any file, and a parser failure MUST carry its reason (`WalkError::Library { reason }`). | tests `fail_parse_missing_a_relation`, `fail_parse_missing_capabilities` |
| REQ-LANGUAGE-6 | The language MUST NOT own a tree layout, and MUST keep each file's own words as build 139 does: cleared per file, lent with the file; a fixed name is its place in them; the store translates a lent column of words once per column. | test `a_fixed_word_is_its_place_in_each_languages_own_words` |

## 7. Behaviour

```gherkin
Feature: one language contract

  Scenario: a linked language answers both engines
    Given a language linked with link!
    When the engine asks its LanguageConnection for walk() and project()
    Then both answer the linked language's engines
    And a clone shares the same engines

  Scenario: one parse per file
    Given a counting parser and a file whose rules read three relations
    When the reader visits the file
    Then the parser runs once
    And every demanded relation is filled from that one walk's file state

  Scenario: columns cross, not rows
    Given a fill of R rows and C columns over a counting TableFill
    When the language fills the relation
    Then the sink sees C take calls and C column calls and nothing per row

  Scenario: a second file's fill allocates no column
    Given the same relation filled for two files through a pooled TableFill
    When the second file is filled
    Then its columns come from the sink's spare and no column is allocated

  Scenario: only demanded columns are written
    Given Demand::Columns naming a subset of a relation's columns
    When the language fills the relation
    Then every undemanded column is handed empty, one column call per catalog column in order
    And under Demand::Exists at most one row is written

  Scenario: a missing filler stops the build
    Given a relation added to the catalog that a language's Fillers does not answer
    When the language is compiled
    Then compilation fails until coverage answers it

  Scenario: a parser failure carries its reason
    Given a file the parser library cannot read
    When the reader visits it
    Then the answer is WalkError::Library with the library's reason

  Scenario: a fixed name is its place in the file's own words
    Given two languages linked together, each reader's words over its own base
    When Connection::fixed is asked for a fixed word in each
    Then the answer is the place after the empty text in that file's own words
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 3: general relations with columns decided at load (without it: fastapi +12%, dagster +16 to +27%) | the fill receives the plan's `Demand`; every fill body (`FillItem::fill`) gets `&Demand` | `FactSource::fill(.., &Demand, ..)` |
| perf row 4: the project environment only for languages that use it (+25% CPU, +70 MiB without) | `WalkEngine::uses_project()`, declared once at link, read before any file | `ProjectUse` |
| perf row 5: one numbered column visit for all nine (15.78 to 14.40; hono 1.38 to 1.29) | `NumberedReader::visit` once per file, one hand-off shape for all nine | `NumberedReader::visit`, `TableFill::column` |
| perf row 12: fill on first use | `NumberedFile.facts: &mut dyn FactSource` lent for the whole visit; `fill` per relation when a step first reads it | `FactSource::fill`, `fills_are_complete` |
| perf row 24: one provider call per file (dagster 13.18 to 12.33) | one `visit` per file; every relation filled from the same lent view; columns taken from the store's spare | `Fillers::File`, `TableFill::take` |
| perf row 31: provider facts read by binding and import rules (nine rules 1.82 to 0.87 s) | one fill function per catalog relation, generated | `Fillers::<relation>` |
| perf row 33: child ids placed by parent; model and fact columns deferred (1.83 to 0.70) | the walk writes the tree in one pass through `TreeWrite`; fact and model columns built only inside a fill | `WalkUseCase::walk(.., &mut FileTreeWriter, ..)` |
| perf row 39: native reads as columns; text cells to symbol ids through a word cache (Django 16.29 to 13.93) | whole columns, one `TableFill::column` call each; each file's words stay the reader's and the store translates a lent column once (M13) | `NumberedFile.fact_words` |
| perf row 44: facts as columns; one parse per file (Django 32.46 to 28.08) | one `visit` per file holds the parse; `fill` writes columns | `NumberedReader::visit`, `FactSource::fill` |
| perf row 45: 21 rules as per-candidate checks (19.93 to 15.00) | the contract is neutral to rule text | nothing |

| Mechanism it must not change | Why |
|---|---|
| M13: each file's own words are the reader's per-file `Dictionary`, cleared per file and lent as `NumberedFile.fact_words`; the store translates a lent Symbol column once per column through the word cache | perf row 39; no interning into the run's layer per cell |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| exclusive instructions of `ryo_language` (G1) on fastapi, dagster, hono, ripgrep, root | measured beside the new tree | +0.2% or less |
| program total instructions (G1) | the same traces | +0.2% or less |
| allocator calls (G3) | build 139's count | +0.5% or less |
| test-only and real-tool symbols (G4, G5) in tm, vec, vec_ts, vec_rust, ryo | 0 | 0 |
| CPU, one worker | dagster 18.167 CPU-s (noise floor 0.75%); Django 8.195 (1.30%); pandas 10.260 (1.85%); fastapi 1.990 (1.67%); hono 0.749 (1.55%); vite 1.327 (0.49%); ripgrep 0.394 (1.64%); clap 0.462 (2.34%) | no worse beyond the noise floor |
| wall and peak, cold | each cell's median | no worse beyond that cell's noise floor |
| Tastemaker check CPU | 21.476 CPU-s (1.11%) | no worse beyond the noise floor |
| warm rerun and one edit (decision 6) | Django 85.8 ms (6.67%), 2,313.2 ms (6.05%); the same for pandas, fastapi, dagster, hono, vite, ripgrep, clap, check | no worse beyond the noise floor, build 139 re-measured in the same window |
| the fill share of CPU | 13% | no worse; rides in the CPU cells |
| each per-step point, with `InstrumentsOff` | measured beside the new tree on fastapi and dagster (and hono, ripgrep for the per-file walk points) | +0.2% instructions or less |
| findings on the twelve workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::linked` | `Languages` (plain data), `I: Instruments` | edges/sdk, edges/cli |
| `NumberedWalk::new` | `W: WalkUseCase`, `I: Instruments` | `link!`, in each language |
| `LinkedProject::new` | `P: ProjectUseCase`, `I: Instruments` | `link!`, in each language |
| `LanguageConnection::new` | `LanguageName`, `LanguageBuild`, `W: WalkEngine`, `P: ProjectEngine` | `link!` |
| `ConnectionService`, the 14 author services | nothing; made by `Default` (no state) | the nine languages and the `fills!` expansion |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a tree or a column buffer of its own | the caller's `FileTree`; the sink's pooled columns (`TableFill::take`) |
| a dictionary beyond the reader's per-file words over its base (M13) | lent with the file |
| the disk | `&dyn FileProject` |
| a store, a clock, a global, an environment variable | through the constructors |
| an `Instruments` adapter or a real tool | the kit through the constructors |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the kit's `RYO_ROUTES_RECORD`, `RYO_ROUTES_CORPUS`, `RYO_ROUTES_CORPUS_NAME` env reads (flags-audit F11) | `routes_frozen` verifies only; `record_routes(&LanguageConnection, ManifestDir, &LanguageName, RecordReason)` rewrites and `routes_corpus_frozen(.., CorpusRoots, CorpusName)` adds a corpus; `routes-rerecord.sh` calls the tools binary `tools/routes_record` |
| `RYO_X_FILLS` (the spike fill counters) | left behind |
| `WalkRequest.explicit: bool` and the other bools | named types (`LanguageNaming`, ...) set from data |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `language.vocabulary` | the vocabulary asked once | no |
| `language.open` | `WalkEngine::open`, per worker | no |
| `language.walk`, `language.walk.syntax`, `language.walk.tree`, `language.walk.model`, `language.walk.recognize` | one file's walk and its stages; outcomes walked, `WalkError::Library`, `WalkError::Unsupported` | out |
| `language.consume`, `language.token_words`, `language.notes` | per file | out |
| `language.fill.<relation>` | one fill; outcomes `Fill::Written`, `Fill::Absent` | out: rows |
| `language.named`, `language.render`, `language.projection.<relation>` | per relation or batch per file | out |
| `language.project`, `language.project_entries`, `language.project.resolve`, `language.project.file_rows`, `language.project.file_entries`, `language.project.context`, `language.project.manifest`, `language.project.spread` | the project path | out |

Places with deliberately no point (per cell, row, element or token; measured out of process by crate): one token word
inside the walk's loop; one row of a fill (`Rows::write`); one projected row; `reads_manifest` of one path;
`Languages::reads` (which language reads a path); the author library's 14 unit services.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | One per-file contract and one linked language | yes: the walk is the one per-file contract (`ParseUseCase` and its twins go); "named" relations are kept | Made | a designed contract is not removed for having no user today |
| 2 | Whose type the tree is | domain/tree's `FileTree`, named here and handed in (`NodeTable` goes) | Made | generics through nine languages cost too much, and the language no longer imports the store |
| 3 | Keys | stated once, by the catalog item (`fills!` key clauses checked); key bodies are not required | Made | no engine code asks a key |
| 4 | One "what is wanted" type | operators' `Demand` and render types, named here, not redefined | Accepted | one definition per concept |
| 5 | The two `dyn` crossings that remain | one `dyn` call per file and one per relation fill, accepted | Accepted | nine languages are held in one run-time list |
| 6 | Project rows still cross one `dyn` call each | keep `&mut dyn RowWriter` on the project path; the warm and one-edit cells no worse in CPU than build 139 beyond their noise floor | Measured | not on the per-file hot path; no perf row rests on it |
| 7 | May the language import the store | no longer asked: the tree is a domain crate, so the language imports no outbound crate | Settled | decision 2 removed the edge |
| 8 | The nine languages import this crate alone, through 78 re-exports | yes | Accepted | one import per language; no SDK re-export |
| 9 | `walk_file`, `buffers`, `project_structure` serve only the kit and tests | replaced by `open` then `visit` | Accepted | one execution path for engine and kit |
| 10 | What the project's population hands the language | `ProjectRequest` gets build 139's fields in the language's own words, made once per request by the linked adapter | Accepted | the language reads the project from a value the engine can build |
| 11 | The conformance kit's public items | listed whole behind `fixtures`, every primitive and `Option` given a named type; check-plain.py is unchanged; the kit holds no cells (`Collect` reads back through `CountingStore`) | Accepted | more types make the work faster; no test-only exception |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `FileRows` with a sink is not exercised | languages | no language declares a named relation |
| the cost of one copy per column in `TableFill::column` against build 139's lent buffers | build bead ryo-fmx3.1.13.23.5.15 | not measured; the gate's CPU cells hold it |
| `tm check` at the tip given the ui-case minimum, the allocation-test template, the collection-members item trait and the default-method rule | build bead ryo-fmx3.1.13.23.5.15 | all four contradict build 139's files |
| `check-types.py` reports `ryo_language::UNAVAILABLE_CAPABILITY` as defined nowhere | checks | it is a `pub const`, which the script's definition pattern does not take |
| the types left from main's port methods (`Expansions`, `ProjectNotes`, `NoteWriting`, `SourceSelection`, `FileToRead`, `FileReading`, `RoleWriting`) | spec bead ryo-fmx3.1.13.23.4.171.16 | not read |
| no `tm check` on a skeleton; no compile of the generic `Rows` change | build bead ryo-fmx3.1.13.23.5.15 | needs the built crate |
