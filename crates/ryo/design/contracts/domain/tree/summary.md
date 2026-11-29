# tree: one page

**What it does.** Holds the syntax tree of one file: its nodes and tokens in order, with their kinds, fields, spans,
parents and children, and the one-pass writer a language's parser fills it with. Every other crate reads it. It also places an offset of the file as a line and a
column (`Locate`), the one locate code execute and project share. [changed: REVIEW 29 Nov: J3: `locate/` was missing from this page]

**Where that code is today.** The language crate's `node_table` (1,977 lines: a `NodeTable` with 42 free functions,
54 public items), its words split between the language and relations, and two probes the executor builds over the
tree's raw columns (`file_version.rs`). Split out of `table` on 28 Nov by the owner ("just make the split now").



**How it is measured.** It takes no measuring kit: it has no service of its own crossed per file, step, worker or request; its once-per-file work is called by services that hold the kit and place the point at the call. It is measured out of process by crate and by its bench. [new: PROFILING 29 Nov]

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// Concept tree_read/ (interface.rs). Reading a tree: per node, always static. 23 reads.
pub trait TreeRead {   // [changed: RECHECK-SHARED 29 Nov: D4: `pub trait TreeRead: TreeText`; the six text reads are `TreeText` (concept `tree_text/`)]
    fn kind_of(&self, at: Position) -> KindBits;   fn parent_of(&self, at: Position) -> Position;
    fn span_of(&self, at: Position) -> ByteSpan;   fn children_of(&self, at: Position) -> &[Position];
    fn form_of(&self, at: Position) -> ElementForm;                 // `Node` or `Token` (was `is_token -> bool`)
    fn decoded_of(&self, at: Position) -> TokenText<'_>;            // `Decoded(text)` or `AsWritten`
    fn property_of(&self, at: Position, p: PropertyId) -> PropertyText<'_>;  // `Recorded(text)` or `Unrecorded`
    fn starting_at(&self, at: Offset) -> &[Position];  fn ending_at(&self, at: Offset) -> &[Position];  // probes
    fn acceptance_of(&self) -> SyntaxAcceptance;  fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_;
    fn ordinal_of(&self, at: Position) -> ChildOrdinal;             // operators read NodeColumn::Ordinal through it
    ..
}
// Why this shape: operators (through PlanInputs::Tree), execute, the screen and the fillers ask exactly these; crossed
// per set, per element only where static dispatch inlines; the test fixture is the real tree; a second backend could read
// a warm run's kept bytes in place.
// Concept tree_write/ (interface.rs). Writing a tree: one pass, per element parsed. 12 writes.
pub trait TreeWrite {
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    fn leave_node(&mut self, end: Offset);  fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);  ..
}
// Why this shape: the nine walks call it once per element, statically; a test hands a recorder (tree_write/fixtures.rs);
// a second backend could keep only the kinds present, for a screen.
// The values (value.rs), each implementing its concept's interface in that concept's service.rs. Send + Sync.
impl FileTree {                                                      // tree_read/file_tree/value.rs
    pub fn default() -> FileTree;                                    // once per worker
    pub fn writer(&mut self, kinds: Count) -> FileTreeWriter<'_>;    // once per file
    pub fn kind_codes(&self) -> &[KindBits];                         // the kind column, for the language's walk
}
impl FileTreeWriter<'_> {                                            // tree_write/file_tree_writer/value.rs
    pub fn finished(&mut self) -> &FileTree;
    pub fn classify_written_fields(&mut self, field: impl Fn(&FileTree, Position) -> FieldCode);  // go's walk
}
impl TreeRead for FileTree { .. }   impl TreeWrite for FileTreeWriter<'_> { .. }   // the two service.rs
// tree_read/types.rs (with 22 more words) and constants.rs (IMPLIED, KIND_LIMIT, NO_FIELD, TOKEN)
pub enum ElementForm { Node, Token }
pub enum TokenText<'a> { Decoded(NameText<'a>), AsWritten }
pub enum PropertyText<'a> { Recorded(NameText<'a>), Unrecorded }
pub enum NodeColumn { Id, Kind, Parent, Field, Ordinal, Start, End, Span, File, Text }  // the catalog's tree columns
// Concept locate/ (interface.rs). Placing an offset: per row, static. Execute and project each hold one.
pub trait Locate {
    fn place_of(&mut self, bytes: PlaceBytes<'_>, at: Offset) -> Place;   // line starts filled on a file's first call
    fn next_file(&mut self);                                              // clears them, keeps the allocation
}
pub enum Place { At { line: Line, column: LineColumn }, Missing }        // Missing: past the bytes (was `None`)
```

### PORTS

```rust
// none: the tree uses no other crate's contract and implements none (NodeColumn is a word, above)
```

### FACTORIES (not a contract)

```rust
pub struct LocateService;   // impl Locate, impl Default: the one implementation of Locate   // [changed: RECHECK-SHARED 29 Nov: N49: `LocateService<I>`, made by `new(I)` (the kit), in place of `Default`]
```

Private now: 1 item, `ElementSets` (decision 6), listed with its reason under NO LONGER PUBLIC in api.txt.
[changed: REVIEW 29 Nov: A3, A5, A6: NodeColumn a word; LocateService under FACTORIES; `kind_codes`, `ordinal_of`,
`classify_written_fields` public again: each has callers outside the crate (was "3 items private")]

`Position`, `Offset`, `ByteSpan`, `Count` and `NameText` are the `table` crate's cell words; everything else above is
defined here once and re-exported flat at the root, so callers still write `ryo_tree::TreeRead`, `ryo_tree::FileTree`.

## The contract: what it promises

1. **One pass.** A language writes its tree in one walk, nodes and tokens in order; child ids are placed by parent.
2. **Nothing is optional.** Every read answers a named case (`TokenText`, `PropertyText`, `ElementForm`), never an
   `Option` or a `bool`.
3. **No layout leaks.** No raw column crosses except `kind_codes`, typed `&[KindBits]`, for the language's walk.
4. **Reused, not reallocated.** A `FileTree` is cleared between files; a steady file loop allocates nothing past the
   parser's own.
5. **Probes built once.** The start and end probes are built inside the tree once per file version and read by every
   rule.
6. **One place for an offset.** A line counts from one and a column is a character of the line, CRLF and multibyte
   counted; an offset past the bytes is `Place::Missing`, never a guess.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `tree` may depend on exactly 1 of our crates (`table`) and one outside crate (`memchr`); any other import fails to build. `FileTree: Send + Sync` is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | The `domain` spec (`idiomatic.arch/domain@0.1.0`, placed by `domain-tree`): each concept has `interface.rs` (one trait, named for its directory, no default bodies) and `service.rs` (impls only); values at `{value}/value.rs`; no `inbound`/`outbound`/`domain` folder (`no-hex-folders`); `lib.rs` only `mod` and `pub use` (`root-declares`); depends on domain crates only (`domain-dependencies`); no I/O (`io-at-boundary`); and the workspace rule `static-domain-interfaces`: no `dyn TreeRead` or `dyn TreeWrite` anywhere. | pre-commit and CI |
| Contract tests in the crate | The tree's 11 case rows and its index test, carried from the tip; the allocation test restated from main (a second file allocates nothing, alone in its process); `form_of` answers as `is_token` did; a `compile_fail` that the engine is out of reach; locate's finding columns; one test per value. | every test run |
| The gate against build 139 | Same findings on all twelve workloads; the one-pass writer's first half holds (django 0.703, dagster 1.560, row 33); no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Is the tree its own crate? Made 28 Nov (owner: make it now): **yes, `domain/tree`, second in the domain order.**
2. Where does the concrete tree live? Made 28 Nov (owner: make it now): **here (`FileTree`, `FileTreeWriter`,
   `KindSet`), not in the store**: one layout, no pool; the language no longer imports the store.
3. Made 28 Nov (owner: make it now): **`TreeRead` and `TreeWrite` stay traits, with `FileTree`/`FileTreeWriter` their one production implementation**: operators and the screen stay generic, their tests hand a small tree, every call static.
4. The tree words relations held. Made 28 Nov (owner: make it now): **eleven of them, `ChildOrdinal` and `NodeColumn` are here;
   `Half` (half a cell word) goes to `table`.**
5. `is_token -> bool`, `kind_codes -> &[u16]`, `KIND_LIMIT: usize`, and two calls with no line. Made 28 Nov (owner:
   make it now): **`form_of -> ElementForm`, `&[KindBits]`, `Count`; `acceptance_of` and `enter_implied_node` added.**
6. `ElementSets`, a one-cache-line summary of an element's neighbours, is on the old SDK surface with no user. **Carry it
   here beside `KindSet`, private.**
   Accepted 29 Nov (owner: sure.): carried, private to the tree.

## Callers to update

Applied 28 Nov (domain reconcile): none needed: no tree name changed; the 21 `is_token` call sites still match `form_of` at the build.
REVIEW 29 Nov: none needed either: `ordinal_of` keeps its name as a `TreeRead` method (a caller holding `FileTree` imports `TreeRead`).

**Full detail for a builder:** `sheet.md` and `api.txt` (277 lines). You don't need them to decide.
