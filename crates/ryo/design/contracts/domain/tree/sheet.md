# domain/tree

The evidence for the tree crate: what build 139 and main have, every quoted line the listing comes from, and why each
line of `api.txt` has its shape. spec.md states what the crate is; this sheet is where each fact comes from.

STATUS: drafted; not agreed by the owner. Bead ryo-fmx3.1.13.23.4.105. Domain pattern: four public concepts and one
private, `tree_read/` (interface `TreeRead`, implemented by the value `FileTree` in its `service.rs`), `tree_text/`
(`TreeText`, `TreeRead`'s supertrait), `tree_write/` (interface `TreeWrite`, implemented by the value `FileTreeWriter`),
`locate/` (`Locate`, section 5x) and the crate-private `numbering/`; every file named by its primitive, with the
public signatures listed in api.txt (section 5g).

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
`Expanded`, ...). Tests: the tree's one `#[test]` over 10 case rows,

```rust
        /// A row of the tree's case table: the first ids go to nodes in pre-order, then tokens; carried as this crate's test.
        name: CaseName("nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order"),  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:91
/// The runner over the tree's case rows; it moves here with them and runs against `FileTree`.
fn succeeds() {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:331
```

and one tree-index test, `fn parent_probe_includes_each_attached_root_and_concrete_child() {`
`@2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:132`. Tastemaker: the tree under `crate-language`
(`crates/ryo/tastemaker.toml` line 120 at the tip).

## 4. What changed between them

- The tree's layout moved from `Elements` (main) to `NodeTable` (`3097109506`); the child ids are placed by parent in
  one pass (`fd83be7ee0`, perf row 33).
- The executor grew start and end probes over the raw columns (`FileVersion.by_start`, `by_end`; row 22).
- Lost that should not have been: main's allocation test (no `tests/allocation.rs` at the tip); owned by
  outbound/language with its positive and negative controls.

## 5. The drafted public interface

The listing is `domain/tree/api.txt` beside this sheet: USE CASES (the four traits `TreeRead` 19 reads, `TreeText` 6
reads, `TreeWrite` 12 writes, `Locate` 2 calls; `FileTree` and `FileTreeWriter` with their impls and 5 inherent calls;
the data types of `tree_read/types.rs`, `KindsPresent` with its three reads and clause collection,
4 constants; `locate/`'s words; the root
re-exports), PORTS 0,
FACTORIES 4 (`LocateService<I>`). Tree publishes only its production API.

### 5a. Reading: `TreeRead` and `TreeText`

The six text and file-level reads (`decoded_of`, `property_of`, `diagnostics`, `embedded_segments`, `acceptance_of`,
`syntax_error_count`) are the concept `tree_text/`'s `TreeText`, `TreeRead`'s supertrait, so a caller bounded by
`TreeRead` keeps all 25 reads and a caller holding `FileTree` imports `TreeText` for those six (section 5t).
Every method is a live call of the tip, the `table: &NodeTable` first parameter becoming `&self`:

```rust
/// The element's kind; becomes `TreeRead::kind_of`, the read every kernel makes per element.
pub fn kind_of(table: &NodeTable, id: Position) -> KindBits {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:945
/// The element's parent; becomes `TreeRead::parent_of`.
pub fn parent_of(table: &NodeTable, id: Position) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:965
/// The element's byte span; becomes `TreeRead::span_of`, the offsets `Locate` places.
pub fn span_of(table: &NodeTable, id: Position) -> ByteSpan {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:989
/// The field an element fills in its parent; becomes `TreeRead::field_of`.
pub fn field_of(table: &NodeTable, id: Position) -> FieldCode {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1021
/// The id after an element's last descendant node (after itself for a token); becomes `TreeRead::subtree_end_of`.
pub fn subtree_end_of(table: &NodeTable, id: Position) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1070
/// An element's children in source order; becomes `TreeRead::children_of`, handed out as a borrowed slice.
pub fn children_of(table: &NodeTable, id: Position) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1095
/// Every element of one kind; becomes `TreeRead::ids_of_kind`, the index a kind-keyed rule reads.
pub fn ids_of_kind(table: &NodeTable, kind: KindBits) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1125
/// Every element filling one field; becomes `TreeRead::ids_of_field`.
pub fn ids_of_field(table: &NodeTable, field: FieldCode) -> &[Position] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1155
/// How many nodes the file segment holds; becomes `TreeRead::node_count`.
pub fn node_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1306
/// How many elements the tree holds; becomes `TreeRead::element_count`, the one read main also had.
pub fn element_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1327
/// A token's decoded text, an `Option` at build 139; becomes `TreeText::decoded_of -> TokenText`.
pub fn decoded_of(table: &NodeTable, id: Position) -> Option<NameText<'_>> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1360
/// The embedded segments in order; becomes `TreeText::embedded_segments`.
pub fn embedded_segments(table: &NodeTable) -> impl Iterator<Item = EmbeddedSpan> + '_ {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1550
/// Whether an element is an implied node; becomes `TreeRead::implied_of`.
pub fn implied_of(table: &NodeTable, id: Position) -> Implied {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1413
/// Node or token as a bool at build 139; becomes `TreeRead::form_of -> ElementForm`.
pub fn is_token(table: &NodeTable, id: Position) -> bool {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1513
/// The set of kinds the tree holds; becomes `TreeRead::kinds_present`, which lets a screen skip a file.
pub fn kinds_present(table: &NodeTable) -> &KindsPresent {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1285
/// The end of the file's own tree, before embedded segments; becomes `TreeRead::own_end`.
pub fn own_end(table: &NodeTable) -> Position {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1481
/// A node's property, an `Option` at build 139; becomes `TreeText::property_of -> PropertyText`.
pub fn property_of(table: &NodeTable, id: Position, property: PropertyId) -> Option<NameText<'_>> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1384
/// How many syntax errors were recorded; becomes `TreeText::syntax_error_count`.
pub fn syntax_error_count(table: &NodeTable) -> Count {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1451
/// Whether the parser accepted the file; becomes `TreeText::acceptance_of`, which execute reads per file.
pub fn acceptance_of(table: &NodeTable) -> SyntaxAcceptance {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1434
/// An element's place among its siblings; becomes `TreeRead::ordinal_of`, which operators read as `NodeColumn::Ordinal`.
pub fn ordinal_of(table: &NodeTable, id: Position) -> ChildOrdinal {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1045
```

`ordinal_of` is a `TreeRead` read: operators' select reads `NodeColumn::Ordinal` through `PlanInputs::Tree: TreeRead`
(the tip's `(Native::Child(_), 2) => ordinal_of`, executor finish.rs:930; view_choice.rs:84), and the language's walk
(numbered.rs:285) and go, typescript, python and html read it too.
Five reads are new. `diagnostics` is what `syntax_error_rows` read from the tree's private `diagnostics` field
(language facts/service.rs:323, the private `listed` of diagnostics/service.rs:49, which moves here with `clear`,
`record` and `count`, ledger L9). The other four are the executor's per-file lazies of `FileVersion`, which move into
`FileTree` (ledger L10):

```rust
/// The start probe, built on its first ask; becomes the `OnceLock<ColumnIndex>` that `TreeRead::starting_at` reads.
    pub by_start: RefCell<Option<Index>>,  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:20
/// The end probe; becomes the `OnceLock<ColumnIndex>` that `TreeRead::ending_at` reads.
    pub by_end: RefCell<Option<Index>>,  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:21
/// Nonzero self-parented positions with fields, in position order; becomes `TreeRead::attached_roots -> &[AttachedRoot]`.
    pub fn extra_roots(&self) -> &Vec<(u16, u32)> {  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:71
/// The parent probe, children plus attached roots; becomes `TreeRead::child_rows`.
    pub fn child_rows(&self, parent: u64) -> impl Iterator<Item = u32> + '_ {  @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:80
/// Build 139's one column index; the probes are table's `ColumnIndex` (ledger L34), built as finish.rs:1063 builds it.
    pub fn build(n: usize, key: impl Fn(usize) -> u64) -> Index {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:3838
```

`starts`/`ends` per element are `span_of`; `starting_at`/`ending_at` are the probes of finish.rs:1059-1068 (offset to
elements), the inverse. The raw columns they read stay private:

```rust
/// The raw start column; private here, the key column of the start probe (an element's own start is `span_of`).
pub fn starts(table: &NodeTable) -> &[u32] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1245
/// The raw end column; private here, the key column of the end probe.
pub fn ends(table: &NodeTable) -> &[u32] {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1265
```

The file and each embedded segment number opening nodes first and pending tokens next. Keep each embedded root,
first-token boundary and exclusive end; node_count counts file-segment nodes only.

Discard provisional start/end and child/root indexes after every classifier callback, before restoring fields,
and on each writer mutation. Recycle ColumnIndex buffers. Finished reads initialize each requested index once.

Each finished-tree lazy is held in a `std::sync::OnceLock` (build 139's `RefCell` and `OnceCell` in their `Sync`
form), built on the
first ask, once per file; the probes' buffers come from and go back to an `IndexSpare` the tree keeps in a
`std::sync::Mutex` (locked once per build; build 139 kept them in the thread-locals `IX_SCRATCH`/`IX_KEPT`), and
`writer` takes every lazy back for the next file. `ryo_table::row_lookup::service::get` answers the table's `MatchedRows` of `RowNumber`,
so `starting_at`/`ending_at` answer `impl Iterator<Item = Position> + '_` over those rows read in place, as `child_rows`
does (decision 12). No raw `&[u32]` column crosses (row 22). The probe by line stays with execute's file version: it
needs the source's line starts, which are execute's,
`Index::build(src.len(), |p| u64::from(self.line(src[p]) as u32))  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1074`.
`TreeRead` has methods answering `impl Iterator` (`embedded_segments`, `diagnostics`, `child_rows`, the probes), so it
is used statically only; every caller
already is (operators' `PlanInputs::Tree: TreeRead`, the screen's `ScreenFile::Tree: TreeRead`, execute and the
nine walkers over `FileTree`).

### 5b. Writing: `TreeWrite`

Each a tip call, `builder: &mut NodeTableBuilder<'_>` becoming `&mut self`:

```rust
/// Opens a node at an offset; becomes `TreeWrite::enter_node`, the one-pass write row 33 depends on.
pub fn enter_node(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:295
/// Opens an implied node with no text; becomes `TreeWrite::enter_implied_node`, which the SDK re-exports to the languages.
pub fn enter_implied_node(builder: &mut NodeTableBuilder<'_>, kind: KindBits, field: FieldCode) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:344
/// Opens a node whose start comes from its children; becomes `TreeWrite::enter_unlocated_node`.
pub fn enter_unlocated_node(builder: &mut NodeTableBuilder<'_>, kind: KindBits, field: FieldCode) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:353
/// Closes the open node; becomes `TreeWrite::leave_node`.
pub fn leave_node(builder: &mut NodeTableBuilder<'_>, end: Offset) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:381
/// Writes a token, keeping its embedded logical bytes when available; becomes `TreeWrite::token`.
pub fn token(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:496
/// Writes a token with its decoded text; becomes `TreeWrite::decoded_token`, the source of `TokenText::Decoded`.
pub fn decoded_token(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:523
/// Records a property on the open node; becomes `TreeWrite::node_property`.
pub fn node_property(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:619
/// Records a formatted property with no intermediate string; becomes `TreeWrite::node_property_fmt`.
pub fn node_property_fmt(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:653
/// Records a diagnostic over a span; becomes `TreeWrite::diagnose`.
pub fn diagnose(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:705
/// Records a diagnostic with phase, impact and code; becomes `TreeWrite::diagnose_with_metadata`.
pub fn diagnose_with_metadata(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:743
/// Records whether the parser accepted the file; becomes `TreeWrite::set_syntax_acceptance`.
pub fn set_syntax_acceptance(builder: &mut NodeTableBuilder<'_>, acceptance: SyntaxAcceptance) {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:774
/// Starts an embedded segment under a host; becomes `TreeWrite::embed`.
pub fn embed(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:828
```

### 5c. The one tree: `FileTree`, `FileTreeWriter`, `KindSet`

`FileTree` and `FileTreeWriter` are the tip's `NodeTable` and `NodeTableBuilder`, moved; `FileTree` implements
`TreeRead` and `TreeText`, `FileTreeWriter` implements `TreeWrite`, every method also listed on the concrete type (the
generated listing's form). Opening and closing a build are inherent, the tip's

```rust
/// Clears the table and opens its writer for one file; becomes `FileTree::writer`.
pub fn builder(table: &mut NodeTable, kinds: Count) -> NodeTableBuilder<'_> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:43
/// Ends the pass and lends the finished table; becomes `FileTreeWriter::finished`.
pub fn finished<'b>(builder: &'b mut NodeTableBuilder<'_>) -> &'b NodeTable {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:862
/// Opens a writer that numbers a structured column per kind set; becomes `FileTree::structured_writer`.
pub fn structured<'t>(  @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:97
/// A set of kinds as four words of bits; the configuration `structured_writer` takes.
pub struct KindSet(pub [u64; 4]);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:97
```

as `FileTree::writer(Count)`, `FileTreeWriter::finished()` and `FileTree::structured_writer(Count, &[KindSet])` (its one
caller python's walk fixture, `walked_structured`). Two calls stay inherent only, public, because their callers name the
concrete tree: `classify_written_fields(impl Fn(&FileTree, Position) -> FieldCode)` (service.rs:914; go's walk,
walk/contract.rs:80, on the `FileTreeWriter` that `WalkUseCase::walk` hands it) and `kind_codes` (service.rs:1183; the
language's walk numbered.rs:151, :256 and its parse fixtures). `FileTree` is Send + Sync: plain columns reused across
files, no `Rc` or `Cell`; the language's `Fillers::File<'f>: Send` (a view holding `&FileTree`) and project's
`FileProject: Sync` need it (languages A2, project V2). A worker keeps one `FileTree` (in execute's `ScanScratch`) and
reuses it for every file; reset clears columns and keeps capacity; larger buckets or texts may grow.

### 5d. The words

Moved from the language with the tree (system review S2), so no crate below the language names a language type:

```rust
/// Whether a node is implied; moves here with the tree so no crate below the language names a language type.
pub enum Implied {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:192
/// The kinds a tree holds; the value `KindsPresent`, its field private, read through `kinds` and `presence_of`.
pub struct KindsPresent(pub Vec<PresenceWord>);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:221
/// The root of an embedded segment, which `embed` answers; moves here.
pub struct EmbeddedRoot(pub Position);  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:246
/// An embedded segment's text and how its offsets map to the host; moves here, its fields written out.
pub struct EmbeddedText<'a> {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:262
/// An embedded segment's host, root and end; moves here, read through `embedded_segments`.
pub struct EmbeddedSpan {  @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:384
/// A diagnostic's code; moves here as a named string so no bare `str` crosses.
pub struct DiagnosticCode(pub &'static str);  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:31
/// Whether a diagnostic came from parsing or validation; moves here.
pub enum DiagnosticPhase {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:35
/// How much of the tree a diagnostic left intact; moves here.
pub enum TreeImpact {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:44
/// A diagnostic's phase, impact and code together; moves here, its fields written out.
pub struct DiagnosticMetadata {  @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/types.rs:58
/// Whether the parser accepted the file; moves here from the language's element words.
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
  prefers explicit text from decoded_token, then an available embedded logical range, including WholeHost. AsWritten
  means the token's text is its source bytes at `span_of`. Most callers already read the missing case that way:
  `node_table::decoded_of(file.table, *token).unwrap_or_else(|| written(file, *token))` (python
  `literal_expression/composition.rs:56`, `raw_format/composition.rs:40`, `shape_facts/service.rs:246` at 2a207464c).
- `property_of(&self, Position, PropertyId) -> PropertyText<'_>`, `enum PropertyText<'a> { Recorded(NameText<'a>),
  Unrecorded }`. `Unrecorded` means no such property on the node; html reads it as `""` (`file_view/service.rs:37`,
  `:44`), typescript as a flag that is off (`bindings/service.rs:149`).

### 5f. The five lines that are not a prefix change

A property write without an open node succeeds without a record. A successful second write replaces the key. A
returned formatting error truncates the bytes to the checkpoint and preserves the previous record.

- **No bool.** `is_token(table, id) -> bool` (quoted in 5a) is `form_of(&self, Position) ->
  ElementForm`, `enum ElementForm { Node, Token }` (the tip's doc: "Whether the element `id` is a token (written text of
  the source) and not a node").
- **No bare integer.** `kind_codes` answers `&[KindBits]` (build 139: `&[u16]`): the private kind column is a
  `Vec<KindBits>`, handed out as is with no cast (`unsafe_code` is forbid); `KIND_LIMIT` is `Count` (build 139:
  `usize`, 1024 at relations service.rs:239); `ElementSets`' fields are `KindSet`, `FieldSet`, `KindBits` and
  `Rootedness` (build 139: `[u64; 4]`, `[u64; 2]`, `u16`, `bool`). `KindsPresent::presence_of` answers `Presence`.
  The screen collects a clause once and calls
  intersects on the borrowed file bitmap once per distinct clause.
- **No call left out.** `acceptance_of` (read by execute,
  `l::node_table::acceptance_of(tree) == l::SyntaxAcceptance::Rejected`, check_session.rs:1154) is a `TreeText`
  method; `enter_implied_node` (the language's walk fixture, fixtures.rs:138, and the SDK's re-export for the nine
  languages, sdk languages.rs:362) is a `TreeWrite` method. Of the 42 tip functions, 32 are methods, 5 inherent, 5
  private (api.txt `# NO LONGER PUBLIC`).
- **Fields written out.** `DiagnosticMetadata`, `EmbeddedSpan`, `EmbeddedText`, `EmbeddedSource`, `Expanded` list their
  fields, so a builder copies nothing by guess.

### 5g. Domain pattern: concepts, no signature changed

`PATTERN.md` and the domain pattern applied:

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
  the domain pattern places it.
- **No `errors.rs`**: reads return named answers; node_property_fmt propagates a returned format error.
- **The root re-exports every listed item flat** (the tree's names and `locate/`'s; PATTERN.md section 2, `domain-root`
  template), so callers keep `ryo_tree::TreeRead`, `ryo_tree::FileTree`, `ryo_tree::KindBits`: the domain pattern
  section 0 has no tree row and no caller line changes.
- **Test support.** A private CallLog in tree_write/service_test.rs pushes each
  call into a list for the generic traversal test to inspect. A complete walk takes FileTreeWriter.
  Reader tests use a FileTree populated through its writer.
- **Why this shape** (the five interface tests, PATTERN.md section 5). `TreeRead`: callers are operators' kernels
  through `PlanInputs::Tree`, execute, the screen and the languages' fillers; crossed per set for slice answers, per
  element only by reads static dispatch inlines; fixture the real tree; second backend a tree read in place from a warm
  run's kept bytes; no `Option` (`TokenText`, `PropertyText`), no bare primitive. `TreeWrite`: callers the nine walks,
  one pass a file; crossed per element, statically (the traversal helper is generic over its writer); fixture the
  local CallLog; second
  backend a writer keeping only the kinds present, for a screen; only newtypes cross.
- **Files split by concept, no ignore** (owner: "No, no exception"): each trait method's doc comment and example sits
  on its declaration in `interface.rs` (the tip's 413 + 240 doc lines leave the two service files), and the writer's
  numbering helpers (node_table/service.rs:112-276) are the crate-private concept `numbering/`, as relations' `form/`.
  Every file is under 400 lines (section 5t).
- **Enforced by** the `domain` spec (`idiomatic.arch/domain@0.1.0`, tm-entries.md section 5a): concept 0.2.0
  (`interface.rs` + `service.rs` per concept, values at `{value}/value.rs`, `service-shape` 0.2.0, `kind-suffix` 0.2.0,
  `interface-shape` 0.2.0), `no-hex-folders`, `root-declares`, `domain-dependencies`, `io-at-boundary`,
  `no-default-trait-methods`, and the workspace rule `static-domain-interfaces` (no `dyn TreeRead`/`dyn TreeWrite`
  anywhere; TreeRead has opaque iterator returns; TreeWrite is object-safe but hot callers dispatch statically).
  `contracts = []`: no other crate implements
  `TreeRead` or `TreeWrite` in production.

### 5x. Locating a place: `Locate`

Execute locates a finding's line and column while the tree is lent; project locates cross-file rows after the run from
the bytes each file's visit read (project decision 8). Both need the same byte-to-line code, which at the tip is core's
`FindingCoordinates` over `domain::finish::{fill_line_starts, place_in}`:

```rust
/// Core's finding coordinates over line starts; becomes `LocateService`, the one locate code execute and project share.
pub struct FindingCoordinates(LineStarts);  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:11
/// Fills a file's line starts up to an offset; stays private inside `LocateService`, filled on a file's first in-range `place_of`.
pub(crate) fn fill_line_starts(source: SourceView<'_>, upto: Offset, starts: &mut LineStarts) {  @2a207464c:crates/ryo/crates/core/src/domain/finish/service.rs:24
/// Places an offset as a line and a character column; becomes `Locate::place_of`, its missing case `Place::Missing`.
pub(crate) fn place_in(source: SourceView<'_>, starts: &LineStarts, offset: Offset) -> Point {  @2a207464c:crates/ryo/crates/core/src/domain/finish/service.rs:38
```

It reads only bytes and an offset, so its home is the lowest crate both callers import: this one (the tree's spans are
the offsets it places). One concept, `locate/`: `Locate::place_of(&mut self, PlaceBytes, Offset) -> Place` fills the
line starts on a file's first in-range call and places by binary search and a character count, as today; `next_file`
clears them
and keeps the allocation. `Option<(u32, u32)>` becomes `Place::{At { line, column }, Missing}` (no Option): the
finding's place lint defined (`ryo_lint::Place`, `Line`, `LineColumn`), which lives here so the concept has one
definition; lint and the SDK re-export it under the same names (lint imports `tree`). Core's `FileLine`, `ColumnNumber`,
`Point` are those three; `LineStarts` stays private. `LocateService<I>` is listed under FACTORIES, the one
implementation of `Locate`, made by `new(I)` (the kit): `Locate` places each finding row and resets per file, so the
service takes the kit and
enters `tree.locate.next_file` and `tree.locate.line_starts` (`TreePoint`, `locate/types.rs`). Execute
(`ScanEnv::Locate`) and project's cross-file run are each handed one, composed by the edges with their kit,
`LocateService::new(kit.clone())` (dataflow.md D14); the service derives `Clone` (its kit is `Clone`), because
`Locate` takes `&mut self`: execute's `open` clones the injected one into each worker's scratch and calls `next_file`
per file (build 139 made a fresh `FindingCoordinates` per file, check_session.rs:1432), and project keeps one clone per
file id across a batch, as build 139's `HashMap<usize, FindingCoordinates>` (batch.rs:849; decision 10). Lint
re-exports the place words as `ryo_lint::Place::At`,
`ryo_lint::Place::Missing`, `ryo_lint::Line` and `ryo_lint::LineColumn`. One outside crate, memchr (as core today), for
the line starts.

### 5t. Tastemaker

No bare primitive, `Option` or `Arc` is in a public line; no signature changed.

- KindSet and FieldSet hold fixed arrays of transparent MaskWord values with reciprocal u64 conversions.
- Rows V61 (`TreeRead`/`TreeWrite` as handed-in traits) and V84 (`FileTree`/`FileTreeWriter` inherent calls) of
  tm-entries.md section 5.15: resolved by the domain pattern (section 5g; the domain pattern): each trait the
  interface of its concept, implemented in its `service.rs`; the inherent calls in each value's `value.rs`.
- tm-entries.md: `domain-tree` names the concepts;
  the domain pattern has `locate/` and `TreeRead::ordinal_of`.

**Files.** The concept tree uses role names from PATTERN.md section 2, with each module file
beside each directory holding only `mod` lines:

```text
crates/domain/idiomatic-sh-ryo-tree/src/
├── lib.rs                        # mod tree_read; mod tree_text; mod tree_write; mod numbering; mod locate; #[cfg(test)] mod cases;
# │                                 root re-exports of the production API
├── cases.rs                      # the case harness (cfg(test)): Case, CaseName, Expect, Word, run, as the ten rows use them
├── tree_read.rs                  # pub mod interface; pub(crate) mod service; pub mod types; pub mod constants; pub mod file_tree; pub mod kinds_present; #[cfg(test)] mod service_test;
├── tree_read/                    # the `tree_read` concept or value
│   ├── interface.rs              # pub trait TreeRead: TreeText (19 reads), each read's doc comment and example on its declaration (about 370 lines)
│   ├── service.rs                # impl TreeRead for FileTree (19 reads; about 160 lines, no ignore)
│   ├── service_test.rs           # the tip's 10 case rows; the probe tests (starting_at, ending_at; child_rows)
│   ├── types.rs                  # AttachedRoot, ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase,
│   # │                             ElementForm, ElementOrigin, ElementSets, EmbeddedMapping, EmbeddedRoot, EmbeddedSource,
│   # │                             EmbeddedSpan, EmbeddedText, Expanded, ExpansionId, Extent, FieldCode, FieldSet, Flags,
│   # │                             Implied, KindBits, KindSet, NodeColumn, Presence, PropertyId, PropertyText, Rootedness,
│   # │                             SyntaxAcceptance, TokenText, TreeImpact
│   ├── constants.rs              # IMPLIED, KIND_LIMIT, NO_FIELD, TOKEN; pub(crate) PRESENCE_BITS, PENDING, UNSPECIFIED_CODE
│   ├── file_tree.rs              # pub mod value; #[cfg(test)] mod value_test;
│   ├── file_tree/                # the `file_tree` concept or value
│   │   ├── value.rs              # FileTree: Default, writer, structured_writer, kind_codes; its private columns and lazies (the
│   # │   │                         probes, attached children and roots), id_after, index; Send + Sync assertion (FileTree and
│   # │   │                         FileTreeWriter); the E0603 compile_fail doctest (the engine out of reach)
│   │   └── value_test.rs         # a_second_file_leaves_nothing_of_the_first
│   ├── kinds_present.rs          # pub mod value; #[cfg(test)] mod value_test;
│   └── kinds_present/            # the `kinds_present` concept or value
│       ├── value.rs              # KindsPresent: kinds, presence_of, intersects and clause collection
│       └── value_test.rs         # kinds_present_holds_each_written_kind_only
├── tree_text.rs                  # pub mod interface; pub(crate) mod service;
├── tree_text/                    # the `tree_text` concept or value
│   ├── interface.rs              # pub trait TreeText (6 reads: decoded_of, property_of, diagnostics, embedded_segments, acceptance_of,
│   # │                             syntax_error_count), each read's doc comment and example on its declaration (about 120 lines)
│   └── service.rs                # impl TreeText for FileTree; the private `text_of` and the diagnostics' clear, record, listed,
│   # │                             count (about 180 lines)
├── numbering.rs                  # pub(crate) mod interface; pub(crate) mod service;
├── numbering/                    # the `numbering` concept or value
│   ├── interface.rs              # pub(crate) trait Numbering: the writer's numbering helpers (in_set, structure_of, mapped, numbered,
│   # │                             listed, presence, placed) as one interface
│   └── service.rs                # NumberingService, impl Numbering (the tip's node_table/service.rs:112-276, about 170 lines)
├── locate.rs                     # pub mod interface; pub mod service; pub mod types; #[cfg(test)] mod service_test;
├── locate/                       # the `locate` concept or value
│   ├── interface.rs              # pub trait Locate { place_of, next_file }
│   ├── service.rs                # LocateService<I> (the kit; line starts, filled on the first in-range place of a file); impl Locate; its points
│   ├── service_test.rs           # the tip's finding_columns_count_characters_and_accept_an_eof_span
│   └── types.rs                  # Place, Line, LineColumn (moved from lint), PlaceBytes, TreePoint
├── tree_write.rs                 # pub mod interface; pub(crate) mod service; pub mod file_tree_writer; #[cfg(test)] mod service_test;
└── tree_write/                   # the `tree_write` concept or value
    ├── interface.rs              # pub trait TreeWrite (12 writes), each write's doc comment and example on its declaration (about 260 lines)
    ├── service.rs                # impl TreeWrite for FileTreeWriter<'_>, over `NumberingService` (about 340 lines, no ignore)
    ├── service_test.rs           # form_of answers as is_token did; the recorded walk; the unlocated node's NO_SPAN
    ├── file_tree_writer.rs       # pub mod value; #[cfg(test)] mod value_test;
    └── file_tree_writer/         # the `file_tree_writer` concept or value
        ├── value.rs              # FileTreeWriter: finished, classify_written_fields
        └── value_test.rs         # finished_answers_the_tree_it_wrote
```

No `inbound/`, `outbound/`, `application/` or `domain/` folder (`no-hex-folders`); no `errors.rs` (node_property_fmt
uses std::fmt::Error); no
file-length ignore (owner: "No, no exception"): the files are split by concept. Every file is under 400 lines, counted
from the tip's ranges: tree_read/interface.rs about 370, tree_read/service.rs about 160, tree_text/ about 120 and 180,
tree_write/interface.rs about 260, tree_write/service.rs about 340, numbering/service.rs about 170. Each trait method's
doc comment and example sits on its declaration in `interface.rs` (the tip's 413 + 240 doc lines leave the two service
files); the writer's numbering helpers (node_table/service.rs:112-276) are the crate-private concept `numbering/`, as
relations' `form/`.
Outside src: the crate's tests folder holds three allocation binaries, ordinary test targets with the default harness,
each with `dhat::Alloc` as `#[global_allocator]` (main's counter) and one `#[test]` under a testing
`dhat::Profiler`, so one profiler runs a process: `tests/allocations.rs` holds the writer growth comparison
`writer_growth_on_reused_columns`, and `tests/crossings.rs` holds
`tree_reads_cross_no_owned_cell`; `tests/points.rs` holds `tree_enters_every_point`.
The fixed-depth test runs alone in tests/constant_allocations.rs.
The crate's divan bench is
`benches/performance.rs` (moves.tsv).

### 5w. Enum variants listed

`ElementOrigin` lists the tip's four variants (2a207464c, relations `src/domain/elements/types.rs:11`): `File`,
`Implied`, `Embedded { host: Position }`, `Expansion { call_site: Position, expansion: ExpansionId }`.

Private service tests exercise FileTree, FileTreeWriter and LocateService directly (tests.tsv).
The dedicated constant_allocations test prices complete fixed-depth files at both sizes.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has three sections: USE CASES
(`TreeRead`, `TreeText`, `TreeWrite`, `Locate` with every type they reach, and the tree values the walks build:
`FileTree`, `FileTreeWriter`, `KindSet`), PORTS 0, FACTORIES 4 (`LocateService<I>`). `FileTree::default`, `writer` and
`structured_writer`, `FileTreeWriter::finished`, `kind_codes`, `ordinal_of` (a `TreeRead` read) and
`classify_written_fields` are public, each having callers outside the crate (5c). `ElementSets` is public, as at build
139 (decision 7).

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| the tree's 10 case rows | `@2a207464c:crates/ryo/crates/language/src/domain/node_table/service_test.rs:91` and siblings | **carried** into this crate's `service_test.rs`, over FileTree/FileTreeWriter. The high-kind case reads membership and enumeration; six storage words are checked inside kinds_present |
| the tree-index test | `@2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:132` | **restated** here over `child_rows`: the parent probe is an index of the tree; **new** beside it, `start_and_end_probes_answer_each_element_at_its_offset` over `starting_at`/`ending_at` |
| writer allocation growth | new | Use N=256 and 4N=1024 elements, a vocabulary of two kinds, one root of kind 0 with all remaining elements one-byte tokens of kind 1, field 0 throughout and no properties. Warm each implementation at 4N so all column and bucket capacities suffice. With dhat total_blocks deltas around the same write and seven ordinary reads, require at each size no more allocations than build 139 using the two keyed counts in tests/writer-reference.tsv. |
| a read hands out no owned column | none | **new**: `tree_reads_cross_no_owned_cell` in `tests/crossings.rs`, the seven ordinary reads in tests.tsv and warmed probe reads at N and 4N make 0 allocations, every answer a `Copy` value or a borrowed slice (profiling.md section 6.2) |
| an unlocated node keeps `NO_SPAN` | none (service.rs:352-361 has no example) | **new**: `an_unlocated_node_spans_no_span` |
| the doc examples of the public calls | `node_table/service.rs` at the tip (35 of its 37 public functions have one; `structured` and `enter_unlocated_node` have none) | **restated** as the methods' doc examples; a new one for each call that had none and each new read; the examples of the five calls private here go |
| `FileTree`, `FileTreeWriter` are Send + Sync | none | **MISSING**: a compile-time assertion (a `const` fn bound, no new crate) |
| `node_table`'s private engine cannot be reached | `compile_fail,E0603` at `node_table/types.rs:16` (tip) | **carried** on `FileTree` |
| `form_of` answers as `is_token` did | the `is_token` doc example (service.rs, above line 1513) | **restated**: two nodes then one token of the same kind answer `Node`, `Node`, `Token` |
| every point entered | none | **new**: `tree_enters_every_point`, `LocateService::new(PointLog::default())` over two fixture files |

Screen reads the existing kinds_present bitmap before pair checks (upgrades.md §1). Fastapi one-worker
pair-screen target 1,455,145,815 Ir and 350,349 File::pass calls; Python one-worker CPU and ten-worker wall
improve beyond noise, with identical findings and replay receipts.

## 7. Perf gains it carries

| Row | State, crates (tsv) | Measured (tsv) | What it needs of this listing | Where the draft keeps it |
|---|---|---|---|---|
| 33 | live; languages/python, domain/tree | first half django 1.826 -> 0.703, dagster 3.878 -> 1.560 | "the tree writer takes nodes in one pass (child ids by parent)" | `TreeWrite` (`enter_node`, `token`, `leave_node`), the tip's calls unchanged, implemented by `FileTreeWriter` |
| 22 (tree half) | live; store, operators, symbols, execute | set-ups 557,238 -> 24,973 (-5.645 CPU-s): the figure is row 22's whole change; the tree half has no figure of its own | "columns and indexes set up once per file version" | the start, end and parent probes live inside `FileTree`, built on the first ask once per file and shared across interested programs (`starting_at`, `ending_at`, `child_rows`, `attached_roots`; decision 11); the line probe stays with execute. The index is table's `ColumnIndex` |

**Past changes that would have landed inside this crate alone.** `3097109506` (the tree's layout, `Elements` to
`NodeTable`) and the tree half of `fd83be7ee0` (row 33); the walker half of `fd83be7ee0` is python's. A change to the
tree's indexes does not reopen the table contract variant C measured, which is why the owner split it.

## 8. Benchmarks that cover it

| Benchmark | What it calls today | After the draft |
|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` and `tm` | every file's tree, through the SDK (`idiomatic-sh-ryo-sdk`) | unchanged in what they measure; the gate of rows 22 and 33 |
| python `fillers` (`crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs`) | `NodeTable::default()`, `node_table::element_count` through the SDK's `ryo::languages` (bench.rs:13, :54, :57, :79) | `FileTree::default()`, `TreeRead::element_count` (re-exported by the language listing); its lock is benchmarks decision 5's |
| `benches/performance.rs` (divan) | none | one bench per method of `TreeRead`, `TreeWrite` and `Locate`, plus `tree/write` and `tree/read`, at N and 4N elements |

## 9. Checks

IMPORTS: table, measure
CROSSED: per cell; `Locate` per finding row with per-file initialization (`next_file`, the line-start fill)

Outside crates: memchr (`locate/`'s line starts, as core's today); dev: dhat =0.3.3 (the allocation tests, build 139's
counter; one `#[test]` a binary, so one profiler a process), divan =0.1.21 (the bench). The work order's `cargo tree`
line expects table, measure and memchr. Domain imports only domain; tree is third in the domain order, after table, so
it may import table (and measure, first in the order); relations, operators, the screen, execute and the language import
it. `check-graph.py` confirms the IMPORTS line. Crossing: the `TreeRead` reads per node (per cell), `TreeWrite` per
element parsed, `writer`/`finished` once per file, `FileTree::default` once per worker, `Locate::next_file` once per
file; always static (callers generic over `impl TreeRead`/`impl TreeWrite` or naming `FileTree`), never `dyn`.

- Layout words in signatures: none. `kind_codes` is the one raw column, typed `&[KindBits]`, inherent; its callers are
  the numbered walk, parse fixtures and file_version.rs:32. `field_codes`, `parent_ids`, `starts`, `ends` are
  private.
- No `Option`, no bare `bool`/`str`/`String`/integer in a signature or field (section 5f). Scalar payloads are
  private. Use the public conversions listed above NO LONGER PUBLIC in api.txt.
- One definition each: `check-types.py` finds every type of this listing defined here only.

**Measuring** (spec.md section 9; PATTERN.md section 9). `LocateService<I>::new(I)` takes the kit: `Locate` is
crossed per finding row, with per-file initialization (`next_file`, and the line-start fill on a file's first
in-range `place_of`), so the edges inject it (execute's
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
- `starting_at` / `ending_at`, `child_rows`, `attached_roots` and the probes they read: none: per-row
- the probes' build, once per file (lazily inside the first keyed read): none: per-row
- `KindSet` (an enclosing column's kinds): none: per-element
- `ElementSets` (one cache line per element, written by a structured writer): none: per-element
- `Locate::place_of` (`FindingCoordinates::at`): none: per-row; the line-start fill before it is the point
  `tree.locate.line_starts`

Swappable parts injected through `new`: the tree as a whole (a second `TreeRead`/`TreeWrite` backend, e.g. kinds present
only, for a screen) is already generic at every reader; `Locate` is injected as `LocateService<I>`.

## 10. Decisions for the owner

1. **The split.** Made by the owner ("just make the split now"): the tree is its own crate, `domain/tree`, third in the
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
6. **`ElementSets`.** `ElementSets` (each element's children's kinds and fields and its parent's
   kind, in one cache line, @2a207464c:crates/ryo/crates/language/src/domain/node_table/types.rs:99-122) is on the tip
   SDK's surface (`pub use ryo::languages::ElementSets`) but the language fit probe constructs it. A public SDK
   item is not dropped without the owner's word, and the screen's per-node tests can read it. Accepted (owner: "sure."):
   carried in `tree_read/types.rs` beside `KindSet`; moves.tsv row 16 carries it. Its visibility is decision 7.
7. **`ElementSets` public or private.** Made (structure): public, as at build 139, its fields typed (`child_kinds:
   KindSet`, `child_fields: FieldSet`, `parent_kind: KindBits`, `root: Rootedness { Child, Root }`). Example: carried
   private, `parent_kind` and `root` are written (service.rs:136-140) and never read, so `dead_code` fails S1 under
   `-D warnings`, and the lint stays on. What we get: the carry compiles in build 139's form, with named types.
   Both masks hold transparent MaskWord values and convert each word in place through u64::from and MaskWord::from.

8. **Where `Locate` lives.** Accepted (inbound/lint decision 5: `FindingCoordinates` to domain/tree): here, the lowest
   crate execute and project both import. The crate owns the tree and the place (line, column) of an offset its spans
   name; `Locate` reads only bytes and an offset.
9. **Writer allocation growth.** Made (reading of service.rs:55-92,207). Columns keep capacity on reset and grow
   when required. Test the workload in tests.tsv against build 139 at N and 4N. Parse allocation controls belong
   to outbound/language.
10. **How `Locate` is held per file.** Made (a reading of check_session.rs:1432 and batch.rs:849): `next_file` clears
    the line starts and keeps the room, its answers equal a fresh value per file. Execute keeps one per worker and calls
    `next_file` per file; project keeps one clone per file id across a batch (`E::Locate: Locate + Clone`, ledger L14).
11. **The start and end probes, the attached children and roots.** Made (a reading of file_version.rs:20-21, :71-93):
    each probe is table's `ColumnIndex` (ledger L34) held in a `std::sync::OnceLock` built on the first
    `starting_at`/`ending_at` (build 139's `RefCell<Option<Index>>`, its `Sync` form); its buffers are kept in the
    FileTree's `IndexSpare` (in a `std::sync::Mutex`, locked once per build) and taken back by `writer`; no
    thread-local. Only finished reads retain these indexes; discard provisional caches at every callback exit and
    mutation.
    `child_rows` and `attached_roots` keep their lists in `OnceLock`s the same way. mechanisms.md M50
    (RELOCATE), checked by G3.
12. **What `starting_at`/`ending_at` answer.** Made (structure): `impl Iterator<Item = Position> + '_`, as `child_rows`.
    Example: `ryo_table::row_lookup::service::get` answers `MatchedRows` of `RowNumber`, which no safe code hands out as `&[Position]`; the
    iterator reads the index's rows in place and maps each to its position, with no copy. Operators extend their list
    from it as build 139 extended from the slice (finish.rs:1065).
13. **Self-contained tests.** Accepted (D8). Tree owns its tests and doubles. Its manifest declares no features.

## 11. Not checked

- Main's tree (`Elements`, `language/src/domain/elements`, f4ae3bd802) was compared with the tip's `node_table` by
  name only: main has 36 `pub fn`, the tip 42; only `element_count` is shared. Main's are a per-element model of the old
  reader (`kind_at`, `parent_at`, `field_at`, `start_at`/`end_at`, sibling and child walks, `notes_of`,
  `take_semantics`, `kind_vocabulary`), deleted with it; their tree reads have `TreeRead` counterparts by meaning
  (`kind_of`, `parent_of`, `field_of`, `span_of`, `children_of`, `diagnostics`, `acceptance_of`), and the notes and
  vocabulary are the language's. mechanisms.md M43 moves the tip's layout, so the listing is rightly the tip's.
- Adapt kind_codes in finish/file_version.rs:32, walk/numbered.rs:151,256 and parse fixtures
frozen.rs:191,198,209, routes.rs:114,201 and walked.rs:48,52,119,123. Adapt tree is_token in walked.rs:52,
numbered.rs:310, HTML adapter_test.rs:95 and Markdown projection.rs:18,74 and walk_test.rs:82. Keep the executor
kind_codes(run) map and language-local Leaf helpers.
- The screen filter effect outside Python is unmeasured. Hold TypeScript and Rust to build 139 (§1.6).
