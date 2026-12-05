# outbound/language: Technical Requirements

Tests cover this crate through its production API with private mocks. The manifest declares zero features. The crate
ships its promises to the nine languages as `idiomatic-sh-ryo-language-test` (section 5.5).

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
columns into the store's `TableFill`. Every other part of the crate is one side of that same contract: the author
library (14 concepts) and macros implement the author interface, and the outbound port
`LanguagePort`, built by `factory::linked(Languages, I)`, is the engine's read of the linked contracts. At build 139
the contract is spread
over four homes (the language crate, core's `LanguagePort` and `LanguageConnection`, the SDK's `Language` and macros,
the executor's `Linked`), and the engine reads each walk through a second copy. It is its own crate because the nine
languages and engine use one linked value.

## 2. Scope

| In | Out |
|---|---|
| the two traits a language implements (`WalkUseCase` with `Fillers`, `ProjectUseCase`) and their erased twins (`WalkEngine`, `ProjectEngine`) | the nine language crates themselves (languages/) |
| `NumberedWalk`: one numbered visit per file, one `FactSource` lent for the visit | the tree's layout and type (domain/tree, `ryo_tree::FileTree`) |
| `LanguageConnection` (made by `link!` through `LanguageConnection::new`) and `Languages` | the run's words and interning (domain/symbols) |
| the outbound port `LanguagePort` and its one adapter `factory::linked` | the catalog of relations, columns, kinds (domain/relations) |
| the author library (14 concepts, made by `Default`) and the `Connection` service | `Demand` and the render types (domain/operators; named here, never redefined) |
| the macros `link!`, `fills!`, `reads!` | the store and its columns (outbound/store, behind `ryo_table::TableFill`) |
| its measuring points | the tools that read them (outbound/profile, chosen at the edge) |

## 3. Definitions

| Term | Meaning |
|---|---|
| walk | a language's one pass over a file: parse it, write its tree through `ryo_tree::FileTreeWriter`, lend the file to `visit`. |
| fill | writing one relation's columns for one file into a `TableFill`, at most once per relation per file, when a rule first reads it. |
| `Fillers` | the per-relation fill functions a language provides, one per `Filled` relation of the catalog, generated. |
| `NumberedWalk` | the crate's one wrapper of a `WalkUseCase`, which is the `WalkEngine` the engine calls. |
| `NumberedReader` | what `WalkEngine::open` makes once per worker; `visit` walks one file. |
| `FactSource` | the lent per-file view whose `fill`, `named`, `render` and `notes` answer the engine; a walk makes it with `Connection::file_source`. |
| `Demand` | the plan's statement of what a rule reads of a relation (operators'); a fill is whole whatever it says, and only a key names a key body. |
| `Coverage` | whether a language answers a relation (`Answers`), never (`Absent(cause)`), or another part does (`Elsewhere`). |
| file's own words | the reader's per-file `Dictionary` (`NumberedFile.fact_words`), cleared per file and lent with the file (mechanisms.md M13). |
| fixed name | a word every file of a language has; its id is its place after the empty text in the file's own words (`Connection::fixed`). |
| author library | the 14 concepts the nine languages call to build trees and read elements (`Builders`, `ElementReads`, `Keys`, `Shapes`, ...). |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, measure | thiserror =2.0.20, hashbrown =0.17.1, rustc-hash =2.1.3, sha2 =0.10.9 and dhat =0.3.3 (dev dependencies) | the nine languages (through its re-exports; they import this crate alone); application/execute (the per-file crossing: `WalkEngine::open`, `NumberedReader::visit`, `FactSource::fill`); application/screen, outbound/corpus (the walk's answers and the project's words); application/project, inbound/lint, inbound/validate (through `LanguagePort`); the edges compose `factory::linked` | file |

No `store` import: the tree is a domain crate (decision 2), so this crate has no outbound-to-outbound edge (decision 7).
Callers read: inbound/lint maps `coverage` (`Absent(_)` absent, `Absent(NotYetRead)` not available) and `SourceWords`;
inbound/lint implements `FileProject` privately (`search_scope -> &ProjectSearchScope`), over outbound/corpus's memo, as
build 139's executor `Environment` (check_session/project.rs:629); the languages whose walks declare no words
answer `SourceWords::Undeclared`. The author library's values get build 139's producers: `Default` for `Elements`,
`RetainedKeyIndex` and `ShapeIndex`, and `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` on `TreesService`.
The crate re-exports `ryo_symbols::{Intern, Lookup}` and `ryo_relations::{Catalog, CatalogService, Cells, CellsService,
Terms, TermsService}` for the nine.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// What a language implements per file, linked through `link!`; named by its full path
/// (`ryo_language::inbound::use_cases::walk::interface`).
pub trait WalkUseCase: Fillers {
    /// The walk's own scratch, made once per worker and reused across files so a walk allocates as its parser does.
    type Scratch: Default + Send + 'static;
    /// How many kinds the language's trees use, so the caller's tree writer is sized once (`FileTree::writer`).
    const KIND_COUNT: ryo_table::Count;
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
    /// Parses one file, writes its tree into `tree` in one pass and lends the walked file to `visit` as `FileFacts`,
    /// whose `facts` it makes with `Connection::file_source`. Returns `WalkError::Library` when the parser fails,
    /// `Unsupported` when it cannot read the file. Called once per file.
    fn walk(&self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, tree: &mut ryo_tree::FileTreeWriter<'_>, scratch: &mut Self::Scratch, visit: &mut impl FileVisit) -> Result<(), WalkError>;
}
/// The per-relation fills of a language: one function per `Filled` relation of the catalog, generated, so a fact the
/// language holds is a relation it fills and nothing language-specific enters the contract.
pub trait Fillers: Send + Sync + 'static {
    /// The language's per-file state, built by the walk and lent for the visit; every fill reads it.
    type File<'f>: Send where Self: 'f;
    /// Writes one relation's rows for the file into `rows` (generic, so a row costs no indirect call): every row,
    /// or one key's rows where `demand` names a key the item has a body for; returns `Written(extent)` or
    /// `Absent(cause)`. At most once per relation per file.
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
    /// Writes each ordered schema into its own sink; returns `Complete` or `Partial(message)`, or a walk error.
    fn named(file: &mut Self::File<'_>, request: NamedRequest<'_, '_>, out: &mut [&mut dyn ryo_table::TableFill])
        -> Vec<Result<FileRows, WalkError>>;
    /// Writes the file's notes (what other files need of it) into `out`.
    fn notes(file: &mut Self::File<'_>, tree: &ryo_tree::FileTree, bytes: ByteSlice<'_>, out: &mut Bytes);
    /// Renders one requested finding into the supplied file dictionary. A node whose text the language
    /// cannot prove answers `RenderOutcome::Unsupported(RenderReason::from(u8::from(reason)))`, relations' `UnknownReason` handed
    /// over by its number, so the rule prints build 139's "unresolved render in {context}: {reason}".
    fn render(file: &mut Self::File<'_>, request: ryo_operators::RenderRequest<'_>, words: &mut ryo_symbols::Dictionary) -> Result<ryo_operators::RenderOutcome, WalkError>;
}
/// What a walk hands the visit: one walked file, lent while the language's parse lives.
pub trait FileVisit {
    /// Receives the walked file; called once per file by the walk, inside `WalkUseCase::walk`.
    fn visit<F: FactSource>(&mut self, file: FileFacts<'_, F>);
}
/// One walked file as the walk lends it.
pub struct FileFacts<'f, F: FactSource + ?Sized = dyn FactSource + 'f> {
    /// The file's tree, written by the walk.
    pub tree: &'f ryo_tree::FileTree,
    /// The file's bytes.
    pub source: ByteSlice<'f>,
    /// The file's number in the run.
    pub file: ryo_relations::FileId,
    /// The file's path.
    pub path: SourcePath<'f>,
    /// The fills of the file, made by `Connection::file_source` over the language's `Fillers::File`.
    pub facts: &'f mut F,
}
/// What a language with manifests implements: reading the repository's project files.
/// At `ryo_language::inbound::use_cases::project::interface`.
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
    /// Writes one project file's entries into `out`; `file` is the file's place in `request.files`, which the caller
    /// finds by path.
    fn file_entries(&self, request: &ProjectRequest, file: FileId, bytes: &Bytes, out: &mut ProjectEntries);
    /// Writes one project file's rows through its generic row sink; `file` is the file's place in
    /// `request.files`; returns what it resolved or an error. Called once per project file.
    fn file_rows(&self, request: &ProjectRequest, file: FileId, bytes: &Bytes, observed: &ObservedEntries, symbols: &mut Symbols, rows: &mut impl ryo_relations::RowWriter) -> Result<Resolved, ProjectError>;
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
    /// The optional capabilities it answers, merged with the catalog's.
    fn capabilities(&self) -> Vec<ryo_relations::OptionalCapability>;
    /// What identifies the parser's configuration (the walk's answer).
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_>;
    /// Whether a relation includes expansions (the walk's answer).
    fn includes_expansions(&self, relation: ryo_relations::Relation) -> ryo_relations::Expansions;
    /// The walk's `KIND_COUNT`.
    fn kind_count(&self) -> ryo_table::Count;
    /// The file-scope relations it declares by name (the walk's answer).
    fn named_declarations(&self) -> &'static [FileRelation];
    /// The relations the crate projects from the tree itself (`NumberedWalk`'s own answer).
    fn projections(&self) -> &'static [ryo_relations::Relation];
    /// Whether the language reads `path` (the walk's answer).
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition;
    /// The directories it never walks (the walk's answer).
    fn skips(&self) -> &'static [SkippedDirectory];
    /// The words it declares (the walk's answer).
    fn source_words(&self) -> SourceWords;
    /// Whether a kind's tokens carry their text (the `Fillers` answer).
    fn spells(&self, kind: ryo_tree::KindBits) -> TextCarriage;
    /// The reasons it may give for an unresolved name (the walk's answer).
    fn unknown_reasons(&self) -> &'static [ryo_relations::UnknownName];
    /// Whether it reads the project (the walk's answer).
    fn uses_project(&self) -> ProjectUse;
}
/// One worker's reader of a language.
pub trait NumberedReader {
    /// Walks one file into the caller's `tree`, then lends the walked file (`NumberedFile`, with its own words and
    /// its `FactSource`) to `consume`; the file's notes are written only under `NoteRequest::Wanted`. Returns a
    /// `WalkError` when the walk fails. Called once per file, one `dyn` call.
    fn visit(&mut self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, named: &[&FileRelation], project: &dyn FileProject, tree: &mut ryo_tree::FileTree, symbols: &mut Symbols, consume: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols)) -> Result<(), WalkError>;
}
/// The lent per-file view the engine fills from, for the whole visit (perf row 12: fill on first use).
pub trait FactSource {
    /// Fills one relation: every column of every row (one key's rows where `demand` names a key the language has a
    /// body for), each column handed whole to `out` from its pooled spare; returns `Answered(extent)`,
    /// `Partial(rows)` or `Refused(cause)`. At most once per relation per file.
    fn fill(&mut self, relation: ryo_relations::Relation, demand: &ryo_operators::Demand, words: &mut ryo_symbols::Dictionary, out: &mut dyn ryo_table::TableFill) -> FactAnswer;
    /// Writes each ordered schema into its own sink.
    fn named(&mut self, request: NamedRequest<'_, '_>, out: &mut [&mut dyn ryo_table::TableFill])
        -> Vec<Result<FileRows, WalkError>>;
    /// Renders one requested finding into the supplied file dictionary.
    fn render(&mut self, request: ryo_operators::RenderRequest<'_>, words: &mut ryo_symbols::Dictionary) -> Result<ryo_operators::RenderOutcome, WalkError>;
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
    /// Reads one project through every linked language, in the order `connections()` lists them, writing rows
    /// through `rows`: one `ProjectRequest` per language, whose notes are that language's own (`FileNote::Written` by
    /// it) and an empty `Bytes` for every other file, as build 139 (core adapter.rs:207); returns the answer or
    /// `LanguageError::Manifest`, also when a language hands back other observations than it was given or two
    /// languages name different unlisted manifests (core adapter.rs:221, :231). Called once per project.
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
    /// Writes every row of the relation for one file; it takes no demand, as every fill is whole (decision 12).
    fn fill(file: &mut <Self::Walk as Fillers>::File<'_>, words: &mut ryo_symbols::Dictionary, rows: &mut impl ryo_relations::Rows<<Self::Relation as RelationsItem>::Row>);
}
/// A relation a language can also fill for one key; key bodies are not required (decision 3).
pub trait KeyedFillItem: FillItem {
    /// The columns this item has a key body for, written by `fills!` from its key clauses, each checked against the
    /// catalog item's `RelationsItem::KEYS` when the language compiles; `filled_keyed` runs a body only for these.
    const KEYS: &'static [ryo_relations::Column];
    /// Writes the rows whose `column` holds `key`, and no other row; asked only by the private growth test's
    /// harness (the engine asks every fill whole).
    fn fill_key(file: &mut <Self::Walk as Fillers>::File<'_>, words: &mut ryo_symbols::Dictionary, column: ryo_relations::Column, key: ryo_table::CellWord, rows: &mut impl ryo_relations::Rows<<Self::Relation as RelationsItem>::Row>);
}
/// A manifest a language reads, as a collection member.
pub trait ManifestItem: declared::Manifest {
    /// The relation the manifest's rows fill.
    type Relation: ryo_relations::RelationsItem;
    /// What the language derives from it.
    type Derived: Send + Sync + 'static;
    /// The manifest's reader, which the `reads!` expansion builds from its fields.
    const READER: ManifestReader<Self::Relation, Self::Derived>;
}
/// How a language reads relation `R` from a project's manifests, once for the run.
pub struct ManifestReader<R: ryo_relations::RelationsItem, D = ()> {
    /// Writes the relation's rows alone, and the names it makes in the symbols.
    pub read: fn(&ManifestInput<'_, D>, &mut Symbols, &mut dyn ryo_relations::Rows<<R as RelationsItem>::Row>),
    /// The relation the rows are of.
    pub relation: core::marker::PhantomData<fn() -> R>,
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// Builds the one `LanguagePort` adapter over the linked languages and the kit. Called once by the edge.
pub fn factory::linked<I: Instruments>(languages: Languages, instruments: I) -> impl LanguagePort;
impl<W: WalkUseCase, I: Instruments> NumberedWalk<W, I> {
    /// Wraps a language's walk as the `WalkEngine` the engine calls, building the base of its fixed names once;
    /// `link!` hands it the kit. Returns `FixedNamesError` when the fixed names repeat or one is empty
    /// (decision 13).
    pub fn new(walk: W, instruments: I) -> Result<Self, FixedNamesError>;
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
    /// Makes the `FactSource` a walk lends as `FileFacts.facts`, over the language's per-file state and the kit the
    /// walk holds; its `fill` enters `language.fill.<relation>` with the rows out and the `Fill` outcome (decision 11).
    /// Called once per file by each walk.
    fn file_source<'a, 'f: 'a, W: Fillers, I: Instruments>(&self, file: &'a mut W::File<'f>, instruments: &'a I) -> impl FactSource + 'a;
    /// A fixed name's id: its place after the empty text in the file's own words (M13).
    fn fixed(&self, words: &ryo_symbols::Dictionary, word: FixedWord) -> ryo_symbols::TextId;
    /// Writes the tree's syntax errors as rows of the syntax-error relation.
    fn syntax_error_rows(&self, tree: &ryo_tree::FileTree, file: FileId, words: &mut ryo_symbols::Dictionary, rows: &mut impl ryo_relations::Rows<SyntaxErrorRow>);
    /// Runs one `FillItem` whole; answers `Written(Asked)`, or `Written(Whole)` where `demand` named a key.
    fn filled<I: FillItem>(&self, file: &mut <I::Walk as Fillers>::File<'_>, words: &mut ryo_symbols::Dictionary, demand: &ryo_operators::Demand, rows: &mut impl ryo_relations::Rows<<I::Relation as RelationsItem>::Row>) -> Fill;
    /// Runs one `KeyedFillItem`: `fill_key` and `Written(Asked)` for a key on a column of the item's own `KEYS` (a
    /// column it has a body for, build 139's `I::KEYS.contains(&column)`), else as `filled`.
    fn filled_keyed<I: KeyedFillItem>(&self, file: &mut <I::Walk as Fillers>::File<'_>, words: &mut ryo_symbols::Dictionary, demand: &ryo_operators::Demand, rows: &mut impl ryo_relations::Rows<<I::Relation as RelationsItem>::Row>) -> Fill;
}
// Re-exported so the nine import this crate alone: ryo_measure's `Instruments` and `InstrumentsOff`.
```

The macros a language writes, each with one arm:

| Macro | Arm | Expands to |
|---|---|---|
| `link!` | `link!(name, walk: W, project: P, instruments: I)` | `NumberedWalk::new(walk, instruments.clone()).map(\|walk\| LanguageConnection::new(LanguageName::from((name).to_string()), LanguageBuild::from(language_crate_version!().to_string()), walk, LinkedProject::new(project, instruments)))`: a `Result<LanguageConnection, FixedNamesError>` (decision 13) |
| `fills!` | `Item => Relation, walk(W) \|file, words, rows\| { .. }`, then `key(column) \|file, words, key, rows\| { .. }` per key body, as build 139 | `impl FillItem` (and `impl KeyedFillItem` with key bodies, its `KEYS` the clauses' columns); no demand reaches a body (decision 12); each key column checked against `RelationsItem::KEYS` |
| `reads!` | `Item => Relation, manifests(D) \|input, symbols\| model m: M = (source) { .. }` | `impl ManifestItem` with `READER: ManifestReader { read, relation }` |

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
pub struct NumberedFile<'a, F: FactSource + ?Sized = dyn FactSource + 'a> {
    /// The file's tree, written by the walk.
    pub tree: &'a ryo_tree::FileTree,
    /// The text symbol of each tree position (`NO_SYMBOL` where the kind is not spelled or the element is no leaf);
    /// empty unless `needs` names the syntax tree.
    pub words: &'a [ryo_relations::Symbol],
    /// The file's own words, cleared per file by the reader (M13); handed to ordinary fills and concrete renders.
    pub fact_words: &'a mut ryo_symbols::Dictionary,
    /// Independent layer for named rows, cleared before each file.
    pub named_words: &'a mut ryo_symbols::Dictionary,
    /// The field names of its tree.
    pub fields: &'a FieldNames,
    /// Whether the walk read the whole file.
    pub completeness: FileCompleteness,
    /// Notes for this file are lent until the visit ends.
    pub notes: &'a Bytes,
    /// The concrete file source keeps render dispatch static in the consumer.
    pub facts: &'a mut F,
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
    /// It wrote every row it could of what it says: the rows asked for, or the whole relation where a key was asked
    /// and it has no body for that key.
    Written(FillExtent),
    /// It wrote nothing, and why.
    Absent(ryo_relations::AbsenceCause),
}
/// How many of a relation's rows a fill wrote.
pub enum FillExtent {
    /// The rows it was asked for.
    Asked,
    /// Every row of the file though a key was asked: the language has no body for that key.
    Whole,
}
/// What `FactSource::fill` answers the engine.
pub enum FactAnswer {
    /// The rows were written: the rows asked for, or every row where a key was asked.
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
/// Why a walk failed; its `Display` is build 139's text, which a refused rule prints.
pub enum WalkError {
    /// The parser library failed ("the parser failed"); the walk's own answer.
    Library,
    /// The language does not read this file ("the language does not read this file"); what the numbered visit
    /// answers for any walk failure, as build 139 (numbered.rs:141).
    Unsupported,
}
/// The crate’s measuring points, each with a stable name through `From<LanguagePoint> for PointName`.
/// The instruments receive the stable names consumed by fixture assertions.
pub(crate) enum LanguagePoint {
    /// `language.walk`: one file's walk.
    Walk,
    /// `language.fill.<relation>`: one relation's fill.
    Fill(Relation),
    // and Vocabulary, Open, WalkSyntax, WalkTree, WalkModel, WalkRecognize, Consume, TokenWords, Notes, Named,
    // Projection(Relation), Project, ProjectEntries, ProjectResolve, ProjectFileRows, ProjectFileEntries,
    // ProjectContext, ProjectManifest, ProjectSpread, OpenLayer, WalkClear, VocabularyFreeze, WalkWriter,
    // WalkFinished
}
/// What the language that read a file wrote of it for the project, in the order of the files.
pub enum FileNote {
    /// No language wrote notes of the file.
    Unwritten,
    /// The notes of the file, which only the language that wrote them reads.
    Written {
        /// The language that wrote them, by its place among the linked ones.
        language: LanguageNumber,
        /// The notes.
        notes: Bytes,
    },
}
/// A language's place among the linked ones, in the order `connections()` lists them.
pub struct LanguageNumber(pub u32);
```

Every two-way answer is a two-variant enum (`Expansions`, `LanguageNaming`, `ProjectUse`, `FillCompleteness`,
`TextCarriage`, `WordForm`); no public line carries `Option`. The author library's former `Option` answers are named
enums (`DecodedText`, `FirstToken`, `KeyWordPush`, `ShapeClass`, `PreparedShapes`, `PlaceLookup`, `SymbolText`).
Each integration target compiles private test support. The library exports only its production API.

`FixedNamesError`, `WalkError`, `ProjectError` and `LanguageError` print build 139's texts (`Display` and `Error`):
"the fixed name at place {place} is the empty text", "the fixed name at place {again} is stated before, at place
{first}" (fixed_names/errors.rs:20-31); "the parser failed", "the language does not read this file" (walk/errors.rs);
"project context: {reason}", "a manifest does not parse: {reason}", "the language does not read a file's project
relations alone" (project/errors.rs); "a manifest failed: {reason}" (core language/errors.rs).

Shared vocabulary (FileVisit, FactSource, Fillers, WalkEngine and numbered file types) lives in domain/connection.
The inbound walk imports that vocabulary and defines NumberedWalk and its WalkEngine implementation in walk/numbered/value.rs.
The numbered.rs module contains declarations only. The crate root re-exports NumberedWalk.
The link factory passes walk and instruments to its fallible constructor.

The growth case owns distinct whole and keyed column sinks. Clear both for each comparison in the same visit.
collect_file clears once, projects tree relations, runs each real fill, keeps partials and propagates refusals.
The route cases own their private column sinks. In sorted traversal, finish the syntax digest and canonical IDs
before clearing and reborrowing the collector for semantic rows. Recorder and verifier use identical digest boundaries.
Project supplies ProjectFileRows to the erased per-file entry. Its generic provider writes directly into the concrete
sink. On success drain_into forwards typed rows in emission order and preserves relation, file, cause and missing kind
for partial reports. Discard the sink on failure. SourcePath and inventory FilePath lend their spelling through AsRef.
ProjectAnswer.consulted carries the original ProjectDependency for each read: its path and the digest of the bytes
actually used or Missing. ObservedEntries::as_slice lends the ordered observations.
Capture entry kinds separately. Preserve the fork digest bytes through the opaque DependencyFingerprint.
Convert its 16 bytes with u128::from_le_bytes and recover them with to_le_bytes for publication and replay.
Bytes::as_slice lends a ByteSlice from the owned buffer. The paired Vec conversions transfer ownership.

Local tests compare emitted rows, relation identity and manifest results against private sample data.

Private walk and project tests allocate their own column sinks.
Nested reads clear and reborrow it, checking rows through read/read_named. The project_rows helper runs resolution and
manifest readers even for an empty file list. The named corpus recorder writes the verifier’s sorted traversal.

The link macro's registration arm calls LanguageRegistration::register(name, build, numbered, project).
Return the registrar's associated Registered value. The ordinary link uses a registrar that builds LanguageConnection.
The execution registrar keeps the same provider with its file consumer and erases the composed whole-file entry.
Its worker opens open_typed once. TypedReader::visit forwards the numbered file to NumberedConsumer::consume
with a sized FactSource over the real Fillers state. The erased fixture reader delegates to the same worker visit.
Enter one render extent per operator step. Pull each reached input, render through the concrete source, intern
the file spelling in the same worker dictionary and emit immediately. Skip NotApplicable; stop at the first
Unsupported, provider error or sink refusal, retaining previous assignments. Allocate no request or result vector.

File fills use the lent fact dictionary. NumberedWalk interns the empty spelling, then the checked fixed names in
order and freezes the base. Each worker opens independent fact and named layers and clears both before a visit.
Bind the needed symbol suffix after filling the columns. For C columns count C takes and C submissions.
Construct text kinds from the walk’s spells. TokenLinks enumerates the provider’s actual ordered links.
Supply current reader presence and token-order availability. A reader override wins before native schema selection.
Use one NamedRequest over the surviving schemas in name order, with file.named_words and the lent Symbols.
Validate reply length before adopting any sink. Refuse every schema on mismatch with
`provider returned the wrong number of named tables`. Keep a named partial message by schema in this file.
Ordinary catalog and project partials retain typed Missing evidence.
Supply the vocabulary width to FileTreeWriter. Preserve no-fill on invalid coordinates. Decode embedded logical text
including WholeHost.
A generic traversal helper may use a recording writer. Complete walks classify fields and finish on the real writer.
Keep the 41 optional capability mappings and the separate baseline answer. Number fixed terms in DeclarationKind
iteration order with IntoEnumIterator in scope. Use the shared catalog membership bound on generic relation items.

The caller lends FileProject per visit. Keep scalar entry for single paths; entries observes an ordered batch
through the concrete bridge once per project phase. Section 5 keeps cross-file lookup reuse behind that bridge. The
Python one-worker CPU cell must improve beyond noise with identical membership rows. The gate
records remaining fastapi observe_entry instructions against 693.3 M. Cross-file dotted-path reuse remains open.
Section 7 uses whole general-relation fills. The I001 rewrite belongs to benchmarks; its fastapi one-worker target
is 0.22 s with 587 identical findings and 413 M Ir after subtracting F631 (control 1,354 M). A narrower import
relation or an extra language fill path has no agreed design.

The private allocation test runs its local reference parser on the same path and bytes. The test owns
its no-output writer and parser callback. Prepare storage before the measured window. Inside the window parse
the complete sample, record syntax acceptance, traverse implied nodes and diagnostics, visit each embedded
annotation once for either mapping, then box and drop the retained parse. The discard path keeps the position
stable and deposits no elements, names or diagnostic rows. Compare walked and parser blocks per sample.
Run the cases serially in an isolated executable with dhat as its
global allocator. Prepare inputs outside both windows.
For each sample pair three warmups, then measure 20 walked reads followed by 20 parser-only read_tree
traversals with the no-output builder in separate block-delta windows. Use identical path, bytes, file id and unwanted notes
and fields. Require walked blocks <= parser-only blocks. The allocating-library control passes and the greedy
per-element reader fails.

### 5.5 Contract checks

The nine languages implement `WalkUseCase` (with `Fillers`) and `ProjectUseCase`; the engine reaches both through the
`LanguageConnection` that `linked` builds. Two more traits of this crate are implemented elsewhere: `FileProject` by
inbound/lint and `LanguageRegistration` by edges/sdk. This crate therefore ships their shared promises as one test-only
crate with one macro per trait.

| Item | Value |
|---|---|
| Checks crate | `crates/outbound/idiomatic-sh-ryo-language-test`, library `ryo_language_test`, `publish = false`, depends on `idiomatic-sh-ryo-language` only (the tree, table, relations, symbols and operators names it needs come through this crate's re-exports) |
| Macros | `ryo_language_test::connection_cases!(<make>, <samples>)`: `<make>` is an expression that builds the language's `LanguageConnection` (each language writes `linked(QuietKit)` with its local no-op kit); `<samples>` is an expression for the language's own sample sources, a slice of (path, bytes) pairs. It is the one macro with a second argument (PATTERN 6.2 rule 5): only an implementer has files it reads. The promise is the same for every language; the expected answers of one language stay in that language's tests. `ryo_language_test::file_project_cases!(<make>)`: `<make>` builds a `FileProject` over a memory corpus. `ryo_language_test::language_registration_cases!(<make>)`: `<make>` builds a `LanguageRegistration`. |
| Implementers | `connection_cases!`: `ryo_python`, `ryo_typescript`, `ryo_rust`, `ryo_go`, `ryo_html`, `ryo_css`, `ryo_markdown`, `ryo_json`, `ryo_toml`, each one's private `WalkUseCase` (with `Fillers`) and `ProjectUseCase` types, through the `LanguageConnection` each hands in. `file_project_cases!`: inbound/lint's walk bridge and collection bridge. `language_registration_cases!`: edges/sdk's `LanguageRegistrations<K>`. |
| Not checked here | one language's rows, kinds, absence reasons or manifest rows (its own conformance, routes and behaviour tests); speed and allocation |

| Promise | Trait line it checks | Check |
|---|---|---|
| every node's span lies inside the file | `WalkUseCase::walk`: "writes its tree into `tree` in one pass" | `every_span_lies_inside_the_file` |
| every node's kind is below the language's kind count | `WalkUseCase::KIND_COUNT`: "so the caller's tree writer is sized once" | `every_kind_is_within_the_kind_count` |
| a sample the language recognises walks, and its file is lent once | `WalkUseCase::recognizes`; `NumberedReader::visit`: "Called once per file" | `a_recognised_sample_walks_and_is_lent_once` |
| the same bytes give the same tree and the same rows twice | `FactSource::fill`: "every column of every row" | `the_same_bytes_give_the_same_facts_twice` |
| a fill writes the columns of the relation asked and no other | `FactSource::fill`: "Fills one relation" | `a_fill_answers_only_what_was_asked` |
| a fill is whole whatever the demand | `FactSource::fill`: "every column of every row"; decision 12 | `a_fill_is_whole_whatever_the_demand` |
| a relation the language never answers is refused with its cause, the sink untouched | `Fillers::coverage`; `FactSource::fill`: "`Refused(cause)`" | `a_relation_never_answered_is_refused_with_its_cause` |
| coverage is the same before and after any file | `WalkEngine::coverage`: "known before any file" | `coverage_does_not_change_with_a_file` |
| a path the language does not read is refused and nothing is lent | `WalkUseCase::walk`: "`Unsupported` when it cannot read the file" | `a_path_the_language_does_not_read_is_unsupported` |
| an empty file walks without error | `WalkUseCase::walk`: "`WalkError::Library` when the parser fails" | `an_empty_file_walks_without_error` |
| notes are written only when wanted | `NumberedReader::visit`: "written only under `NoteRequest::Wanted`" | `notes_are_written_only_when_wanted` |
| named relations answer once per schema, in order | `FactSource::named`: "Writes each ordered schema into its own sink" | `named_answers_once_per_schema_in_order` |
| an empty project resolves and writes no row | `ProjectUseCase::resolve`: "returns what it derived or a `ProjectError`" | `an_empty_project_resolves_with_no_rows` |
| a batch of paths answers one state per path, in order | `FileProject::entries`: "observes an ordered batch" | `entries_answer_one_state_per_path_in_order` |
| a path answers the same state whether asked alone or in a batch | `FileProject::entry`, `FileProject::entries` | `entry_and_entries_agree` |
| a second ask of a path answers what the first did | `FileProject::entry`: memoised per corpus value | `a_path_answers_the_same_twice` |
| the search scope is the same on every call | `FileProject::search_scope` | `the_search_scope_does_not_change` |
| a registered language answers its registration | `LanguageRegistration::register`: "calls register(name, build, numbered, project)" | `register_answers_the_registration` |
| two names register independently | `LanguageRegistration::register` | `two_names_register_independently` |

The first thirteen checks run through `connection_cases!`, the next four through `file_project_cases!` and the last two
through `language_registration_cases!`. Each check is one `pub fn` generic over the engines the connection holds (or the
trait), and each macro expands to one `#[test]` per row of its trait, each with its own `<make>`. A language with no
manifests passes the project row with zero rows; a language whose `named_declarations` is empty passes the named row
with an empty request.

This crate also implements a trait of domain/relations: `ryo_relations::Rows` by `ColumnsWriter`, the sink every fill
writes its rows into. Dev-dependency `idiomatic-sh-ryo-relations-test`. In `src/domain/connection/service_test.rs`:
`ryo_relations_test::rows_cases!(<make ColumnsWriter over the column sinks of a local relation>)`, one call. The
promises are domain/relations' 5.5; what the writer stores stays this crate's own test.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-LANGUAGE-1 | The crate MUST offer one contract and one value: two traits and one `link!`; the engine and the local walk test MUST read the same `LanguageConnection`. | tests `a_connection_clones_and_answers_both_engines`, `linked_adapter_reports_connections_and_refusals` |
| REQ-LANGUAGE-2 | `visit` MUST walk a file once into the caller's tree, and every relation the language fills for that file MUST be filled from that one walk's file state (`Fillers::File`). | test `visit_parses_once_per_file` |
| REQ-LANGUAGE-3 | Columns, never rows, MUST cross: at most one fill per relation per file, each column whole, its buffer pooled (`TableFill::take`). | tests `a_fill_crosses_once_per_column`, `a_second_files_fill_allocates_no_column` |
| REQ-LANGUAGE-4 | A fill MUST be whole, as build 139 fills: every column of every row whatever the `Demand`, and a key body only where the demand names a key the item has a body for. | test `a_fill_writes_every_column_of_every_row` |
| REQ-LANGUAGE-5 | Every relation MUST have an answer: `coverage` is known before any file; a parser failure MUST be the walk's `WalkError::Library`, and the numbered visit MUST answer `WalkError::Unsupported` for any walk failure, as build 139 (numbered.rs:141), so a refused rule prints build 139's text. | tests `fails` (walk/use_case_test.rs, row `a_parser_that_fails_is_the_languages_failure`), `succeeds` (row `a_relation_a_language_never_answers_has_its_cause_before_any_file_is_walked`) |
| REQ-LANGUAGE-6 | The language MUST NOT own a tree layout, and MUST keep each file's own words as build 139 does: cleared per file, lent with the file; a fixed name is its place in the file dictionary. | test `a_fixed_word_is_its_place_in_each_languages_own_words` |
| REQ-LANGUAGE-7 | A named relation MUST be read as build 139's named path reads it, with no new mechanism: the caller hands `visit` the named relations of the programs that survived the screen and reads all surviving unique schemas in name order in one call (build 139's `supplier.named(schemas, ..)`, check_session.rs:1320-1350); `named` MUST write one `take`/`column` pair per `FileRelation.columns` entry, in that order, at most once per named relation per file, its Symbol cells in the named dictionary, and answer `Partial(message)` when rows are missing, which the caller keeps apart from the fills' partials (build 139's `named_partials`). `indent-region` (python) and `mention` (rust) are named relations of the language that owns each (owner D2). | test `a_named_relation_writes_its_declared_columns_in_order` |
| REQ-LANGUAGE-8 | The port MUST append every individually refused manifest with its author, keep readable rows and continue after a successful reply. Its project read MUST ask every linked language, give each only the notes it wrote (an empty `Bytes` for every other file), and MUST answer `LanguageError::Manifest` for a failed project operation, for observations a language hands back that differ from those it was given, and for two languages that name different unlisted manifests, with build 139's texts. | tests `each_language_reads_only_its_own_notes`, `the_port_refuses_two_languages_that_name_different_unlisted_manifests`, `the_port_refuses_a_changed_observation_receipt`, `succeeds`, `refuses` (project/use_case_test.rs) |
| REQ-LANGUAGE-9 | A language whose fixed names repeat or hold an empty name MUST be refused at link with its `FixedNamesError`, which prints build 139's text naming the places. | tests `a_language_whose_fixed_names_repeat_is_refused_at_link`, `Scenario: a vocabulary that states a fixed name twice is refused, naming it` (walk/numbered/value_test.rs) |

A named corpus recorder and verifier MUST share the sorted traversal of files and relations. Record into an empty
directory, verify, then change a row and require verification to fail. The local test accepts each catalog
folder and each owning walk declaration with dashes mapped to underscores. Reject unknown folders and require a
positive sample for each kind whose spells returns Carries. Inherit borrows the caller’s linked configuration.

ProjectContext MUST stably sort a lookup batch by path in ObservedEntries::new. Keep duplicates. A missing lookup,
duplicate or Unknown state yields Unknown. GivenProjectInventory preserves supplied order and completeness separately.
Call file_entries before file_rows. Languages receive the supplied repository tag and scope. They execute their own
project tools on the project caller, while the scheduler spreads engine jobs.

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

  Scenario: a fill is whole whatever the demand
    Given Demand::Columns naming a subset of a relation's columns, or Demand::Exists
    When the language fills the relation
    Then every column of every row is written, one column call per catalog column in order
    And the answer is Answered(Asked)

  Scenario: a missing filler stops the build
    Given a Filled relation added to the catalog that a language's Fillers has no function for
    When the language is compiled
    Then compilation fails until its Fillers function exists (it fills it or answers Fill::Absent)

  Scenario: a relation the language lacks is refused with its cause
    Given a relation whose Fillers function answers Fill::Absent(cause)
    When the engine fills it
    Then the answer is FactAnswer::Refused(cause) and the columns are as they were

  Scenario: a part the filler cannot read is a partial answer
    Given a filler that calls partial and then partial_at with different causes and missing values
    When the engine fills the relation
    Then the answer is FactAnswer::Partial with the exact first sentence and first missing value, including when partial_at comes first

  Scenario: a file the language does not read is refused
    Given a path the language does not recognise, named by no request
    When the reader visits it
    Then the answer is WalkError::Unsupported and nothing is lent

  Scenario: a named relation writes its declared columns
    Given two surviving declarations with separate sinks and independent named and ordinary words
    When the engine requests both schemas once through FactSource::named in each of two visited files
    Then the sink sees three take calls and three column calls, in the declared order
    And a file with rows missing answers FileRows::Partial with the tool's message

  Scenario: each language reads only its own notes
    Given two linked languages and a project whose files each language noted
    When the port reads the project
    Then each language's request holds its own notes and an empty Bytes for every other file

  Scenario: a successful mixed manifest reply keeps its rows and refusals
    Given one refused and one readable manifest and another linked language
    When the first language returns Ok(Resolved)
    Then keep its readable rows, tag the refused path with its author and read the next language

  Scenario: a failed project operation stops the project
    Given a language whose project read answers ProjectError::Manifest
    When the port reads the project
    Then the answer is LanguageError::Manifest with the language's reason

  Scenario: a language whose fixed names repeat is refused at link
    Given a walk whose vocabulary names one fixed name twice
    When it is linked
    Then link! answers FixedNamesError::Twice and no connection is made

  Scenario: a parser failure refuses the file as build 139
    Given a file the parser library cannot read
    When the language walks it
    Then the walk answers WalkError::Library
    And the reader's visit answers WalkError::Unsupported, printed "the language does not read this file"

  Scenario: two languages that name different unlisted manifests stop the project
    Given two linked languages whose project reads each name a different manifest the run does not list
    When the port reads the project
    Then the answer is LanguageError::Manifest with build 139's text

  Scenario: a fixed name is its place in the file's own words
    Given two languages linked together, each reader's words over its own base
    When Connection::fixed is asked for a fixed word in each
    Then the answer is the place after the empty text in that file's own words
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 3: general relations with columns decided at load, a loss build 139 carries (fastapi +12%, dagster +16 to +27%; M49; I001 evaluation is priced in upgrades.md section 7) | every fill whole, as build 139: the contract neither narrows nor widens the loss | `FactSource::fill(.., &Demand, ..)` |
| perf row 4: the project environment only for languages that use it (+25% CPU, +70 MiB without) | `WalkEngine::uses_project()`, declared once at link, read before any file | `ProjectUse` |
| perf row 5: one numbered column visit for all nine (15.78 to 14.40; hono 1.38 to 1.29) | `NumberedReader::visit` once per file, one hand-off shape for all nine | `NumberedReader::visit`, `TableFill::column` |
| perf row 12: fill on first use | `NumberedFile<F>.facts: &mut F` lent for the whole visit; `fill` per relation when a step first reads it | `FactSource::fill`, `fills_are_complete` |
| perf row 24: one provider call per file (dagster 13.18 to 12.33) | one `visit` per file; every relation filled from the same lent view; columns taken from the store's spare | `Fillers::File`, `TableFill::take` |
| perf row 31: provider facts read by binding and import rules (nine rules 1.82 to 0.87 s) | one fill function per `Filled` relation of the catalog, generated | `Fillers::<relation>` |
| perf row 33: child ids placed by parent; model and fact columns deferred (1.83 to 0.70) | the walk writes the tree in one pass through `TreeWrite`; fact and model columns built only inside a fill | `WalkUseCase::walk(.., &mut FileTreeWriter, ..)` |
| perf row 39: native reads as columns; text cells to symbol ids through a word cache (Django 16.29 to 13.93) | whole columns, one `TableFill::column` call each; each file's words stay the reader's and the store translates a lent column once (M13) | `NumberedFile.fact_words` |
| perf row 44: facts as columns; one parse per file (Django 32.46 to 28.08) | one `visit` per file holds the parse; `fill` writes columns | `NumberedReader::visit`, `FactSource::fill` |
| perf row 45: 21 rules as per-candidate checks (19.93 to 15.00) | the contract is neutral to rule text | nothing |
| perf row 56: heavy rules start from a cheap decisive test on a filled fact (dagster suppression 2.651 to 0.680 s) | `fragments/noqa-ranges.ryoql` reads `indent-region`, which python declares as a named relation (owner D2), read once per file on the named path; gate-outcome.md section 8.4's Ruff suppression cell on dagster measures it | `WalkUseCase::named_declarations`, `FactSource::named` |

| Mechanism it must not change | Why |
|---|---|
| M13: each file's own words are the reader's per-file `Dictionary`, cleared per file and lent as `NumberedFile.fact_words`; the store translates a lent Symbol column once per column through the word cache | perf row 39; no interning into the run's layer per cell |
| M49: a fill writes every column of every row, as build 139's `Wanted::Whole` fill | no measurement or owner ask carried a narrowed fill; upgrades.md section 7 targets I001 evaluation |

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
| each per-step point but `language.projection.<relation>` (entered by the private projection driver alone, which no lint path calls), with `InstrumentsOff` | measured beside the new tree on fastapi and dagster (and hono, ripgrep for the per-file walk points) | +0.2% instructions or less |
| findings on the twelve workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::linked` | `Languages` (plain data), `I: Instruments` | edges/sdk, edges/cli |
| `NumberedWalk::new` | `W: WalkUseCase`, `I: Instruments`; answers `Result<Self, FixedNamesError>` | `link!`, in each language |
| `Connection::file_source` (a call, once per file) | the language's `Fillers::File`, `&I` the kit the walk holds | each language's walk |
| `LinkedProject::new` | `P: ProjectUseCase`, `I: Instruments` | `link!`, in each language |
| `LanguageConnection::new` | `LanguageName`, `LanguageBuild`, `W: WalkEngine`, `P: ProjectEngine` | `link!` |
| `ConnectionService`, the 14 author services | nothing; made by `Default` (no state) | the nine languages and the `fills!` expansion |
| the private projection driver (a call each) | `&impl Instruments`, the caller's kit | this crate’s points test |
| Private test language | test-local engines and instruments | allocation, points and benchmark targets |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a tree or a column buffer of its own | the caller's `FileTree`; the sink's pooled columns (`TableFill::take`) |
| a dictionary beyond the reader's per-file words over its base (M13) | lent with the file |
| the disk | `&dyn FileProject` |
| a store, a clock, a global, an environment variable | through the constructors |
| an `Instruments` adapter or a real tool | the kit through the constructors |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the kit's `RYO_ROUTES_RECORD`, `RYO_ROUTES_CORPUS`, `RYO_ROUTES_CORPUS_NAME` env reads (F11) | The snapshot binary owns regeneration; frozen cases verify both fixture and named-corpus inputs. |
| `RYO_X_FILLS` (the spike fill counters) | left behind |
| `WalkRequest.explicit: bool` and the other bools | named types (`LanguageNaming`, ...) set from data |

| Measuring point | Where it is entered | Rows in / out |
|---|---|---|
| `language.vocabulary` | `NumberedWalk::new`, the vocabulary asked once | no |
| `language.vocabulary.freeze` | `NumberedWalk::new`: `Dictionary::freeze` of the base of fixed names | no |
| `language.open` | `WalkEngine::open`, per worker | no |
| `language.open.layer` | `open`: `FrozenDictionary::layer`, the reader's per-file words | no |
| `language.walk` | `NumberedReader::visit`; outcomes walked, `WalkError::Library`, `WalkError::Unsupported` | out |
| `language.walk.clear` | `visit`: `Dictionary::clear` of the file's own words | no |
| `language.walk.writer` | `visit`: `FileTree::writer(KIND_COUNT)` | no |
| `language.consume`, `language.token_words`, `language.notes` | `visit`, per file | out |
| `language.walk.syntax`, `language.walk.tree`, `language.walk.model`, `language.walk.recognize`, `language.walk.finished` | entered by the neutral fixture, inside its walk, through the kit its walk holds (`.finished` around `FileTreeWriter::finished`); by the fixture language in this crate's points test | out |
| `language.fill.<relation>` | the `FactSource` made by `Connection::file_source`, around each fill; outcomes `Fill::Written`, `Fill::Absent` | out: rows |
| `language.named` | the lent `FactSource`, per surviving named batch | out |
| `language.projection.<relation>` | The private point test projects each declared relation and checks its recorded extent. | out |
| `language.project`, `language.project_entries` | `LanguagePort::project`, `project_entries` | out |
| `language.project.resolve`, `language.project.file_rows`, `language.project.file_entries` | `LinkedProject`, around the project use case's calls | out |
| `language.project.context`, `language.project.manifest`, `language.project.spread` | entered by the neutral fixture, inside its project read, through the kit its project contract holds; by the fixture language in this crate's points test | out |

Places with deliberately no point (per cell, row, element or token; measured out of process by crate): one token word
inside the walk's loop; one row of a fill (`Rows::write`); one projected row; `reads_manifest` of one path;
`Languages::reads` (which language reads a path); the author library's 14 unit services.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | One per-file contract and one linked language; where `indent-region` and `mention` live | yes: the walk is the one per-file contract (`ParseUseCase` and its twins go); "named" relations are kept; `indent-region` and `mention` leave the engine's catalog, and the language that owns each (python, rust) declares it as a named relation, read on build 139's named path (`supplier.named(schemas, ..)` for the programs that survived the screen, partials kept apart, check_session.rs:1320-1350), no new mechanism (REQ-LANGUAGE-7; mechanisms.md M51) | Accepted | owner (D2): "2. no fix it right now"; the leak rule quoted on languages/sheet.md 5L: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates" |
| 2 | Whose type the tree is | domain/tree's `FileTree`, named here and handed in (`NodeTable` goes) | Made | generics through nine languages cost too much, and the language no longer imports the store |
| 3 | Keys | stated once, by the catalog item (`fills!` checks each key clause against `RelationsItem::KEYS`); key bodies are not required; an item's `KeyedFillItem::KEYS` lists the columns it has a body for, and `filled_keyed` runs a body only for those, as build 139 (`I::KEYS.contains(&column)`, fillers/service.rs:93) | Made | no engine code asks a key; a catalog key with no body is answered whole (`Written(Whole)`), never empty |
| 4 | One "what is wanted" type | operators' `Demand` and render types, named here, not redefined | Accepted | one definition per concept |
| 5 | The two `dyn` crossings that remain | one `dyn` call per file and one per relation fill, accepted | Accepted | nine languages are held in one run-time list |
| 6 | Project row dispatch | ProjectUseCase::file_rows accepts a generic sink. ProjectEngine::file_rows takes concrete ProjectFileRows. Only project-wide entries dispatch through dyn RowWriter. | Measured | warm and one-edit CPU cells hold the project path |
| 7 | May the language import the store | no longer asked: the tree is a domain crate, so the language imports no outbound crate | Settled | decision 2 removed the edge |
| 8 | The nine languages import this crate alone, through its re-exports | yes | Accepted | one import per language; no SDK re-export |
| 9 | `walk_file`, `buffers`, `project_structure` serve only the kit and tests | replaced by `open` then `visit` | Accepted | one execution path for engine and kit |
| 10 | What the project's population hands the language | `ProjectToRead.notes` holds each file's `FileNote` (its writer by `LanguageNumber`, as build 139's `FileNotes`); the linked adapter makes one `ProjectRequest` per language with that language's notes alone and an empty `Bytes` for every other file | Made | a language refuses another language's notes, so it must be given its own only, as build 139's adapter does (core adapter.rs:26-51) |
| 11 | Test visibility | Zero Cargo features and zero test exports. | Settled | Owner D8 |
| 12 | What a fill writes | every column of every row, as build 139 (`packet.rs:210`, `:251`); the engine asks every fill whole; `Demand` still reaches `Fillers::<relation>` and `filled`, and a key body runs only for a key the private growth test's harness asks; a `FillItem` body takes no demand (M49) | Made | a narrowed fill changed the hottest loop with no measurement and no owner ask; perf upgrades.md section 7 targets I001 evaluation |
| 13 | Moved code that stopped on an invalid state | a typed outcome: `NumberedWalk::new`, `link!` and the nine `linked` answer `Result<_, FixedNamesError>`, which prints build 139's texts (5.4); the private reads named in moves.tsv rows of decoded, elements and the project steps answer a value | Made | build 139 stopped with `expect`, which the workspace denies (`expect_used`), and `panic` and `indexing_slicing` fail under `-D warnings`; no waiver is allowed |
| 14 | A parser failure through the numbered walk | the walk answers `WalkError::Library`; the numbered visit answers `WalkError::Unsupported` for any walk failure, as build 139 (numbered.rs:141), so a refused rule prints "the language does not read this file" | Made | the code's way: any other text changes the answer of every rule refused in that file |
| 15 | How findings’ texts are rendered | Compose the execution consumer with the concrete numbered walk before erasing the linked entry. Enter one measured step. Render, intern and emit each reached row immediately; skip NotApplicable and stop on the first provider or sink refusal. | Made | packet.rs:477-484 and finish.rs:2359-2362 preserve first error and word assignments |
| 16 | How a walk makes the `FactSource` it lends | `Connection::file_source(file, &I)`, public, taking the kit the walk holds | Made | all nine walks call it (build 139's public `fillers::file_source`), and only it sees a fill's rows and answer |
| 17 | Test scope | Local mocks exercise only this crate. Probes compose the language listing. Tests assert language behavior with locally defined doubles for dependencies. The promises the nine languages share are shipped as `idiomatic-sh-ryo-language-test` (section 5.5), and each language runs them. | Settled | D8: “Every single crate needs to be self-contained.” |
| 18 | Case storage | Each case owns its local column mock. Growth uses separate whole and keyed sinks. | Settled | D8 |
| 19 | Allocation comparison | A private test compares the numbered walk against its local parser on identical samples. | Settled | D8 |
| 20 | Projection points | Private projection tests inject a local point log. | Settled | D8 |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the two `dyn` calls per column (`take`, `column`) against build 139's lent buffers | build bead ryo-fmx3.1.13.23.5.15 | not measured; the gate's CPU cells hold it |
| `tm check` at the tip given the ui-case minimum, the allocation-test template, the collection-members item trait and the default-method rule | build bead ryo-fmx3.1.13.23.5.15 | all four contradict build 139's files |
| `check-types.py` reports `ryo_language::UNAVAILABLE_CAPABILITY` as defined nowhere | checks | it is a `pub const`, which the script's definition pattern does not take |
| Cross-file memo keyed by dotted path | Python CPU gate at one worker | FileProject is lent per visit; record remaining fastapi instructions against 693.3 M Ir at observe_entry (upgrades.md 5.6). |
| I001 evaluation residual | Benchmark gate, upgrades.md §7.6 | Price excess over 413 M Ir on fastapi; keep general fills and record the excess as OWED. |
