# relations: one page

**What it does.** The catalog of tables: which relations exist (80 of them), their columns, what each column holds,
and how each relation's rows come about. Pure data and compile-time code; it runs nothing.

**Where that code is today.** The crate `crates/ryo/crates/relations`: about 9,800 Rust lines without tests, one
folder per relation, its only dependency `strum`. It also holds things that are not the catalog (cell layout words,
notes buffers, tree words) only because it depended on nothing. The new crate keeps the catalog, sends the layout
words to `table`, the notes words to `language` and the tree words to `tree` (28 Nov).

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// One sealed implementation per relation; a language is generic over it. Fixed at compile time, never `dyn`.
pub trait RelationsItem: Sealed + 'static {
    type Row; type Column: Copy; type Words: AsRef<[CellWord]>;
    const CLASS: Class; const SCOPE: RowScope; const NOTES: RelationNotes;
    const FORM: FactForm; const KEYS: &'static [Column]; const NODE_COLUMNS: &'static [(Self::Column, NodeColumn)];
    /// Once per row a language writes: the row as table words.
    fn words(row: Self::Row) -> Self::Words;
    fn relation() -> Relation; fn columns() -> &'static [Self::Column]; fn kinds() -> &'static [CellKind]; ..
}
pub enum FactForm { NodeTable(NodeExtent), Filled { key: FilledKey, size: RelationSize } }

// The same facts by value: when rules load, and per file per bound relation (each a `match`, no allocation).
pub fn all() -> &'static [Relation];
pub fn columns(r: Relation) -> &'static [Column];
pub fn fact_form(r: Relation) -> FactForm;
pub fn scope_of(r: Relation) -> RowScope;
pub fn is_key(c: Column) -> ColumnKeyness;                 // derived from what each item declares
pub fn promise_of(r: Relation) -> RelationPromise;         // Baseline | Optional(OptionalCapability)
pub const fn capability_relation(c: OptionalCapability) -> Relation;
pub fn kind_column(r: Relation) -> KindColumn;             // Kinded(Column) | Unkinded
pub fn effective_extent(e: NodeExtent, expansions: Expansions) -> NodeExtent;   // Expansions { Included, Excluded }: TM 28 Nov, no bool
// .. name, kind, kinds, key_columns, number_of, class_of, needs_notes, covers_own_tree_for, ..

/// Once, when RyoQL text enters: text to a variant.
pub fn relation_named(text: NameRef) -> RelationLookup;    // Found(Relation) | NotARelation
pub fn column_named(r: Relation, text: NameRef) -> ColumnLookup;   // Found(Column) | NotAColumn

/// Per cell: what a `Symbol` cell stands for.
pub fn symbol_meaning(s: Symbol) -> SymbolMeaning;         // Name | Word(text) | Unknown(reason) | Unassigned

// Where a language writes, one typed row at a time.
pub trait Rows<Row> { fn write(&mut self, row: Row); fn partial(..); fn partial_at(..); }

// The one list every crate that handles each relation expands, and one generated family per relation.
macro each_relation!; macro relation_row!; ..   // + per relation: a unit type, a row struct, a column enum, a macro

// Typed cells, the shared names (RelationName, LanguageName, HostedRelation, ..) and the held tree words.
pub enum Value { .. }  pub struct FileId(pub u32);  pub struct NodeId(pub u64);  pub struct Symbol(pub u32);  ..
```

No type parameter on the crate: a caller names the functions or is generic over `R: RelationsItem`.

## The contract: what it promises

1. **Every lookup is total.** Each answers for every relation, column or symbol; a case with "nothing to give" is a
   named variant, never an `Option`.
2. **Nothing costs anything at run time.** Every answer is a `match` over a closed enum or a static slice: no heap, no
   state, no port, no `dyn`, no disk.
3. **Only this crate defines a relation.** The item trait is sealed; a language that tries fails to compile.
4. **One definition per fact.** Uniqueness (`is_key`) is derived from each item's form, never restated by hand; the
   extent and size live inside the form, once.
5. **Optional relations and capabilities are one set**, proved by a round trip both ways.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `relations` may depend on exactly 2 crates (`table`, `tree`); any other import fails to build. The seal and the fixed item types are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-relations` and `nu-hex-relations`; `catalog-lists-every-item`; `no-default-trait-methods`; `local-dependency-allowlist` (must list `table`). | pre-commit and CI |
| Contract tests in the crate | 80 item tests (81 rows, `words` per relation); catalog 14 rows; relations 8; terms 8; answers 1; the capability round trip, restored; the seal's compile-fail test, moved here; about 34 doctests. To add: `is_key` equals today's 13-column list, and a column only in `KEYS` is not a key. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three
   places. **Move those 12 down (to `table`; `KindBits`, `FieldCode`, `PropertyId` to `tree`, Made 28 Nov); keep `Symbol`,
   `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` here.**
2. How rows come about (form, extent, size, keys) is catalog knowledge, which a plan needs when rules load.
   **Keep it all here; derive `is_key` from the form, never from `KEYS`** (that would mark 11 shared columns unique).
3. The typed cells (`Value`, `FileId`, `NodeId`, the cross-file `Name`, ..) were waiting on the table spike. Made 28 Nov
   (owner: make it now): **own them here, final**; the table keeps `CellWord` and `CellKind` only.
4. `capability_relation` and `is_declaring` were deleted at the tip because nothing called them. **Restore both from
   main**, with the round-trip test.
5. Twelve tree words (`Flags`, `Extent`, `Expanded`, ..) are not the catalog. Made 28 Nov (owner: make it now):
   **eleven and `ChildOrdinal` to `domain/tree`; `Half` (half a cell word) to `table`.** This crate imports `tree`.
6. Every public `Option` is gone: eleven lines became named answers (`FactForm` carries extent and size;
   `RelationLookup`, `ColumnLookup`, `KindColumn`, `RelationPromise`, `SymbolMeaning`). **Take them as drafted.**

## Callers to update

Applied 28 Nov (reconcile). No sheet line named a replaced item. At the build, these tip sites change:

| Crate | Line at the tip | What |
|---|---|---|
| executor | `check_session.rs:1468` | `node_extent(rel) != Some(Own)` becomes a match on `fact_form(rel)` for `NodeTable(Own)` |
| executor | `reader_run/packet.rs:72`, `:384`; `pair_checks.rs:330` | `term_text` / `unknown_reason` become `symbol_meaning` |
| executor, query_language, core, sdk | every `relation_named` site (9 files, 4, 1, the re-export) | match `RelationLookup` |
| language | `walk/numbered.rs:251` | `effective_extent(..) == Some(Own)` becomes `covers_own_tree_for` |
| language | `walk/use_case.rs:146` | `optional_capability` becomes `promise_of`, keeping `Optional(c)` |
| language | `fillers/fixtures/growth.rs:257` | `relation_size` becomes the `size` of `FactForm::Filled` |
| language | `symbols/service.rs:66`, `:142`; parse fixtures `routes.rs`, `rows.rs`; walk `fixtures.rs:226` | `symbol_meaning`; `column_named` |
| core | `finish/service.rs`, `relation_lookup/service.rs:20` | `symbol_meaning`; `RelationLookup` |


**Full detail for a builder:** `sheet.md` (606 lines) and `api.txt` (351 lines). You don't need them to decide.
