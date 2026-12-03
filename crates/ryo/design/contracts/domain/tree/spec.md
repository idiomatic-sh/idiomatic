# tree: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.6 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.5 | the crate's build | open |

## 1. Purpose

`ryo_tree` owns one file's syntax tree: its nodes and tokens in pre-order with their kinds, fields, spans, parents and
children, what a parser records on them (properties, decoded texts, diagnostics, embedded segments), the one-pass writer
a language's walk fills it with, and `Locate`, which turns a byte offset into a line and a character column. Every crate
above it reads the tree. It is its own crate so that a change to the tree's layout or indexes never reopens the table
contract, which was measured on its own.

## 2. Scope

| In | Out |
|---|---|
| the tree value `FileTree` and its reads (`TreeRead`, `TreeText`) | what a table is and the cell words (`Position`, `Offset`, `ByteSpan`, `Count`, `NameText`): domain/table |
| the one-pass writer `FileTreeWriter` (`TreeWrite`) | how a language parses and walks its syntax: outbound/language and the language crates |
| the tree's words (kinds, fields, properties, diagnostics, embedded segments, `NodeColumn`, `ChildOrdinal`) | what a relation means and the catalog: domain/relations |
| start and end probes, built once per file version | the probe by line: execute's file version (it needs execute's line starts) |
| placing an offset as line and column (`Locate`) | the finding rows that use the place: inbound/lint, application/execute, application/project |
| | measuring tools: outbound/profile (the crate only takes the `Instruments` kit) |

## 3. Definitions

| Term | Meaning |
|---|---|
| element | a node or a token of the tree, numbered by `Position` |
| pre-order | nodes take the first ids in the order they open, then tokens in source order |
| one pass | the walk writes each element once, in order; child ids are placed by parent as they are written |
| probe | an index from an offset to the elements that start (or end) there, built once per file version |
| implied node | a node the grammar implies with no text of its own (`enter_implied_node`) |
| embedded segment | a region of the file parsed as another tree inside its host node (`embed`) |
| `KindSet` | four words of bits naming a set of kinds, used to number a structured column |
| `Instruments` | the measuring kit from domain/measure, handed to a service through `new`; `InstrumentsOff` does nothing |
| point | a named place a service reports to the kit (`tree.locate.next_file`) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| gate | the final measurement of the whole build against build 139 (gate-outcome.md, gate-nocopy.md) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, measure | memchr =2.8.3 (line starts); dev: divan =0.1.21, measure with `fixtures` | relations, operators, the screen, execute, project, lint, the language crates, the SDK | cell (`TreeRead`, `TreeWrite`); file (`Locate`) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The texts and file-level facts a parser recorded on the tree. `TreeRead`'s supertrait, so a caller bounded by
/// `TreeRead` keeps every read; split out so no file passes the 400-line budget.
pub trait TreeText {
    /// The decoded text of a token: `Decoded` when the parser gave one, `AsWritten` when the source bytes are the text.
    fn decoded_of(&self, at: Position) -> TokenText<'_>;
    /// A recorded property of a node: `Recorded` with its text, `Unrecorded` when the node has none.
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_>;
    /// Every diagnostic the parser recorded, in order; read by the language's syntax error rows.
    fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_;
    /// Every embedded segment (a region parsed as a tree inside its host node), in order.
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_;
    /// Whether the parser accepted the file; execute reads it for every file.
    fn acceptance_of(&self) -> SyntaxAcceptance;
    /// How many syntax errors the parser recorded.
    fn syntax_error_count(&self) -> Count;
}

/// Reading one file's tree, per element and always static. Operators (through `PlanInputs::Tree`), the screen,
/// execute and a language's fillers read the tree only through this.
pub trait TreeRead: TreeText {
    /// The element's kind.
    fn kind_of(&self, at: Position) -> KindBits;
    /// The element's parent.
    fn parent_of(&self, at: Position) -> Position;
    /// The element's byte span in the file.
    fn span_of(&self, at: Position) -> ByteSpan;
    /// The field the element fills in its parent, or `NO_FIELD`.
    fn field_of(&self, at: Position) -> FieldCode;
    /// The element's place among its parent's children; operators read `NodeColumn::Ordinal` through it.
    fn ordinal_of(&self, at: Position) -> ChildOrdinal;
    /// Node or token, in place of a bool.
    fn form_of(&self, at: Position) -> ElementForm;
    /// Whether the element is a node the grammar implies with no text.
    fn implied_of(&self, at: Position) -> Implied;
    /// The last position inside the element's subtree.
    fn subtree_end_of(&self, at: Position) -> Position;
    /// The element's children, nodes and tokens merged in source order.
    fn children_of(&self, at: Position) -> &[Position];
    /// Every element of one kind, in pre-order.
    fn ids_of_kind(&self, kind: KindBits) -> &[Position];
    /// Every element filling one field, in pre-order.
    fn ids_of_field(&self, field: FieldCode) -> &[Position];
    /// The elements that start at an offset, from the start probe built once per file version.
    fn starting_at(&self, at: Offset) -> &[Position];
    /// The elements that end at an offset, from the end probe built once per file version.
    fn ending_at(&self, at: Offset) -> &[Position];
    /// The set of kinds the tree holds; a screen skips a file whose kinds a rule cannot match.
    fn kinds_present(&self) -> &KindsPresent;
    /// How many nodes the tree holds.
    fn node_count(&self) -> Count;
    /// How many elements (nodes and tokens) the tree holds.
    fn element_count(&self) -> Count;
    /// The last position of the file's own tree, before any embedded segment.
    fn own_end(&self) -> Position;
}

/// Writing one file's tree in one pass, per element parsed. A language's walk is generic over its writer, so a test
/// hands a recorder and production hands `FileTreeWriter`.
pub trait TreeWrite {
    /// Opens a node at a byte offset; its id is the next node id in pre-order.
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    /// Opens a node the grammar implies, with no text of its own.
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);
    /// Opens a node whose start is not yet known; its span comes from its children.
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode);
    /// Closes the open node at a byte offset.
    fn leave_node(&mut self, end: Offset);
    /// Writes a token whose text is its source bytes.
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    /// Writes a token with the decoded text the parser's library gave it (an escaped string).
    fn decoded_token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset, text: NameText<'_>);
    /// Records a property on the open node.
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>);
    /// Records a property formatted in place, with no intermediate string.
    fn node_property_fmt(&mut self, property: PropertyId, text: std::fmt::Arguments<'_>) -> std::fmt::Result;
    /// Records a diagnostic over a byte span.
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>);
    /// Records a diagnostic with its phase, impact and code.
    fn diagnose_with_metadata(&mut self, start: Offset, end: Offset, message: NameText<'_>, metadata: DiagnosticMetadata);
    /// Records whether the parser accepted the file.
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance);
    /// Starts an embedded segment under a host node; answers its root.
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot;
}

/// Placing a byte offset as a line and a character column. Execute and project each hold one; the line starts
/// are filled on a file's first call and kept until `next_file`. `LocateService` is `Clone`, so each worker keeps
/// its own copy of the one injected service.
pub trait Locate {
    /// The line and character column of an offset in the file's bytes, or `Missing` past the end.
    fn place_of(&mut self, bytes: PlaceBytes<'_>, at: Offset) -> Place;
    /// Clears the line starts for the next file and keeps the allocation.
    fn next_file(&mut self);
}

impl FileTree {
    /// An empty tree, made once per worker and reused for every file.
    pub fn default() -> FileTree;
    /// Clears the tree and opens its writer for one file, sized for `kinds` kinds.
    pub fn writer(&mut self, kinds: Count) -> FileTreeWriter<'_>;
    /// As `writer`, numbering a structured column per enclosing kind set.
    pub fn structured_writer(&mut self, kinds: Count, sets: &[KindSet]) -> FileTreeWriter<'_>;
    /// The kind column as typed words; the one raw column, for a language's walk.
    pub fn kind_codes(&self) -> &[KindBits];
}

impl FileTreeWriter<'_> {
    /// Ends the pass and lends the finished tree.
    pub fn finished(&mut self) -> &FileTree;
    /// Sets each written element's field from a classifier that reads the tree written so far.
    pub fn classify_written_fields(&mut self, field: impl Fn(&FileTree, Position) -> FieldCode);
}
```

### 5.2 Ports (what the crate needs or implements)

None. The tree uses no other crate's contract and implements none.

### 5.3 Factories (how an edge builds it)

```rust
impl<I: Instruments> LocateService<I> {
    /// Builds the one implementation of `Locate` from the measuring kit (`InstrumentsOff` in default builds), which it
    /// enters at `tree.locate.next_file` and `tree.locate.line_starts`. Composed by the edges for execute and project.
    pub fn new(instruments: I) -> Self;
}
```

`FileTree` and `FileTreeWriter` are values made by `FileTree::default` and `writer`; they need no factory.

### 5.4 Key types

```rust
/// Whether an element is a node or a token, in place of `is_token -> bool`.
pub enum ElementForm {
    /// A node of the grammar.
    Node,
    /// Written text of the source.
    Token,
}

/// A token's text.
pub enum TokenText<'a> {
    /// The text the parser's library decoded (an escaped string).
    Decoded(NameText<'a>),
    /// The token's text is its source bytes at `span_of`.
    AsWritten,
}

/// A node's property.
pub enum PropertyText<'a> {
    /// The recorded text.
    Recorded(NameText<'a>),
    /// The node has no such property.
    Unrecorded,
}

/// Whether the parser accepted the file.
pub enum SyntaxAcceptance {
    /// Parsed with no fatal error.
    Accepted,
    /// The parser refused the file.
    Rejected,
    /// The parser did not say.
    Undetermined,
}

/// The catalog's ten tree columns; operators and relations name them from here.
pub enum NodeColumn { Id, Kind, Parent, Field, Ordinal, Start, End, Span, File, Text }

/// Where an offset falls in a file.
pub enum Place {
    /// Inside the bytes: a line from one and a character column.
    At { line: Line, column: LineColumn },
    /// Past the end of the bytes.
    Missing,
}

/// The crate's measuring points, mapped into `PointName` (`tree.locate.next_file`, `tree.locate.line_starts`).
pub enum TreePoint {
    /// Once per file, around `next_file`.
    NextFile,
    /// Once per file, the line-start fill on the first `place_of`.
    LineStarts,
}

/// An element's kind, the language's numbering. `#[repr(transparent)]` so the kind column is handed out as is.
pub struct KindBits(pub u16);
/// The field an element fills in its parent.
pub struct FieldCode(pub u16);
/// A property a parser records on a node.
pub struct PropertyId(pub u16);
/// An element's place among its parent's children.
pub struct ChildOrdinal(pub u32);
/// A set of kinds as four words of bits.
pub struct KindSet(pub [u64; 4]);
/// A line number, from one.
pub struct Line(pub u32);
/// A character column, from one; CRLF and multibyte counted.
pub struct LineColumn(pub u32);
/// A file's bytes, lent to `place_of`.
pub struct PlaceBytes<'a>(pub &'a [u8]);

/// One recorded diagnostic, read by `diagnostics`.
pub struct Diagnostic<'a> {
    /// Where the span starts.
    pub start: Offset,
    /// Where the span ends.
    pub end: Offset,
    /// The parser's message.
    pub message: NameText<'a>,
    /// Phase, impact and code.
    pub metadata: DiagnosticMetadata,
}

/// One embedded segment: its host node, its root and its last position.
pub struct EmbeddedSpan {
    /// The node that holds the segment.
    pub host: Position,
    /// The segment's root element.
    pub root: Position,
    /// The segment's last element.
    pub end: Position,
}

/// The largest kind number a language may use (1024).
pub const KIND_LIMIT: Count;
/// The field of an element that fills none.
pub const NO_FIELD: FieldCode;
```

The full listing, with `ElementOrigin`, `EmbeddedMapping`, `EmbeddedSource`, `EmbeddedText`, `Expanded`, `ExpansionId`,
`Extent`, `Flags`, `TOKEN`, `IMPLIED`, `DiagnosticCode`, `DiagnosticMetadata`, `DiagnosticPhase`, `TreeImpact`,
`KindsPresent` and the root re-exports, is `api.txt`. `ElementSets` (one cache line of an element's neighbours) is
carried private.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-TREE-01 | A language MUST write its tree in one walk, nodes and tokens in order, with child ids placed by parent. | tests `nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order`, `a_node_subtree_ends_after_its_last_descendant_node`, `children_merge_nodes_and_tokens_in_source_order` |
| REQ-TREE-02 | Every read MUST answer a named case (`TokenText`, `PropertyText`, `ElementForm`), never an `Option` or a `bool`. | tests `the_readers_answer_ordinal_kind_ids_property_acceptance_and_errors`, `form_of_answers_as_is_token_did`; `checks/check-plain.py` |
| REQ-TREE-03 | No raw column MUST cross the interface except `kind_codes`, typed `&[KindBits]`; the tree's private engine MUST NOT be reachable. | doctest `NodeTable compile_fail,E0603`; listing check |
| REQ-TREE-04 | A `FileTree` MUST be cleared, not reallocated, between files: a second file written into the same tree allocates nothing past the parser's own. | tests `allocation::language::reading_allocates_as_the_parser_library_does`, `a_second_file_leaves_nothing_of_the_first` |
| REQ-TREE-05 | The start and end probes MUST be built inside the tree once per file version and read by every rule. | test `parent_probe_includes_each_attached_root_and_concrete_child` |
| REQ-TREE-06 | A line MUST count from one and a column MUST be a character of the line, CRLF and multibyte counted; an offset past the bytes MUST answer `Place::Missing`. | test `finding_columns_count_characters_and_accept_an_eof_span` |

## 7. Behaviour

```gherkin
Feature: Writing and reading a tree

  Scenario: Nodes take the first ids, tokens follow in source order
    Given an empty FileTree
    When a walk enters a node, writes two tokens, enters a child node and leaves both
    Then the two nodes hold the first two positions in the order they opened
    And the tokens hold the next positions in source order

  Scenario: A token's decoded text
    Given a token written with decoded_token
    When decoded_of reads it
    Then it answers Decoded with the parser's text

  Scenario: A token with no decoded text
    Given a token written with token
    When decoded_of reads it
    Then it answers AsWritten and the text is the source bytes at span_of

  Scenario: A property the node does not have
    Given a node with no recorded property
    When property_of reads that property
    Then it answers Unrecorded

  Scenario: Form instead of a bool
    Given two nodes and then one token of the same kind
    When form_of reads each
    Then it answers Node, Node, Token

  Scenario: A reused tree allocates nothing for the next file
    Given a FileTree that has held one file
    When a second file is written into it at N and at 4N elements
    Then the second file makes no allocation

  Scenario: Reads hand out no owned cell
    Given a written tree of N and of 4N elements
    When every element is read in pre-order through TreeRead
    Then no allocation is made and every answer is a Copy value or a borrowed slice

  Scenario: Probes built once per file version
    Given a written tree with an embedded segment
    When starting_at and ending_at are read many times
    Then each probe is built once and the parent probe includes each attached root and concrete child

Feature: Locating an offset

  Scenario: A place inside the bytes
    Given bytes with CRLF line ends and multibyte characters
    When place_of is called with an offset on the third line
    Then it answers At with line 3 and the character column of that offset

  Scenario: The end of the file
    Given bytes of a file
    When place_of is called with the offset just past the last byte
    Then it answers At with the last line and the column after its last character

  Scenario: Past the end
    Given bytes of a file
    When place_of is called with an offset beyond the end
    Then it answers Missing

  Scenario: The next file keeps the allocation
    Given a LocateService that placed offsets in one file
    When next_file is called
    Then the line starts are cleared and the allocation is kept

  Scenario: Every point is entered
    Given a LocateService built with RecordingInstruments
    When two fixture files are placed
    Then tree.locate.next_file and tree.locate.line_starts are each entered and left in balance
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 33: the writer takes nodes in one pass, child ids by parent (first half django 1.826 -> 0.703, dagster 3.878 -> 1.560) | `tree_write/service.rs`, `numbering/service.rs` | `TreeWrite` (`enter_node`, `token`, `leave_node`) unchanged, implemented by `FileTreeWriter` |
| row 22, tree half: start and end probes set up once per file version (set-ups 557,238 -> 24,973, -5.645 CPU-s) | `tree_read/file_tree/value.rs`, `tree_read/service.rs` | `starting_at`, `ending_at` read the probes built inside `FileTree`; the column-index half is the store's |

| Mechanism it must not change | Why |
|---|---|
| M43: the node table's layout | build 139's layout moves unchanged; the listing is the tip's |
| the one-pass writer | it carries row 33 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_tree` and the program total (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less, or `below floor` |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| total CPU, one worker | dagster 18.167 CPU-s (NF 0.75%), fastapi 1.990 (1.67%), Django 8.195 (1.30%), pandas 10.260 (1.85%) | `median(new) <= median(b139) x (1 + NF)` |
| peak memory, one worker (G2) | fastapi 240.0 MiB, dagster 419.3, Django 386.1, pandas 361.3 (NF 0.00%) | at build 139 or better beyond noise |
| findings | the 12 workloads of `short-check.sh` | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LocateService::new` | `I: ryo_measure::Instruments` (generic, never `dyn`) | the edges, for execute (`ScanEnv::Locate`) and project's cross-file run |
| `FileTree::default` (value) | nothing | a language's walk, execute, project, once per worker |
| `FileTree::writer`, `structured_writer` (value) | the element count, the kind sets | a language's walk, once per file |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a scheduler, a clock, a measuring tool, a global or static, another crate's service | the kit through `LocateService::new`; nothing else is needed |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code | `fixtures` stays a test-only feature: the recording `TreeWrite`, no behaviour |
| `is_token -> bool` | `form_of -> ElementForm` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `tree.locate.next_file` (`TreePoint::NextFile`) | `locate/service.rs`, around `next_file`, once per file | no (`RowsIn(0)`, `RowsOut(0)`) |
| `tree.locate.line_starts` (`TreePoint::LineStarts`) | `locate/service.rs`, the line-start fill on a file's first `place_of` | no |

Places with deliberately no point (measured out of process by crate): every `TreeRead` and `TreeText` read on
`FileTree` (per element); every `TreeWrite` call on `FileTreeWriter` (per element); `starting_at`, `ending_at` and the
probes' build (per row); `KindSet` and `ElementSets` (per element); `Locate::place_of` after the fill (per row). The
calls made once per file or worker (`default`, `writer`, `finished`, `classify_written_fields`) are measured at the
calling service's point.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Is the tree its own crate? | yes: `domain/tree`, second in the domain order | Made | a change to the tree's indexes never reopens the measured table contract |
| 2 | Where does the concrete tree live? | here (`FileTree`, `FileTreeWriter`, `KindSet`), not in the store | Made | one layout, no pool; the language needs no outbound crate for its tree |
| 3 | Traits or concrete types? | `TreeRead` and `TreeWrite` stay traits; `FileTree`/`FileTreeWriter` are their one production implementation | Made | operators and the screen stay generic, their tests hand a small tree, every call static |
| 4 | Where do the tree words relations held go? | the eleven words, `ChildOrdinal` and `NodeColumn` are here; `Half` is the table's | Made | each word has one home, below every crate that names it |
| 5 | Bool, bare integer, missing calls | `form_of -> ElementForm`, `kind_codes -> &[KindBits]`, `KIND_LIMIT: Count`; `acceptance_of` and `enter_implied_node` added | Made | no `bool`, no bare integer, no call left without a line |
| 6 | `ElementSets`, on the old SDK surface with no user | carried here beside `KindSet`, private | Accepted | a public SDK item is not dropped without the owner's word |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Send + Sync of `FileTree` and `FileTreeWriter` (`FileTree: Send + Sync`) | builder (bead ryo-fmx3.1.13.23.5.5) | held by a compile-time assertion the build adds (test `file_tree_and_writer_are_send_and_sync`) |
| main's `Elements` compared by name only | none | main's 36 functions were a per-element model of the old reader; the listing is the tip's (mechanisms.md M43) |
| the 21 `is_token` and 7 `kind_codes` call sites | builder | counted, not read; each becomes `form_of(..) == ElementForm::Token` or a `KindBits` column |
