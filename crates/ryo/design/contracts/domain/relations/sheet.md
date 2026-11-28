# domain/relations
STATUS: drafted (28 Nov 2026; reviewed, not agreed). Bead ryo-fmx3.1.13.23.4.5.
Revised after review.md (28 Nov): the per-file `Symbol`, `NO_SYMBOL` and `TextHash` stay here and `NameText` goes to the table (B2), the shared names other sheets use are defined here (B1: `RelationName`, `LanguageName`, `KindWord`, `KindVocabulary`, `KindVocabularies`, the host declaration), the 80-relation generated family is listed as one item, decision 3 keeps the wrapper ports, the typed cells and the cross-file name wait on the table spike, and section 7 is re-checked against perf-gains.tsv with the aim-3 list.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff`. A quote is one line, two spaces, `@rev:path:line`.
Paths without a root are under `crates/ryo/crates/relations/src/` (`R/` below). Lines naming a `ryo_table` type are
UNPROVEN until `domain/table/spike.md` records a pass.

## 1. Owns
The catalog of tables: which relations exist, their columns, what each column holds, and what each relation declares
of where its rows come from. One thing. Its words include the names a relation is known by beyond the catalog (a
relation's name as text, a relation a host declares beside the catalog, the kind words of each linked language), which
review.md B1 places here because plan, programs, ryoql, validate, describe, lint and the SDK all name them and only a
domain crate below plan can hold them. The draft takes out what is not the catalog (section 5 and decision 1): the cell
layout types and `NameText` (to `domain/table`), the notes words (to `outbound/language`), and a group of tree words
that today live here only because this crate depends on nothing (decision 5).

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
  ```
  pub trait RelationsItem: sealed::Sealed + 'static {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:21
  ```
  the one list every crate that handles each relation expands, and the lookups over it:
  ```
  macro_rules! each_relation {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/catalog/service.rs:10
  macro_rules! relation_row {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/catalog/service.rs:173
  pub fn all() -> &'static [Relation] {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:195
          pub const fn capability_relation(  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:181
  pub fn is_declaring(relation: Relation) -> RelationDeclaring {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:201
  pub fn is_key(column: Column) -> ColumnKeyness {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service.rs:353
  ```
  and the typed row writer a language is handed:
  ```
          pub trait RowWriter:  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:260
  pub trait Rows<Row> {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:276
  pub trait Term: Copy {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/terms/types.rs:54
  ```
  Five `pub trait` lines: `Sealed`, `RelationsItem`, `RowWriter`, `Rows`, `Term`.
  Beside them, in the same `types.rs`, the cell and layout types: `pub enum Value {`
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:176`, `pub struct FactColumn(pub Vec<u64>);`
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:357`, `pub struct ColumnsView<'a> {`
  `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:362`.
- **Who implements it.** Only the crate: `RelationsItem` is sealed, and each relation's `item.rs` implements it
  through `relation_row!`. A language that tries is refused at compile time by
  `impl RelationsItem for Mine {`  `@f4ae3bd802:crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs:9`.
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
  ```
  pub trait RelationsItem: sealed::Sealed + 'static {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:22
      type Words: AsRef<[Bits]>;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:28
      const SCOPE: RowScope;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:36
      const FORM: FactForm;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:44
      const NODE_COLUMNS: &'static [(Self::Column, NodeColumn)];  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:48
      const EXTENT: Option<NodeExtent>;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:52
      const SIZE: Option<RelationSize>;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:56
      const KEYS: &'static [Column];  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:60
      fn words(row: Self::Row) -> Self::Words;  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:75
  ```
  An item states them in its macro, for example:
  ```
          form Filled(Many(Reference)),  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/lookup_scope/item.rs:39
          size PerElement,  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/lookup_scope/item.rs:40
          keys [Reference],  @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/lookup_scope/item.rs:41
  ```
  and the catalog answers them by value:
  ```
  macro_rules! each_relation {  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:11
          pub fn fact_form(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:208
          pub fn relation_size(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:253
          pub fn key_columns(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:278
  pub fn effective_extent(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:332
  pub fn covers_own_tree_for(  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:358
  macro_rules! relation_row {  @2a207464c:crates/ryo/crates/relations/src/domain/catalog/types.rs:77
  pub fn all() -> &'static [Relation] {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:185
          pub trait RowWriter:  @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:261
  pub trait Rows<Row> {  @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:277
  pub trait Term: Copy {  @2a207464c:crates/ryo/crates/relations/src/domain/terms/types.rs:54
  ```
  Still five `pub trait` lines, the same five.
- **Who implements it.** The same: sealed, 80 items; the compile-fail test is unchanged
  (`impl RelationsItem for Mine {`  `@2a207464c:crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs:9`).
- **Who calls it** (files naming `ryo_relations`, by crate): language 95, query_language 53, values 30, executor 22,
  core 12, sdk 9, execution_domain 8, cli 6, execution 1. The SDK has 56 `pub use ryo_relations` lines (new at the
tip: `NodeExtent`, `RelationSize`, `FactColumn`, `RowWriter`, `Expanded`), among them
  `pub use ryo_relations::domain::relations::collections::relations::interface::RelationsItem as CatalogRelation;`
  `@2a207464c:crates/ryo/crates/sdk/src/resources/languages.rs:237` and
  `pub use ryo_relations::domain::relations::service::all;`  `@2a207464c:crates/ryo/crates/sdk/src/resources/languages.rs:335`.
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
  `    fn relations(&self) -> Result<RelationList, LanguageError>;`  `@2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:21`,
  whose adapter is `        Ok(RelationList(all().to_vec()))`
  `@2a207464c:crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:75`. A second port wraps the
  same call for RyoQL: `pub trait CatalogPort: Send + Sync {`
  `@2a207464c:crates/ryo/crates/query_language/src/outbound/catalog/interface.rs:7`, adapter
  `        Ok(Relations(all().to_vec()))`  `@2a207464c:crates/ryo/crates/query_language/src/outbound/catalog/adapters/language/adapter.rs:15`.
- **Proof.** 85 `#[test]`: 80 item tests (81 case rows) and the five service tests (answers 1, catalog 14,
  kinds 4, relations 8, terms 8 rows). About 34 doctests (68 fences). No acceptance feature.
- **Tastemaker entries** (at the tip): 27 `local-dependency-allowlist`, 28 `internal-package-allowlist`, 42
  `no-default-trait-methods`, 72 `catalog-lists-every-item`, 121 `crate-relations`, 182 `nu-hex-relations`.

## 4. What changed between them
`git diff --stat f4ae3bd802 2a207464c -- crates/ryo/crates/relations`: 100 files, +1,417 / -256. Twelve commits
(`git log f4ae3bd802..2a207464c -- crates/ryo/crates/relations`), 19 to 27 Nov.

**Added**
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
`        name: CaseName("optional capability identities round trip without weakening baseline"),`
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service_test.rs:115`, and `is_declaring` (main
`service.rs:201`). The macro that generated `capability_relation` is left empty:
`    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {};`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:178`, and the type `is_declaring` returned
is left with no user anywhere: `pub enum RelationDeclaring {`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:336`. On main `is_declaring` was read by the
language contract's row checks (`language/src/inbound/use_cases/parse/fixtures/row_checks.rs:20`).

**Lost that should not have been.** Both deletions are of designed contract on "nothing live names it" evidence,
which is what the owner stopped on 27 Nov (memory "Contracts are not dead code"). The round trip from an optional
capability to its relation is the only check that the 41 capabilities and the 41 optional relations stay one set.
The draft restores both (decision 4).

**Changed in reach, not in code.** Callers fell from 11 crates to 9 because the crates that called the catalog
(operators, execution_runtime, derived) were deleted; files naming `ryo_relations` outside the crate fell from 856
to 236.

## 5. The drafted public interface
The listing is `domain/relations/api.txt` beside this sheet: **463 public items**, of which **143 are hand surface**
and **320 one generated family** (80 relations, each a unit type, a row struct, a column enum and a declaration macro),
listed as four family lines with the 80 module names in a comment, as review.md section C asks. Against 686 on main and
717 at the tip. Tagged lines before `# NO LONGER PUBLIC`: 206 (147 items, 19 trait members, 40 variant lines); by tag
147 `[main]`, 28 `[perf]`, 31 `[changed]`, 0 `[new]`. Everything below explains a line that is changed, a `[perf]` line
kept, or a removal.

**The claim it starts from.** Appendix A 3.3 says "exists, unchanged" and lists `RelationsItem` with `CLASS`,
`SCOPE`, `FORM`, `EXTENT`, `SIZE`, `KEYS`, then says the layout types leave when `table` lands and `CellKind` moves
down. Checked: the trait as written there is the **tip's**, not main's (main has no `FORM`, `EXTENT`, `SIZE`, `KEYS`,
section 4); it omits `NOTES` and `NODE_COLUMNS`; and "unchanged" does not hold once `CellKind`, `Bits`, `Count`,
`Position`, `Offset`, `KindBits`, `PropertyId`, `FieldId`, `Span` and `NameText` are owned by the table listing. The
trait's shape survives; ten names in and around it change owner. (The first draft also sent `Symbol`, `TextHash` and
`NO_SYMBOL` to the symbols listing; review.md B2 keeps them here, below.)

### 5a. Three ways in, all kept (decision 3)
1. **By type**: `RelationsItem`, sealed, one implementation per relation, used generically by the language crate
   (fillers, readers, collectors). Kept with every const, the five tip declarations included.
2. **By value**: 30 free functions over `Relation` and `Column` (`all`, `name`, `columns`, `kind`, `scope_of`,
   `fact_form`, `key_columns`, ...). A plan, the describe use cases and RyoQL use these; each is a `match` over a closed
   enum, fixed at compile time.
3. **As tokens**: `each_relation!` and the 80 per-relation macros, which the language contract expands to generate a
   method, a fill arm and a fixture row per relation (for example `language/src/domain/fillers/types.rs:324`).

### 5b. Changed lines
- `RelationsItem::Words: AsRef<[ryo_table::CellWord]>`, `words(row) -> Self::Words`: today
  `    type Words: AsRef<[Bits]>;`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:28`
  with `pub struct Bits(pub u64);`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:51` ("the
  number a value is stored as"). The table listing's `CellWord(pub u64)` is the same concept; one word survives, the
  table's (rule: one definition per concept). The 80 item tests change only the type they compare.
- `kind`, `kinds`, `RelationsItem::kind(s)`, `kind_name`: `CellKind` is the table's
  (`pub enum CellKind {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:220`, carried as
  `[main]` on the table listing). `number_of` returns the table's `Count`.
- `is_key(column) -> ColumnKeyness`: today a hand list of 13 columns,
  `pub fn is_key(column: Column) -> ColumnKeyness {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:330`,
  read by RyoQL as `            unique: if is_key(column) == ColumnKeyness::Key {`
  `@2a207464c:crates/ryo/crates/query_language/src/domain/resolving/service.rs:47`. The items already declare which
  column is unique, for example `            form Filled(Unique(Id)),`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/function/item.rs:36`, and the
  hand list repeats `Column::Function(FunctionColumn::Id)`. Drafted: the same signature, answered from the
  declarations. Whether the two agree today for all 13 is not checked (section 11).
- `Symbol(pub u32)` and `NO_SYMBOL` stay, `[main]` (review B2): one file's name number, what a reader writes in a
  `Symbol` cell and what the SDK re-exports to language authors (`pub use ryo::languages::Symbol`). It is not the
  symbols crate's `TextId` (the run's number); the terms functions (`term_symbol`, `term_text`, `is_term`, ...) keep
  answering in it. `TextHash` stays beside `Name` (the cross-file name, below). The terms functions that returned the
  old `NameText` now return the table's `NameText` (one word for a borrowed name text).
- **The shared names (review B1).** `RelationName`, `LanguageName`, `KindWord`, `FieldWord`, `FixedName`,
  `KindVocabulary`, `KindVocabularies`, `HostedRelation`, `HostedColumn`, `HostRelationName`, `HostColumnName`,
  `HostKind` and `host_cell_kind` were named by plan, programs, ryoql, validate, describe, lint and the SDK as
  `ryo_relations::*` and defined by no listing. Today each exists twice, in `values` and in the SDK:
  ```
  pub struct HostedRelation {  @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:5
  pub struct HostDeclaration {  @2a207464c:crates/ryo/crates/sdk/src/domain/host/types.rs:6
  pub struct HostRelationName(pub Box<str>);  @2a207464c:crates/ryo/crates/sdk/src/domain/host/types.rs:15
  pub struct HostColumnName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:55
  pub enum HostKind {  @2a207464c:crates/ryo/crates/values/src/domain/hosted/types.rs:59
  pub fn kind_of(kind: HostKind) -> CellKind {  @2a207464c:crates/ryo/crates/values/src/domain/hosted/service.rs:8
  pub struct LanguageName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:126
  pub struct RelationName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:130
  pub struct KindWord(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:134
  pub struct KindVocabulary {  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:163
  pub struct KindVocabularies(pub Vec<KindVocabulary>);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:176
  ```
  One definition each here. Two folds: values' compiler-side `HostedRelation { name: HostedName, columns:
  Vec<HostedColumn { name: ColumnLabel, kind: CellKind }> }` and the SDK's `HostDeclaration { name, columns:
  Vec<HostColumn { name, kind: HostKind }> }` are one declaration, written with `HostKind` (a host may declare only a
  file, a text or a number) and read as a table kind through `host_cell_kind`; `KindVocabulary` is here and not on
  plan (the review lists it under plan), because `KindVocabularies` holds it and relations cannot import plan.
  `LanguageName` is here, not on the language listing as the first language draft had it, because plan (domain)
  names it and cannot import outbound; the language listing now names `ryo_relations::LanguageName`.
- `Value`, `to_bits`, `from_bits`, `node_id`, `node_position`, `location`, `NO_SPAN`: only the table's type names in
  their signatures change. They are a **no-home group until the table spike decides** (review.md section B; decision
  2): the table listing puts `Value` under NO LONGER
  PUBLIC, but `to_bits` / `from_bits` (`pub fn to_bits(value: Value) -> Bits {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:253`,
  `pub fn from_bits(kind: CellKind, bits: Bits) -> Value {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:267`) are called by `language` and by the
  python, rust and typescript crates to encode a typed cell, and `relation_row!` builds `words` from them.

### 5c. `[perf]` lines kept, and why (decision 2)
`FORM`, `NODE_COLUMNS`, `EXTENT`, `SIZE`, `KEYS`, `FactForm`, `FilledKey`, `NodeColumn`, `NodeExtent`, `RelationSize`,
`fact_form`, `node_extent`, `effective_extent`, `covers_own_tree_for`, `relation_size`, `key_columns`, the three new
relations, `declared_terms`. They are what a relation is in logical terms (derived from the tree, or filled by the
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
  for having no caller); reported.

### 5d. Restored from main (decision 4)
`capability_relation(OptionalCapability) -> Relation` and `is_declaring(Relation) -> RelationDeclaring`, both
`[main]`, with the case row deleted at 070d4a1275.

### 5e. What stops being public, and what leaves
| Side | Public | Stays | Private | Leaves to table | Leaves to symbols | Leaves, no home yet |
|---|---|---|---|---|---|---|
| main | 686 | — | — | — | — | — |
| tip | 717 | 450 (incl. 2 restored) | 241 | 12 | 0 | 16 (3 now on the language listing) |

(717 + 2 restored = 719 = 450 + 241 + 12 + 0 + 16.) The listing's 463 are those 450 plus the 13 shared names moved in
from `values` and the SDK (review B1). Before the review: 447 stayed, 11 left to the table and 4 to symbols; B2 keeps
`Symbol`, `NO_SYMBOL` and `TextHash` here and sends `NameText` to the table. Private: the 240 per-relation `constants::{name, summary,
column_name}` (no caller outside the crate at either revision; every caller uses `name`, `summary`, `column_name`)
and `ALL` (`        pub const ALL: &[Relation] = &[`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:44`, a second name for `all()`; one reader
in `executor`). To the table: `CellKind`, `Bits` (as `CellWord`), `Count`, `KindBits`, `Offset`, `Position`,
`PropertyId`, `FieldId` (as `FieldCode`), `Span` (as `ByteSpan`), and the two layout types
`pub struct FactColumn(pub Vec<u64>);`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:358` and
`pub struct ColumnsView<'a> {`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:363`, which is
what the table sheet already says, and `NameText` (review B2). Kept here, not sent to symbols (review B2): `Symbol`,
`TextHash` and
pub const NO_SYMBOL: Symbol = Symbol(u32::MAX);  @2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:112
To the language listing: `Bytes`, `kinds!`, `NameNote`. No home: the tree words (decision 5). Every item is named in api.txt's `# NO LONGER PUBLIC`.

**How it is built.** Nothing: static data and compile-time code. No constructor, no port, no `dyn`.

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| 80 item tests (81 rows): `words(row)` per relation | `R/domain/relations/collections/relations/*/item_test.rs` at the tip | carried; the compared type becomes `[CellWord; N]` |
| catalog service test, 14 rows (form, extent, size, keys, scope, notes) | `fn succeeds() {`  `@2a207464c:crates/ryo/crates/relations/src/domain/catalog/service_test.rs:275` | carried as is |
| relations service test, 8 rows | `R/domain/relations/service_test.rs` at the tip | carried |
| the capability round trip row | `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/service_test.rs:115` | **restored from main** |
| terms 8 rows, answers 1 row | `R/domain/{terms,answers}/service_test.rs` | carried |
| kinds 4 rows | `R/domain/kinds/service_test.rs` | leave with `kinds!` (decision 5) |
| the seal, compile-fail | `@2a207464c:crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs:9` | carried; it should move here, beside the trait it proves (it names only this crate) |
| about 34 doctests | the crate | carried; those naming moved types are restated |
| growth harness (size and keys held per language) | `language/src/domain/fillers/fixtures/growth.rs` | stays with the language contract; it is the proof of `SIZE`/`KEYS` |
| `is_key` agrees with what items declare | — | **MISSING**: one row asserting the drafted `is_key` equals the 13-column list it replaces |
| the engine's copies of catalog facts match the catalog | — | **MISSING** while the copies exist (section 9: `TOKEN_COLS`, relation names as text) |
| acceptance feature | — | none on either side; `describe`'s features (in `core` today) cover listing and describing |

## 7. Perf gains it carries
No row of `perf-gains.tsv` has code in this crate: the catalog is declarations. Re-checked row by row against the tsv
(the first draft was written before it existed and used section 10.3): the rows the review names (3, 7, 12, 31, 44,
and 4, 24, 45 added) plus 39, which the first draft paired with 44. For each, the declaration here it depends on.

| Row | State, crates (tsv) | Measured (tsv) | What here it depends on |
|---|---|---|---|
| 3 | live (a regression, open as ryo-fmx3.1.16.13); languages/python | fastapi +12%, dagster +16 to +27%; I001 alone 0.22 -> 0.455 s | the general relations themselves (`annotation-evaluation` added baee62831b, 11-26) and each relation's columns (`columns`, `Column`): the tsv's fix is "the language fills only the columns the rule reads (passed down at load)", which needs the plan to name columns of the catalog (operators' `Demand::Columns`, over `Column`). Nothing here blocks it |
| 4 | live; project, language | without it: sources 6,205 -> 26,183, parses 8,660 -> 25,762, +70 MiB, +25% CPU | `RowScope::Project` / `scope_of`: which relations need the project; the per-language statement (`uses_project`) is the language contract's |
| 7 | live; project, plan | dagster 26.127 -> 22.124 CPU-s and 1,245.4 -> 477.0 MiB; fastapi 3.371 -> 2.768 | `SCOPE` / `scope_of` ("which the partition of a step that reads it follows", interface.rs:34): the plan's cut reads it when rules load |
| 12 | live; language, execute | not measured | `FactForm`: a `NodeTable` relation is never filled, a `Filled` one is filled at first read (executor `check_session.rs:1216`) |
| 24 | live; language | dagster 13.183 -> 12.333, django -8.93% | `FactForm` and `NodeExtent` let one provider call per file answer every relation a surviving program needs (the call is the language contract's) |
| 31 | live, partly undone by row 3; languages/python | nine rules' step CPU django 1.818 -> 0.866 s; I001 dagster 2.796 -> 0.887 s | the catalog lets a language publish a fact it holds as a relation: `binding-resolution` and `lookup-scope` (added 11-19, 11-20); the link to these two is by date |
| 39 | live; language, symbols | django 16.29 -> 13.93; native_get 229.2 M -> 12.5 M | `FactForm::NodeTable` and `NodeColumn`: the tree relations are read in place as columns, not filled (`reader_run/packet.rs:205`) |
| 44 | live; languages/python, language | fact layer django 0.763 -> 0.293 CPU-s; django 32.46 -> 28.08 | `FactForm::Filled` with `FilledKey`: facts written by the language as columns of a catalog relation |
| 45 | live; languages/python | 19.93 -> 15.00 CPU-s; peak 1,118 -> 946 MiB | nothing here: rule text over the catalog's relations; the catalog does not force a whole-file form |

Room it must keep for gains not yet had: rows-trace causes 4 and 6 (a plan that sees `keys` and `size` can swap a
derived table for a keyed fill and pass columns and keys down to the language). That is why `SIZE`, `KEYS` and
`is_key` stay, and why decision 2 asks for one definition of a key.

**Aim 3: past changes that would have landed inside this crate alone under the draft.** The catalog additions of
8abefc84de (`SIZE`, `KEYS`, `NODE_COLUMNS`, `EXTENT`: every item's clauses), 3097109506 (`FactForm`), 23cf0575d0
(`effective_extent`), 6dd5a7db92 (`covers_own_tree_for`, moved in from the executor) and 234cbf3c2b
(`declared_terms`) are declarations here; under the draft they land here and their readers change only where they
use the new fact. **Would still cross:** a new relation (rows 31 and 44, baee62831b) is a catalog line plus each
language's fill, by design; row 3's fix crosses operators (`Demand`), the plan and python; rows 3 and 45 of the
review's aim-3 list (languages, relations, operators' `Demand`) cross because the demand that names a catalog column
is the plan's.

## 8. Benchmarks that cover it
Nothing benchmarks the catalog itself (its lookups are `match` arms). What reaches its names:
| Benchmark | What it names here | After the draft |
|---|---|---|
| python `fillers` (tip only; per relation `ns-per-element`, `growth-percent`; **no Asymptote lock holds them** at either revision, benchmarks sheet G11; the lock to add: the bench registered as a `[[bench]]` of the python crate and its measures seeded in the `bench` operation's lock, `crates/ryo/.asymptote/operations/`, benchmarks decision 5) | `Relation` and `Column` through the SDK: `    self, CellWord, Column, Count, FactAnswer, FillExtent, FilledColumns, NodeTable, Relation,` `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:13` | unchanged in what it measures; `Relation`/`Column` keep their names |
| the growth harness (a contract test, not a bench) | `fact_form`, `key_columns`, `relation_size`, `all`, `columns` | unchanged |
| the lint images, the Tastemaker check, `benchmark` crate | no `ryo_relations` name at either revision (the `benchmark` crate names none) | untouched |
The bars this crate answers for: none directly. It must not add a run-time cost: every lookup stays a compile-time
`match`, and the engine must stop looking relations up by text per file (section 9).

## 9. Checks
IMPORTS: table
CROSSED: per row
- **Imports.** Today none (Cargo: `strum` only; Tastemaker line 27 allows no sibling). Drafted: `table`, below
  `relations` in the agreed order. The first draft also imported `symbols`; after review B2 nothing here names a
  symbols type. The Tastemaker allowlist (tip line 27) must list `table`.
- **Layout words in signatures.** Removed from this crate: `FactColumn(pub Vec<u64>)`, `ColumnsView`, `Bits`.
  `FactForm::NodeTable` names the tree (a logical thing every file has), not a layout. `FilledKey`'s doc says "how
  the engine indexes" a relation; its variants are logical (unique, many, whole); the doc wording is decision 2.
- **How often it is crossed.** The lookups: per request, when rules load, in a plan. `Rows<Row>::write` is crossed
  **once per row, through `dyn`**: `    rows: &mut dyn Rows<<I::Relation as RelationsItem>::Row>,`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/service.rs:54`. That breaks the owner's rule (once per
  file or set, generic); the fix is on the language sheet (make the fill generic over `impl Rows<Row>`, or hand over
  whole columns), not here: the trait's shape allows both.
- **Catalog facts read at run time by text, and copied.** The executor looks relations up by name while running a
  file: `                    let rel = relations::service::relation_named(NameRef(name))?;`
  `@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1465` (inside `visit`, which starts at :864), and
  `    match relation_named(NameRef(rel)) {`  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:597`;
  `relation_named` is a scan of all 80 names (`pub fn relation_named(text: NameRef<'_>) -> Option<Relation> {`
  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/service.rs:191`). It names relations as text:
  `        "syntax-tree" | "semantic-syntax" => Some(Native::Tree(extent_of(run, rel))),`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:606`, and copies a relation's columns:
  `pub const TOKEN_COLS: [(&str, Ty); 5] = [("source", Ty::Node), ("target", Ty::Node), ("link-kind", Ty::Sym), ("file", Ty::File), ("span", Ty::Span)];`
  `@2a207464c:crates/ryo/crates/executor/src/finish.rs:591`. The catalog's own doc says "so the engine never names
  one" (`types.rs:389`). Owner's rule: decided when rules load, never looked up while running. The draft keeps
  `relation_named` for RyoQL (text enters once) and asks the plan, programs and execute sheets to hold `Relation`.
- **One definition per concept.** Three statements of "which columns are keys": `is_key`'s list, the items' `KEYS`
  and `FilledKey::Unique`, and the language's `    const KEYS: &'static [Column];`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:82`, held equal only by a doctest
  (`/// assert_eq!(<TokenLinkFill as KeyedFillItem>::KEYS, key_columns(Relation::TokenLink));`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:78`). Also two names for a column's name: this
  crate's `NameRef<'static>` and `pub struct ColumnName(pub Box<str>);`
  `@2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:218`, beside the table listing's own
  `ColumnName(pub Box<str>)` (decision 1).
- **Generics, not `dyn`.** Nothing in the drafted listing is a `dyn`; the two ports that wrap `all()` (core's
  `LanguagePort::relations`, RyoQL's `CatalogPort`) are `dyn` today and are the describe and ryoql sheets' to settle.

## 10. Decisions for the owner
**1. What leaves the catalog for the table.**
Example: the row type of `lookup-scope` has fields `NodeId`, `Symbol`, `Integer`, `FileId`, `Span`; its words are
`Bits`; its kinds are `CellKind`. `CellKind`, `Bits`, `Span`, `Position` are table shape; `Symbol` is one file's name
number (not the run's: review B2), so it stays.
Why: three crates now define the same things, and the table listing already claims these names.
What we get: one definition each, and this crate imports `table`, below it. Also one word for a
column's name: today `values::descriptions::ColumnName`, this crate's `NameRef`, and the table listing's `ColumnName`.
**My pick:** move the 12 items listed in 5e to the table (the 11 layout words and `NameText`); keep `Symbol`,
`NO_SYMBOL` and `TextHash` here, as review B2 resolves (the first draft sent them to symbols); `Rows<Row>` and
`RowWriter` stay here (they name the catalog's row types, and the table sheet agrees); the table listing's `ColumnName`
and `values`' are made one, owned by the table.

**2. Storage hints are catalog knowledge; one definition of a key.**
Example: `lookup-scope` declares `form Filled(Many(Reference))`, `size PerElement`, `keys [Reference]`; `function`
declares `Filled(Unique(Id))` and `is_key` repeats `Function::Id` by hand. `relation_size` and `key_columns` are read
only by the growth harness; `NODE_COLUMNS` by nothing outside this crate.
Why: these are logical facts (derivation, extent, cardinality, keys), exactly what a plan needs to pass demand down
when rules load; the alternative (moving them to the store) would make the plan import an outbound crate.
What we get: the inputs for rows-trace causes 4 and 6 stay in the domain; one key definition instead of three.
**My pick:** keep all five declarations here; derive `is_key` from them; make the language's `KeyedFillItem::KEYS`
read `key_columns` instead of restating it; reword `FilledKey`'s doc from "how the engine indexes" to "which column
identifies a row". Also settle **the typed cells**: the table sheet lists `Value` as no longer public, yet `to_bits` /
`from_bits` / `NodeId` / `FileId` / `Integer` / `Flag` and the cross-file `Name` are what five crates encode rows
with. **Review's recommendation (section B), which this draft follows: decide with the table spike; until then
api.txt's typed-cell group is a no-home group, marked, and the table listing names none of it.** My own lean, for
that decision: they move to the table beside `CellKind` and `CellWord` (table sheet decision 4).

**3. One sealed trait plus `all()`: does it serve every caller?**
Example: the language crate is generic over `R: RelationsItem`; the plan, describe and RyoQL call `columns(relation)`
and friends by value; the language contract expands `each_relation!` and the per-relation macros; the executor calls
`relation_named` by text inside `visit`.
Why: the three static ways cost nothing at run time; the fourth (by text, at run time) is the one that does, and it is
outside this crate. Two ports (`LanguagePort::relations`, `CatalogPort::relations`) exist only to return `all()`.
What we get: the catalog stays a domain crate with no use case and no port (a trait with one implementation would be
an abstraction with one user).
**My pick:** yes, keep the three ways; write them as the contract (5a); the engine holds `Relation` values resolved
once at load. **Withdrawn after review.md (section B, "Language port"):** the first draft recommended that describe and
ryoql call `ryo_relations::all()` directly and drop the two wrapper ports. A contract is not dropped for having one
caller: the language port (`LanguagePort::relations`, `supports`) is kept with its tested failure path, as the describe
sheet keeps it and the language listing carries it; `CatalogPort` is the ryoql sheet's to keep.

**4. Restore what 070d4a1275 deleted.**
Example: `capability_relation` and its round-trip row; `is_declaring`, whose type `RelationDeclaring` is still
public with no user.
Why: deleted on "nothing live names it", the evidence the owner ruled out on 27 Nov.
What we get: the check that capabilities and optional relations are one set; no orphan public type.
**My pick:** restore both from main (`[main]` in api.txt) with the row. If the owner wants `is_declaring` gone, the
type goes with it, by his word.

**5. Sixteen items that are not the catalog and have no home on any sheet.**
Example: `Flags`, `TOKEN`, `IMPLIED`, `NO_FIELD`, `KIND_LIMIT`, `Extent` and the five `elements` types (a file's tree
and its embedded segments); `kinds!` (a language's kind numbering over `strum` enums,
`macro_rules! kinds {`  `@2a207464c:crates/ryo/crates/relations/src/domain/kinds/service.rs:13`); `Bytes`, `Words`,
`Half`, `NameNote` (notes and buffers). Also the cross-file name cell `Name` with `NamePlace`, `PlaceNumber`,
`Origin`, `WorkerNumber`, `CROSS_FILE`, `CROSS_PLACE`, kept here for now.
Why: they sit here because this crate depended on nothing, so everything could import it; "we do not colocate by
mechanism". What we get: a catalog that owns one thing.
**My pick:** tree words to the table's tree half (beside `KindBits`, `FieldCode`), or to `outbound/language` if the
owner splits the tree out of `table`; `Half` to the table. Done in this revision: `kinds!`, `Bytes`, `NameNote` have
their lines on the language listing; `Words` has no caller at the tip and its concept is the store's private packed
form (store sheet 5). **Withdrawn:** the cross-file name no longer goes to `symbols` (the symbols sheet does not take
it: the run's dictionary is another concept); it stays with the typed cells, decided with the table spike (decision 2).
The tree words, `Half` and the elements types remain "no home" rows for `ledger.tsv` and `INDEX.md` until the table
sheet's tree half takes them.

## 11. Not checked
- Whether `is_key`'s 13 columns equal what the items declare (`Unique` keys and node ids). The drafted `is_key` may
  answer differently for some column; RyoQL's `unique` flag would change. Needs a one-off comparison.
- Per-language: which of the nine crates use `Value`, `to_bits`, `from_bits` through the SDK and how often per file
  (I saw python, rust, typescript, toml, go by file name only).
- The 236 tip files naming `ryo_relations` were counted by crate, not read; "mainly reaches for" in section 3 is from
  `git grep -o` frequencies, not from call sites. Main's 856 were not broken down by item.
- How often `Rows::write` is called per file at the tip, and what the `dyn` costs; no profile was read.
- Which call sites of `relation_named` in the executor's 9 files run per file and which per request; only
  `check_session.rs:1465` was placed (inside `visit`).
- The link between perf gains 31, 44, 39, 3 and specific commits here is by date and subject, not by reading
  `engine/STATE.md`.
- Whether the SDK's re-export of `NodeExtent`, `RelationSize`, `FactColumn` (tip only) has a user in the language
  crates.
- Build 133: not read for this crate (CONTRACT-SHEETS.md says the crate is the same there).
- Doctest counts are fence counts halved, not a run of `cargo test --doc`.
- No `tm check` on a skeleton of the drafted listing (the scoper's step); no check script exists yet.
- **Cross-sheet, from this revision:** needs inbound/lint, inbound/describe, edges/sdk: `ryo_language::LanguageName`
  -> `ryo_relations::LanguageName` (one definition, here, because plan names it; plan already writes it so). Checked
  after this revision: programs already writes `ryo_relations::KindVocabulary` and execute `ryo_language::Bytes`.
  Needs ledger.tsv: `Sealed` (the seal of `RelationsItem`) is this sheet's,
  fate carried (review section D), not symbols'.
- `check-types.py` reports this listing's constants (`NO_SPAN`, `NO_SYMBOL`, `BOOLEAN`, ...) as "defined by no
  listing": its definition pattern takes `pub struct|enum|trait|type` only, not `pub const`. They are defined here
  (`pub const ryo_relations::...`); the script's limit, not a gap.
- Whether values' `HostedColumn.kind: CellKind` ever held a kind other than File, Symbol (text) or Number at the tip
  (the fold to `HostKind` assumes not): not checked.
- The path form: api.txt writes flat paths (`ryo_relations::Relation`); whether the crate re-exports at its root or
  keeps today's `domain::...` paths is not decided.
- The Tastemaker `collection-members` and `item-fixtures` entries (tip lines 59, 62) mention relation items in the
  language crates; not read for what they require of this crate.
