# language: one page

**What it does.** The contract every language (python, go, rust and the other six) implements: recognise a file, walk
it into a tree, fill its relations when a rule asks, read the repository's manifests; plus the one value a linked language is.

**Where that code is today.** The crate `crates/language` (11,259 lines without tests, 392 public items, 24 traits),
plus three more homes: core (`LanguagePort`, `LanguageConnection`), the SDK (`Language`, the macros) and the executor
(`Linked`). The engine never calls the walk a language implements; it reads each one through a second copy.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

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
// `LanguagePort` through its one adapter: `ryo_language::outbound::language::factory::linked(languages) -> impl LanguagePort`.
pub struct LanguageConnection { .. }   // name(), build(), walk() -> &dyn WalkEngine, project() -> &dyn ProjectEngine
// What the engine calls: the erased twin of the walk.
pub trait WalkEngine: Send + Sync {
    /// Once per run: the metadata above, and the language's fixed names reserved in the run's dictionary.
    fn coverage(&self, relation: Relation) -> Coverage;
    fn fixed_ids(&self, words: &mut Dictionary) -> FixedIds;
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
```

`impl Rows<Row>` is generic, not `dyn`, so a row costs no indirect call. Also public, unchanged: the author library
(118 items) and 78 re-exports, so a language imports this crate alone. A parser failure is `WalkError::Library { reason }`.

## The contract: what it promises

1. **One contract, one value.** Two traits, one `link!`; engine and conformance kit read the same `LanguageConnection`.
2. **One parse per file.** `visit` walks the file once into the caller's tree; every relation is filled from that walk.
3. **Columns, never rows, cross.** At most one fill per relation per file, each column whole, its buffer pooled.
4. **A fill sees what the rule reads.** It gets the plan's `Demand` and may skip a column no rule reads.
5. **Every relation has an answer.** `coverage` is known before any file; a parser failure carries its reason.
6. **The language owns no dictionary and no tree layout.** Fixed names are run ids, the same in every worker.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `language` may depend on exactly 5 crates (`table`, `tree`, `symbols`, `relations`, `operators`); any other import fails to build. The nine languages may depend on this crate only. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-language` and `nu-hex-language`; `no-default-trait-methods` (no default bodies); `collection-members` (`FillItem`, `ManifestItem`); the compile-fail case count and the allocation-test template. | pre-commit and CI |
| Contract tests in the crate | The walk feature (8 scenarios), parse (2, restated on the walk) and project (1); routes against frozen rows (4) and frozen (3); 7 compiler cases (4 restored from main); the allocation test, restored. Five to write: a parser failure is `Library`; a fill writes only demanded columns; no column allocates in steady state; fixed ids agree across workers; a key clause on an undeclared column fails to compile. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse; the fill share of CPU (13% today) no worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. One per-file contract, one linked language (go today builds its walk twice)? **Yes**. Made 28 Nov (owner: make it
   now): **"named" relations are kept** (a designed contract is not removed for having no user today).
2. Whose type is the tree? Made 28 Nov (owner: make it now): **`domain/tree`'s `FileTree`, named here and handed in**;
   generics through nine languages cost too much, and the language no longer imports the store.
3. Keys stated once, read from the catalog? **Yes**. Made 28 Nov (owner: make it now): **key bodies are not required**
   (go, rust and typescript have none; no engine code asks a key).
4. Accept one `dyn` call per file and one per relation fill (nine languages in one run-time list)? **Yes**.
5. Project rows still cross one `dyn` call each. Made 28 Nov (owner: make it now): **keep `dyn RowWriter`**. Measured
   at the gate: the warm and one-edit cells no more than +0.5% CPU against build 139.
6. May the language import the store (same layer, no loop)? Made 28 Nov (owner: make it now): **no longer asked**:
   the tree is a domain crate, so the language imports no outbound crate.
7. The nine languages import this crate alone, through 78 re-exports? **Yes**.
8. `walk_file`, `buffers`, `project_structure` serve only the kit and tests. **Replace with `open` then `visit`.**

## Callers to update

Applied 28 Nov (OPTION, bead .114; owner: "optional is moronic"): the author library's last ten `Option` answers are named enums (`DecodedText`, `FirstToken`, `KeyWordPush`, `ShapeClass`, `PreparedShapes`, `PlaceLookup`, `SymbolText`) and `search_roots` goes (callers match `ProjectSearchScope`); the languages' call sites are listed in the languages sheet 5v. ENUMS: the 19 enums listed bare list their variants (sheet 5w).

Applied 28 Nov (reconcile). lint L6: `coverage` (`Absent(_)` absent, `Absent(NotYetRead)` not available) and `SourceWords`; corpus 11: `FileProject::search_scope`; languages 5b: the six `source_words` answer `SourceWords::Undeclared`, `Fillers::absent` is `coverage` (`Elsewhere`, `Answers`, `Absent`).

Applied 28 Nov (domain reconcile): `pub use ryo_symbols::{Intern, Lookup}`, `pub use ryo_relations::{Catalog, CatalogService, Cells, CellsService, Terms, TermsService}`; `connection/` (`Connection`) and the author-library modules take the concept shape (nu-hex 0.4.0).

**Full detail for a builder:** `sheet.md` (666 lines) and `api.txt` (556 lines). You don't need them to decide.
