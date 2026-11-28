# tree: one page

**What it does.** Holds the syntax tree of one file: its nodes and tokens in order, with their kinds, fields, spans,
parents and children, and the one-pass writer a language's parser fills it with. Every other crate reads it.

**Where that code is today.** The language crate's `node_table` (1,977 lines: a `NodeTable` with 42 free functions,
54 public items), its words split between the language and relations, and two probes the executor builds over the
tree's raw columns (`file_version.rs`). Split out of `table` on 28 Nov by the owner ("just make the split now").

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// Reading a tree: per node, always static (callers are generic or name `FileTree`). 22 reads.
pub trait TreeRead {
    fn kind_of(&self, at: Position) -> KindBits;   fn parent_of(&self, at: Position) -> Position;
    fn span_of(&self, at: Position) -> ByteSpan;   fn children_of(&self, at: Position) -> &[Position];
    fn form_of(&self, at: Position) -> ElementForm;                 // `Node` or `Token` (was `is_token -> bool`)
    fn decoded_of(&self, at: Position) -> TokenText<'_>;            // `Decoded(text)` or `AsWritten`
    fn property_of(&self, at: Position, p: PropertyId) -> PropertyText<'_>;  // `Recorded(text)` or `Unrecorded`
    fn starting_at(&self, at: Offset) -> &[Position];  fn ending_at(&self, at: Offset) -> &[Position];  // probes
    fn acceptance_of(&self) -> SyntaxAcceptance;  fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_;
    ..
}
// Writing a tree: one pass, per element parsed. 12 writes.
pub trait TreeWrite {
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    fn leave_node(&mut self, end: Offset);  fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);  ..
}
// The one tree. A worker keeps one and reuses it for every file; Send + Sync.
impl FileTree {
    pub fn default() -> FileTree;                                    // once per worker
    pub fn writer(&mut self, kinds: Count) -> FileTreeWriter<'_>;    // once per file
}
impl FileTreeWriter<'_> { pub fn finished(&mut self) -> &FileTree; } // once per file
impl TreeRead for FileTree { .. }   impl TreeWrite for FileTreeWriter<'_> { .. }
pub enum ElementForm { Node, Token }
pub enum TokenText<'a> { Decoded(NameText<'a>), AsWritten }
pub enum PropertyText<'a> { Recorded(NameText<'a>), Unrecorded }
```

`Position`, `Offset`, `ByteSpan`, `Count` and `NameText` are the `table` crate's cell words; everything else above is
defined here once.

## The contract: what it promises

1. **One pass.** A language writes its tree in one walk, nodes and tokens in order; child ids are placed by parent.
2. **Nothing is optional.** Every read answers a named case (`TokenText`, `PropertyText`, `ElementForm`), never an
   `Option` or a `bool`.
3. **No layout leaks.** No raw column crosses except `kind_codes`, typed `&[KindBits]`, for its one caller.
4. **Reused, not reallocated.** A `FileTree` is cleared between files; a steady file loop allocates nothing past the
   parser's own.
5. **Probes built once.** The start and end probes are built inside the tree once per file version and read by every
   rule.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `tree` may depend on exactly 1 crate (`table`); any other import fails to build. `FileTree: Send + Sync` is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-tree` and `nu-hex-tree` (inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | The tree's 11 case rows and its index test, carried from the tip; the allocation test restated from main (a second file allocates nothing); `form_of` answers as `is_token` did; a `compile_fail` that the engine is out of reach. | every test run |
| The gate against build 139 | Same findings on all twelve workloads; the one-pass writer's first half holds (django 0.703, dagster 1.560, row 33); no speed, memory or start-up figure more than 0.5% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Is the tree its own crate? Made 28 Nov (owner: make it now): **yes, `domain/tree`, second in the domain order.**
2. Where does the concrete tree live? Made 28 Nov (owner: make it now): **here (`FileTree`, `FileTreeWriter`,
   `KindSet`), not in the store**: one layout, no pool; the language no longer imports the store.
3. Keep `TreeRead`/`TreeWrite` as traits with one production implementor? Made 28 Nov (owner: make it now): **yes**:
   operators and the screen stay generic and their tests hand a small tree.
4. The tree words relations held. Made 28 Nov (owner: make it now): **eleven of them, `ChildOrdinal` and `NodeColumn` are here;
   `Half` (half a cell word) goes to `table`.**
5. `is_token -> bool`, `kind_codes -> &[u16]`, `KIND_LIMIT: usize`, and two calls with no line. Made 28 Nov (owner:
   make it now): **`form_of -> ElementForm`, `&[KindBits]`, `Count`; `acceptance_of` and `enter_implied_node` added.**

## Callers to update

Applied 28 Nov (the split): table and store listings lose their tree lines; relations names `ryo_tree::ChildOrdinal`
and imports `tree`; the language's signatures and re-exports, the languages' fixtures, operators' `PlanInputs::Tree`,
the screen's `ScreenFilePort::Tree` and execute's private `FileTree` name `ryo_tree`; the language and execute no
longer import `store`, the store no longer imports `relations`. At the build: the 21 files calling `is_token` match
`form_of`.

**Full detail for a builder:** `sheet.md` and `api.txt` (181 lines). You don't need them to decide.
