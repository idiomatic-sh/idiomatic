# domain/relations

STATUS: drafted; reviewed, not agreed.

The crate is four concepts behind interfaces (`catalog/` with `Catalog` and its collection of relation items,
`description/` with `Description`, `terms/` with `Terms`, `cells/` with `Cells`) and one contract (`row_writer/` with
`RowWriter`); the public lookups are methods on unit services (section 5g). The per-file
`Symbol`, `NO_SYMBOL` and `TextHash` stay here; `NameText` goes to the table; the shared names other sheets use are
defined here (`RelationName`, `LanguageName`, `KindWord`, `KindVocabulary`, `KindVocabularies`, the host declaration);
the generated relation family is listed as one item. `is_key` is derived from each item's form and never reads `KEYS`
(a promised fill by key, not uniqueness: reading it would mark 11 non-unique columns unique); `columns` answers a static
slice instead of allocating per call on the project row path (decision 9); `const fn` is kept where main has it.
`Description::summary`, `Holds` and each relation item's `summary()` constant are not built
(their one reader, the describe crate, is dropped; owner: "crate? delete both."); where a section below names them, it
describes build 139.

The tree is `domain/tree`: the eleven tree words (`IMPLIED`, `KIND_LIMIT`, `NO_FIELD`, `TOKEN`, `ElementOrigin`,
`EmbeddedMapping`, `EmbeddedSource`, `ExpansionId`, `Expanded`, `Extent`, `Flags`) and `ChildOrdinal` live there; `Half`
is in the table beside `CellWord`; the typed cells and `Value` stay here (decisions 2 and 5). This crate imports table
and tree; the store does not import it. Row 56 of perf-gains.tsv is carried by catalog relations kept unchanged.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff`. A quote is one line, two spaces,
`@rev:path:line`.
Paths without a root are under `crates/ryo/crates/relations/src/` (`R/` below). Lines naming a `ryo_table` type are
UNPROVEN until the table spike (gate-outcome.md section 8.9, S1) records a pass.

## 1. Owns

The relation catalog: what each relation declares, down to the typed cells its rows are written in.
In detail: which relations exist, their columns, what each column holds, what each relation declares of where its rows
come from. Its words include the names a relation is known by beyond the catalog (a
relation's name as text, a relation a host declares beside the catalog, the kind words of each linked language), which
the contract review B1 places here because plan, programs, ryoql, validate, describe, lint and the SDK all name them and
only a domain crate below plan can hold them. The draft takes out what is not the catalog (section 5 and decision 1):
the cell layout types and `NameText` (to `domain/table`), the notes words (to `outbound/language`), and a group of tree
words that today live here only because this crate depends on nothing (decision 5).

## 2. On main (f4ae3bd802)

- **Where.** The crate `crates/ryo/crates/relations` (package `idiomatic-sh-ryo-relations`, library `ryo_relations`).
  13,067 Rust lines with tests, 8,916 without (tests, `fixtures.rs` and `cases.rs` are 4,151). 77 relations, one
  folder each under `R/domain/relations/collections/relations/<name>/` (`item.rs`, `constants.rs`, `item_test.rs`).
  Its only Cargo dependency is `strum`. No use case, no port: free functions, one sealed trait, macros.
- **Public items: 686.** Counted as `pub struct|enum|trait|fn|const|type` outside tests and the `fixtures` feature
  (140), the per-relation `constants.rs` functions `name`, `summary`, `column_name` (231) and unit types (77), the
  row struct and column enum `relation_row!` generates per relation (154), and `#[macro_export]` macros (84: 77 per
  relation plus `each_relation`, `relation_names`, `optional_relations`, `baseline_relations`, `kept_relations`,
  `relation_row`, `kinds`). The unnameable `sealed::Sealed` is not counted.
- **The contract, verbatim.** The item trait, with `type Row; type Column: Copy; type Words: AsRef<[Bits]>;`, the
  consts `CLASS`, `SCOPE`, `NOTES` and the functions `relation`, `columns`, `kinds`, `kind`, `words`:

  ```text
  /// The sealed item trait: one implementation per relation declares its row, columns and kinds.
  pub trait RelationsItem: sealed::Sealed + 'static {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:21
  ```

  the one list every crate that handles each relation expands, and the lookups over it:

  ```text
  macro_rules! each_relation {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/catalog/service.rs:10
  macro_rules! relation_row {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/catalog/service.rs:173
  /// Lists every relation of the catalog; the one way callers enumerate relations.
  pub fn all() -> &'static [Relation] {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:195
          /// Maps an optional capability to the relation it stands for (deleted at the tip, restored here).
          pub const fn capability_relation(  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:181
  /// Says whether a relation's rows declare something (deleted at the tip, restored here).
  pub fn is_declaring(relation: Relation) -> RelationDeclaring {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:201
  /// Says whether no two rows share a column, from a hand list of 13 columns.
  pub fn is_key(column: Column) -> ColumnKeyness {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:353
  ```

  and the typed row writer a language is handed:

  ```text
          /// The bundle of typed row sinks, one per row type, that a language's filler writes to.
          pub trait RowWriter:  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:260
  /// The typed sink for one row type: write a row, report a partial file.
  pub trait Rows<Row> {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:276
  /// The handle every closed word set implements so its words turn into symbols.
  pub trait Term: Copy {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/terms/types.rs:54
  ```

  Five `pub trait` lines: `Sealed`, `RelationsItem`, `RowWriter`, `Rows`, `Term`.
  Beside them, in the same `types.rs`, the cell and layout types: `pub enum Value {`
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:176`, `pub struct FactColumn(pub Vec<u64>);`
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:357`, `pub struct ColumnsView<'a> {`
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:362`.
- **Who implements it.** Only the crate: `RelationsItem` is sealed, and each relation's `item.rs` implements it
  through `relation_row!`. A language that tries is refused at compile time by
  `impl RelationsItem for Mine {`
  `@f4ae3bd802:crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs:9`.
- **Who calls it** (files naming `ryo_relations`, by crate): operators 140, language 123, execution 120,
  query_language 107, core 104, execution_domain 93, execution_runtime 73, derived 39, values 38, sdk 13, cli 6.
  The SDK re-exports the catalog to the language crates in 53 `pub use ryo_relations` lines
  (`sdk/src/resources/languages.rs`).
- **List and describe** are not here: `core`'s `ListRelationsUseCase` and `DescribeRelationUseCase` (with acceptance
  features) read the catalog through `core`'s `LanguagePort::relations()`. Same at the tip (section 3).
- **Proof.** 82 `#[test]`: one `item_test.rs` per relation (77, 78 case rows: each checks `words(row)`) and five
  service tests (answers 1, catalog 3, kinds 4, relations 9, terms 8 case rows). About 21 doctests (42 fences). No
  acceptance feature. The seal is proved by the compile-fail test above (it lives in `language`).
- **Tastemaker entries** (`crates/ryo/tastemaker.toml` at main): line 30 `local-dependency-allowlist` (no sibling),
  31 `internal-package-allowlist`, 44 `no-default-trait-methods` (includes `crates/relations/src/**`), 77
  `catalog-lists-every-item`, 131 `crate-relations`, 192 `nu-hex-relations` (`exposed = []`, no item trait).

## 3. On the perf branch (2a207464c)

- **Where.** The same crate. 14,228 lines with tests, 9,822 without (4,406). 80 relations: 39 `baseline`, 41
  `optional` (main: 39 and 38).
- **Public items: 717** (counted as for main: 150 + 240 + 80 + 160 + 87).
- **The contract actually called.** The item trait gained five declarations, all required of every item:

  ```text
  /// The sealed item trait at the tip, with `EXTENT`, `SIZE` and `KEYS` added for the plan.
  pub trait RelationsItem: sealed::Sealed + 'static {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:22
      /// The words a row is written as; `Bits` here, the table's `CellWord` after the move.
      type Words: AsRef<[Bits]>;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:28
      const SCOPE: RowScope;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:36
      const FORM: FactForm;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:44
      const NODE_COLUMNS: &'static [(Self::Column, NodeColumn)];  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:48
      const EXTENT: Option<NodeExtent>;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:52
      const SIZE: Option<RelationSize>;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:56
      const KEYS: &'static [Column];  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:60
      /// Turns one row into its words, once per row a language writes.
      fn words(row: Self::Row) -> Self::Words;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:75
  ```

  An item states them in its macro, for example:

  ```text
          form Filled(Many(Reference)),  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/lookup_scope/item.rs:39
          size PerElement,  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/lookup_scope/item.rs:40
          keys [Reference],  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/lookup_scope/item.rs:41
  ```

  and the catalog answers them by value:

  ```text
  macro_rules! each_relation {  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:11
          /// Identifies native tree access or filled table access; provenance distinguishes the producer.
          pub fn fact_form(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:208
          /// Says how many rows a filled relation has per element, file or pair.
          pub fn relation_size(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:253
          /// Lists the columns a fill by key is promised on.
          pub fn key_columns(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:278
  /// Widens a node table's extent when the language's tree holds macro expansions.
  pub fn effective_extent(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:332
  /// Says whether a relation's rows cover the file's own tree; moved in from the executor.
  pub fn covers_own_tree_for(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:358
  macro_rules! relation_row {  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/types.rs:77
  /// Lists every relation of the catalog at the tip.
  pub fn all() -> &'static [Relation] {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:185
          /// The row-sink bundle at the tip, unchanged from main apart from its path.
          pub trait RowWriter:  @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:261
  /// The typed sink for one row type at the tip, unchanged from main.
  pub trait Rows<Row> {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:277
  /// The closed-word handle at the tip, unchanged from main.
  pub trait Term: Copy {  @2a207464c:crates/ryo/crates/relations/src/domain/terms/types.rs:54
  ```

  Still five `pub trait` lines, the same five.
- **Who implements it.** The same: sealed, 80 items; the compile-fail test is unchanged
  (`impl RelationsItem for Mine {`
  `@2a207464c:crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs:9`).
- **Who calls it** (files naming `ryo_relations`, by crate): language 95, query_language 53, values 30, executor 22,
  core 12, sdk 9, execution_domain 8, cli 6, execution 1. The SDK has 56 `pub use ryo_relations` lines (new at the
tip: `NodeExtent`, `RelationSize`, `FactColumn`, `RowWriter`, `Expanded`), among them
  `pub use ryo_relations::domain::relations::collections::relations::interface::RelationsItem as CatalogRelation;`
  `@2a207464c:crates/ryo/crates/sdk/src/resources/languages.rs:237` and
  `pub use ryo_relations::domain::relations::service::all;`
  `@2a207464c:crates/ryo/crates/sdk/src/resources/languages.rs:335`.
  What each crate reaches for (by `git grep -o "ryo_relations::..."`):

  | Crate | Mainly | Through |
  |---|---|---|
  | language | `RelationsItem` generically (`Reader<R: RelationsItem>`, fillers), `Rows`, `each_relation!` (11 files) and the per-relation macros | static: by type and by tokens |
  | executor | `relation_named` (9 files), `name`, `fact_form`, `node_extent`, `covers_own_tree_for`, `CellKind`, `Missing`, terms | by value, often by relation **text** (section 9) |
  | query_language | `Relation`, `CellKind`, `Vocabulary`, `relation_named`, `columns`, `column_name`, `kind`, `is_key`, `scope_of`, column-name constants; `CatalogPort` returns `all()` | by value |
  | values | `CellKind`, `Relation`, `Column`, `Value`, `columns`, `summary`, `column_name` (`descriptions` builds the listings) | by value |
  | core | `all()` behind `LanguagePort::relations()`, `class_of`, `reason_name`, `RowWriter` | by value |
  | sdk, cli | re-exports; `location`, `NO_SPAN`, `Locatedness` | by value |

- **List and describe.** Unchanged in place: `pub trait ListRelationsUseCase: Send + Sync {`
  `@2a207464c:crates/ryo/crates/core/src/inbound/use_cases/list_relations/interface.rs:7` and
  `pub trait DescribeRelationUseCase: Send + Sync {`
  `@2a207464c:crates/ryo/crates/core/src/inbound/use_cases/describe_relation/interface.rs:7`, over
  `fn relations(&self) -> Result<RelationList, LanguageError>;`
  `@2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:21`,
  whose adapter is `Ok(RelationList(all().to_vec()))`
  `@2a207464c:crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:75`. A second port wraps the
  same call for RyoQL: `pub trait CatalogPort: Send + Sync {`
  `@2a207464c:crates/ryo/crates/query_language/src/outbound/catalog/interface.rs:7`, adapter
  `Ok(Relations(all().to_vec()))`
  `@2a207464c:crates/ryo/crates/query_language/src/outbound/catalog/adapters/language/adapter.rs:15`.
- **Proof.** 85 `#[test]`: 80 item tests (81 case rows) and the five service tests (answers 1, catalog 14,
  kinds 4, relations 8, terms 8 rows). About 34 doctests (68 fences). No acceptance feature.
- **Tastemaker entries** (at the tip): 27 `local-dependency-allowlist`, 28 `internal-package-allowlist`, 42
  `no-default-trait-methods`, 72 `catalog-lists-every-item`, 121 `crate-relations`, 182 `nu-hex-relations`.

## 4. What changed between them

`git diff --stat f4ae3bd802 2a207464c -- crates/ryo/crates/relations`: 100 files, +1,417 / -256. Twelve commits
(`git log f4ae3bd802..2a207464c -- crates/ryo/crates/relations`), 19 to.

**Added.**

| What | Commit | Why, from the commit |
|---|---|---|
| relation `binding-resolution` (optional) | 57df0568c7 (11-19) | "spike: binding-resolution contract (S1, red)" |
| relation `lookup-scope` (optional); its size and key | 7f03f3068b, 523a48d800, 459b39d42f (11-20, 11-21) | "the namespaces a name is looked up in, filled by today's parse-side semantics" |
| `FactForm`, `FilledKey`, `NodeColumn`, `RelationsItem::FORM`, `catalog::service::fact_form` | 3097109506 (11-20) | "the engine contract beside today's engine" |
| `RelationSize`, `NodeExtent`, `RelationsItem::{NODE_COLUMNS, EXTENT, SIZE, KEYS}`, `node_extent`, `relation_size`, `key_columns`; every item's `form`, `size`, `keys` clauses (77 items, about 6 lines each); `relation_row!` moved from `catalog/service.rs` to `catalog/types.rs`; the item macros take extra arguments | 8abefc84de (11-20) | "a relation says how its rows grow with the file and which keys it promises a fill by ... No engine reads the new parts yet" (74 filled items: 8 `PerFile`, 66 `PerElement`; 12 declare keys) |
| `effective_extent` | 23cf0575d0 (11-26) | the engine's reads and the numbered adapter's projection "take one rule" |
| `covers_own_tree_for` | 6dd5a7db92 (11-26) | moved from the executor into the catalog |
| `declared_terms` | 234cbf3c2b (11-25) | closed vocabulary in its declared namespace |
| relation `annotation-evaluation` (optional) | baee62831b (11-26) | "a shared optional catalog relation (WIP, frozen files to re-record)" |
| catalog case rows 3 -> 14 | 8abefc84de and later | the new declarations are each held by a row |

**Removed**, in one commit, 070d4a1275 (11-27): "the never-run functions nothing live names are deleted with their
tests (21 functions)". In this crate: `capability_relation` (main `service.rs:181`) with its case row
`name: CaseName("optional capability identities round trip without weakening baseline"),`
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service_test.rs:115`, and `is_declaring` (main
`service.rs:201`). The macro that generated `capability_relation` is left empty:
`( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {};`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:178`, and the type `is_declaring` returned
is left with no user anywhere: `pub enum RelationDeclaring {`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:336`. On main `is_declaring` was read by the
language contract's row checks (`language/src/inbound/use_cases/parse/fixtures/row_checks.rs:20`).

**Lost that should not have been.** Both deletions are of designed contract on "nothing live names it" evidence,
which is what the owner stopped (memory "Contracts are not dead code"). The round trip from an optional
capability to its relation is the only check that the 41 capabilities and the 41 optional relations stay one set.
The draft restores both (decision 4).

**Changed in reach, not in code.** Callers fell from 11 crates to 9 because the crates that called the catalog
(operators, execution_runtime, derived) were deleted; files naming `ryo_relations` outside the crate fell from 856
to 236.

## 5. The drafted public interface

B2 compares every listed declaration after expansion. The family expands once per admitted declaration.
The membership conversion, row fields, column variants, declaration macro and module re-export follow each item.
The four public interfaces have 39 methods (section 5g).

**The claim it starts from.** The plan's first draft says "exists, unchanged" and lists `RelationsItem` with `CLASS`,
`SCOPE`, `FORM`, `EXTENT`, `SIZE`, `KEYS`, then says the layout types leave when `table` lands and `CellKind` moves
down. Checked: the trait as written there is the **tip's**, not main's (main has no `FORM`, `EXTENT`, `SIZE`, `KEYS`,
section 4); it omits `NOTES` and `NODE_COLUMNS`; and "unchanged" does not hold once `CellKind`, `Bits`, `Count`,
`Position`, `Offset`, `KindBits`, `PropertyId`, `FieldId`, `Span` and `NameText` are owned by the table listing. The
trait's shape survives; ten names in and around it change owner. (The first draft also sent `Symbol`, `TextHash` and
`NO_SYMBOL` to the symbols listing; the contract review B2 keeps them here, below.)

### 5a. Three ways in, all kept (decision 3)

1. **By type**: `RelationsItem`, sealed, one implementation per relation, used generically by the language crate
   (fillers, readers, collectors). Kept with every const, the five tip declarations included.
2. **By value**: 30 free functions over `Relation` and `Column` (`all`, `name`, `columns`, `kind`, `scope_of`,
   `fact_form`, `key_columns`, ...). A plan, the describe use cases and RyoQL use these; numeric lookups match
   closed enums and text searches scan borrowed names in order. They are the methods of `Catalog` and `Description`
   (section 5g),
   statically dispatched on a unit service a caller holds as a type parameter.
3. **As tokens**: `each_relation!` and the 78 per-relation macros, which the language contract expands to generate a
   method, a fill arm and a fixture row per relation (for example `language/src/domain/fillers/types.rs:324`); they and
   `relation_names!` are `#[macro_export]`, `#[doc(hidden)]`, because a caller's crate expands them by path.

### 5b. Changed lines

- `RelationsItem::Words: AsRef<[ryo_table::CellWord]>`, `words(row) -> Self::Words`: today
  `type Words: AsRef<[Bits]>;`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:28`
  with `pub struct Bits(pub u64);`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:51` ("the
  number a value is stored as"). The table listing's `CellWord(pub u64)` is the same concept; one word survives, the
  table's (rule: one definition per concept).
  The 79 cases for the 78 admitted items compare each encoded word in a local TableWrite mock.
- `kind`, `kinds`, `RelationsItem::kind(s)`, `kind_name`: `CellKind` is the table's
  (`pub enum CellKind {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:220`, carried as
  `[main]` on the table listing). `number_of` returns the table's `Count`.
- `is_key(column) -> ColumnKeyness`: today a hand list of 13 columns,
  `pub fn is_key(column: Column) -> ColumnKeyness {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:330`,
  read by RyoQL as `unique: if is_key(column) == ColumnKeyness::Key {`
  `@2a207464c:crates/ryo/crates/query_language/src/domain/resolving/service.rs:47`. The items already declare which
  column is unique, for example `form Filled(Unique(Id)),`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/function/item.rs:36`, and the
  hand list repeats `Column::Function(FunctionColumn::Id)`. Drafted: the same signature, answered from the
  declarations. The rule, checked against all 80 items at the tip: `Key` iff the item's `FORM` is
  `Filled(Unique(column))` (11 items: bytes_literal, call_argument, comment, function, mention, prose, reference,
  resolves, source_location, static_call, string_literal), or its `FORM` is `NodeTable` with extent `Own` and the
  column maps to `NodeColumn::Id` (syntax_tree `Id`, syntax_child `Child`; under 5f, `FORM` is `NodeTable(Own)`); the
  two `Embedded` node tables are not
  keys today. That is exactly the 13 at build 139; `mention` (its `Occurrence`) leaves the catalog with its relation
  (decision 8), so the derived rule answers `Key` for exactly 12 here. `KEYS` is **not** an input: it is "the columns
  every language that fills it
  promises a fill by key for" (`const KEYS: &'static [Column];`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:60`), and many keyed
  columns repeat, for example `form Filled(Many(Parent)),`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/scope/item.rs:36` with
  `keys [Child],`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/scope/item.rs:38`.
  Reading `KEYS` would mark 11 shared columns unique and RyoQL would drop the de-duplication they need.
- `columns(relation)` and `RelationsItem::columns()` answer `&'static [..]`, as `kinds` already does. Today
  both build a `Vec` (`pub fn columns(relation: Relation) -> Vec<Column> {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:72` maps the item's
  `fn columns() -> Vec<$column> {`  `@2a207464c:crates/ryo/crates/relations/src/domain/catalog/types.rs:156`
  and collects: two allocations a call), and a project row pays it to learn its width:
  `let (row, after) = rest.split_at(columns(*relation).len());`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/collect.rs:49`, walked per file at
  `'rows: for (relation, cells) in rows.rows() {`
  `@2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:242`;
  the executor also pays it per bound node column per file:
  `let label = catalog::column_name(catalog::columns(relation)[column]).0;`
  `@2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:127`. The per-item macro emits a private
  `&[Column]` constant beside `KEYS` (which already builds `Column::Item(..)` values in a const), and the by-value
  function matches to it. Callers that index, take `.len()` or `.iter()` are unchanged; three that write
  `.into_iter().map(..)` (executor `finish.rs:419`, `pair_summary.rs:598`, query_language `resolving/service.rs:40`)
  add `.copied()`. Recorded as decision 9 (structure: the same columns in the same order).
- `Symbol(pub u32)` and `NO_SYMBOL` stay, `[main]` (review B2): one file's name number, what a reader writes in a
  `Symbol` cell and what the SDK re-exports to language authors (`pub use ryo::languages::Symbol`). It is not the
  symbols crate's `TextId` (the run's number); the terms functions (`term_symbol`, `term_text`, `is_term`, ...) keep
  answering in it. `TextHash` stays beside `Name` (the cross-file name, below). The terms functions that returned the
  old `NameText` now return the table's `NameText` (one word for a borrowed name text).
- **The shared names (review B1).** `RelationName`, `LanguageName`, `KindWord`, `FieldWord`, `FixedName`,
  `KindVocabulary`, `KindVocabularies`, `HostedRelation`, `HostedColumn`, `HostRelationName`, `HostColumnName`,
  `HostKind` and `host_cell_kind` were named by plan, programs, ryoql, validate, describe, lint and the SDK as
  `ryo_relations::*` and defined by no listing. Today each exists twice, in `values` and in the SDK:

  ```text
  /// values' copy of a host-declared relation, which ryoql and programs take; folds into one here.
  pub struct HostedRelation {  @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:5
  /// The SDK's copy of a host-declared relation, which lint takes; folds into `HostedRelation`.
  pub struct HostDeclaration {  @2a207464c:crates/ryo/crates/sdk/src/domain/host/types.rs:6
  /// The SDK's name of a host relation; becomes the one definition here.
  pub struct HostRelationName(pub Box<str>);  @2a207464c:crates/ryo/crates/sdk/src/domain/host/types.rs:15
  /// values' name of a host column; becomes the one definition here.
  pub struct HostColumnName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:55
  /// The kinds a host may declare (file, number, text), defined twice at the tip; one here.
  pub enum HostKind {  @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:59
  /// Gives the table kind of a host column; becomes `Catalog::host_cell_kind`.
  pub fn kind_of(kind: HostKind) -> CellKind {  @2a207464c:crates/ryo/crates/values/src/domain/hosted/service.rs:8
  /// A language's name, defined twice at the tip; one definition here so plan can name it.
  pub struct LanguageName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:126
  /// A relation's name, defined twice at the tip; one definition here.
  pub struct RelationName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:130
  /// One node kind a language declares, defined twice at the tip; one definition here.
  pub struct KindWord(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:134
  /// One language's kinds, fields and fixed names, which validate checks a query against.
  pub struct KindVocabulary {  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:163
  /// Every linked language's vocabulary; the input of the kind check.
  pub struct KindVocabularies(pub Vec<KindVocabulary>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:176
  ```

  One definition each here. Two folds: values' compiler-side `HostedRelation { name: HostedName, columns:
  Vec<HostedColumn { name: ColumnLabel, kind: CellKind }> }`and the SDK's`HostDeclaration { name, columns:
  Vec<HostColumn { name, kind: HostKind }> }` are one declaration, written with `HostKind` (a host may declare only a
  file, a text or a number) and read as a table kind through `host_cell_kind`; `KindVocabulary` is here and not on
  plan (the review lists it under plan), because `KindVocabularies` holds it and relations cannot import plan.
  `LanguageName` is here, not on the language listing as the first language draft had it, because plan (domain)
  names it and cannot import outbound; the language listing now names `ryo_relations::LanguageName`.
- `Value`, `to_bits`, `from_bits`, `node_id`, `node_position`, `location`: only the table's type names in
  their signatures change (`NO_SPAN` lives beside `ByteSpan` in the table and is re-exported here, ledger L12). They are
  **owned here** (decision 2): the review's "no-home group until the table
  spike decides" waited on a pass, and the spike recorded FAIL, so no decision comes from it; the generated
  row structs and `Rows::partial_at` hold `FileId`, `NodeId`, `Integer`, `Flag`, `Name`, so these types live in this
  crate or below it. The table listing still puts `Value` under NO LONGER PUBLIC (a conflict, the adversarial review).
  Corrected: `to_bits` / `from_bits` (`pub fn to_bits(value: Value) -> Bits {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:253`,
  `pub fn from_bits(kind: CellKind, bits: Bits) -> Value {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:267`) are **not** called by the python, rust
  or
  typescript crates at the tip (the earlier text said so; the rust hit is a corpus fixture's source text). Outside this
  crate `from_bits` has one caller, a language test fixture:
  `use ryo_relations::domain::relations::service::from_bits;`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/fixtures/rows.rs:10`; inside it `relation_row!`
  builds each row's `words` from `to_bits` per cell:
  `$crate::domain::relations::service::to_bits($crate::domain::relations::types::Value::$kind($value))`
  `@2a207464c:crates/ryo/crates/relations/src/domain/catalog/types.rs:180`. `Value` itself is named by `values`
  (rows, cycles), `execution_domain` (spelling), the SDK's re-export and language fixtures.

### 5c. Lines kept for build 139's speed, and why (decision 2)

`FORM`, `NODE_COLUMNS`, `EXTENT`, `SIZE`, `KEYS`, `FactForm`, `FilledKey`, `NodeColumn`, `NodeExtent`, `RelationSize`,
`fact_form`, `node_extent`, `effective_extent`, `covers_own_tree_for`, `relation_size`, `key_columns`, the three new
relations, `declared_terms`. `EXTENT` and `SIZE` are now carried inside `FORM`, and
`node_extent` and `relation_size` are answered by `fact_form` (section 5f): the facts are all kept, under fewer names.
They are what a relation is in logical terms (derived from the tree, or filled by the
language; which ids; how many rows per file; which columns are keys), which is catalog knowledge and the input a plan
needs to pass demand down when rules load (rows-trace causes 4 and 6). Who reads them today:

- `fact_form`: the executor (check_session.rs:658, :1216; pairs.rs:93; reader_run/packet.rs:205, :299) and the growth
  harness.
- `node_extent`, `covers_own_tree_for`, `effective_extent`: the executor and the language's numbered walk.
- `relation_size`, `key_columns`: **no engine code**; only the language's growth harness, which holds every
  language's fillers to them in its contract test:
  `use ryo_relations::domain::catalog::service::{fact_form, key_columns, relation_size};`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/fixtures/growth.rs:13`. So they are proved, not dead.
- `NODE_COLUMNS`: read by nothing outside the crate's own catalog test. Kept (a designed declaration is never dropped
  for having no caller); reported. Under the draft the derived `is_key` reads it (with `EXTENT`), so it gains
  a reader inside the crate.

### Surface audit

The audit compares the other listings and probes and checks/dataflow_paths.py. For names without a direct mention,
the source trace follows the importing sheets’ moves at 2a207464c, including directory moves and renamed calls.
The following names stay public through a moved call, a public signature, a closed enum, or an item declaration.
The service lookups and constant constructors with moved callers have exact consumer lines in the requests file.

| Owner | Public names without a direct mention |
|---|---|
| Catalog | column_name, column_named, covers_own_tree_for, is_key, key_columns, relation_of |
| constants | SYNTAX_ERRORS |
| Class | Structure |
| types | ColumnKeyness, ColumnLookup, FilledKey, Provenance, RelationPromise, TreeCoverage, Folder, FieldWord, FixedName, DeclarationKindIter, DependencyKindIter, DependencyOriginIter, MappingKindIter, ParameterKindIter, SymbolMeaning, ValueKindIter, WordBlock, Wordness, DeclaredTerm, Origin, PlaceNumber, WorkerNumber, TreeColumn |
| ColumnLookup | NotAColumn |
| FilledKey | Many, Unique |
| Provenance | Manifests |
| RelationLookup | NotARelation |
| RelationPromise | Baseline, Optional |
| RelationSize | PerElement, PerPair |
| Expansions | Excluded |
| TreeCoverage | NotOwnTree |
| Description | folder_of, promise_of, provenance_of |
| Terms | is_term, symbol_meaning, term_symbol, unknown_symbol |
| AbsenceCause | NotCode, NotAKeyedDocument, NotADocument, NotYetRead, NoManifests |
| DeclarationKind | Method, Struct, Enum, EnumMember, Trait, Interface, TypeAlias, TypeParameter, Namespace, Package, Import, Variable, Macro, Section, Label, Implementation |
| DependencyKind | Dev, Peer |
| DependencyOrigin | Git, Url, Workspace |
| MappingKind | Implicit, Dotted, Inline, SequenceMember |
| Optionality | Required, Optional |
| ParameterKind | Receiver, Positional, PositionalOrKeyword, KeywordOnly, VariadicPositional, VariadicKeyword |
| ValueKind | Float, Boolean, Datetime, Sequence, InlineMapping, Mapping, SequenceOfMappings, Null |
| WordBlock | Declaration, Mapping, Dependency, Origin |
| ReasonName | literal |
| Symbol | from_le_bytes |
| Cells | node_file, node_id, node_position |
| Flag | Lowered, Raised |
| FileId | from_le_bytes |
| Integer | from_le_bytes |
| RelationsItem | CLASS, FORM, NODE_COLUMNS, SCOPE |
| Term | BLOCK |
| RowKind | literal |

The four private lookups are kind_column, kind_name, capability_relation and is_declaring. KindColumn and
RelationDeclaring are their private results. The dropped describe service was the only external kind_name caller.
PlaceNumber, WorkerNumber and ReportText keep crate-private constructors for constants. Folder, NodeId and TextHash
use From. The item family exports its declaration macro and typed columns and rows for generated language fillers.

### 5d. Restored from main (decision 4)

`capability_relation(OptionalCapability) -> Relation` and `is_declaring(Relation) -> RelationDeclaring`, both
`[main]`, with the case row deleted at 070d4a1275.

### 5e. What stops being public, and what leaves

| Side | Public | Stays | Private | Leaves to table | Leaves to symbols | Leaves to language | Replaced |
|---|---|---|---|---|---|---|---|
| main | 686 | — | — | — | — | — | — |
| tip | 717 | 462 (incl. 2 restored, 12 tree words held) | 241 | 12 | 0 | 3 | 1 (`Words`) |

(717 + 2 restored = 719 = 462 + 241 + 12 + 0 + 3 + 1.) The listing's 475 are those 462 plus the 13 shared
names moved in from `values` and the SDK (review B1). The earlier "16 leave, no home yet" is gone: twelve of them (the
tree words) are named today by language, the SDK, the executor and three language crates, and no listing defines them,
so they were held here, public (decision 5); they moved to `domain/tree` (`Half` to the table). Before the review: 447
stayed, 11 left to the table and 4 to symbols; B2 keeps
`Symbol`, `NO_SYMBOL` and `TextHash` here and sends `NameText` to the table. Private: the 240 per-relation
`constants::{name, summary,
column_name}` (no caller outside the crate at either revision; every caller uses `name`, `summary`, `column_name`)
and `ALL` (`pub const ALL: &[Relation] = &[`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:44`, a second name for `all()`; one reader
in `executor`). To the table: `CellKind`, `Bits` (as `CellWord`), `Count`, `KindBits`, `Offset`, `Position`,
`PropertyId`, `FieldId` (as `FieldCode`), `Span` (as `ByteSpan`), and the two layout types
`pub struct FactColumn(pub Vec<u64>);`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:358` and
`pub struct ColumnsView<'a> {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:363`, which is
what the table sheet already says, and `NameText` (review B2). Kept here, not sent to symbols (review B2): `Symbol`,
`TextHash` and
pub const NO_SYMBOL: Symbol = Symbol(u32::MAX);
@2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:112
To the language listing: `Bytes`, `kinds!`, `NameNote`. Held here: the tree words (decision 5). Every item that leaves
is named in api.txt's `# NO LONGER PUBLIC`.

**How it is built.** Nothing: static data and compile-time code. No constructor, no port, no `dyn`.
The edge constructs the four unit services and hands each using service its dependencies through new.

Each opaque value lives in its concept’s snake-case value directory, with its payload and constructors in value.rs.
The concept’s types.rs re-exports the value at its listed path. Integer constants use from_le_bytes and borrowed
text constants use literal. Runtime callers use From in each direction.
Only NameRef, ReasonName, UnknownReason, FileId, Integer, Symbol and RowKind expose const construction.
PlaceNumber, WorkerNumber and ReportText have crate-private const constructors for the local constants.
Opaque integer and text values use reciprocal From conversions. Const integer constructors preserve all bits.
Text literal constructors validate UTF-8 during const evaluation. Private const helpers work on raw representations
inside the defining module. Table and tree values use their listed conversions. The six term sets keep their
declaration order, EnumCount, static text conversions and IntoEnumIterator. Their private tag decoders return a miss
past the last variant. Term::number and Term::text preserve the declared ordinal and spelling.

### 5f. No `Option` (owner)

Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a
configuration ocnern like that" / "optional is moronic". The listing had eleven public lines answering or holding an
`Option`. Each was read at the tip and split into the cases it really has; the replaced lines are api.txt's NO LONGER
PUBLIC group 6.

- **`EXTENT`, `SIZE`, `node_extent`, `relation_size`, `effective_extent`.** Every item is one of two forms, and the item
  macro already pairs each form with its one extra fact: a node table states an extent and no size,
  `extent { Some($crate::domain::relations::types::NodeExtent::$extent) },`
  `@2a207464c:crates/ryo/crates/relations/src/domain/catalog/types.rs:89`,
  a filled relation a size and no extent,
  `size { Some($crate::domain::relations::types::RelationSize::$size) },`
  `@2a207464c:crates/ryo/crates/relations/src/domain/catalog/types.rs:107`.
  Checked over all 80 items at the tip: 4 node tables, each with an extent; 76 filled, each with a size; none without.
  Here 78: the 4 node tables and 74 filled (decision 8).
  Drafted: `FactForm::NodeTable(NodeExtent)` and `FactForm::Filled { key: FilledKey, size: RelationSize }`; the two
  consts and the two lookups go, `fact_form` answers both. `effective_extent` takes the `NodeExtent` a caller matched
  out
  of `NodeTable` and is total. `covers_own_tree_for(Relation, bool) -> bool` is unchanged (false for a filled relation).
- **`relation_named`, `column_named`** (RyoQL text to a variant): a named answer, `RelationLookup::{Found(Relation),
  NotARelation}` and `ColumnLookup::{Found(Column), NotAColumn}`.
- **`kind_column`**: `KindColumn::{Kinded(Column), Unkinded}`. Private helper and private result, with no moved caller.
- **`optional_capability`**: every relation is declared `baseline` or `optional`, and the `None` was the baseline case,
  `Some(crate::domain::catalog::types::OptionalCapability::$variant)`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:167`.
  Drafted: `promise_of(Relation) -> RelationPromise::{Baseline, Optional(OptionalCapability)}`; its inverse
  `capability_relation` (5d) is unchanged.
- **`term_text`, `unknown_reason`**: two corners of one question, what a `Symbol` cell stands for. Drafted: one
  `symbol_meaning(Symbol) -> SymbolMeaning::{Name, Word(NameText<'static>), Unknown(UnknownReason), Unassigned}`
  (`Unassigned`: in the words' range but no declared word). It stays a concrete, allocation-free `#[inline]` free
  function (adv B5: read per cell): two subtractions and a `match`, as the two calls are today.

Callers at the tip that change (other sheets' code, for the reconcile pass):
`|| ryo_relations::domain::catalog::service::node_extent(rel)`
`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1468`,
`let (Some(size), Some(wide), Some(narrow)) = (relation_size(relation), larger.rows, narrow)`
`@2a207464c:crates/ryo/crates/language/src/domain/fillers/fixtures/growth.rs:257`,
`let covered = if effective_extent(relation, self.walk.walk.includes_expansions(relation)) == Some(NodeExtent::Own) {`
`@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:251`,
`.filter_map(|relation| optional_capability(*relation))`
`@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/use_case.rs:146`,
`ryo_relations::domain::terms::service::term_text(l::Symbol(code))`
`@2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:72`;
and every `relation_named` site (executor 9 files, query_language 4, core 1, the SDK's re-export), `unknown_reason`
(executor `pair_checks.rs:330`, core `finish/service.rs`, language fixtures) and `column_named` (a language fixture).
No other listing names a replaced line; plan's `NodeDemand` names `NodeExtent`, which stays.

### 5g. Domain pattern

Applied from the domain pattern and `PATTERN.md`; enforced by the `domain-relations` entry
(`idiomatic.arch/domain@0.1.0`,
`contracts = ["row_writer"]`, `item-trait = []`; tm-entries.md section 5). Every type on the listing is kept; nothing is
renamed.

- **Four concepts and one contract.** `catalog/`, `description/`, `terms/`, `cells/` each hold `interface.rs` (one trait
  named for
  the directory) and `service.rs` (its unit service and the `impl`); `row_writer/` is a contract concept
  (outbound/language
  implements `RowWriter`), so it has `interface.rs` and a private `interface_test.rs`. Section 5t "Files" is the
  tree.
- The 18 Catalog and six Description methods follow api.txt. Terms has eight methods: `term_symbol`,
  `symbol_meaning`, `is_term`, `declared_terms`,
  `words_of`, `owner_of`, `reason_name`, `unknown_symbol`), `Cells` (7: `to_bits`, `from_bits`, `node_id`, `node_file`,
  `node_position`, `diagnostic_id`, `location`). Why: `service.rs` exports nothing but impls (concept 0.2.0
  `service-shape`),
  so plan and ryoql can test against a local two-relation catalog. The full catalog has 78 relations.
  The split follows the callers: what a query and a plan read (`Catalog`), what is said
  of a
  relation (`Description`, describe and the SDK), what a `Symbol` cell means (`Terms`), how a typed cell is a word
  (`Cells`).
- **Unit services** `CatalogService`, `DescriptionService`, `TermsService`, `CellsService`: `Clone + Copy + Default`, no
  field.
  Catalog lookups scan static names in order. Callers hold generic dependencies supplied through new by the edge.
  The catalog, description, terms and cells services may have zero-sized production implementations.
  This keeps the per-cell calls (`symbol_meaning`, `is_term`, `to_bits`; adv B5) static and `#[inline]`
  (PATTERN.md
  section 5, test 2; no `dyn`, `static-domain-interfaces`).
- **`const fn`.** Five were `const fn` (`capability_relation`, `number_of`, `provenance_of`, `owner_of`,
  `unknown_symbol`);
  a trait method cannot be `const`, so their const forms stay private in `service.rs` (the item macros still use them in
  consts). PM: a const caller gets a named constant in `constants.rs`. Searched at the tip: no `const` or `static`
  item outside this crate is built from any of the five; the only const callers are two `const fn` wrappers that take a
  parameter, `pub(crate) const fn unknown(reason: Unresolved) -> Symbol {`
  `@2a207464c:crates/ryo/languages/python/src/domain/names/service.rs:23`
  and `pub(crate) const fn unknown(reason: Unresolved) -> Symbol {`
  `@2a207464c:crates/ryo/languages/go/src/domain/walked/names.rs:26`,
  each called only at run time (fills and walks). A constant cannot carry the parameter, so no constant is added: the
  two
  wrappers drop `const` and call `TermsService.unknown_symbol(..)` (summary, "Callers to update").
- **Types placed by concept**: the catalog's facts and the shared names (review B1) in `catalog/types.rs`, the 20 words
  in
  `catalog/constants.rs`; the closed vocabularies, `Symbol` and `NO_SYMBOL` in `terms/`; the typed cells and the
  cross-file
  name in `cells/`; `Missing`, `ReportText`, `RowKind`, `UNLOCATED` in `row_writer/`. `src/lib.rs` re-exports each flat,
  so
  every caller's `ryo_relations::Name` path is unchanged.
- **The collection.** The opaque CatalogMembership and the RelationsItem bound live in
  `catalog/collections/relations/interface.rs`; each relation is an item
  directory `catalog/collections/relations/<module>/` with `item.rs` (the unit type, `membership conversion`, `impl
  RelationsItem`, the row
  struct,
  column enum and declaration macro `relation_row!` generates), `item_test.rs`, and `constants.rs` (the three private
  `name` and `column_name` words, section 5e; `summary` is not built). The root re-exports each item module as
  `<module>`
  (`pub use catalog::collections::relations::<module>::item as <module>`), so
  `ryo_relations::syntax_error::SyntaxErrorRow` keeps
  its path. The five list macros live in `catalog/service.rs` (`#[macro_export]` keeps `each_relation!` and the hidden
  `relation_names!` at the root, as each item's hidden declaration macro is, ledger L19);
  `relation_row!` is in `form/service.rs` and builds
  each row's words through `CellsService`'s `to_bits`.
- Private mocks in cases.rs compare borrowed cells
  and retain partial reports for the blanket writer implementation test.
  Each concept’s `service_test.rs` carries its section 6 cases
  (catalog 14, relations 8 split between
  `catalog/`
  and `description/`, terms 8, answers 1 into `terms/`).
- **Nothing in a nu-hex folder.** No `domain/`, `inbound/`, `outbound/`, `use_cases/`: `no-hex-folders` refuses them,
  and the
  `nu-hex-relations` entry is replaced by `domain-relations`.
- **The crate-private concept `form/`** : `pub(crate) trait Form` (`fact_form`, `scope_of`, `key_columns`, `is_key`,
  `effective_extent`, `covers_own_tree_for`, `tree_reading`) and `FormService`, holding the tip's `domain/catalog/`
  mechanics
  (`declared_lookups!`, the extent and coverage functions, `relation_row!`) and `is_key`. `CatalogService` answers those
  seven
  `Catalog` methods by calling `FormService` (`#[inline]`, static, both unit structs: no run-time cost). It exists only
  so
  `catalog/service.rs` fits the 400-line `file-length` budget (section 5t); nothing outside the crate sees it. The
  shared names
  of review B1 sit in `description/types.rs` for the same reason. `tree_reading` is one `match` there over `Relation`
  (the six
  relations the tip named by string), not a new item clause.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-relations`, `nu-hex-relations`,
`idiomatic-rust`, the
`catalog-lists-every-item` and `grammar-lists-every-parser` entries; tm-entries.md). Row V7 of tm-entries.md section
5.15 and 26 lines the owner's
rule adds (constants and words that Tastemaker allows in a `constants.rs`; the owner allows none).

- `Expansions { Included, Excluded }` is the tip's `includes_expansions: bool` (catalog/service.rs:334, :360), defined
  here once:
  `effective_extent` and `covers_own_tree_for` take it, and the language's `WalkUseCase::includes_expansions` answers
  it.
- `covers_own_tree_for -> TreeCoverage { OwnTree, NotOwnTree }` in place of `bool`.
- `NODE_COLUMNS: &'static [TreeColumn<Self::Column>]` with `TreeColumn { column, node }`, and
  `declared_terms -> impl Iterator<Item = DeclaredTerm>`
  with `DeclaredTerm { symbol, text }`, in place of two tuples; same order, same contents.
- The 20 column and relation words (`BOOLEAN` .. `UNPARSED`) and `kind_name` are `NameRef<'static>`, the type
  `name`/`column_name`
  already answer; `UNLOCATED` is `ReportText<'static>` (a word a report writes); `DIAGNOSTIC_BASE` is
  `ryo_tree::ChildOrdinal`
  (the first ordinal `diagnostic_id` gives a diagnostic) and `CROSS_PLACE` is `PlaceNumber` (the bit of a name that left
  its file).
  Values unchanged.

**Files.** The concept tree (`PATTERN.md` sections 2 and 3; the domain pattern). Files are named only by
primitive; each directory's sibling module file holds `mod` lines only.

```text
crates/ryo/crates/domain/idiomatic-sh-ryo-relations/src/
├── lib.rs                        # concept `mod` lines (`mod form;` crate-private); flat `pub use`; 78 item re-exports
├── catalog/folder.rs  # mod lines only
├── catalog/name_ref.rs  # mod lines only
├── terms/reason_name.rs  # mod lines only
├── terms/unknown_reason.rs  # mod lines only
├── terms/symbol.rs  # mod lines only
├── cells/file_id.rs  # mod lines only
├── cells/integer.rs  # mod lines only
├── cells/node_id.rs  # mod lines only
├── cells/place_number.rs  # mod lines only
├── cells/text_hash.rs  # mod lines only
├── cells/worker_number.rs  # mod lines only
├── row_writer/report_text.rs  # mod lines only
├── row_writer/row_kind.rs  # mod lines only
├── description/language_name.rs  # mod lines only
├── description/relation_name.rs  # mod lines only
├── description/kind_word.rs  # mod lines only
├── description/field_word.rs  # mod lines only
├── description/fixed_name.rs  # mod lines only
├── description/host_column_name.rs  # mod lines only
├── description/host_relation_name.rs  # mod lines only
├── catalog.rs                    # mod lines of catalog/
├── catalog/<value>/value.rs  # folder, name_ref: private representation and conversions
├── catalog/                      # what a query and a plan read of each relation
│   ├── interface.rs              # Catalog (18 methods)
│   ├── service.rs                # CatalogService; form methods via FormService; the list macros (about 340 lines)
│   ├── service_test.rs           # the catalog rows
│   ├── types.rs                  # Relation, Column, FactForm, the lookups, TreeReading, Folder, NameRef (about 350 lines)
│   ├── constants.rs              # BOOLEAN .. UNPARSED, the 20 private words
│   ├── collections.rs            # pub mod relations;
│   ├── collections/relations.rs  # one `mod` per item (78)
│   └── collections/relations/    # the collection: one sealed item per relation
│       ├── interface.rs          # RelationsItem and CatalogMembership
│       ├── analyzed_source.rs  # mod lines only
│       ├── annotates.rs  # mod lines only
│       ├── annotation_evaluation.rs  # mod lines only
│       ├── assigns.rs  # mod lines only
│       ├── attribute_path.rs  # mod lines only
│       ├── binding_event.rs  # mod lines only
│       ├── binding_read.rs  # mod lines only
│       ├── binding_resolution.rs  # mod lines only
│       ├── binding_shadow.rs  # mod lines only
│       ├── binding_use.rs  # mod lines only
│       ├── brace_format_field.rs  # mod lines only
│       ├── brace_format_parse.rs  # mod lines only
│       ├── bytes_literal.rs  # mod lines only
│       ├── call_argument.rs  # mod lines only
│       ├── comment.rs  # mod lines only
│       ├── compiler_feature.rs  # mod lines only
│       ├── constant_key.rs  # mod lines only
│       ├── decorates.rs  # mod lines only
│       ├── defines.rs  # mod lines only
│       ├── directive.rs  # mod lines only
│       ├── embedded_expression.rs  # mod lines only
│       ├── entry.rs  # mod lines only
│       ├── expression_shape.rs  # mod lines only
│       ├── expression_type.rs  # mod lines only
│       ├── file_package.rs  # mod lines only
│       ├── filesystem_executable.rs  # mod lines only
│       ├── filesystem_file.rs  # mod lines only
│       ├── filesystem_line_count.rs  # mod lines only
│       ├── filesystem_read_failure.rs  # mod lines only
│       ├── flow_block.rs  # mod lines only
│       ├── flow_edge.rs  # mod lines only
│       ├── flow_member.rs  # mod lines only
│       ├── flow_step.rs  # mod lines only
│       ├── format_field.rs  # mod lines only
│       ├── format_parse.rs  # mod lines only
│       ├── format_specification.rs  # mod lines only
│       ├── function.rs  # mod lines only
│       ├── function_terminal.rs  # mod lines only
│       ├── identifier.rs  # mod lines only
│       ├── implicit_symbol.rs  # mod lines only
│       ├── inherits.rs  # mod lines only
│       ├── interpolated_string_literal.rs  # mod lines only
│       ├── language_target.rs  # mod lines only
│       ├── literal_expression_parse.rs  # mod lines only
│       ├── literal_properties.rs  # mod lines only
│       ├── lookup_scope.rs  # mod lines only
│       ├── manifest_diagnostic.rs  # mod lines only
│       ├── mapping.rs  # mod lines only
│       ├── module_identity.rs  # mod lines only
│       ├── numeric_literal.rs  # mod lines only
│       ├── package_dependency.rs  # mod lines only
│       ├── parameter.rs  # mod lines only
│       ├── pattern_child.rs  # mod lines only
│       ├── pattern_parse.rs  # mod lines only
│       ├── pattern_syntax.rs  # mod lines only
│       ├── project_namespace_membership.rs  # mod lines only
│       ├── prose.rs  # mod lines only
│       ├── qualified_name.rs  # mod lines only
│       ├── raw_format_field.rs  # mod lines only
│       ├── raw_format_segment.rs  # mod lines only
│       ├── reference.rs  # mod lines only
│       ├── resolves.rs  # mod lines only
│       ├── scope.rs  # mod lines only
│       ├── semantic_child.rs  # mod lines only
│       ├── semantic_syntax.rs  # mod lines only
│       ├── sequence_element.rs  # mod lines only
│       ├── source_dependency.rs  # mod lines only
│       ├── source_location.rs  # mod lines only
│       ├── standard_library_import.rs  # mod lines only
│       ├── static_call.rs  # mod lines only
│       ├── static_import.rs  # mod lines only
│       ├── string_literal.rs  # mod lines only
│       ├── syntax_child.rs  # mod lines only
│       ├── syntax_error.rs  # mod lines only
│       ├── syntax_tree.rs  # mod lines only
│       ├── token_link.rs  # mod lines only
│       ├── visibility.rs  # mod lines only
│       ├── workspace_member.rs  # mod lines only
│       └── <module>/{item.rs,item_test.rs,constants.rs}   # .. 78 item directories; constants: name, column_name
├── form.rs                       # crate-private: `pub(crate) mod interface; pub(crate) mod service;`
├── form/{interface.rs, service.rs}   # Form, FormService, declared_lookups!, is_key, tree_reading, relation_row!
├── description/<value>/value.rs  # Private boxed spelling, conversions and borrowed view
├── description.rs                # mod lines of description/
├── description/{interface.rs, service.rs, service_test.rs, types.rs}   # Description (6 methods), the shared names
├── terms.rs                      # mod lines of terms/
├── terms/<value>/value.rs  # reason_name, unknown_reason, symbol: private representation and conversions
├── terms/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # Terms, the word sets, NO_SYMBOL
├── cells.rs                      # mod lines of cells/
├── cells/<value>/value.rs  # file_id, integer, node_id, place_number, text_hash, worker_number: private representation and conversions
├── cells/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # Cells, the typed cells, the constants
├── row_writer.rs                 # mod lines; #[cfg(test)] mod interface_test;
├── row_writer/<value>/value.rs  # report_text, row_kind: private representation and conversions
└── row_writer/{interface.rs, types.rs, constants.rs, interface_test.rs}   # RowWriter, Rows, private test
```

What each file holds beyond the comment:

- `catalog/service.rs`: `CatalogService`, `impl Catalog` (`fact_form`, `scope_of`, `key_columns`, `is_key`,
  `effective_extent`, `covers_own_tree_for`, `tree_reading` answered by form's `FormService`); `each_relation!`,
  `kept_relations!`, `optional_relations!`, `relation_names!`; the catalog half of the tip's
  `catalog_lookups!`; the private const form of `number_of`.
- `catalog/types.rs`: `Relation`, `Column`, `Class`, `ColumnKeyness`, `ColumnLookup`, `FactForm`, `FilledKey`,
  `KindColumn`, `NodeExtent`, `OptionalCapability`, `Provenance`, `RelationDeclaring`, `RelationLookup`,
  `RelationNotes`, `RelationPromise`, `RelationSize`, `RowScope`, `Expansions`, `TreeCoverage`, `TreeColumn<C>`,
  `TreeReading`, `Folder`, `NameRef`.
- `form/service.rs` (about 370 lines): `pub(crate) trait Form` (the seven methods above), `FormService`;
  `declared_lookups!` (the tip's catalog/service.rs 170-308 less `needs_notes`), `effective_extent`,
  `covers_own_tree_for`, `is_key`, `tree_reading` (one match), `relation_row!`.
- `description/`: `Description` (6 methods), `DescriptionService`; private const forms of `capability_relation`,
  `provenance_of`; types `HostKind`, `HostColumnName`, `HostRelationName`, `HostedColumn`, `HostedRelation`,
  `KindVocabularies`, `KindVocabulary`, `KindWord`, `FieldWord`, `FixedName`, `LanguageName`, `RelationName`.
- `terms/`: `Terms` (handle `Term`), `TermsService`; types `Symbol`, `AbsenceCause`, `DeclarationKind`,
  `DependencyKind`, `DependencyOrigin`, `MappingKind`, `Optionality`, `ParameterKind`, `SymbolMeaning`, `ValueKind`,
  `Vocabulary`, `WordBlock`, `Wordness`, `ReasonName`, `UnknownName`, `UnknownReason`, `DeclaredTerm`; constant
  `NO_SYMBOL`; private const forms of `owner_of`, `unknown_symbol`.
- `cells/`: `Cells`, `CellsService`; types `Value`, `Flag`, `Locatedness`, `FileId`, `Integer`, `NodeId`, `Origin`,
  `Name`, `NamePlace`, `PlaceNumber`, `TextHash`, `WorkerNumber`; constants `NO_FILE`, `NO_SPAN`, `DIAGNOSTIC_BASE`,
  `CROSS_FILE`, `CROSS_PLACE`.
- `row_writer/`: the contract `RowWriter` (handle `Rows<Row>`); types `Missing`, `ReportText`, `RowKind`; constant
  `UNLOCATED`; `interface_test.rs` tests the blanket implementation with local sinks.

Why this split: the tip's `domain/catalog/` mechanics (`declared_lookups!`, the extent and keys, `relation_row!`) sit
in the crate-private concept `form/`, and the shared names in `description/types.rs`, so `catalog/service.rs` and
`catalog/types.rs` stay under `idiomatic.arch/file-length`'s 400 lines (one tree put about 650 and 440 there). `form/`
follows application/screen sheet 5x: a crate-private concept (PATTERN.md section 2), so no public line changes; a
caller still holds `R: Catalog`. Sizes are the summed source ranges plus the new glue. The two one-language relations
(`indent_region`, `mention`) are left behind for their languages; `Holds` and each item's `summary()` are not built.
No `errors.rs` (every lookup is total), named opaque scalar values, no `item-trait` (the items
implement this crate's own `RelationsItem`). The seal's compile-fail test (section 6) sits in `tests/ui/` of this
crate. Its trybuild integration driver is `tests/compile_fail.rs`. Beside it, `tests/allocations.rs` (`dhat::Alloc`
as its global allocator, build 139's counter, one test alone in
its process: `columns_answer_a_static_slice`; moves.tsv's last row) and `benches/performance.rs` (brief item 7).

### 5w. Enum variants listed

`AbsenceCause`, `DeclarationKind` (22), `DependencyKind`, `DependencyOrigin`, `MappingKind`, `Optionality`,
`ParameterKind`, `ValueKind`, `Vocabulary` (`Open`, `Closed(WordBlock)`), `WordBlock`, `Wordness`, `Locatedness`,
`Value` (`Node(NodeId)`, `Symbol(Symbol)`, `Name(Name)`, `File(FileId)`, `Span(ByteSpan)`, `Number(Integer)`,
`Flag(Flag)`) and `Origin` (`Source`, `Derived(WorkerNumber)`) list the tip's variants (2a207464c, relations
`src/domain/...`; path and line in each first variant's tag). The 78 column enums (`<Relation>Column`) are one template
line: one unit variant per column, the row's field in UpperCamel, in the row's order (`relation_row!`); the stub check
instantiates it for every declaration in catalog-fields.tsv.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has three sections. Public
lines in USE CASES, PORTS and FACTORIES are compared after expansion. 44 lines are listed private, each with its reason.
USE CASES: the four interfaces (`Catalog`, `Description`, `Terms`, `Cells`), the 78-relation family (each relation's
item, row and column, which `Column` names and the languages fill), and `each_relation!`, which a language expands.
PORTS: `RelationsItem` with its opaque `CatalogMembership`, `Term` with its six sets, `RowWriter` and `Rows`, the
contracts the
items and the languages implement, with all they name. FACTORIES: the four unit services. Public as moved callers name
them (ledger L19, L20): `relation_names!`, the 78 `<relation>!`, `CONTEXT`, `NUMBER`, `PARENT`, `SOURCE`,
`SYNTAX_ERRORS`, `UNPARSED`, `DIAGNOSTIC_BASE`, and `CROSS_FILE`, `CROSS_PLACE` (outbound/language's moved symbol table
reads them, ledger L74). Private: the catalog's 14 other name constants and four internal collection macros.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- **The catalog holds 78 relations, not 80 (decision 8).** Owner (D2): "2. no fix it right now". The criterion
  is checks/leaks.py:150-158's: a relation one language fills while every other language answers a `Not*` absence,
  never `NotYetRead`; only `indent-region` (python) and `mention` (rust) meet it. Both leave for languages/python and
  languages/rust, which declare them as named relations (`WalkUseCase::named_declarations()`, `Fillers::named`,
  outbound/language sheet 5L); the engine reads them on build 139's named path (`supplier.named(schemas, ..)`, read for
  the surviving programs only, partials kept apart; check_session.rs:1320-1350), with no new mechanism
  (mechanisms.md, the row for this move). moves.tsv rows 243-246 and 279-282 are `left-behind: to languages/<lang>`;
  rows 42, 54, 55 and 81 drop their arms and mod lines; the item tests move to languages/tests.tsv. Gate: Ruff
  suppression on dagster (`fragments/noqa-ranges.ryoql` reads `indent-region`; perf row 56) and the Tastemaker rules
  that read `mention` keep their answers and are measured at gate-outcome.md section 8.4.
- **`Catalog::tree_reading(relation) -> TreeReading` (new)**: `Nodes`, `Edges`, `Places`, `TokenLinks`, `Filled`,
  declared by the catalog in one `match` (`form/service.rs`). screen and plan decide which relations the engine reads
  Plan retains the relation address for fallback. A supplied table wins for all four native schemas.
  TokenLinks requires token order. Each eligible schema retains its own columns. Operators binds this per file
  without importing the catalog. Filled uses table access; provenance distinguishes engine, manifest and tree facts.
- Column docs say each column once in logical words (rows 40, 292); the doc examples and the value-kind doc name no
  language
  (rows 58, 75); `summary()` texts go with describe, so the interpreted-language wording in them is not carried (rows
  114, 226).

### 5T2. Tastemaker on the stubs (tm-assets/proof/stubs-specs.tsv)

- `each_relation!` and the four private collection macros are listed at `catalog::service`, where PATTERN.md section 2
  puts a concept's macros (`root-declares`); `#[macro_export]` exports `each_relation!` at the root. `relation_names!`
  (defined in `catalog/service.rs`) and each relation's declaration macro (defined in its `item.rs`, where the tip's
  `crate::<relation>!(crate::relation_row)` call sits) are listed at the root path their `#[macro_export]` gives them.
- `RelationsItem` names the table's `ryo_table::tables::types::{CellWord, CellKind}`, its concept module, which
  `collection` 0.1.2's
  interface allowlist admits for a domain crate (0.1.1 refused the flat root name).

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is
tagged ``. Build 139's mechanisms are moved, not redesigned.

- **`Description` has callers again** (dataflow.md D17; decision 7's flag settled by build 139's own callers, moved with
  their code):
  screen's `prepare_screens` calls `class_of` (executor check_session/pairs.rs:87) and project's population calls
  `needs_notes` (check_session/project.rs:62); their listings name it on a `# DATAFLOW` CALLS line, and dataflow.py
  reaches it. Nothing in this listing changes but the tag.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 78 item tests (79 rows): `words(row)` per relation | `R/domain/relations/collections/relations/*/item_test.rs` at the tip | carried; the compared type becomes `[CellWord; N]` |
| catalog service test, 14 rows (form, extent, size, keys, scope, notes) | `fn succeeds() {`  `@2a207464c:crates/ryo/crates/relations/src/domain/catalog/service_test.rs:275` | carried as is |
| relations service test, 8 rows | `R/domain/relations/service_test.rs` at the tip | carried |
| the capability round trip row | `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service_test.rs:115` | **restored from main** |
| terms 8 rows, answers 1 row | `R/domain/{terms,answers}/service_test.rs` | carried |
| kinds 4 rows | `R/domain/kinds/service_test.rs` | leave with `kinds!` (decision 5) |
| the seal, compile-fail | `@2a207464c:crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs:9` | trybuild driver runs a conforming local impl and checks the missing membership conversion alone |
| 34 pinned doctests | catalog methods, six types and five item modules | 29 retained; the five summary examples leave with describe |
| growth harness (size and keys held per language) | `language/src/domain/fillers/fixtures/growth.rs` | stays with the language contract; it is the proof of `SIZE`/`KEYS` |
| `is_key` agrees with what items declare | — | **MISSING**: one row asserting the drafted `is_key` equals the 13-column list it replaces less `mention`'s (12), and one asserting a `KEYS`-only column (scope `Child`, token_link `Source`) is `Plain` (checked by reading at the tip: equal) |
| the engine's copies of catalog facts match the catalog | — | **MISSING** while the copies exist (section 9: `TOKEN_COLS`, relation names as text) |
| `tree_reading` names the six relations the tip read from the tree, every other `Filled` | — | **new** (tests.tsv) |
| a cross-file `Name` is equal, ordered and hashed by its hash alone (types.rs:126-156) | — | **new** (tests.tsv `a_cross_file_name_is_equal_ordered_and_hashed_by_its_hash`) |
| acceptance feature | — | none on either side; `describe`'s features (in `core` today) cover listing and describing |

## 7. Perf gains it carries

No row of `perf-gains.tsv` has code in this crate: the catalog is declarations. Re-checked row by row against the tsv
(the first draft was written before it existed and used section 10.3): the rows the review names (3, 7, 12, 31, 44,
and 4, 24, 45 added) plus 39, which the first draft paired with 44. For each, the declaration here it depends on.

| Row | State, crates (tsv) | Measured (tsv) | What here it depends on |
|---|---|---|---|
| 3 | upgrades.md §7, benchmarks | I001 fastapi 1,354 M to 413 M finishing Ir, 0.455 to 0.22 s | rewrite query text over general relations; 587 byte-equal findings, fastapi/dagster CPU beyond noise |
| 4 | live; project, language | without it: sources 6,205 -> 26,183, parses 8,660 -> 25,762, +70 MiB, +25% CPU | `RowScope::Project` / `scope_of`: which relations need the project; the per-language statement (`uses_project`) is the language contract's |
| 7 | live; project, plan | dagster 26.127 -> 22.124 CPU-s and 1,245.4 -> 477.0 MiB; fastapi 3.371 -> 2.768 | `SCOPE` / `scope_of` ("which the partition of a step that reads it follows", interface.rs:34): the plan's cut reads it when rules load |
| 12 | live; language, execute | not measured | `FactForm`: a `NodeTable` relation is never filled, a `Filled` one is filled at first read (executor `check_session.rs:1216`) |
| 24 | live; language | dagster 13.183 -> 12.333, django -8.93% | `FactForm` and `NodeExtent` let one provider call per file answer every relation a surviving program needs (the call is the language contract's) |
| 31 | live, partly undone by row 3; languages/python | nine rules' step CPU django 1.818 -> 0.866 s; I001 dagster 2.796 -> 0.887 s | the catalog lets a language publish a fact it holds as a relation: `binding-resolution` and `lookup-scope` (added 11-19, 11-20); the link to these two is by date |
| 39 | live; language, symbols | django 16.29 -> 13.93; native_get 229.2 M -> 12.5 M | `FactForm::NodeTable` and `NodeColumn`: the tree relations are read in place as columns, not filled (`reader_run/packet.rs:205`) |
| 44 | live; languages/python, language | fact layer django 0.763 -> 0.293 CPU-s; django 32.46 -> 28.08 | `FactForm::Filled` with `FilledKey`: facts written by the language as columns of a catalog relation |
| 45 | live; languages/python | 19.93 -> 15.00 CPU-s; peak 1,118 -> 946 MiB | nothing here: rule text over the catalog's relations; the catalog does not force a whole-file form |
| 56 (**F1**) | live; languages/python, domain/relations | c57 -> c62 on one binary: dagster 15.17 -> 13.21, django 6.80 -> 6.34 total CPU-s (the gain is c57 -> c61: dagster 12.48); suppression dagster 2.651 -> 0.680 | the catalog relations the rewritten rule text reads, `token_link` and `annotation_evaluation` (their items, `columns`, `FactForm::Filled`), declared here once and filled by the language; nothing of the rule text is here (L2), and no catalog line forces a whole-file form, so a rule's first step stays the cheap test it is written with (the plan's `Lower::lower`) [row added: perf-gains.tsv names this crate; the sheet had no line for it] |

**Hot paths through this crate, traced (adversarial review).** The catalog is crossed at run time in four ways;
each survives the draft:

- per project row: build 139's `Collect::rows` read `columns(relation).len()` with two heap allocations per row;
  `columns` is now a static slice, zero. `Collect::rows` and its row copy are gone (outbound/language api.txt): the
  local tests borrow the encoded row to compare cells. The project path fills the store in application/project.
- per file, per bound relation: `number_of`, `kinds`, `fact_form`, `node_extent`, `scope_of` (`match` over a closed
  enum, static answers; rows 12, 24, 39), plus `columns(..)[column]` per node column, allocation-free under the draft.
- per cell: `term_text` (`packet.rs:72`), `unknown_reason` (`pair_checks.rs:330`) and `to_bits` inside each item's
  `words`: concrete, allocation-free free functions (row 39's word cache sits on them). Kept so, with `#[inline]`.
- per row inside a fill: `Rows::write` then `words(row)`, monomorphic. The language listing already makes the fill
  generic (`&mut impl Rows<Row>`), which removes the `dyn` call per row the tip pays (rows 5, 44).
- by text: `relation_named` inside `visit` (section 9). Not this crate's call site; the operators and execute listings
  already hand a `Relation` (`OperatorCall::Base(RelationInput)`, `&[Relation]`).
Whole fills remain the unit of production. M49 defers demand narrowing. Upgrade §7 attributes 21 M of 941 M
additional instructions to fills. The benchmark owns the evaluation rewrite.

Room it must keep for gains not yet had: rows-trace causes 4 and 6 (a plan that sees `keys` and `size` can swap a
derived table for a keyed fill and pass columns and keys down to the language). That is why `SIZE`, `KEYS` and
`is_key` stay, and why decision 2 asks for one definition of a key.

**Aim 3: past changes that would have landed inside this crate alone under the draft.** The catalog additions of
8abefc84de (`SIZE`, `KEYS`, `NODE_COLUMNS`, `EXTENT`: every item's clauses), 3097109506 (`FactForm`), 23cf0575d0
(`effective_extent`), 6dd5a7db92 (`covers_own_tree_for`, moved in from the executor) and 234cbf3c2b
(`declared_terms`) are declarations here; under the draft they land here and their readers change only where they
use the new fact. **Would still cross:** a new relation (rows 31 and 44: `binding-resolution` 57df0568c7 and
`lookup-scope` 7f03f3068b) is a catalog line plus each
language's fill. The benchmark query rewrite uses the existing catalog.

The L28 catalog addition regenerates the language method and changes the implementing languages and pack together.
Gate both D2 cells in gate-outcome.md §8.4. Project receives the edge-selected Description at construction.

## 8. Benchmarks that cover it

Name lookups scan in declaration order. Typed catalog values select match arms. The performance bench covers both.

| Benchmark | What it names here | After the draft |
|---|---|---|
| python `fillers` (tip only; per relation `ns-per-element`, `growth-percent`; **no Asymptote lock holds them** at either revision, benchmarks sheet G11; the lock to add: the bench registered as a `[[bench]]` of the python crate and its measures seeded in the `bench` operation's lock, `crates/ryo/.asymptote/operations/`, benchmarks decision 5) | `Relation` and `Column` through the SDK: `self, CellWord, Column, Count, FactAnswer, FillExtent, FilledColumns, NodeTable, Relation,` `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:13` | unchanged in what it measures; `Relation`/`Column` keep their names |
| the growth harness (a contract test, not a bench) | `fact_form`, `key_columns`, `relation_size`, `all`, `columns` | unchanged |
| the lint images, the Tastemaker check, `benchmark` crate | no `ryo_relations` name at either revision (the `benchmark` crate names none) | untouched |

Name resolution borrows names in order, up to 78 relations or the columns of one relation. Hits and misses allocate
nothing. The scalar per-cell operations stay generic and inline.

## 9. Checks

IMPORTS: table, tree
CROSSED: per row

- **Imports.** Today none (Cargo: `strum` only; Tastemaker line 27 allows no sibling). Drafted: `table` and `tree`
  (Made: `ChildOrdinal` in `diagnostic_id`), below
  `relations` in the agreed order. The first draft also imported `symbols`; after review B2 nothing here names a
  symbols type. The Tastemaker allowlist (tip line 27) must list `table` and `tree`. Dev only: `dhat` =0.3.3 (the
  allocation test's counter, build 139's; ledger L2), trybuild and divan (the bench).
- **Layout words in signatures.** Removed from this crate: `FactColumn(pub Vec<u64>)`, `ColumnsView`, `Bits`.
  `FactForm::NodeTable` names the tree (a logical thing every file has), not a layout. `FilledKey`'s doc says "how
  the engine indexes" a relation; its variants are logical (unique, many, whole); the doc wording is decision 2.
- **How often it is crossed.** The lookups: per request, when rules load, in a plan. `Rows<Row>::write` is crossed
  **once per row, through `dyn`**: `rows: &mut dyn Rows<<I::Relation as RelationsItem>::Row>,`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/service.rs:54`. That breaks the owner's rule (once per
  file or set, generic); the fix is on the language sheet (make the fill generic over `impl Rows<Row>`, or hand over
  whole columns), not here: the trait's shape allows both. The language listing has taken the generic fill;
  its project path (`file_rows`, `project`) still takes `&mut dyn RowWriter`, a `dyn` call per project row.
  `columns(relation)` allocated per call (two `Vec`s) and is read per project row; the draft answers a static slice
  (section 5b).
- **Catalog facts read at run time by text, and copied.** The executor looks relations up by name while running a
  file: `let rel = relations::service::relation_named(NameRef(name))?;`
  `@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1465` (inside `visit`, which starts at :864), and
  `match relation_named(NameRef(rel)) {`  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:597`;
  `relation_named` is a scan of up to 78 admitted names (80 at the tip) (`pub fn relation_named(text: NameRef<'_>)
  -> Option<Relation> {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:191`). It names relations as text:
  `"syntax-tree" | "semantic-syntax" => Some(Native::Tree(extent_of(run, rel))),`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:606`, and copies a relation's columns:
  `pub const TOKEN_COLS: [(&str, Ty); 5] = [("source", Ty::Node), ("target", Ty::Node),`
  `("link-kind", Ty::Sym), ("file", Ty::File), ("span", Ty::Span)];`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:591`. The catalog's own doc says "so the engine never names
  one" (`types.rs:389`). Owner's rule: decided when rules load, never looked up while running. The draft keeps
  `relation_named` for RyoQL (text enters once) and asks the plan, programs and execute sheets to hold `Relation`.
- **One definition per concept.** Two concepts, not one: "no two rows share it" (`is_key`'s list, the items'
  `FilledKey::Unique` and own node-table ids) and "a fill by key is promised for it" (the items' `KEYS` and the
  language's `KeyedFillItem::KEYS`). Each gets one definition; they are not merged. The earlier text counted three
  statements of one concept: `is_key`'s list, the items' `KEYS`
  and `FilledKey::Unique`, and the language's `const KEYS: &'static [Column];`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:82`, held equal only by a doctest
  (`/// assert_eq!(<TokenLinkFill as KeyedFillItem>::KEYS, key_columns(Relation::TokenLink));`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:78`). Also two names for a column's name: this
  crate's `NameRef<'static>` and `pub struct ColumnName(pub Box<str>);`
  `@2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:218`, beside the table listing's own
  `ColumnName(pub Box<str>)` (decision 1).
- **Generics, not `dyn`.** Nothing in the drafted listing is a `dyn`; the two ports that wrap `all()` (core's
  `LanguagePort::relations`, RyoQL's `CatalogPort`) are `dyn` today and are the describe and ryoql sheets' to settle (:
  ryoql removed `CatalogPort` and reads `Catalog` as a generic; describe keeps the language port as a port).

## 10. Decisions for the owner

**1. What leaves the catalog for the table.**
Example: the row type of `lookup-scope` has fields `NodeId`, `Symbol`, `Integer`, `FileId`, `Span`; its words are
`Bits`; its kinds are `CellKind`. `CellKind`, `Bits`, `Span`, `Position` are table shape; `Symbol` is one file's name
number (not the run's: review B2), so it stays.
Why: three crates now define the same things, and the table listing already claims these names.
What we get: one definition each, and this crate imports `table`, below it. Also one word for a
column's name: today `values::descriptions::ColumnName`, this crate's `NameRef`, and the table listing's `ColumnName`.
**My pick:** move the 12 items listed in 5e down (the 11 layout words and `NameText`): to the table, except `KindBits`,
`FieldCode` and `PropertyId`, which are tree words and are `domain/tree`'s (Made, owner: make it now); keep `Symbol`,
`NO_SYMBOL` and `TextHash` here, as review B2 resolves (the first draft sent them to symbols); `Rows<Row>` and
`RowWriter` stay here (they name the catalog's row types, and the table sheet agrees); the table listing's `ColumnName`
and `values`' are made one, owned by the table.

**2. Storage hints are catalog knowledge; one definition of a key.**
Example: `lookup-scope` declares `form Filled(Many(Reference))`, `size PerElement`, `keys [Reference]`; `function`
declares `Filled(Unique(Id))` and `is_key` repeats `Function::Id` by hand. `relation_size` and `key_columns` are read
only by the growth harness; `NODE_COLUMNS` by nothing outside this crate.
Why: these are logical facts (derivation, extent, cardinality, keys), exactly what a plan needs to pass demand down
when rules load; the alternative (moving them to the store) would make the plan import an outbound crate.
What we get: the inputs for rows-trace causes 4 and 6 stay in the domain; one definition for each of the two
key concepts instead of three statements (uniqueness; a promised fill by key).
**My pick:** keep all five declarations here; derive `is_key` from `FORM` (`Unique`) and, for node tables, `EXTENT`
`Own` with `NODE_COLUMNS` mapping to `NodeColumn::Id`, **never from `KEYS`** (checked: equal to today's 13;
`KEYS` would add 11 columns that repeat); make the language's `KeyedFillItem::KEYS` read `key_columns` instead of
restating it (same concept); reword `FilledKey`'s doc from "how the engine indexes" to "which column identifies a
row". Also settle **the typed cells** (`Value`, `to_bits`, `from_bits`, `NodeId`, `FileId`, `Integer`, `Flag`, the
cross-file `Name`). The review said decide with the table spike. The spike recorded FAIL (its cost is
in the executor's per-cell reads, not in these types), so that decision will not come from it, and a group with no home
cannot be built. **Recommendation, applied in api.txt: they are owned here**, as today: the generated row structs and
`Rows::partial_at` hold them, so they must sit in this crate or below, and the execute, project, screen, language and
programs listings already name them `ryo_relations::*`. Made (owner: make it now): **they stay here, final** (table
sheet decision 4 agrees); the
cross-file name cell (`Name`, `NamePlace`, `PlaceNumber`, `Origin`, `WorkerNumber`, `CROSS_FILE`, `CROSS_PLACE`) with
them.
   Accepted (owner: accept all picks for now): form, extent, size and keys stay in relations; `is_key` is derived from
   the form, never from `KEYS`.

**3. One sealed trait plus `all()`: does it serve every caller?.**
Example: the language crate is generic over `R: RelationsItem`; the plan, describe and RyoQL call `columns(relation)`
and friends by value; the language contract expands `each_relation!` and the per-relation macros; the executor calls
`relation_named` by text inside `visit`.
Why: the three static ways cost nothing at run time; the fourth (by text, at run time) is the one that does, and it is
outside this crate. At build 139, two wrapper ports returned `all()`. RyoQL reads the injected Catalog directly.
What we get: the catalog stays a domain crate with no use case and no port (a trait with one implementation would be
an abstraction with one user).
The owner binds selected Relation inputs once per compatible load and language before spread. Workers read
BoundPrograms. RyoQL receives Catalog through its constructor. The same catalog serves by-value lookups, generic
items and
generated macros.

   Accepted (owner: accept all picks for now): the three ways callers use today are kept, written as the contract; the
   owner binds selected relations before spread (M8).

**4. Restore what 070d4a1275 deleted.**
Example: `capability_relation` and its round-trip row; `is_declaring`, whose type `RelationDeclaring` is still
public with no user.
Why: deleted on "nothing live names it", the evidence the owner ruled out.
What we get: the check that capabilities and optional relations are one set; no orphan public type.
**My pick:** restore both from main (`[main]` in api.txt) with the row. If the owner wants `is_declaring` gone,
the type goes with it, by his word.
   Accepted (owner: accept all picks for now): `capability_relation` and `is_declaring` are restored from main, with the
   round-trip test.

**5. Sixteen items that are not the catalog and have no home on any sheet.**
Example: `Flags`, `TOKEN`, `IMPLIED`, `NO_FIELD`, `KIND_LIMIT`, `Extent` and the five `elements` types (a file's tree
and its embedded segments); `kinds!` (a language's kind numbering over `strum` enums,
`macro_rules! kinds {`  `@2a207464c:crates/ryo/crates/relations/src/domain/kinds/service.rs:13`); `Bytes`, `Words`,
`Half`, `NameNote` (notes and buffers); the cross-file name cell `Name` with `NamePlace`, `PlaceNumber`, `Origin`,
`WorkerNumber`, `CROSS_FILE`, `CROSS_PLACE`.
Why: they sat here because this crate depended on nothing, so everything could import it; "we do not colocate by
mechanism". What we get: a catalog that owns one thing.
**My pick, made (owner: make it now):** the tree words to the tree, which is now its own crate, `domain/tree`
(the pick named "the table's tree half ... or outbound/language if the owner splits the tree out of `table`"; the
owner split it into domain): `IMPLIED`, `KIND_LIMIT` (now `Count`, not `usize`), `NO_FIELD`, `TOKEN`, `ElementOrigin`,
`EmbeddedMapping`, `EmbeddedSource`, `ExpansionId`, `Expanded`, `Extent`, `Flags`, with `ChildOrdinal`; `Half` to the
table beside `CellWord`. Earlier in this revision: `kinds!`, `Bytes`, `NameNote` have their lines on the language
listing; `Words` has no caller at the tip and its concept is the store's private packed form (store sheet 5). The
cross-file name stays here with the typed cells (decision 2, made). Nothing is held any more.

6. **The catalog adapter's refusal test.** Example: `query_language`'s catalog adapter test `fails`
   proves a `CatalogPort` refusal; check now reads this crate's static `Catalog`, which cannot fail. **Recommend: accept
   "out of reach by type" as the proof: the compiler proves it.**
   Accepted (owner: sure.): the row stays restated as out of reach by type.
7. **`Description` after describe was dropped (dataflow.md D14, D17).** Example: `ryo_relations::Description` (api.txt)
   lost describe (owner: "crate? delete both.") and has build 139's own callers: `class_of` (check_session/pairs.rs:87,
   now screen's `prepare_screens`) and `needs_notes` (check_session/project.rs:62, now project's population); both
   listings name `Description` on a `# DATAFLOW` CALLS line, and dataflow.py reaches it. Why: a designed contract is not
   removed on dead-code evidence. **Keep it.**
   Accepted (owner: sure.): kept; the other callers D14 names are `# CALLS` lines of the execute, command-line and
   languages listings.

8. **`indent-region` and `mention` leave the catalog (owner D2).** Example: `indent-region` is filled by python alone
   and `mention` by rust alone; every other language answers a `Not*` absence for them, never `NotYetRead`
   (checks/leaks.py:150-158). Why: a language's own concept in the engine's catalog is a leak (languages/sheet.md 5L:
   "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates").
   What we get: 78 relations; each language declares its relation as a named relation and the engine reads it on build
   139's named path (`supplier.named(schemas, ..)`, surviving programs only, partials kept apart), no new mechanism;
   12 key columns, 74 filled relations; mechanisms.md records the move and gate-outcome.md measures Ruff suppression
   on dagster and the Tastemaker rules that read `mention`.
   Accepted (owner, D2: "2. no fix it right now"): they leave in this build; no fallback keeps them here.
9. **`columns` answers a static slice.** Example: build 139's `columns(relation)` maps the item's `fn columns() ->
   Vec<$column>` and collects, two allocations a call, paid per project row (collect.rs:49) and per bound node column
   (packet.rs:127). Why: the per-item macro already builds `Column` values in a const (`KEYS`). What we get: the same
   columns in the same order, no allocation; three callers add `.copied()`.
   Settled mechanism (R4, U2). Repeated lookup allocates zero item or erased catalog vectors.
10. **Closed membership.** Each admitted item supplies one From<[Item; 0]> for the opaque CatalogMembership.
    Foreign conversion and array types prevent downstream implementations. The trybuild integration case
    implements every associated item and checks only the missing bound. Made, structure.

11. **Numbers without `as`.** Example: `Count(relation as usize)` under `#[expect(clippy::as_conversions)]`
    (service.rs:242-249) and `#![allow(clippy::as_conversions)]` over terms/service.rs (`self as u8`, `reason.0 as u32`,
    `i as u32`). Why: `as_conversions` is deny and nothing may silence it. What we get: `number_of` one generated
    `match` of positions (a recursive `@count` rule in the `each_relation!` callback); `Term::number` one `match` that
    `term!` generates from the set's variants in order; `unknown_symbol` widens with `u32::from_le_bytes([raw_reason, 0,
    0, 0])`, still `const`; `declared_terms` numbers by `(first..).zip(words)`. The same numbers.
    Made: a reading of the code.
12. **`Deref` of `Folder` and `NameRef`.** Example: build 139's `impl Deref for Folder { type Target = str; .. }` and
    the same for `NameRef` (labels/types.rs:15-63). Why: `Target = str` and `fn deref(&self) -> &str` put a bare `str`
    in a public signature. What we get: a caller reads the text through From; `Display` of both and `Folder`'s
    `AsRef<Path>` are carried.
    Made: structure (the same text, read through From).

13. **Local test writers.**
    Accepted (owner D8): "crates should be self contained" / "you can just mock the fixutr".
    The tests and probes use their own table writer. All tests are private. The crate declares no Cargo features.
14. **Measured upgrades from the start.**
    Accepted (owner D7): "i thought we were aligning on moving the speed upgrades in right off the bat".
    Apply upgrades.md §4 to the shared prepared subset from the first build. Relations supplies catalog inputs.
    Section 7 keeps the general catalog and whole fills. Benchmarks rewrites I001 in this build and proves parity,
    587 byte-equal fastapi findings, 413 M finishing Ir, 0.22 s at one worker and gains beyond noise on both workloads.

## 11. Not checked

- `is_key`'s 13 columns against what the items declare: equal under the rule in 5b (read from every item's `form`,
  `keys` and node-table map at the tip); 12 here without `mention`; not run as a test until
  `is_key_equals_the_twelve_columns_it_replaces`.
- Per-language use of `Value`, `to_bits`, `from_bits` through the SDK: none: no file under `crates/ryo/languages` at
  2a207464c names the relations' `Value`, `to_bits` or `from_bits` through the SDK (`languages::Value`,
  `relations::service::to_bits`: no hit; the 20 `to_bits`/`from_bits` lines are `f64`'s, the `Value` lines
  `toml::Value`, `serde_json::Value` or a test's own alias); the SDK re-export a language uses is `ValueKind` (go 1
  file, toml 4). Per file: 0.
- The 236 tip files naming `ryo_relations` were counted by crate, not read; "mainly reaches for" in section 3 is from
  `git grep -o` frequencies, not from call sites. Main's 856 were not broken down by item.
- How often `Rows::write` is called per file at the tip, and what the `dyn` costs; no profile was read.
- Call sites of `relation_named` in the executor: of the 11 outside tests, one runs per file: `visit`'s `complete_base`
  (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1465`); per worker: `Run::catalog` (cached per run,
  `finish.rs:418`), `bind_tables` (`check_session/hosted.rs:69`), the screen's `from_roots`
  (`check_session/pairs.rs:83`), `Builder::base` (`pair_summary.rs:595`) and `fact_family` (`reader_run.rs:38`); per
  load or program: `assemble` (`check_session.rs:110`), `Catalog::from_readers` (`named.rs:17`), `prepare`
  (`replay/batch.rs:153`), `local_class` (`finish/session/demand.rs:28`), `extent_of` (`finish.rs:597`, when a native
  base is resolved).
- Perf gains 31, 44, 39, 3 and their commits, from `engine/STATE.md` (evidence repository) at the lines
  perf-gains.tsv cites: row 31 is the c42 to c44 rounds of (:4040-4051, :4175-4183) over `binding-resolution`
  (57df0568c7) and `lookup-scope` (7f03f3068b); row 39 the start to c5 series of (:3320-3332); row 44 the m1 to c6
  series of (:1985-1996, :2875-2885); row 3 is bead ryo-fmx3.1.16.13. So `baee62831b` (`annotation-evaluation`) is
  row 3's relation, not rows 31 and 44's.
- The SDK's re-export of `NodeExtent`, `RelationSize`, `FactColumn` (tip only): in `crates/ryo/languages/` at 2a207464c
  `NodeExtent` and `RelationSize` have no user; `FactColumn` is named in 9 files (`git grep -lw`).
- Build 133: `git diff --stat f0219b3b3 2a207464c -- crates/ryo/crates/relations` is 6 files, +8 -169: build 133 still
  has `is_declaring` and `capability_relation` with their tests, which the tip deleted and decision 4 restores from
  main; nothing else differs.
- Doctest counts are fence counts halved, not a run of `cargo test --doc`.
- No `tm check` on a skeleton of the drafted listing (the scoper's step); no check script exists yet.
- **Cross-sheet, from this revision:** needs inbound/lint, inbound/describe, edges/sdk: `ryo_language::LanguageName`
  -> `ryo_relations::LanguageName` (one definition, here, because plan names it; plan already writes it so). Checked
  after this revision: programs already writes `ryo_relations::KindVocabulary` and execute `ryo_language::Bytes`.
  Needs ledger.tsv: `CatalogMembership` (the seal of `RelationsItem`) is this sheet's,
  fate carried (review section D), not symbols'.
- `check-types.py`'s "named but defined nowhere" pass counts `pub const|fn|macro` lines and passes over this listing.
- Values' `HostedColumn.kind: CellKind` held only File, Symbol or Number: its one non-test constructor maps the SDK's
  `HostKind`
  (`kind: match column.kind {`  `@2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/schemas.rs:141`),
  so the fold holds; one query_language test writes `CellKind::File` directly.
- How many times per file `packet.rs:127` calls `columns` on dagster or fastapi: not counted (the static slice
  removes the allocation whatever the count).
- The Tastemaker `collection-members` and `item-fixtures` entries (tip lines 59, 62) require nothing of this crate:
  `collection-members` (tip line 59) says a language's relations, manifests and links collections' items implement
  `ryo::languages::ReadItem`, the language side's trait (re-pointed in tm-entries.md:204), and `item-fixtures` (line 62)
  covers `crates/core/**` and `languages/**`, re-pointed to operators and the languages (tm-entries.md:206); neither
  includes `crates/relations`.

## Applied from the other crates

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section
holds.

- `HostedRelation` and `HostedColumn` derive Clone, Debug, PartialEq, Eq (the tip's derives,
  values/src/domain/hosted/types.rs:4, :17; the edges' refusal adapter hands
  validate the lent declarations). The `kinds!` rows 79-80 cite outbound/language, which claims them. tm-entries.md:
  The manifest declares no features; `domain-relations` names `form/` and
  `description/types.rs`.

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes no kit (one line, settlement 2): **takes no `I: Instruments`.** The catalog is pure data and compile-time code:
Ordered name scans and word-list calls run inside the caller’s measurement. Scalar calls use a
`match` arm, a shift or a static slice, so the call is a few instructions that inline into the caller (B rule 4: no
point on a per-element, per-row or per-cell call). Programs walks the vocabulary when seeding a load. Judge calls
Terms::words_of for each eligible comparison,
including repeated blocks. On an unknown word it retains the owner, ordered choices and filter span. Each caller
measures its own traversal. A kit held by a `Copy + Default` unit service that never calls it is a hollow field.
Below the callers' points
`ryo_relations` is measured out of process by crate (Callgrind `CRATE ryo_relations`).

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- `Catalog::name`, `columns`, `kind`, `kinds` (per relation or column, generated per item): none: per-element
- `Catalog::column_name` is per column and `Catalog::tree_reading` per plan relation.
- `Catalog::all`, `relation_named`, `column_named` (lookup by name): none: per-element
- `Catalog::is_key`, `number_of`, `relation_of`, `host_cell_kind`: none: per-element
- `Catalog::scope_of`, `fact_form`, `key_columns`: none: per-element
- `Catalog::effective_extent`, `covers_own_tree_for`: none: per-element
- `Description::class_of`, `folder_of`, `promise_of`, `provenance_of`: none: per-element
- `Description::vocabulary_of`: none: per-element
- `Description::needs_notes`: none: per-element
- `Terms::is_term`, `symbol_meaning` (a Symbol cell's meaning): none: per-cell
- `Terms::term_symbol`, `unknown_symbol`, `owner_of`, `reason_name`: none: per-element
- `Cells::to_bits`, `from_bits` (a typed cell to its word and back): none: per-cell
- `Cells::node_id`, `node_file`, `node_position`, `diagnostic_id`: none: per-cell
- `Cells::location`: none: per-cell
- `RowWriter` / `Rows<Row>` (the typed row sink a language writes): none: per-row
- `RelationsItem` (one catalog item per relation, sealed): none: per-element
- `Term` (the handle of `Terms`): none: per-element
- swap the catalog: none: per-element

Swappable parts injected through `new`: none.

Bench and allocation test : `benches/performance.rs` has one bench per method of `Catalog`,
`Description`, `Terms` and `Cells` (the four unit services by `Default`) at N and 4N; `columns_answer_a_static_slice`
runs alone in
`tests/allocations.rs` under `dhat::Alloc` (build 139's counter, ledger L2), a dev-dependency only.
