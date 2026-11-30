# domain/tree

The evidence for the tree crate: what build 139 and main have, every quoted line the listing comes from, and why each
line of `api.txt` has its shape. spec.md states what the crate is; this sheet is where each fact comes from.

STATUS: drafted; not agreed by the owner. Bead ryo-fmx3.1.13.23.4.105. Domain pattern: four public concepts and one
private, `tree_read/` (interface `TreeRead`, implemented by the value `FileTree` in its `service.rs`), `tree_text/`
(`TreeText`, `TreeRead`'s supertrait), `tree_write/` (interface `TreeWrite`, implemented by the value `FileTreeWriter`),
`locate/` (`Locate`, section 5x) and the crate-private `numbering/`; every file named by its primitive, with no
signature and no caller changed (section 5g). The owner made the split ("just make the split now"): every line of this
listing was on another sheet's listing and moved here unchanged in signature (prefix only), except the five lines
section 5f names.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139).
Read-only: `git show <rev>:<path>`. No checkout. Quotes are `@rev:path:line`.

## 1. Owns

One file's syntax tree. What that covers: its elements (nodes, tokens) in pre-order, with their kinds, fields, spans,
parents, children; what a parser records on them (properties, decoded texts, diagnostics, embedded segments); the
one-pass writer a language's walk fills it with; the place (line, column) of an offset the tree's spans name, in the
file's bytes (`locate/`, section 5x). It does not own what a table is (domain/table), what a relation means
(domain/relations), or how a language parses (outbound/language).

## 2. On main (f4ae3bd802)

The tree is the language crate's `Elements`:
`pub struct Elements {`  `@f4ae3bd802:crates/ryo/crates/language/src/domain/elements/types.rs:114` ("its syntax tree in
pre-order, column by column, 28 bytes for each element"), read through 36 `pub fn` in `language/src/domain/elements/
service.rs` (`kind_at`, `parent_at`, `children`, `end_at`, `element_count`, ...). Tests: 2 `#[test]` in the module
(1,088 lines with tests), and main's allocation test,
`@f4ae3bd802:crates/ryo/crates/language/tests/allocation.rs:16` (reading allocates as the parser library does).
`node_table` does not exist on main (`git show f4ae3bd802:crates/ryo/crates/language/src/domain/node_table/service.rs`
fails), so every line of this listing is a tip-only quote.

## 3. On the perf branch (2a207464c)

The tree is the language's node table, a nominal type with free functions:
`pub struct NodeTable(pub(crate) NodeTableEngine);`
`@2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:31` and
`pub struct NodeTableBuilder<'a>(pub(crate) BuilderState<'a>);`
`@2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:287`, with 42 `pub fn` in
`node_table/service.rs` (1,578 lines; 1,977 with types and constants, 54 public items). The executor reads its raw
columns (`FileVersion { kind: &[u16], start, end, parent, field }`, file_version.rs:13-17) and builds probes over them
(`by_start`, `by_end`, `by_line`). Callers: `NodeTable`/`NodeTableBuilder` in 23 files of the language crate, 14 of
the executor, 9 of relations, 4 of the SDK and 100 across the nine languages (python 24, json 12, markdown 12, css 11,
html 11, go 8, toml 8, typescript 8, rust 6). The tree's words are split between the language (`Implied`,
`KindsPresent`, `EmbeddedRoot`, `EmbeddedText`, `EmbeddedSpan`, `KindSet`, `FieldCode`, the diagnostics' types,
`SyntaxAcceptance`) and relations (`KindBits`, `PropertyId`, `Flags`, `Extent`, `ChildOrdinal`, `EmbeddedMapping`,
`Expanded`, ...). Tests: the tree's one `#[test]` over 11 case rows,

```rust
        /// The member `name` at build 139, quoted with its type because the listing carries it.
        name: CaseName("nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order"),  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:91
/// The fn `succeeds` at build 139, quoted as the source of the listing line this section explains.
fn succeeds() {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:331
```

and one tree-index test, `fn parent_probe_includes_each_attached_root_and_concrete_child() {`
`@2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:132`. Tastemaker: the tree under `crate-language`
(`crates/ryo/tastemaker.toml` line 120 at the tip).

## 4. What changed between them

- The tree's layout moved from `Elements` (main) to `NodeTable` (`3097109506`); the child ids are placed by parent in
  one pass (`fd83be7ee0`, perf row 33).
- The executor grew start and end probes over the raw columns (`FileVersion.by_start`, `by_end`; row 22).
- Lost that should not have been: main's allocation test (no `tests/allocation.rs` at the tip); restated in section 6.

## 5. The drafted public interface

The listing is `domain/tree/api.txt` beside this sheet: USE CASES (the four traits `TreeRead` 17 reads, `TreeText` 6
reads, `TreeWrite` 12 writes, `Locate` 2 calls; `FileTree` and `FileTreeWriter` with their impls and 5 inherent calls;
the data types of `tree_read/types.rs`, `KindsPresent`, 4 constants; `locate/`'s words; the root re-exports), PORTS 0,
FACTORIES 4 (`LocateService<I>`). This part explains every line that is changed or new.

### 5a. Reading: `TreeRead` and `TreeText`

The six text and file-level reads (`decoded_of`, `property_of`, `diagnostics`, `embedded_segments`, `acceptance_of`,
`syntax_error_count`) are the concept `tree_text/`'s `TreeText`, `TreeRead`'s supertrait, so a caller bounded by
`TreeRead` keeps all 23 reads and a caller holding `FileTree` imports `TreeText` for those six (section 5t).
Every method is a live call of the tip, the `table: &NodeTable` first parameter becoming `&self`:

```rust
/// The fn `kind_of` at build 139, quoted as the source of the listing line this section explains.
pub fn kind_of(table: &NodeTable, id: Position) -> KindBits {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:945
/// The fn `parent_of` at build 139, quoted as the source of the listing line this section explains.
pub fn parent_of(table: &NodeTable, id: Position) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:965
/// The fn `span_of` at build 139, quoted as the source of the listing line this section explains.
pub fn span_of(table: &NodeTable, id: Position) -> ByteSpan {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:989
/// The fn `field_of` at build 139, quoted as the source of the listing line this section explains.
pub fn field_of(table: &NodeTable, id: Position) -> FieldCode {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1021
/// The fn `subtree_end_of` at build 139, quoted as the source of the listing line this section explains.
pub fn subtree_end_of(table: &NodeTable, id: Position) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1070
/// The fn `children_of` at build 139, quoted as the source of the listing line this section explains.
pub fn children_of(table: &NodeTable, id: Position) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1095
/// The fn `ids_of_kind` at build 139, quoted as the source of the listing line this section explains.
pub fn ids_of_kind(table: &NodeTable, kind: KindBits) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1125
/// The fn `ids_of_field` at build 139, quoted as the source of the listing line this section explains.
pub fn ids_of_field(table: &NodeTable, field: FieldCode) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1155
/// The fn `node_count` at build 139, quoted as the source of the listing line this section explains.
pub fn node_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1306
/// The fn `element_count` at build 139, quoted as the source of the listing line this section explains.
pub fn element_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1327
/// The fn `decoded_of` at build 139, quoted as the source of the listing line this section explains.
pub fn decoded_of(table: &NodeTable, id: Position) -> Option<NameText<'_>> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1360
/// The fn `embedded_segments` at build 139, quoted as the source of the listing line this section explains.
pub fn embedded_segments(table: &NodeTable) -> impl Iterator<Item = EmbeddedSpan> + '_ {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1550
/// The fn `implied_of` at build 139, quoted as the source of the listing line this section explains.
pub fn implied_of(table: &NodeTable, id: Position) -> Implied {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1413
/// The fn `is_token` at build 139, quoted as the source of the listing line this section explains.
pub fn is_token(table: &NodeTable, id: Position) -> bool {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1513
/// The fn `kinds_present` at build 139, quoted as the source of the listing line this section explains.
pub fn kinds_present(table: &NodeTable) -> &KindsPresent {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1285
/// The fn `own_end` at build 139, quoted as the source of the listing line this section explains.
pub fn own_end(table: &NodeTable) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1481
/// The fn `property_of` at build 139, quoted as the source of the listing line this section explains.
pub fn property_of(table: &NodeTable, id: Position, property: PropertyId) -> Option<NameText<'_>> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1384
/// The fn `syntax_error_count` at build 139, quoted as the source of the listing line this section explains.
pub fn syntax_error_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1451
/// The fn `acceptance_of` at build 139, quoted as the source of the listing line this section explains.
pub fn acceptance_of(table: &NodeTable) -> SyntaxAcceptance {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1434
/// The fn `ordinal_of` at build 139, quoted as the source of the listing line this section explains.
pub fn ordinal_of(table: &NodeTable, id: Position) -> ChildOrdinal {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1045
```

`ordinal_of` is a `TreeRead` read: operators' select reads `NodeColumn::Ordinal` through `PlanInputs::Tree: TreeRead`
(the tip's `(Native::Child(_), 2) => ordinal_of`, executor finish.rs:930; view_choice.rs:84), and the language's walk
(numbered.rs:285) and go, typescript, python and html read it too.
Three reads are new: `diagnostics` (what `syntax_error_rows` read from the tree's private `diagnostics` field, language
facts/service.rs:323, as data), and `starting_at`/`ending_at(Offset) -> &[Position]`, which replace the raw columns
`starts`/`ends`:

```rust
/// The fn `starts` at build 139, quoted as the source of the listing line this section explains.
pub fn starts(table: &NodeTable) -> &[u32] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1245
/// The fn `ends` at build 139, quoted as the source of the listing line this section explains.
pub fn ends(table: &NodeTable) -> &[u32] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1265
```

They are execute's `FileVersion.by_start`/`by_end` probes, built inside the tree once per file version, so no raw
`&[u32]` column crosses (store decision 4 (j), taken by the system review; row 22). The probe by line stays with
execute's file version: it needs the source's line starts, which are execute's,
`Index::build(src.len(), |p| u64::from(self.line(src[p]) as u32))  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1074`.
`TreeRead` has generic methods (`embedded_segments`, `diagnostics`), so it is used statically only; every caller
already is (operators' `PlanInputs::Tree: TreeRead`, the screen's `ScreenFile::Tree: TreeRead`, execute and the
nine walkers over `FileTree`).

### 5b. Writing: `TreeWrite`

Each a tip call, `builder: &mut NodeTableBuilder<'_>` becoming `&mut self`:

```rust
/// The fn `enter_node` at build 139, quoted as the source of the listing line this section explains.
pub fn enter_node(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:295
/// The fn `enter_implied_node` at build 139, quoted as the source of the listing line this section explains.
pub fn enter_implied_node(builder: &mut NodeTableBuilder<'_>, kind: KindBits, field: FieldCode) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:344
/// The fn `enter_unlocated_node` at build 139, quoted as the source of the listing line this section explains.
pub fn enter_unlocated_node(builder: &mut NodeTableBuilder<'_>, kind: KindBits, field: FieldCode) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:353
/// The fn `leave_node` at build 139, quoted as the source of the listing line this section explains.
pub fn leave_node(builder: &mut NodeTableBuilder<'_>, end: Offset) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:381
/// The fn `token` at build 139, quoted as the source of the listing line this section explains.
pub fn token(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:496
/// The fn `decoded_token` at build 139, quoted as the source of the listing line this section explains.
pub fn decoded_token(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:523
/// The fn `node_property` at build 139, quoted as the source of the listing line this section explains.
pub fn node_property(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:619
/// The fn `node_property_fmt` at build 139, quoted as the source of the listing line this section explains.
pub fn node_property_fmt(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:653
/// The fn `diagnose` at build 139, quoted as the source of the listing line this section explains.
pub fn diagnose(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:705
/// The fn `diagnose_with_metadata` at build 139, quoted as the source of the listing line this section explains.
pub fn diagnose_with_metadata(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:743
/// The fn `set_syntax_acceptance` at build 139, quoted as the source of the listing line this section explains.
pub fn set_syntax_acceptance(builder: &mut NodeTableBuilder<'_>, acceptance: SyntaxAcceptance) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:774
/// The fn `embed` at build 139, quoted as the source of the listing line this section explains.
pub fn embed(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:828
```

### 5c. The one tree: `FileTree`, `FileTreeWriter`, `KindSet`

`FileTree` and `FileTreeWriter` are the tip's `NodeTable` and `NodeTableBuilder`, moved; `FileTree` implements
`TreeRead` and `TreeText`, `FileTreeWriter` implements `TreeWrite`, every method also listed on the concrete type (the
generated listing's form). Opening and closing a build are inherent, the tip's

```rust
/// The fn `builder` at build 139, quoted as the source of the listing line this section explains.
pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43
/// The fn `finished` at build 139, quoted as the source of the listing line this section explains.
pub fn finished<'b>(builder: &'b mut NodeTableBuilder<'_>) -> &'b NodeTable {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:862
/// The fn `structured` at build 139, quoted as the source of the listing line this section explains.
pub fn structured<'t>(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:97
/// The struct `KindSet` at build 139, quoted as the source of the listing line this section explains.
pub struct KindSet(pub [u64; 4]);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:97
```

as `FileTree::writer(Count)`, `FileTreeWriter::finished()` and `FileTree::structured_writer(Count, &[KindSet])` (its one
caller python's walk fixture, `walked_structured`). Two calls stay inherent only, public, because their callers name the
concrete tree: `classify_written_fields(impl Fn(&FileTree, Position) -> FieldCode)` (service.rs:914; go's walk,
walk/contract.rs:80, on the `FileTreeWriter` that `WalkUseCase::walk` hands it) and `kind_codes` (service.rs:1183; the
language's walk numbered.rs:151, :256 and its parse fixtures). `FileTree` is Send + Sync: plain columns reused across
files, no `Rc` or `Cell`; the language's `Fillers::File<'f>: Send` (a view holding `&FileTree`) and project's
`FileProject: Sync` need it (languages A2, project V2). A worker keeps one `FileTree` (in execute's `ScanScratch`) and
reuses it for every file; its columns are cleared, never reallocated.

### 5d. The words

Moved from the language with the tree (system review S2), so no crate below the language names a language type:

```rust
/// The enum `Implied` at build 139, quoted as the source of the listing line this section explains.
pub enum Implied {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:192
/// The struct `KindsPresent` at build 139, quoted as the source of the listing line this section explains.
pub struct KindsPresent(pub Vec<PresenceWord>);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:221
/// The struct `EmbeddedRoot` at build 139, quoted as the source of the listing line this section explains.
pub struct EmbeddedRoot(pub Position);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:246
/// The struct `EmbeddedText` at build 139, quoted as the source of the listing line this section explains.
pub struct EmbeddedText<'a> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:262
/// The struct `EmbeddedSpan` at build 139, quoted as the source of the listing line this section explains.
pub struct EmbeddedSpan {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:384
/// The struct `DiagnosticCode` at build 139, quoted as the source of the listing line this section explains.
pub struct DiagnosticCode(pub &'static str);  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:31
/// The enum `DiagnosticPhase` at build 139, quoted as the source of the listing line this section explains.
pub enum DiagnosticPhase {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:35
/// The enum `TreeImpact` at build 139, quoted as the source of the listing line this section explains.
pub enum TreeImpact {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:44
/// The struct `DiagnosticMetadata` at build 139, quoted as the source of the listing line this section explains.
pub struct DiagnosticMetadata {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:58
/// The enum `SyntaxAcceptance` at build 139, quoted as the source of the listing line this section explains.
pub enum SyntaxAcceptance {  @2a207464c:crates/ryo/crates/language/src/domain/elements/types.rs:100
```

`Diagnostic<'a>` is new (one recorded diagnostic, read by `diagnostics`). `KindBits`, `PropertyId` (main's verbatim,
`@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:42,377`) and `FieldCode` (main's
`pub struct FieldId(pub u16);` `@f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:372` renamed)
come from the table listing: only tree calls and the language name them. From the relations listing (relations
decision 5): `IMPLIED`, `KIND_LIMIT`, `NO_FIELD`, `TOKEN`, `ElementOrigin`, `EmbeddedMapping`, `EmbeddedSource`,
`ExpansionId`, `Expanded`, `Extent`, `Flags`, and `ChildOrdinal` (what `ordinal_of` answers; relations' `diagnostic_id`
names it from here), and `NodeColumn` (the catalog's ten tree columns, operators decision 5: operators'
`TreeInput.columns` and relations' `NODE_COLUMNS` name it from here; a word in USE CASES). Relations' twelfth held word,
`Half`, is one half of a cell word, not a tree word; it is on the table listing beside `CellWord`. `Position`, `Offset`,
`ByteSpan`, `Count` and `NameText` stay on the table listing: they are cell words (a node cell holds a `Position`,
a span cell a `ByteSpan`) that relations, operators and lint name too; this crate imports them.

### 5e. No Option

Owner: "optional is moronic". The two tree reads that answered `Option` (quoted in 5a) name their two cases:

- `decoded_of(&self, Position) -> TokenText<'_>`, `enum TokenText<'a> { Decoded(NameText<'a>), AsWritten }`. `Decoded`
  is the text the parser's library gave the token (written by `decoded_token`, e.g. an escaped string); `AsWritten`
  means the token's text is its source bytes at `span_of`. Most callers already read the missing case that way:
  `node_table::decoded_of(file.table, *token).unwrap_or_else(|| written(file, *token))` (python
  `literal_expression/composition.rs:56`, `raw_format/composition.rs:40`, `shape_facts/service.rs:246` at 2a207464c).
- `property_of(&self, Position, PropertyId) -> PropertyText<'_>`, `enum PropertyText<'a> { Recorded(NameText<'a>),
  Unrecorded }`. `Unrecorded` means no such property on the node; html reads it as `""` (`file_view/service.rs:37`,
  `:44`), typescript as a flag that is off (`bindings/service.rs:149`).

### 5f. The five lines that are not a prefix change

- **No bool.** `is_token(table, id) -> bool` (quoted in 5a; 21 files call it) is `form_of(&self, Position) ->
  ElementForm`, `enum ElementForm { Node, Token }` (the tip's doc: "Whether the element `id` is a token (written text of
  the source) and not a node").
- **No bare integer.** `kind_codes` answers `&[KindBits]` (build 139: `&[u16]`; `KindBits` is `#[repr(transparent)]`, so
  the column is handed out as is); `KIND_LIMIT` is `Count` (build 139: `usize`, 1024 at relations service.rs:239).
- **No call left out.** `acceptance_of` (read by execute,
  `l::node_table::acceptance_of(tree) == l::SyntaxAcceptance::Rejected`, check_session.rs:1154) is a `TreeText`
  method; `enter_implied_node` (the language's walk fixture, fixtures.rs:138, and the SDK's re-export for the nine
  languages, sdk languages.rs:362) is a `TreeWrite` method. Of the 42 tip functions, 32 are methods, 5 inherent, 5
  private (api.txt `# NO LONGER PUBLIC`).
- **Fields written out.** `DiagnosticMetadata`, `EmbeddedSpan`, `EmbeddedText`, `EmbeddedSource`, `Expanded` list their
  fields, so a builder copies nothing by guess.

### 5g. Domain pattern: concepts, no signature changed

`PATTERN.md` and `domain-interfaces.md` section 2 applied:

- **Every line's path shows its concept and primitive file.** `TreeRead` is `ryo_tree::tree_read::interface::TreeRead`,
  `TreeWrite` `ryo_tree::tree_write::interface::TreeWrite`: each trait is the interface of its own concept, named the
  UpperCamelCase of its directory (no `UseCase`/`Port` suffix; V61).
- **`FileTree`, `FileTreeWriter`, `KindsPresent` are values** (V84): `tree_read/file_tree/value.rs`,
  `tree_write/file_tree_writer/value.rs`, `tree_read/kinds_present/value.rs`, private fields. Their inherent calls stay
  inherent there (`default` by derive, `writer`, `structured_writer`, `kind_codes`; `finished`,
  `classify_written_fields`): their callers name the concrete tree, so moving them into an interface would widen
  `TreeRead`/`TreeWrite` past what their callers ask (five interface tests, 1). `ordinal_of` is a `TreeRead` read, since
  generic callers (operators through `PlanInputs::Tree`) read it.
- **The impls are each concept's `service.rs`** (V61): `impl TreeRead for FileTree` in `tree_read/service.rs`, `impl
  TreeText for FileTree` in `tree_text/service.rs`, `impl TreeWrite for FileTreeWriter<'_>` in `tree_write/service.rs`.
  A value implementing its concept's interface is the pattern (as symbols' `Dictionary`), so there is no
  `TreeReadService`/`TreeWriteService` struct.
- **The words are one `types.rs`, the constants one `constants.rs`, both in `tree_read/`.** `TreeWrite` names
  `DiagnosticMetadata`, `EmbeddedText` and `EmbeddedRoot` too, but every word has one home and the reads define most of
  them; `tree_write` imports them from `tree_read`. `KindSet` (the configuration of `structured_writer`) sits there as
  domain-interfaces.md section 2 places it.
- **No `errors.rs`**: reads never fail and writes take what the parser gives.
- **The root re-exports every listed item flat** (the tree's names and `locate/`'s; PATTERN.md section 2, `domain-root`
  template), so callers keep `ryo_tree::TreeRead`, `ryo_tree::FileTree`, `ryo_tree::KindBits`: domain-interfaces.md
  section 0 has no tree row and no caller line changes.
- **Test support** (not public API): `tree_write/fixtures.rs`, a recording `TreeWrite` (a dozen lines) that pushes each
  call into a list, so a walk's test asserts the calls, not the columns. Reads need no fixture: the real `FileTree`
  written by a few `TreeWrite` calls is pure and cheap.
- **Why this shape** (the five interface tests, PATTERN.md section 5). `TreeRead`: callers are operators' kernels
  through `PlanInputs::Tree`, execute, the screen and the languages' fillers; crossed per set for slice answers, per
  element only by reads static dispatch inlines; fixture the real tree; second backend a tree read in place from a warm
  run's kept bytes; no `Option` (`TokenText`, `PropertyText`), no bare primitive. `TreeWrite`: callers the nine walks,
  one pass a file; crossed per element, statically (a walk is generic over its writer); fixture the recorder; second
  backend a writer keeping only the kinds present, for a screen; only newtypes cross.
- **Files split by concept, no ignore** (owner: "No, no exception"): each trait method's doc comment and example sits
  on its declaration in `interface.rs` (the tip's 413 + 240 doc lines leave the two service files), and the writer's
  numbering helpers (node_table/service.rs:112-276) are the crate-private concept `numbering/`, as relations' `form/`.
  Every file is under 400 lines (section 5t).
- **Enforced by** the `domain` spec (`idiomatic.arch/domain@0.1.0`, tm-entries.md section 5a): concept 0.2.0
  (`interface.rs` + `service.rs` per concept, values at `{value}/value.rs`, `service-shape` 0.2.0, `kind-suffix` 0.2.0,
  `interface-shape` 0.2.0), `no-hex-folders`, `root-declares`, `domain-dependencies`, `io-at-boundary`,
  `no-default-trait-methods`, and the workspace rule `static-domain-interfaces` (no `dyn TreeRead`/`dyn TreeWrite`
  anywhere; both have generic methods, so `dyn` would not compile either). `contracts = []`: no other crate implements
  `TreeRead` or `TreeWrite` in production.

### 5x. Locating a place: `Locate`

Execute locates a finding's line and column while the tree is lent; project locates cross-file rows after the run from
the bytes each file's visit read (project decision 8). Both need the same byte-to-line code, which at the tip is core's
`FindingCoordinates` over `domain::finish::{fill_line_starts, place_in}`:

```rust
/// The struct `FindingCoordinates` at build 139, quoted as the source of the listing line this section explains.
pub struct FindingCoordinates(LineStarts);  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:11
/// The fn `fill_line_starts` at build 139, quoted as the source of the listing line this section explains.
pub(crate) fn fill_line_starts(source: SourceView<'_>, upto: Offset, starts: &mut LineStarts) {  @2a207464c:crates/ryo/crates/core/src/domain/finish/service.rs:24
/// The fn `place_in` at build 139, quoted as the source of the listing line this section explains.
pub(crate) fn place_in(source: SourceView<'_>, starts: &LineStarts, offset: Offset) -> Point {  @2a207464c:crates/ryo/crates/core/src/domain/finish/service.rs:38
```

It reads only bytes and an offset, so its home is the lowest crate both callers import: this one (the tree's spans are
the offsets it places). One concept, `locate/`: `Locate::place_of(&mut self, PlaceBytes, Offset) -> Place` fills the
line starts on a file's first call and places by binary search and a character count, as today; `next_file` clears them
and keeps the allocation. `Option<(u32, u32)>` becomes `Place::{At { line, column }, Missing}` (no Option): the
finding's place lint defined (`ryo_lint::Place`, `Line`, `LineColumn`), which lives here so the concept has one
definition; lint and the SDK re-export it under the same names (lint imports `tree`). Core's `FileLine`, `ColumnNumber`,
`Point` are those three; `LineStarts` stays private. `LocateService<I>` is listed under FACTORIES, the one
implementation of `Locate`, made by `new(I)` (the kit): `Locate` is crossed per file, so the service takes the kit and
enters `tree.locate.next_file` and `tree.locate.line_starts` (`TreePoint`, `locate/types.rs`). Execute
(`ScanEnv::Locate`) and project's cross-file run hold one each, composed by the edges with their kit,
`LocateService::new(kit.clone())` (dataflow.md D14). Lint re-exports the place words as `ryo_lint::Place::At`,
`ryo_lint::Place::Missing`, `ryo_lint::Line` and `ryo_lint::LineColumn`. One outside crate, memchr (as core today), for
the line starts.

### 5t. Tastemaker

No bare primitive, `Option` or `Arc` is in a public line; no signature changed.

- Nothing to type: `KindSet(pub [u64; 4])` is a newtype, the one place a primitive is named.
- Rows V61 (`TreeRead`/`TreeWrite` as handed-in traits) and V84 (`FileTree`/`FileTreeWriter` inherent calls) of
  tm-violations.md: resolved by the domain pattern (section 5g; domain-interfaces.md section 9): each trait the
  interface of its concept, implemented in its `service.rs`; the inherent calls in each value's `value.rs`.
- tm-entries.md: `domain-tree` names the concepts and `test-only-features` lists `idiomatic-sh-ryo-tree/fixtures`;
  domain-interfaces.md section 2 has `locate/` and `TreeRead::ordinal_of`.

**Files.** The concept tree; every file named only by its primitive (PATTERN.md section 2), the module file `<dir>.rs`
beside each directory holding only `mod` lines:

```text
crates/domain/idiomatic-sh-ryo-tree/src/
├── lib.rs                        # mod tree_read; mod tree_text; mod tree_write; mod numbering; mod locate; the flat `pub use` of the listing's 36 names and locate's 8
├── tree_read.rs                  # mod lines for the tree_read directory
├── tree_read/                    # the `tree_read` concept or value
│   ├── interface.rs              # pub trait TreeRead: TreeText (17 reads), each read's doc comment and example on its declaration (about 330 lines)
│   ├── service.rs                # impl TreeRead for FileTree (17 reads; about 140 lines, no ignore)
│   ├── service_test.rs           # the tip's 11 case rows; the tree-index test (starting_at, ending_at, parent probe)
│   ├── types.rs                  # ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, ElementForm,
│   # │                             ElementOrigin, EmbeddedMapping, EmbeddedRoot, EmbeddedSource, EmbeddedSpan, EmbeddedText,
│   # │                             Expanded, ExpansionId, Extent, FieldCode, Flags, Implied, KindBits, KindSet, NodeColumn,
│   # │                             PropertyId, PropertyText, SyntaxAcceptance, TokenText, TreeImpact
│   ├── constants.rs              # IMPLIED, KIND_LIMIT, NO_FIELD, TOKEN
│   ├── file_tree.rs              # mod lines for the file_tree directory
│   ├── file_tree/                # the `file_tree` concept or value
│   │   ├── value.rs              # FileTree: Default, writer, structured_writer, kind_codes; Send + Sync assertion (FileTree and
│   # │   │                         FileTreeWriter); the E0603 compile_fail doctest (the engine out of reach)
│   │   └── value_test.rs         # a_second_file_leaves_nothing_of_the_first
│   ├── kinds_present.rs          # mod lines for the kinds_present directory
│   └── kinds_present/            # the `kinds_present` concept or value
│       ├── value.rs              # KindsPresent
│       └── value_test.rs         # kinds_present_holds_each_written_kind_only
├── tree_text.rs                  # mod lines for the tree_text directory
├── tree_text/                    # the `tree_text` concept or value
│   ├── interface.rs              # pub trait TreeText (6 reads: decoded_of, property_of, diagnostics, embedded_segments, acceptance_of,
│   # │                             syntax_error_count), each read's doc comment and example on its declaration (about 120 lines)
│   └── service.rs                # impl TreeText for FileTree; the private `text_of` (about 110 lines)
├── numbering.rs                  # mod lines for the numbering directory
├── numbering/                    # the `numbering` concept or value
│   ├── interface.rs              # pub(crate) trait Numbering: the writer's numbering helpers (in_set, structure_of, mapped, numbered,
│   # │                             listed, presence, placed) as one interface
│   └── service.rs                # NumberingService, impl Numbering (the tip's node_table/service.rs:112-276, about 170 lines)
├── locate.rs                     # mod lines for the locate directory
├── locate/                       # the `locate` concept or value
│   ├── interface.rs              # pub trait Locate { place_of, next_file }
│   ├── service.rs                # LocateService<I> (the kit; line starts, filled on the first place of a file); impl Locate; its points
│   ├── service_test.rs           # the tip's finding_columns_count_characters_and_accept_an_eof_span
│   └── types.rs                  # Place, Line, LineColumn (moved from lint), PlaceBytes, TreePoint
├── tree_write.rs                 # mod lines for the tree_write directory
└── tree_write/                   # the `tree_write` concept or value
    ├── interface.rs              # pub trait TreeWrite (12 writes), each write's doc comment and example on its declaration (about 260 lines)
    ├── service.rs                # impl TreeWrite for FileTreeWriter<'_>, over `NumberingService` (about 340 lines, no ignore)
    ├── service_test.rs           # form_of answers as is_token did (two nodes, one token: Node, Node, Token)
    ├── fixtures.rs               # a recording TreeWrite for a walk's test (`fixtures` feature)
    ├── file_tree_writer.rs       # mod lines for the file_tree_writer directory
    └── file_tree_writer/         # the `file_tree_writer` concept or value
        ├── value.rs              # FileTreeWriter: finished, classify_written_fields
        └── value_test.rs         # finished_answers_the_tree_it_wrote
```

No `inbound/`, `outbound/`, `application/` or `domain/` folder (`no-hex-folders`); no `errors.rs` (nothing fails); no
file-length ignore (owner: "No, no exception"): the files are split by concept. Every file is under 400 lines, counted
from the tip's ranges: tree_read/interface.rs about 330, tree_read/service.rs about 140, tree_text/ about 120 and 110,
tree_write/interface.rs about 260, tree_write/service.rs about 340, numbering/service.rs about 170. Each trait method's
doc comment and example sits on its declaration in `interface.rs` (the tip's 413 + 240 doc lines leave the two service
files); the writer's numbering helpers (node_table/service.rs:112-276) are the crate-private concept `numbering/`, as
relations' `form/`.
Outside src: the crate's tests folder holds the allocations binary (an ordinary test target, the default harness;
moves.tsv row 43, tests.tsv) with `ryo_measure::allocations::counting_allocator::value::CountingAllocator` as
`#[global_allocator]` (settlement 4) and two `#[test]` functions, each counting its own thread through
`CountingAllocator::counts`: main's, at N and 4N elements, reported as
`allocation::language::reading_allocates_as_the_parser_library_does`, and `tree_reads_cross_no_owned_cell`. No
libtest-mimic: `CountingAllocator::counts` reads the calling thread's own calls, so each test counts only itself. The
crate's divan bench is `benches/performance.rs` (moves.tsv).

### 5w. Enum variants listed

`ElementOrigin` lists the tip's four variants (2a207464c, relations `src/domain/elements/types.rs:11`): `File`,
`Implied`, `Embedded { host: Position }`, `Expansion { call_site: Position, expansion: ExpansionId }`.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has three sections: USE CASES
(`TreeRead`, `TreeText`, `TreeWrite`, `Locate` with every type they reach, and the tree values the languages build:
`FileTree`, `FileTreeWriter`, `KindSet`), PORTS 0, FACTORIES 4 (`LocateService<I>`). `FileTree::default`, `writer` and
`structured_writer`, `FileTreeWriter::finished`, `kind_codes`, `ordinal_of` (a `TreeRead` read) and
`classify_written_fields` are public, each having callers outside the crate (5c). `ElementSets` is the one private line.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| the tree's 11 case rows | `@2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:91` and siblings | **carried** into this crate's `service_test.rs`, over `FileTree`/`FileTreeWriter` |
| the tree-index test | `@2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:132` | **carried** here: the parent probe and the start/end probes are indexes of the tree (`starting_at`, `ending_at`) |
| reading allocates as the parser library does | `@f4ae3bd802:crates/ryo/crates/language/tests/allocation.rs:16` | **restated** against `FileTree`/`FileTreeWriter` in `tests/allocations.rs`, its own test binary with ryo_measure's `CountingAllocator`: a second file written into the same `FileTree` allocates nothing, at N and 4N elements |
| a read hands out no owned column | none | **new**: `tree_reads_cross_no_owned_cell`, a pre-order read through `TreeRead` at N and 4N elements makes 0 allocations, every answer a `Copy` value or a borrowed slice (profiling.md section 6.2) |
| the doc examples of the 42 functions | `node_table/service.rs` at the tip (one example per `pub fn`) | **carried** as the methods' doc examples |
| `FileTree`, `FileTreeWriter` are Send + Sync | none | **MISSING**: a compile-time assertion (a `const` fn bound, no new crate) |
| `node_table`'s private engine cannot be reached | `compile_fail,E0603` at `node_table/types.rs:16` (tip) | **carried** on `FileTree` |
| `form_of` answers as `is_token` did | the `is_token` doc example (service.rs, above line 1513) | **restated**: two nodes then one token of the same kind answer `Node`, `Node`, `Token` |
| every point entered | none | **new**: `tree_enters_every_point`, `LocateService::new(RecordingInstruments)` over two fixture files |

## 7. Perf gains it carries

| Row | State, crates (tsv) | Measured (tsv) | What it needs of this listing | Where the draft keeps it |
|---|---|---|---|---|
| 33 | live; languages/python, domain/tree | first half django 1.826 -> 0.703, dagster 3.878 -> 1.560 | "the tree writer takes nodes in one pass (child ids by parent)" | `TreeWrite` (`enter_node`, `token`, `leave_node`), the tip's calls unchanged, implemented by `FileTreeWriter` |
| 22 (tree half) | live; store, operators, symbols, execute | set-ups 557,238 -> 24,973 (-5.645 CPU-s) | "columns and indexes set up once per file version" | the start and end probes live inside `FileTree`, built once per file version and read by every program (`starting_at`, `ending_at`); the line probe stays with execute. The column-index half is the store's (`matching`) |

**Past changes that would have landed inside this crate alone.** `3097109506` (the tree's layout, `Elements` to
`NodeTable`) and the tree half of `fd83be7ee0` (row 33); the walker half of `fd83be7ee0` is python's. A change to the
tree's indexes does not reopen the table contract variant C measured, which is why the owner split it.

## 8. Benchmarks that cover it

| Benchmark | What it calls today | After the draft |
|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` and `tm` | every file's tree, through the SDK (`idiomatic-sh-ryo-sdk`, feature `bench-hooks`) | unchanged in what they measure; the gate of rows 22 and 33 |
| python `fillers` (`crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs`) | `NodeTable::default()`, `node_table::element_count` through the SDK's `ryo::languages` (bench.rs:13, :54, :57, :79) | `FileTree::default()`, `TreeRead::element_count` (re-exported by the language listing); its lock is benchmarks decision 5's |
| `benches/performance.rs` (divan) | none | one bench per method of `TreeRead`, `TreeWrite` and `Locate`, plus `tree/write` and `tree/read`, at N and 4N elements |

## 9. Checks

IMPORTS: table, measure
CROSSED: per cell; `Locate` per file (`next_file`, the line-start fill)

Outside crates: memchr (`locate/`'s line starts, as core's today); dev: idiomatic-sh-ryo-measure with features
["fixtures"] (`CountingAllocator`, settlement 4; `RecordingInstruments` for `tree_enters_every_point`), divan =0.1.21
(the bench). No libtest-mimic: `CountingAllocator::counts` reads the calling thread's own calls, so each `#[test]`
counts only itself and the default harness serves. The work order's `cargo tree` line expects table, measure and
memchr. Domain imports only domain; tree is second in the domain order, after table, so it may import table (and
measure, first in the order); relations, operators, the screen, execute and the language import it. `check-graph.py`
confirms the IMPORTS line. Crossing: the `TreeRead` reads per node (per cell), `TreeWrite` per element parsed,
`writer`/`finished` once per file, `FileTree::default` once per worker, `Locate::next_file` once per file; always static
(callers generic over `impl TreeRead`/`impl TreeWrite` or naming `FileTree`), never `dyn`.

- Layout words in signatures: none. `kind_codes` is the one raw column, typed `&[KindBits]`, inherent; its callers are
  the language's walk (numbered.rs:151, :256) and its parse fixtures. `field_codes`, `parent_ids`, `starts`, `ends` are
  private.
- No `Option`, no bare `bool`/`str`/`String`/integer in a signature or field (section 5f). `DiagnosticCode(pub &'static
  str)` and the `pub u16`/`pub u32` newtypes are the named types themselves.
- One definition each: `check-types.py` finds every type of this listing defined here only.

**Measuring** (profiling-beads/2-tree.md; PATTERN.md section 9). `LocateService<I>::new(I)` takes the kit: `Locate` is
crossed per file (`next_file`, and the line-start fill on a file's first `place_of`), so the edges inject it (execute's
`ScanEnv::Locate`, project's cross-file run) and it places its own points, `tree.locate.next_file` and
`tree.locate.line_starts` (`TreePoint`). `FileTree` and `FileTreeWriter` take no kit: every `TreeRead` and `TreeWrite`
call is per element. The calls made once per file or per worker (`default`, `writer`, `finished`,
`classify_written_fields`) are made by a service that holds the kit (the language's walk, execute, project), and a point
at that call site measures the same span; a kit in the values would make `FileTree` generic in nine languages,
operators and the screen for no extra reading. Below those points `ryo_tree` is measured out of process by crate
(Callgrind `CRATE ryo_tree`, perf, heap, allocator calls).

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- `TreeRead` on `FileTree` (`kind_of`, `parent_of`, `span_of`, `children_of`, `form_of`, `decoded_of`, `property_of`,
  `ordinal_of`, ..): none: per-element
- `TreeWrite` on `FileTreeWriter` (`enter_node`, `token`, `leave_node`, `enter_implied_node`, ..): none: per-element
- `starting_at` / `ending_at` and the start/end probes: none: per-row
- the probes' build, once per file version (lazily inside the first keyed read): none: per-row
- `KindSet` (an enclosing column's kinds): none: per-element
- `ElementSets` (private, one cache line per element): none: per-element
- `Locate::place_of` (`FindingCoordinates::at`): none: per-row; the line-start fill before it is the point
  `tree.locate.line_starts`

Swappable parts injected through `new`: the tree as a whole (a second `TreeRead`/`TreeWrite` backend, e.g. kinds present
only, for a screen) is already generic at every reader; `Locate` is injected as `LocateService<I>`.

## 10. Decisions for the owner

1. **The split.** Made by the owner ("just make the split now"): the tree is its own crate, `domain/tree`, second in the
   domain order (table decision 5, system review O1). Example: the table listing carried two concepts, the table
   (`Tables`, `TableRead`, `TableWrite`, `TableFill`) and the tree (`TreeRead`, `TreeWrite`); nothing in one named the
   other but the cell words `Position`, `Offset`, `Count`. What we get: a change to the tree's indexes never reopens the
   measured table contract.
2. **Where the concrete tree lives.** Made by the owner: `FileTree`, `FileTreeWriter` and `KindSet` are this crate's,
   not the store's (store decision 1). It has one layout, no pool and no second adapter, and the nine walkers, execute
   and the screen read it. What we get: the language imports no outbound crate for its tree, the store imports no
   relations, and opening a tree needs no port line (store decision 4 (c) closed).
3. **Traits and one implementor.** Made by the owner: `TreeRead` and `TreeWrite` stay traits and
   `FileTree`/`FileTreeWriter` are their one production implementation. Example: operators' `PlanInputs::Tree:
   TreeRead` and the screen's `ScreenFile::Tree: TreeRead` are generic, and their contract tests hand a small tree.
   What we get: no signature change in operators or the screen; static calls only.
4. **The held tree words.** Made by the owner: the eleven tree words relations held, `ChildOrdinal` and `NodeColumn`
   (operators decision 5) are here; `Half` is the table's, beside `CellWord` (relations decision 5).
5. **No bool, no bare integer, no call left out.** Made by the owner: `form_of -> ElementForm`,
   `kind_codes -> &[KindBits]`, `KIND_LIMIT: Count`, and `acceptance_of`, `enter_implied_node` added (section 5f).
6. **`ElementSets` (UNKNOWNS.md U-OWN-04).** `ElementSets` (each element's children's kinds and fields and its parent's
   kind, in one cache line, @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:99-122) is on the tip
   SDK's surface (`pub use ryo::languages::ElementSets`) but no language and no drafted listing uses it. A public SDK
   item is not dropped without the owner's word, and the screen's per-node tests can read it. Accepted (owner: "sure."):
   carried in `tree_read/types.rs` beside `KindSet`, private (api.txt NO LONGER PUBLIC, SURFACE private); moves.tsv
   row 16 carries it; the SDK's re-export goes.

## 11. Not checked

- Main's tree (`Elements`, `language/src/domain/elements`, f4ae3bd802) was compared with the tip's `node_table` by
  name only: main has 36 `pub fn`, the tip 42; only `element_count` is shared. Main's are a per-element model of the old
  reader (`kind_at`, `parent_at`, `field_at`, `start_at`/`end_at`, sibling and child walks, `notes_of`,
  `take_semantics`, `kind_vocabulary`), deleted with it; their tree reads have `TreeRead` counterparts by meaning
  (`kind_of`, `parent_of`, `field_of`, `span_of`, `children_of`, `diagnostics`, `acceptance_of`), and the notes and
  vocabulary are the language's. mechanisms.md M43 moves the tip's layout, so the listing is rightly the tip's.
- The 21 files calling `is_token` and the 7 calling `kind_codes` were counted (`git grep -lw` at 2a207464c), not read;
  each becomes `form_of(..) == ElementForm::Token` / a `KindBits` column at the build. No caller line changes for the
  tree's names; `ordinal_of` keeps its name as a `TreeRead` method (a caller holding `FileTree` imports `TreeRead`).
