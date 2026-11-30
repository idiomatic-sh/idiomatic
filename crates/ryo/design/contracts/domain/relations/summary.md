# relations: one page
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): `Description` has callers again (screen's `class_of`, project's `needs_notes`, build 139's own), so decision 7's flag is settled.
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `Description::summary` and `Holds` go (describe's relation listing was their one reader), and each relation item's `summary()` constant with them. Sections below that name them are the record.

**Owns.** The relation catalog: what each relation declares, down to the words and typed cells its rows are written in. [changed: REVIEW 29 Nov: H1]

**What it does.** The catalog of tables: which relations exist (78 of them; LEAK 29 Nov: the two one language fills alone, `indent-region` and `mention`, are declared by that language), their columns, what each column holds,
and how each relation's rows come about. Pure data and compile-time code; it runs nothing.

**Where that code is today.** The crate `crates/ryo/crates/relations`: about 9,800 Rust lines without tests, one
folder per relation, its only dependency `strum`. It also holds things that are not the catalog (cell layout words,
notes buffers, tree words) only because it depended on nothing. The new crate keeps the catalog, sends the layout
words to `table`, the notes words to `language` and the tree words to `tree` (28 Nov). Domain pattern (28 Nov): four
concepts behind interfaces and one contract, each a directory (`catalog/`, `description/`, `terms/`, `cells/`, `row_writer/`). Inside, one crate-private concept, `form/`, holds the catalog's form, keys and extent code, so no file passes 400 lines; no caller sees it. [changed: REVIEW 29 Nov: D4]



**How it is measured.** It takes no measuring kit: it has no service of its own crossed per file, step, worker or request; its once-per-file work is called by services that hold the kit and place the point at the call. It is measured out of process by crate and by its bench. [new: PROFILING 29 Nov]

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. Every
`ryo_relations::Name` path a caller writes today still works: `src/lib.rs` re-exports each item flat.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// catalog/: what a query and a plan read. CatalogService is a unit struct (Clone + Copy + Default).
pub trait Catalog {
    fn all(&self) -> &'static [Relation];
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup;          // Found(Relation) | NotARelation
    fn column_named(&self, r: Relation, text: NameRef<'_>) -> ColumnLookup; // Found(Column) | NotAColumn
    fn columns(&self, r: Relation) -> &'static [Column];
    fn fact_form(&self, r: Relation) -> FactForm;   // NodeTable(NodeExtent) | Filled { key, size }
    fn is_key(&self, c: Column) -> ColumnKeyness;   // derived from what each item declares
    fn effective_extent(&self, e: NodeExtent, x: Expansions) -> NodeExtent;
    fn tree_reading(&self, r: Relation) -> TreeReading;  // Nodes | Edges | Places | TokenLinks | Filled: what the engine reads from the tree itself
    // .. name, column_name, kinds, kind, key_columns, kind_column, relation_of, scope_of, number_of,
    //    covers_own_tree_for, host_cell_kind (19 in all)
}
// Why this shape: ryoql, plan, programs and validate ask these, once per relation per load; each is a `match` that
// inlines, a test hands in a two-relation fixture instead of the 80, and a second catalog could add a request's hosted
// relations.
// description/: what is said of a relation. DescriptionService.
pub trait Description {
    fn promise_of(&self, r: Relation) -> RelationPromise;          // Baseline | Optional(OptionalCapability)
    fn capability_relation(&self, c: OptionalCapability) -> Relation;
    // .. folder_of, class_of, provenance_of, needs_notes, is_declaring, vocabulary_of, kind_name (9 in all)
}
// Also here: the names a relation and its kinds are known by beyond the catalog (RelationName, LanguageName, KindWord,
// KindVocabulary, HostedRelation, ..), which plan, programs, ryoql, validate, lint and the SDK name.
// Why this shape: screen reads a relation's class, project whether it needs notes, language and programs the promise,
// per request or at link; a localised description could replace it with the same facts in other words.
// terms/: what a Symbol cell stands for. TermsService.
pub trait Terms {
    fn symbol_meaning(&self, s: Symbol) -> SymbolMeaning;          // Name | Word(text) | Unknown(reason) | Unassigned
    fn term_symbol<T: Term>(&self, term: T) -> Symbol;
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol;
    // .. is_term, declared_terms, words_of, owner_of, reason_name (8 in all)
}
// Why this shape: languages write term and unknown symbols, operators and lint read a cell's meaning; per cell, but a
// unit service's two subtractions and a `match` inline. A language could extend the closed words above the shared
// blocks.
// cells/: a typed cell as a table word, and node ids. CellsService.
pub trait Cells {
    fn to_bits(&self, v: Value) -> CellWord;   fn from_bits(&self, k: CellKind, w: CellWord) -> Value;
    fn node_id(&self, f: FileId, at: Position) -> NodeId;
    // .. node_file, node_position, diagnostic_id, location (7 in all)
}
pub enum Value { .. }  pub struct FileId(pub u32);  pub struct NodeId(pub u64);  pub struct Symbol(pub u32);  ..
// Why this shape: the languages and the kernels convert per cell, inlined; a node id with a wider position half for
// very large files could sit beside today's 32/32 split.
```

### PORTS

```rust
// terms/: the closed word sets implement it.
pub trait Term: Copy { .. }                                        // handle: the closed word sets implement it
// row_writer/: the contract a language's filler writes to; outbound/language implements it. No service.
pub trait Rows<Row> { fn write(&mut self, row: Row); fn partial(..); fn partial_at(..); }   // handle
pub trait RowWriter: Rows<..Row> for every row type of the catalog {}
// catalog/collections/relations/: one sealed item per relation; a language is generic over it, never `dyn`.
pub trait RelationsItem: Sealed + 'static {
    type Row; type Column: Copy; type Words: AsRef<[CellWord]>;
    const CLASS: Class; const SCOPE: RowScope; const NOTES: RelationNotes;
    const FORM: FactForm; const KEYS: &'static [Column]; const NODE_COLUMNS: &'static [TreeColumn<Self::Column>];
    fn words(row: Self::Row) -> Self::Words;   // once per row a language writes
    fn relation() -> Relation; fn columns() -> &'static [Self::Column]; fn kinds() -> &'static [CellKind]; ..
}
macro each_relation!; macro relation_row!; ..   // + per relation: a unit type, a row struct, a column enum, a macro
```

### FACTORIES (not a contract)

```rust
// The types other crates' signatures name (full form in api.txt):
// CatalogService, DescriptionService, TermsService, CellsService
```

Private now: 52 lines leave the public surface (the 20 name constants, three cell constants, five collection macros and the 78 declaration macros as one line, with their re-exports), among them `relation_row!`. [changed: REVIEW 29 Nov: J3: was "29 items"] Each is listed with its reason under NO LONGER PUBLIC in api.txt.

Why this shape: every filler writes typed rows once per row, statically (`W: RowWriter`); a list sink is the test fixture [changed: KIT-CELLS 30 Nov: owner "no exceptcion": the test fixture is `Written`, a writer over ryo_table's fixture `CountingStore`, read back through the table's readers; no list]
and the contract's cases (`row_writer/fixtures/contract.rs`) hold every writer, the store's column writer included.

## The contract: what it promises

1. **Every lookup is total.** Each answers for every relation, column or symbol; a case with "nothing to give" is a
   named variant, never an `Option`.
2. **Nothing costs anything at run time.** Every method is a `match` over a closed enum or a static slice on a unit
   service, called statically: no heap, no state, no port, no `dyn`, no disk.
3. **Only this crate defines a relation.** The item trait is sealed; a language that tries fails to compile.
4. **One definition per fact.** Uniqueness (`is_key`) is derived from each item's form, never restated by hand; the
   extent and size live inside the form, once.
5. **Optional relations and capabilities are one set**, proved by a round trip both ways.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `relations` may depend on exactly 2 crates (`table`, `tree`); any other import fails to build. The seal and the fixed item types are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker: the `domain` spec (`domain-relations`, `contracts = ["row_writer"]`) | concept 0.2.0: each concept has `interface.rs` (one trait named for its directory, `kind-suffix` 0.2.0, `interface-shape` 0.2.0) and `service.rs` (`service-shape` 0.2.0: impls, one unit `<Dir>Service`, no `pub fn` outside an impl); `row_writer` has `fixtures/contract.rs` and no service; `domain-dependencies` (domain crates only); `no-hex-folders`; `root-declares` (lib.rs only `mod` and `pub use`); `io-at-boundary`; `orphan-rust-files`; `no-default-trait-methods`; `no-runtime-fixtures`; `hollow-artifacts`; collection and item 0.1.1 (`catalog-lists-every-item`). Plus `crate-relations` and the workspace rule `static-domain-interfaces` (no `dyn Catalog` anywhere). | pre-commit and CI |
| Contract tests in the crate | 78 item tests (79 rows, `words` per relation); catalog 14 rows; relations 8; terms 8; answers 1, each in its concept's `service_test.rs`; the capability round trip, restored; the seal's compile-fail test, moved here; the `row_writer` contract cases; about 34 doctests. To add: `is_key` equals today's 13-column list, a column only in `KEYS` is not a key, and `tree_reading` names the six relations the engine reads from the tree. [changed: REVIEW 29 Nov: I3, J3] | the crate's tests |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three
   places. **Move those 12 down (to `table`; `KindBits`, `FieldCode`, `PropertyId` to `tree`, Made 28 Nov); keep `Symbol`,
   `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` here.**
2. How rows come about (form, extent, size, keys) is catalog knowledge, which a plan needs when rules load.
   **Keep it all here; derive `is_key` from the form, never from `KEYS`** (that would mark 11 shared columns unique).
   Accepted 29 Nov (owner: accept all picks for now): form, extent, size and keys stay in relations; `is_key` is derived from the form, never from `KEYS`.
3. One sealed trait plus `all()`, or a second way in for each caller? **Keep the three ways callers use today, written as the contract**; the engine holds `Relation` values resolved once when rules load.
   Accepted 29 Nov (owner: accept all picks for now): the three ways callers use today are kept, written as the contract; the engine holds `Relation` values resolved once at load.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): the engine resolves `Relation` values at each worker's binding (execute's `open`), as build 139's `Run::catalog` caches them per run; resolving once at load is a later perf iteration. The pick above is withdrawn.]
4. `capability_relation` and `is_declaring` were deleted at the tip because nothing called them. **Restore both from
   main**, with the round-trip test.
   Accepted 29 Nov (owner: accept all picks for now): `capability_relation` and `is_declaring` are restored from main, with the round-trip test.
5. Sixteen tree words and macros sat in this crate with no home on any sheet. Made 28 Nov (owner: make it now): **the tree words went to `domain/tree`**, the rest to the sheets their callers name.

(Settled, not on this list: the typed cells live here, made 28 Nov; no `Option`, owner 28 Nov; the concepts, interfaces
and services, domain-interfaces.md section 4. The tree words that went to `tree` are decision 5.)
6. A test of a catalog refusal that can no longer happen: **the compiler proves it**.
   Accepted 29 Nov (owner: sure.): the compiler proves it.
7. The catalog's description interface lost its only caller with describe. **Keep it**, flagged.
   Accepted 29 Nov (owner: sure.): kept.

## Callers to update

Applied 28 Nov (domain reconcile): the free functions are methods on the unit services: outbound/language re-exports `Catalog`, `CatalogService`, `Cells`, `CellsService`, `Terms`, `TermsService` (was `all`, `diagnostic_id`, `node_id`, `node_position`, `term_symbol`, `unknown_symbol`); cli `Cells::location`; plan `Catalog::scope_of`; describe `CatalogService.all()`; the SDK's `ryo::languages` re-exports follow; the tip sites change at the build.

**Full detail for a builder:** `sheet.md` (section 5g for the pattern, 5t "Files" for the tree) and `api.txt`. You don't need
them to decide.
