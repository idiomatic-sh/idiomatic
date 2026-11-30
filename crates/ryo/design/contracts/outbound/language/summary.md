# language: one page
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): the author library's values get build 139's producers: `Default` for `Elements`, `RetainedKeyIndex`, `ShapeIndex`, and `Trees::lossless(builder, start)` (was private), so a language can make what `ElementReads`, `Keys`, `Shapes` and `Trees` take.
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `LanguagePort::{relations, supports}` and `RelationList`, `Answers`, `RelationAnswer`, `Absence` go (describe's relation use cases were their only callers); the linked adapter and the fake lose them. Sections below that name them are the record.

REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.152; review.md beside the sheet): the language port and its answers are listed as a port; what the nine build has its fields and constructors; the macros and the test kit sit in primitive files; the free functions are methods or constructors (`Connection`, `LanguageConnection::new`, `CheckedNames::try_from`); and, as build 139 does (mechanisms.md M13), each file's words stay the reader's own, lent as `NumberedFile.fact_words`, so `fixed_ids` and `FixedIds` go. Decision 11 below is new.

**What it does.** The contract every language (python, go, rust and the other six) implements: recognise a file, walk
it into a tree, fill its relations when a rule asks, read the repository's manifests; plus the one value a linked language is.

**Where that code is today.** The crate `crates/language` (11,259 lines without tests, 392 public items, 24 traits),
plus three more homes: core (`LanguagePort`, `LanguageConnection`), the SDK (`Language`, the macros) and the executor
(`Linked`). The engine never calls the walk a language implements; it reads each one through a second copy.



**How it is measured.** Its services take the measuring kit through `new` (`factory::linked`, `NumberedWalk::new`, `LinkedProject::new`; RECHECK 29 Nov: J3) and call it at 22 named points (`language.vocabulary`, `language.open`, `language.walk`, `language.walk.syntax`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// What a language implements, through `link!`. Two traits; nothing else. Both are named by their full paths
// (ryo_language::inbound::use_cases::{walk,project}::interface, TM 28 Nov), each an SDK-facing contract with a fixtures/contract.rs.
pub trait WalkUseCase: Fillers {
    /// Once per run: which files it reads, and what it promises.
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition;   // Named | Detected
    fn source_words(&self) -> SourceWords;   // also skips, capabilities, uses_project, named_declarations, ..
    /// Once per file: parse it, write its tree into the store's writer, lend the file to `visit`.
    fn walk(&self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, tree: &mut FileTreeWriter<'_>,
            scratch: &mut Self::Scratch, visit: &mut dyn FileVisit) -> Result<(), WalkError>;
}
pub trait Fillers: Send + Sync + 'static {
    /// At most once per relation per file, when a rule first reads it (one per catalog relation, generated).
    fn <relation>(file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<<Relation>Row>) -> Fill;  // STUB 28 Nov: the relation's own row
    /// Once per run: does this language answer the relation, never, or does another part?
    fn coverage(relation: Relation) -> Coverage;
}
pub trait ProjectUseCase: Send + Sync {
    /// Once per run, for the four languages with manifests (and `file_rows` once per project file).
    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError>;
}
// What the engine holds: one value per linked language, made only by `link!`; a list of them (`Languages`) becomes the
// `LanguagePort` through its one adapter: `ryo_language::outbound::language::factory::linked(languages, instruments) -> impl LanguagePort` (RECHECK 29 Nov: J3: the kit added).
pub struct LanguageConnection { .. }   // name(), build(), walk() -> &dyn WalkEngine, project() -> &dyn ProjectEngine
// What the engine calls: the erased twin of the walk.
pub trait WalkEngine: Send + Sync {
    /// Once per run: the metadata above, and the language's fixed names reserved in the run's dictionary.
    fn coverage(&self, relation: Relation) -> Coverage;
    fn open(&self) -> Box<dyn NumberedReader + '_>;   // once per worker
}
pub trait NumberedReader {
    /// Once per file: walk into the tree the caller hands in, lend the walked file to `consume`.
    fn visit(&mut self, request: WalkRequest<'_>, needs: RelationNeeds<'_>, named: &[&FileRelation], project: &dyn FileProject,
             tree: &mut FileTree, symbols: &mut Symbols, consume: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols)) -> Result<(), WalkError>;
}
pub trait FactSource {
    /// At most once per relation per file: each column handed whole to the sink, only demanded ones filled.
    fn fill(&mut self, relation: Relation, demand: &Demand, words: &mut Dictionary, out: &mut dyn TableFill) -> FactAnswer;
}
pub enum Coverage { Answers, Absent(AbsenceCause), Elsewhere }
pub enum SourceWords { Declared { identifier: &'static dyn IdentifierTest, columns: &'static [DeclaredColumn] }, Undeclared }
// TM 28 Nov: no bool anywhere: Expansions, LanguageNaming, ProjectUse, FillCompleteness, TextCarriage, WordForm are two-variant enums.
pub enum FileRows { Complete, Partial(ToolMessage) }        // what `named` says of a file-scope relation
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
pub trait Builders {
    fn decoded_token(&self, &mut TableBuilder<'_>, ryo_tree::KindBits, ryo_table::Offset, ryo_table::Offset, ryo_table::NameText<'_>);
    fn diagnose(&self, &mut TableBuilder<'_>, ryo_relations::ReportText<'_>, ryo_table::Offset, ryo_table::Offset);
    fn enter_node(&self, &mut TableBuilder<'_>, ryo_tree::KindBits, ryo_table::Offset);
    fn leave_node(&self, &mut TableBuilder<'_>, ryo_table::Offset);
    fn node_property(&self, &mut TableBuilder<'_>, ryo_tree::PropertyId, ryo_table::NameText<'_>);
    fn node_property_fmt(&self, &mut TableBuilder<'_>, ryo_tree::PropertyId, Arguments<'_>) -> Result;
    fn table_builder<'a>(&self, &'a mut Elements, &'a mut Symbols, ByteSlice<'a>) -> TableBuilder<'a>;
    fn token(&self, &mut TableBuilder<'_>, ryo_tree::KindBits, ryo_table::Offset, ryo_table::Offset);
}
pub trait Decoded {
    fn binary64_text<'b>(&self, FloatBits, &'b mut FloatBuffer) -> ryo_table::NameText<'b>;
    fn decoded_at<'e>(&self, &'e Elements, ryo_table::Position) -> DecodedText<'e>;
    fn exact_digits(&self, ryo_table::NameText<'_>, FloatBits) -> ryo_relations::Flag;
    fn property_at<'e>(&self, &'e Elements, ryo_table::Position, ryo_tree::PropertyId) -> DecodedText<'e>;
}
pub trait ElementReads {
    fn children<'e>(&self, &'e Elements, ryo_table::Position) -> Children<'e>;
    fn diagnostic_count(&self, &Elements) -> ryo_table::Count;
    fn diagnostics<'e>(&self, &'e Elements) -> impl Iterator<Item = ryo_tree::Diagnostic<'e>> + 'e;
    fn end_at(&self, &Elements, ryo_table::Position) -> ryo_table::Offset;
    fn end_of(&self, &Elements) -> ryo_table::Position;
    fn first_token_text(&self, &Elements, ryo_table::Position) -> FirstToken;
    fn flags_at(&self, &Elements, ryo_table::Position) -> ryo_tree::Flags;
    fn kind_at(&self, &Elements, ryo_table::Position) -> ryo_tree::KindBits;
    fn last_at(&self, &Elements, ryo_table::Position) -> ryo_table::Position;
    fn ordinal_at(&self, &Elements, ryo_table::Position) -> ryo_tree::ChildOrdinal;
    fn parent_at(&self, &Elements, ryo_table::Position) -> ryo_table::Position;
    fn positions(&self, &Elements) -> impl Iterator<Item = ryo_table::Position>;
    fn start_at(&self, &Elements, ryo_table::Position) -> ryo_table::Offset;
    fn text_at(&self, &Elements, ryo_table::Position) -> ryo_relations::Symbol;
}
pub trait ExpansionMarks {
    fn adopt(&self, &mut TableBuilder<'_>, ryo_table::Position);
    fn mark_expansion(&self, &mut TableBuilder<'_>, ryo_table::Position, ryo_table::Position, ryo_tree::ExpansionId);
    fn release(&self, &mut TableBuilder<'_>);
}
pub trait Files {
    fn primary_role_from_manifests(&self, SourcePath<'_>, impl Iterator<Item = ManifestName>) -> PrimaryFileRole;
}
pub trait Flow {
    fn flow_edge_word(&self, FlowEdgeKind) -> ryo_table::NameText<'static>;
    fn flow_step_word(&self, FlowStepKind) -> ryo_table::NameText<'static>;
}
pub trait Keys {
    fn clear_keys<Class, Word>(&self, &mut RetainedKeyIndex<Class, Word>);
    fn intern_key<Class, Word>(&self, &mut RetainedKeyIndex<Class, Word>, ryo_table::Position) -> ryo_table::Position where Word: Hash + Eq + Clone;
    fn push_key_word<Class, Word>(&self, &mut RetainedKeyIndex<Class, Word>, Word) -> KeyWordPush;
}
pub trait Names {
    fn begin_name(&self, &Symbols) -> NameStart;
    fn derived_of<'s>(&self, &'s Symbols) -> &'s Bytes;
    fn end_name(&self, &mut Symbols, ByteSlice<'_>, NameStart) -> ryo_relations::Symbol;
    fn name_count(&self, &Symbols) -> ryo_table::Count;
    fn places_of<'s>(&self, &'s Symbols) -> &'s [ryo_relations::NamePlace];
    fn push_name(&self, &mut Symbols, ByteSlice<'_>, ryo_relations::Symbol);
    fn push_span(&self, &mut Symbols, ByteSlice<'_>, ryo_table::Offset, ryo_table::Offset);
    fn push_text(&self, &mut Symbols, ryo_table::NameText<'_>);
}
pub trait Notes {
    fn has_noted_words(&self, &Symbols) -> Noted;
    fn note_of(&self, &Symbols, ryo_relations::Symbol) -> NameNote;
    fn note_word(&self, &mut Symbols, ryo_table::CellWord);
    fn set_note(&self, &mut Symbols, ryo_relations::Symbol, NameNote);
}
pub trait ProjectContext {
    fn entries<'o>(&self, &'o ObservedEntries) -> &'o [EntryObservation];
    fn receipt(&self, &ObservedEntries) -> Vec<EntryObservation>;
    fn state(&self, &ObservedEntries, &FilePath) -> ObservedEntryState;
}
pub trait Shapes {
    fn child_class(&self, &ShapeKey<'_>, ryo_table::Position) -> ShapeClass;
    fn clear_shapes(&self, &mut ShapeIndex);
    fn prepare_shapes<'a, Build>(&self, &'a ShapeIndex, &Elements, ShapeExtent, Build) -> PreparedShapes<'a> where Build: FnMut(ryo_table::Position, &mut ShapeKey<'_>) -> ShapeStep;
    fn push_shape_word(&self, &mut ShapeKey<'_>, ShapeWord);
    fn shape_class_at(&self, &ShapeClasses<'_>, ryo_table::Position) -> ShapeClass;
}
pub trait SymbolTable {
    fn clear_symbols(&self, &mut Symbols);
    fn intern_derived(&self, &mut Symbols, ByteSlice<'_>, ryo_table::NameText<'_>) -> ryo_relations::Symbol;
    fn place_of(&self, ryo_relations::Name, &[ryo_relations::NamePlace], &Symbols) -> PlaceLookup;
    fn text_of<'a>(&self, &'a Symbols, ByteSlice<'a>, ryo_relations::Symbol) -> SymbolText<'a>;
    fn vocabulary_symbol(&self, &mut Symbols, ByteSlice<'_>, ryo_tree::KindBits, ryo_table::NameText<'_>) -> ryo_relations::Symbol;
}
pub trait Targets {
    fn reach_of(&self, WrittenTarget<'_>) -> TargetReach;
    fn resolve_target(&self, SourcePath<'_>, WrittenTarget<'_>) -> ResolvedTarget;
}
pub trait Trees {
    fn fill_to(&self, &mut Lossless<'_, '_>, ryo_table::Offset, &mut impl FnMut(&mut TableBuilder<'_>, ryo_table::Offset, ryo_table::Offset));
    fn lossless_decoded_token(&self, &mut Lossless<'_, '_>, ryo_tree::KindBits, ryo_table::Offset, ryo_table::Offset, ryo_table::NameText<'_>, &mut impl FnMut(&mut TableBuilder<'_>, ryo_table::Offset, ryo_table::Offset));
    fn lossless_enter(&self, &mut Lossless<'_, '_>, ryo_tree::KindBits, ryo_table::Offset, &mut impl FnMut(&mut TableBuilder<'_>, ryo_table::Offset, ryo_table::Offset));
    fn lossless_leave(&self, &mut Lossless<'_, '_>, ryo_table::Offset, &mut impl FnMut(&mut TableBuilder<'_>, ryo_table::Offset, ryo_table::Offset));
    fn lossless_token(&self, &mut Lossless<'_, '_>, ryo_tree::KindBits, ryo_table::Offset, ryo_table::Offset, &mut impl FnMut(&mut TableBuilder<'_>, ryo_table::Offset, ryo_table::Offset));
    fn readable_text<'b>(&self, ByteSlice<'b>) -> ReadableText<'b>;
}
```

### PORTS

```rust
// REVIEW 29 Nov: the outbound port project, lint and validate hold; its one adapter is `factory::linked(Languages)`.
pub trait LanguagePort: Send + Sync {
    fn connections(&self) -> &[LanguageConnection];
    fn kind_vocabularies(&self) -> KindVocabularies;
    fn linked(&self) -> LinkedNames;
    fn project(&self, &ProjectToRead<'_>, &mut Symbols, &mut dyn RowWriter) -> Result<ProjectAnswer, LanguageError>;
    fn project_entries(&self, &ProjectToRead<'_>) -> ProjectEntries;
    fn reads_manifest(&self, &FilePath) -> ManifestReading;
    fn unknown_reasons(&self) -> UnknownReasons;
}
```

```rust
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
pub trait FillItem {
    type Relation: ryo_relations::RelationsItem;
    type Walk: Fillers;
    fn fill(&mut <Self::Walk as Fillers>::File<'_>, &mut ryo_symbols::Dictionary, &ryo_operators::Demand, &mut impl ryo_relations::Rows<<Self::Relation as ryo_relations::RelationsItem>::Row>);
}
pub trait KeyedFillItem: FillItem {
    fn fill_key(&mut <Self::Walk as Fillers>::File<'_>, &mut ryo_symbols::Dictionary, ryo_relations::Column, ryo_table::CellWord, &mut impl ryo_relations::Rows<<Self::Relation as ryo_relations::RelationsItem>::Row>);
}
pub trait ManifestItem: declared::Manifest {
    type Relation: ryo_relations::RelationsItem;
    type Derived: Send + Sync + 'static;
    const READER: ManifestReader<Self::Relation, Self::Derived>;
}
pub trait declared::Manifest { .. }
pub trait ExpectedRow { .. }
```

### FACTORIES (not a contract)

```rust
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
impl LanguageConnection { pub fn new<W: WalkEngine + 'static, P: ProjectEngine + 'static>(ryo_relations::LanguageName, LanguageBuild, W, P) -> LanguageConnection; }  // REVIEW 29 Nov: was the free `link`; `link!` calls it
// REVIEW 29 Nov: the 15 unit services (`ConnectionService` and the author library's 14) are made by `Default`, as relations' are.
pub trait Connection {   // REVIEW 29 Nov: was four free functions; the nine and the `fills!` expansion call these
    fn fixed(&self, words: &Dictionary, word: FixedWord) -> TextId;   // the place after the empty text in the file's own words
    fn syntax_error_rows(&self, &FileTree, FileId, &mut Dictionary, &mut impl Rows<SyntaxErrorRow>);
    fn filled<I: FillItem>(&self, ..) -> Fill;
    fn filled_keyed<I: KeyedFillItem>(&self, ..) -> Fill;
}
```

```rust
// PROFILING 29 Nov (RECHECK 29 Nov: J3: not shown before): the constructors that take the measuring kit, and the point type.
pub fn outbound::language::factory::linked<I: Instruments>(languages: Languages, instruments: I) -> impl LanguagePort;
impl<W: WalkUseCase, I: Instruments> NumberedWalk<W, I> { pub fn new(walk: W, instruments: I) -> Self; }    // a WalkEngine
impl<P: ProjectUseCase, I: Instruments> LinkedProject<P, I> { pub fn new(project: P, instruments: I) -> Self; } // the one ProjectEngine
pub use ryo_measure::{Instruments, Kit, InstrumentsOff};   // so the nine import this crate alone   // [changed: SIMPLER 29 Nov: owner "simplify it"]
pub enum LanguagePoint { Vocabulary, Open, Walk, .., Fill(Relation), Projection(Relation), .., ProjectSpread }  // 22 points
```

Private now: 1 item leaves the public surface. Each is listed with its reason under NO LONGER PUBLIC in api.txt.

`impl Rows<Row>` is generic, not `dyn`, so a row costs no indirect call. Also public, unchanged: the author library
(118 items) and 78 re-exports, so a language imports this crate alone. A parser failure is `WalkError::Library { reason }`.

## The contract: what it promises

1. **One contract, one value.** Two traits, one `link!`; engine and conformance kit read the same `LanguageConnection`.
2. **One parse per file.** `visit` walks the file once into the caller's tree; every relation the language fills for that file is filled from that one walk's file state (`Fillers::File`). [changed: SEMANTIC 29 Nov (bead .163): was "every relation is filled from that walk", which ruled out a relation backed by another library (REVIEW-CHECKLIST.md M2) and was not true of build 139 either: a project-scope relation comes from `ProjectUseCase` (`source_dependency` from every file's notes), a host relation from the host. The file state is the language's own type, so it may also hold what another library answered of the file (a type checker behind python's `expression_type`); no signature changes (semantic.md)]
3. **Columns, never rows, cross.** At most one fill per relation per file, each column whole, its buffer pooled.
4. **A fill sees what the rule reads.** It gets the plan's `Demand` and may skip a column no rule reads.
5. **Every relation has an answer.** `coverage` is known before any file; a parser failure carries its reason.
6. **The language owns no tree layout, and keeps each file's own words as build 139 does.** The reader clears them per file and lends them with the file; a fixed name is its place in them; the store translates a lent column of words once per column (REVIEW 29 Nov, mechanisms.md M13; was "owns no dictionary; fixed names are run ids").

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `language` may depend on exactly 5 crates (`table`, `tree`, `symbols`, `relations`, `operators`); any other import fails to build. The nine languages may depend on this crate only. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-language` and `nu-hex-language`; `no-default-trait-methods` (no default bodies); `collection-members` (`FillItem`, `ManifestItem`); the compile-fail case count and the allocation-test template. | pre-commit and CI |
| Contract tests in the crate | The walk feature (8 scenarios), parse (2, restated on the walk) and project (1); routes against frozen rows (4) and frozen (3); 7 compiler cases (4 restored from main); the allocation test, restored. Five to write: a parser failure is `Library`; a fill writes only demanded columns; no column allocates in steady state; a fixed word is its place in each language's own words; a key clause on an undeclared column fails to compile. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); the fill share of CPU (13% today) no worse. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. One per-file contract, one linked language (go today builds its walk twice)? **Yes**. Made 28 Nov (owner: make it
   now): **"named" relations are kept** (a designed contract is not removed for having no user today).
2. Whose type is the tree? Made 28 Nov (owner: make it now): **`domain/tree`'s `FileTree`, named here and handed in**;
   generics through nine languages cost too much, and the language no longer imports the store.
3. Keys stated once, read from the catalog? **Yes**. Made 28 Nov (owner: make it now): **key bodies are not required**
   (go, rust and typescript have none; no engine code asks a key).
4. One "what is wanted" type: **operators' `Demand` and render types, named here, not redefined**.
   Accepted 29 Nov (owner: accept all picks for now): one "what is wanted" type: operators' `Demand` and render types, named here, not redefined.
5. Accept one `dyn` call per file and one per relation fill (nine languages in one run-time list)? **Yes**.
   Accepted 29 Nov (owner: accept all picks for now): one `dyn` call per file and one per relation fill is accepted (nine languages in one run-time list).
6. Project rows still cross one `dyn` call each. Made 28 Nov (owner: make it now): **keep `dyn RowWriter`**. Measured
   at the gate: the warm and one-edit cells no worse in CPU than build 139 beyond their noise floor (gate-outcome.md).
7. May the language import the store (same layer, no loop)? Made 28 Nov (owner: make it now): **no longer asked**:
   the tree is a domain crate, so the language imports no outbound crate.
8. The nine languages import this crate alone, through 78 re-exports? **Yes**.
   Accepted 29 Nov (owner: accept all picks for now): the nine languages import this crate alone, through its re-exports.
9. `walk_file`, `buffers`, `project_structure` serve only the kit and tests. **Replace with `open` then `visit`.**
   Accepted 29 Nov (owner: accept all picks for now): `walk_file`, `buffers` and `project_structure` are replaced by `open` then `visit`.
10. The language reads the project from a value the engine could not build. **Give it the tip's fields** in the language's
   own words.
   Accepted 29 Nov (owner: sure.): the tip's fields.
11. The test kit (`ryo_language::contract`, test-only) is about 60 items the nine languages write, full of plain numbers, text and
   `Option` (`node(3)`, `name("x")`, `Fixtures { shape: Option<Shape>, .. }`). Listing them as they are breaks the no-plain-types
   check, which has no test-only exception, while Tastemaker's rules exempt test fixtures. **List them as the tip has them and give
   the check the fixtures exception Tastemaker has** (or rename about 25 kit types across the nine).
   Accepted 29 Nov (owner: "sure whatever those look fine"; then "more types should make you move faster"): every kit type named, no test-only exception: the kit (`ryo_language::contract`) is listed in api.txt behind `fixtures`, one line per item as the tip has it otherwise, with each primitive and `Option` given a named type (`NodePlace`, `ExpectedName`, `ExpectedReason`, `ExpectedPath`, `ExpectedSpan`, `ExpectedFlag`, `WalkSource`, `FixtureShape`, `FixtureOracle`, `CollectedWord`, ..; the tip's `Cell`, `Count`, `Shape`, `Point`, `Text` renamed `Expected*` where another listing defines the name); the nine languages' call sites follow languages sheet 5v; check-plain.py is unchanged.
   Changed 30 Nov (owner, on the kit's `Collect` holding cells copied out of a table as `CollectedWord(u64)`, which `no-cell-copies` cannot see: "no exceptcion") [changed: KIT-CELLS 30 Nov: owner "no exceptcion"]: the kit holds no cells. `contract::Collect` writes what a language fills through ryo_table's fixture `CountingStore` (`TableWrite::row`, as the relations item tests do) and reads it back through `Collect::read` -> `CollectedReader` (`TableRead`, `ColumnRead`); `CollectedWord`, `CollectedRow`, `Collect::rows`, `Collect::count` and the `relations`/`words` lists go (api.txt NO LONGER PUBLIC); the language crate's `fixtures` feature forwards `idiomatic-sh-ryo-table/fixtures`; `TableRead`, `ColumnRead`, `RowNumber`, `ColumnNumber` are re-exported for the nine. The acceptance above stands for every other kit type.

## Callers to update

Applied 28 Nov (OPTION, bead .114; owner: "optional is moronic"): the author library's last ten `Option` answers are named enums (`DecodedText`, `FirstToken`, `KeyWordPush`, `ShapeClass`, `PreparedShapes`, `PlaceLookup`, `SymbolText`) and `search_roots` goes (callers match `ProjectSearchScope`); the languages' call sites are listed in the languages sheet 5v. ENUMS: the 19 enums listed bare list their variants (sheet 5w).

Applied 28 Nov (reconcile). lint L6: `coverage` (`Absent(_)` absent, `Absent(NotYetRead)` not available) and `SourceWords`; corpus 11: `FileProject::search_scope`; languages 5b: the six `source_words` answer `SourceWords::Undeclared`, `Fillers::absent` is `coverage` (`Elsewhere`, `Answers`, `Absent`).

Applied 28 Nov (domain reconcile): `pub use ryo_symbols::{Intern, Lookup}`, `pub use ryo_relations::{Catalog, CatalogService, Cells, CellsService, Terms, TermsService}`; `connection/` (`Connection`) and the author-library modules take the concept shape (nu-hex 0.4.0).

**Full detail for a builder:** `sheet.md` (858 lines) and `api.txt` (1031 lines; RECHECK 29 Nov: J3: was 804 and 856). You don't need them to decide.
