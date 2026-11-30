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

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_language::inbound::use_cases::walk::interface: what a language implements, through link!
pub trait WalkUseCase: Fillers {
    type Scratch: Default + Send + 'static;
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition;
    fn source_words(&self) -> SourceWords;
    fn skips(&self) -> &'static [SkippedDirectory];
    fn capabilities(&self) -> &'static [ryo_relations::OptionalCapability];
    fn uses_project(&self) -> ProjectUse;
    fn named_declarations(&self) -> &'static [FileRelation];
    fn includes_expansions(&self, relation: ryo_relations::Relation) -> ryo_relations::Expansions;
    fn unknown_reasons(&self) -> &'static [ryo_relations::UnknownName];
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_>;
    /// Once per file: parse it, write its tree into the writer, lend the file to `visit`.
    fn walk(&self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, tree: &mut ryo_tree::FileTreeWriter<'_>,
        scratch: &mut Self::Scratch, visit: &mut dyn FileVisit) -> Result<(), WalkError>;
}
pub trait Fillers: Send + Sync + 'static {
    type File<'f>: Send where Self: 'f;
    /// One per catalog relation, generated: at most once per relation per file.
    fn <relation>(file: &mut Self::File<'_>, words: &mut ryo_symbols::Dictionary, demand: &ryo_operators::Demand,
        rows: &mut impl ryo_relations::Rows<Row>) -> Fill;
    fn coverage(relation: ryo_relations::Relation) -> Coverage;
    fn vocabulary() -> WalkVocabulary;
    fn spells(kind: ryo_tree::KindBits) -> TextCarriage;
    fn completeness(file: &Self::File<'_>) -> FileCompleteness;
    fn fills_are_complete(file: &mut Self::File<'_>) -> FillCompleteness;
    fn named(file: &mut Self::File<'_>, request: NamedRequest<'_, '_>, out: &mut dyn ryo_table::TableFill)
        -> Result<FileRows, WalkError>;
    fn notes(file: &mut Self::File<'_>, tree: &ryo_tree::FileTree, bytes: ByteSlice<'_>, out: &mut Bytes);
    fn render(file: &mut Self::File<'_>, requests: ryo_operators::RenderRequests<'_>,
        words: &mut ryo_symbols::Dictionary) -> Result<ryo_operators::RenderOutcomes, WalkError>;
}
// ryo_language::inbound::use_cases::project::interface
pub trait ProjectUseCase: Send + Sync {
    type Derived: Send + Sync + 'static;
    fn manifests(&self) -> &'static [ManifestName];
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;
    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError>;
    fn project_entries(&self, request: &ProjectRequest, out: &mut ProjectEntries);
    fn file_entries(&self, request: &ProjectRequest, file: FileId, bytes: &Bytes, out: &mut ProjectEntries);
    fn file_rows(&self, request: &ProjectRequest, file: FileId, bytes: &Bytes, observed: &ObservedEntries,
        symbols: &mut Symbols, rows: &mut dyn ryo_relations::RowWriter) -> Result<Resolved, ProjectError>;
    fn <manifest relation>(&self) -> Support<ManifestReader<Item, Self::Derived>>;
}
// what the engine calls: the erased twins and the per-file view
pub trait WalkEngine: Send + Sync {
    fn coverage(&self, relation: ryo_relations::Relation) -> Coverage;
    fn vocabulary(&self) -> WalkVocabulary;
    fn open(&self) -> Box<dyn NumberedReader + '_>; // once per worker
    /* recognizes, source_words, skips, capabilities, uses_project, named_declarations, projections,
       includes_expansions, unknown_reasons, configuration_identity, spells, kind_count */
}
pub trait NumberedReader {
    fn visit(&mut self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, named: &[&FileRelation],
        project: &dyn FileProject, tree: &mut ryo_tree::FileTree, symbols: &mut Symbols,
        consume: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols)) -> Result<(), WalkError>;
}
pub trait FactSource {
    fn fill(&mut self, relation: ryo_relations::Relation, demand: &ryo_operators::Demand,
        words: &mut ryo_symbols::Dictionary, out: &mut dyn ryo_table::TableFill) -> FactAnswer;
    fn named(&mut self, request: NamedRequest<'_, '_>, out: &mut dyn ryo_table::TableFill) -> Result<FileRows, WalkError>;
    fn render(&mut self, requests: ryo_operators::RenderRequests<'_>, words: &mut ryo_symbols::Dictionary)
        -> Result<ryo_operators::RenderOutcomes, WalkError>;
    fn notes(&mut self, tree: &ryo_tree::FileTree, bytes: ByteSlice<'_>, out: &mut Bytes);
    fn completeness(&self) -> FileCompleteness;
    fn fills_are_complete(&mut self) -> FillCompleteness;
}
pub trait ProjectEngine: Send + Sync { /* coverage, manifest_names, primary_role, project, project_entries,
                                          file_entries, file_rows */ }
```

The author library's 14 concept traits (`Builders`, `Decoded`, `ElementReads`, `ExpansionMarks`, `Files`, `Flow`,
`Keys`, `Names`, `Notes`, `ProjectContext`, `Shapes`, `SymbolTable`, `Targets`, `Trees`) are listed method by method
in api.txt; each is implemented by its unit service, made by `Default`.

### 5.2 Ports (what the crate needs or implements)

```rust
// the outbound port application/project, inbound/lint and inbound/validate hold; one adapter: factory::linked
pub trait LanguagePort: Send + Sync {
    fn connections(&self) -> &[LanguageConnection];
    fn kind_vocabularies(&self) -> ryo_relations::KindVocabularies;
    fn linked(&self) -> LinkedNames;
    fn project(&self, project: &ProjectToRead<'_>, symbols: &mut Symbols, rows: &mut dyn ryo_relations::RowWriter)
        -> Result<ProjectAnswer, LanguageError>;
    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries;
    fn reads_manifest(&self, path: &FilePath) -> ManifestReading;
    fn unknown_reasons(&self) -> UnknownReasons;
}
// collection members a language declares
pub trait FillItem {
    type Relation: ryo_relations::RelationsItem;
    type Walk: Fillers;
    fn fill(file: &mut <Self::Walk as Fillers>::File<'_>, words: &mut ryo_symbols::Dictionary,
        demand: &ryo_operators::Demand, rows: &mut impl ryo_relations::Rows<<Self::Relation as RelationsItem>::Row>);
}
pub trait KeyedFillItem: FillItem { /* fill_key(file, words, Column, CellWord, rows) */ }
pub trait ManifestItem: declared::Manifest {
    type Relation: ryo_relations::RelationsItem;
    type Derived: Send + Sync + 'static;
    const READER: ManifestReader<Self::Relation, Self::Derived>;
}
```

### 5.3 Factories (how an edge builds it)

```rust
pub fn factory::linked<I: Instruments>(languages: Languages, instruments: I) -> impl LanguagePort;
impl<W: WalkUseCase, I: Instruments> NumberedWalk<W, I> { pub fn new(walk: W, instruments: I) -> Self; } // a WalkEngine
impl<P: ProjectUseCase, I: Instruments> LinkedProject<P, I> { pub fn new(project: P, instruments: I) -> Self; } // the ProjectEngine
impl LanguageConnection {
    pub fn new<W: WalkEngine + 'static, P: ProjectEngine + 'static>(name: ryo_relations::LanguageName,
        build: LanguageBuild, walk: W, project: P) -> LanguageConnection; // link! calls it
}
pub trait Connection { // ConnectionService, made by Default; the nine and the fills! expansion call it
    fn fixed(&self, words: &ryo_symbols::Dictionary, word: FixedWord) -> ryo_symbols::TextId;
    fn syntax_error_rows(&self, tree: &ryo_tree::FileTree, file: FileId, words: &mut ryo_symbols::Dictionary,
        rows: &mut impl ryo_relations::Rows<SyntaxErrorRow>);
    fn filled<I: FillItem>(&self /* , .. */) -> Fill;
    fn filled_keyed<I: KeyedFillItem>(&self /* , .. */) -> Fill;
}
pub use ryo_measure::instruments::interface::Instruments; // so the nine import this crate alone
pub use ryo_measure::instruments::service::InstrumentsOff;
```

### 5.4 Key types

```rust
pub struct Languages(pub Vec<LanguageConnection>);
impl LanguageConnection { // Clone; shares its engines
    pub fn name(&self) -> &ryo_relations::LanguageName;
    pub fn build(&self) -> &LanguageBuild;
    pub fn walk(&self) -> &dyn WalkEngine;
    pub fn project(&self) -> &dyn ProjectEngine;
}
pub struct NumberedFile<'a> {
    pub tree: &'a ryo_tree::FileTree,
    pub words: &'a [ryo_relations::Symbol],
    pub fact_words: &'a mut ryo_symbols::Dictionary, // the file's own words, cleared per file
    pub fields: &'a FieldNames,
    pub completeness: FileCompleteness,
    /* notes, facts: &'a mut dyn FactSource */
}
pub enum Coverage { Answers, Absent(ryo_relations::AbsenceCause), Elsewhere }
pub enum Fill { Written(FillExtent), Absent(ryo_relations::AbsenceCause) }
pub enum FillExtent { Asked, Whole }
pub enum FactAnswer { Answered(FillExtent), Partial(PartialRows), Refused(ryo_relations::AbsenceCause) }
pub enum FileRows { Complete, Partial(ToolMessage) }
pub enum SourceWords { Declared { identifier: &'static dyn IdentifierTest, columns: &'static [DeclaredColumn] }, Undeclared }
pub enum FillCompleteness { Complete, Incomplete }
pub enum WalkError { Library { reason: ToolMessage }, Unsupported }
pub enum LanguagePoint { Vocabulary, Open, Walk, /* .. */ Fill(Relation), Projection(Relation), /* .. */ ProjectSpread }
```

Every two-way answer is a two-variant enum (`Expansions`, `LanguageNaming`, `ProjectUse`, `FillCompleteness`,
`TextCarriage`, `WordForm`); no public line carries `Option`. The author library's former `Option` answers are named
enums (`DecodedText`, `FirstToken`, `KeyWordPush`, `ShapeClass`, `PreparedShapes`, `PlaceLookup`, `SymbolText`).
`impl Rows<Row>` is generic, not `dyn`, so a row costs no indirect call. The conformance kit is listed whole behind
`fixtures`, every primitive and `Option` given a named type (`NodePlace`, `ExpectedName`, `ExpectedReason`,
`ExpectedPath`, `ExpectedSpan`, `ExpectedFlag`, `WalkSource`, `FixtureShape`, `FixtureOracle`, ...); the kit holds no
cells: `contract::Collect` writes through ryo_table's fixture `CountingStore` and reads back through `Collect::read`
(`CollectedReader`: `TableRead`, `ColumnRead`). `LanguagePoint` has 22 points and its `From<LanguagePoint> for PointName`.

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
