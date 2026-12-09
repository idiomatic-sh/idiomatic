# tree: Technical Requirements

## Tree crate directory structure

```text
idiomatic-sh-ryo-tree/
├── Cargo.toml
├── LICENSE
├── README.md
├── benches/
│   ├── archive/
│   │   └── sources/
│   │       ├── Cargo.toml.in
│   │       ├── compare_python.rs.in
│   │       ├── growth_reference.rs.in
│   │       └── operations.rs.in
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/
│       ├── locate.rs
│       ├── numbering.rs
│       ├── tree_read.rs
│       ├── tree_text.rs
│       └── tree_write.rs
├── src/
│   ├── cases.rs
│   ├── lib.rs
│   ├── locate.rs
│   ├── numbering.rs
│   ├── tree_read.rs
│   ├── tree_text.rs
│   ├── tree_write.rs
│   ├── locate/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── numbering/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── tree_read/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── schema_test.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   ├── types_test.rs
│   │   └── types/
│   │       └── conversions.rs
│   ├── tree_text/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   └── tree_write/
│       ├── constants.rs
│       ├── interface.rs
│       ├── schema.rs
│       ├── schema_test.rs
│       ├── service.rs
│       ├── service_test.rs
│       ├── types.rs
│       └── types_test.rs
└── tests/
    ├── allocations.rs
    ├── contracts.rs
    ├── fixtures/
    │   └── tree_write/
    │       ├── dagster/
    │       │   ├── case.toml
    │       │   └── tree.bin
    │       ├── django/
    │       │   ├── case.toml
    │       │   └── tree.bin
    │       ├── ruff/
    │       │   ├── case.toml
    │       │   └── tree.bin
    │       ├── vscode/
    │       │   ├── case.toml
    │       │   └── tree.bin
    │       └── writer-reference/
    │           ├── case.toml
    │           └── writer-reference.toml
    ├── suites/
    │   ├── allocations.rs
    │   ├── contracts.rs
    │   ├── locate/
    │   │   └── contract.rs
    │   ├── tree_read/
    │   │   ├── allocations.rs
    │   │   └── contract.rs
    │   ├── tree_text/
    │   │   └── contract.rs
    │   └── tree_write/
    │       ├── allocations.rs
    │       └── contract.rs
    └── support/
        ├── instruments/
        │   └── recorder.rs
        ├── tree_read/
        │   └── builder.rs
        └── tree_write/
            └── builder.rs
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `tree_read` | FileTree columns, lazy indexes and KindsPresent bitset. | Read and cache index probes, traverse nodes, and query presence in tree_read. Put writer factories, cache invalidation and column reuse in tree_write. |
| `tree_write` | FileTreeWriter and its mutable writer state. | Open a writer, classify fields, append nodes and tokens, finish the tree, and implement TreeWrite. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


Numbering is a crate-private service. Keep the role-local unit tests and public documentation examples. The
contract target includes the public read, text, write and locate conformance cases. Its locate
suite also runs `tree_enters_every_point` against the private instrument recorder.

The allocation target runs `tree_reads_cross_no_owned_cell` for tree reads and both
`constant_file_allocations` and `writer_growth_on_reused_columns` for tree writes.
Keep the two keyed reference counts for N=256 and 4N=1024 in `writer-reference.toml`.
Pin its producing revision and digest in the sibling manifest. Load both budgets before
starting DHAT and retain the existing per-size comparisons and fixed-depth equality check.

The separate pinned Django case contains real source bytes, writer events, location requests,
and their expected node/token order, text, spans and places. Rebuild the starting tree in
`prepare` for read, text and locate cases. Replay writes against fresh writer state.
Numbering is crate-private. Register its suite from the owning module in the optimized test
harness and replay the original numbering input. The product library keeps its private boundary.

Each `benches/suites/` file implements `ReplayCase` for its production service. Run public contract
and allocation cases as ordinary `#[test]` functions under their respective Cargo targets. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the roles and isolation rules.
Each capture manifest pins its actual input and expected answers. The paths above are the build target.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.6 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.5 | the crate's build | open |

## 1. Purpose

`ryo_tree` owns one file's syntax tree: its nodes and tokens in pre-order with their kinds, fields, spans, parents and
children, what a parser records on them (properties, decoded texts, diagnostics, embedded segments), the one-pass writer
a language's walk fills it with, and `Locate`, which turns a byte offset into a line and a character column (the place
of an offset the tree's spans name; it lives here as the lowest crate execute and project both import, decision 8).
The direct importers are relations, operators, plan, screen, execute, project, language, lint, SDK and CLI. It is
its own crate so that a change to the tree's layout or indexes never reopens
the table contract, which was measured on its own.

## 2. Scope

| In | Out |
|---|---|
| the tree value `FileTree` and its reads (`TreeRead`, `TreeText`) | what a table is and the cell words (`Position`, `Offset`, `ByteSpan`, `Count`, `NameText`): domain/table |
| the one-pass writer `FileTreeWriter` (`TreeWrite`) | how a language parses and walks its syntax: outbound/language and the language crates |
| the tree's words (kinds, fields, properties, diagnostics, embedded segments, `NodeColumn`, `ChildOrdinal`) | what a relation means and the catalog: domain/relations |
| the start and end probes and the parent probe (`child_rows`, `attached_roots`), each built on its first ask, once per file | the probe by line: execute's file version (it needs execute's line starts); the column index itself: domain/table (`ColumnIndex`) |
| placing an offset as line and column (`Locate`) | the finding rows that use the place: inbound/lint, application/execute, application/project |
| | measuring tools: outbound/profile (the crate only takes the `Instruments` kit) |

## 3. Definitions

| Term | Meaning |
|---|---|
| element | a node or a token of the tree, numbered by `Position` |
| pre-order | within each segment, nodes take the first ids in the order they open, then tokens in source order |
| one pass | the walk writes each element once, in order; child ids are placed by parent as they are written |
| probe | an index from an offset to the elements that start (or end) there, the inverse of `span_of`, built on its first ask, once per file |
| implied node | a node the grammar implies with no text of its own (`enter_implied_node`) |
| embedded segment | a region of the file parsed as another tree inside its host node (`embed`) |
| `KindSet` | four words of bits naming a set of kinds, used to number a structured column |
| `Instruments` | the shared `instrumentation::Instruments` capability, fixed when the worker is constructed; `instrumentation::Off` performs no recording |
| point | a named place a service reports to the kit (`tree.locate.next_file`) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| gate | the final measurement of the whole build against build 139 (gate-outcome.md, gate-nocopy.md) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, measure | memchr =2.8.3 (line starts); dev: dhat =0.3.3 (allocation tests), divan =0.1.21 | relations, operators, plan, screen, execute, project, language, lint, SDK and CLI | cell (`TreeRead`, `TreeWrite`); finding row (place); file (reset) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The texts and file-level facts a parser recorded on the tree. `TreeRead`'s supertrait, so a caller bounded by
/// `TreeRead` keeps every read; split out so no file passes the 400-line budget.
pub trait TreeText {
    /// Explicit decoded text, then an available embedded logical range, otherwise AsWritten.
    fn decoded_of(&self, at: Position) -> TokenText<'_>;
    /// A recorded property of a node: `Recorded` with its text, `Unrecorded` when the node has none.
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_>;
    /// Every diagnostic the parser recorded, in order; read by the language's syntax error rows.
    fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_;
    /// Every embedded segment (a region parsed as a tree inside its host node), in order.
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_;
    /// Whether the parser accepted the file; execute reads it for every file.
    fn acceptance_of(&self) -> SyntaxAcceptance;
    /// How many diagnostics the parser recorded, of every phase (parse and validation).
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
    /// Node or token at this segment’s first-token boundary.
    fn form_of(&self, at: Position) -> ElementForm;
    /// Whether the element is a node the grammar implies with no text.
    fn implied_of(&self, at: Position) -> Implied;
    /// The id after the element's last descendant node (the id after itself for a token): tokens are numbered after
    /// the nodes of their segment, so a node's subtree end counts its descendant nodes only.
    fn subtree_end_of(&self, at: Position) -> Position;
    /// The element's children, nodes and tokens merged in source order; an embedded root is not among its host's.
    fn children_of(&self, at: Position) -> &[Position];
    /// The parent probe: the element's children and the embedded roots attached to it, each whose parent it is; the
    /// attached list is built on the first ask, once per file. Operators' Child reads call it.
    fn child_rows(&self, at: Position) -> impl Iterator<Item = Position> + '_;
    /// Nonzero self-parented positions with their fields, in position order. Built on first finished request.
    fn attached_roots(&self) -> &[AttachedRoot];
    /// Every element of one kind, in pre-order.
    fn ids_of_kind(&self, kind: KindBits) -> &[Position];
    /// Every element filling one field, in pre-order.
    fn ids_of_field(&self, field: FieldCode) -> &[Position];
    /// The elements that start at an offset, in element order, from the start probe (a `ColumnIndex` of the start
    /// offsets, built on the first ask, once per file); none where no element starts. The inverse of `span_of`.
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_;
    /// The elements that end at an offset, from the end probe, as `starting_at`.
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_;
    /// The set of kinds the tree holds; a screen skips a file whose kinds a rule cannot match.
    fn kinds_present(&self) -> &KindsPresent;
    /// How many nodes the file segment holds, excluding embedded nodes.
    fn node_count(&self) -> Count;
    /// How many elements (nodes and tokens) the tree holds.
    fn element_count(&self) -> Count;
    /// The id after the last element of the file's own tree: the first embedded segment's root, or the element count.
    fn own_end(&self) -> Position;
}

/// Writing one file's tree in one pass, per element parsed. Generic traversal helpers take TreeWrite.
/// A complete language walk takes FileTreeWriter for classification and completion.
pub trait TreeWrite {
    /// Opens a node at a byte offset; its id is the next node id in pre-order.
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    /// Opens a node the grammar implies, with no text of its own.
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);
    /// Opens an implied node whose source location is absent: its span is `NO_SPAN` and stays so.
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode);
    /// Closes the open node at a byte offset.
    fn leave_node(&mut self, end: Offset);
    /// Writes a plain token, retaining its logical bytes when an embedded range is available.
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

/// Placing a byte offset as a line and a character column. The line starts are filled on a file's first in-range call and
/// kept until `next_file`. `LocateService` is `Clone`: execute keeps one copy per worker and calls `next_file` per
/// file; project keeps one copy per file id across a batch, as build 139's map of coordinates (decision 10).
pub trait Locate {
    /// The line and character column of an offset in the file's bytes, or `Missing` past the end.
    fn place_of(&mut self, bytes: PlaceBytes<'_>, at: Offset) -> Place;
    /// Clears the line starts for the next file and keeps the allocation; the answers equal a fresh value's.
    fn next_file(&mut self);
}

/// Per-worker reusable columns and the builder for its lazy start/end indexes.
pub struct FileTree<I = instrumentation::Off> { /* private */ }
pub struct FileTreeWriter<'t, I = instrumentation::Off> { /* private */ }
pub fn with_indexes<I>(indexes: ryo_table::IndexBuilder<I>) -> FileTree<I>;

// src/tree_write/service.rs
/// Clears the tree and its probes (their buffers kept for the next file's) and opens its writer for one file, sized
/// for `kinds` kinds.
pub fn writer<I: Instruments>(file_tree: &mut FileTree<I>, kinds: Count) -> FileTreeWriter<'_, I>;
/// As `writer`, numbering a structured column per enclosing kind set.
pub fn structured_writer<'t, I: Instruments>(file_tree: &'t mut FileTree<I>, kinds: Count, sets: &[KindSet]) -> FileTreeWriter<'t, I>;
// src/tree_read/service.rs
/// The kind column as typed words; the one raw column, for a language's walk.
pub fn kind_codes<I>(file_tree: &FileTree<I>) -> &[KindBits];

// src/tree_write/service.rs
/// Ends the pass and lends the finished tree.
pub fn finished<'w, I: Instruments>(file_tree_writer: &'w mut FileTreeWriter<'_, I>) -> &'w FileTree<I>;
/// Classifies provisional elements. Discard callback caches before restoring fields or appending.
pub fn classify_written_fields<I: Instruments>(file_tree_writer: &mut FileTreeWriter<'_, I>, field: impl Fn(&FileTree<I>, Position) -> FieldCode);

// src/tree_read/service.rs
/// Each kind the tree holds, in code order (the screen's kind walk).
pub fn kinds(kinds_present: &KindsPresent) -> impl Iterator<Item = KindBits> + '_;
/// Whether the tree holds one kind (a language's table laws).
pub fn presence_of(kinds_present: &KindsPresent, kind: KindBits) -> Presence;
/// Checks prepared clause words in place and stops on the first common bit.
pub fn intersects(kinds_present: &KindsPresent, clause: &KindsPresent) -> Presence;
```

### 5.2 Ports (what the crate needs or implements)

LocateService takes the shared instrumentation library’s Instruments contract. Tree reads also use domain/table’s ColumnIndex and
IndexSpare.

### 5.3 Factories (how an edge builds it)

```rust
impl<I: Instruments> LocateService<I> {
    /// Builds the one implementation of `Locate` from the measuring kit (`instrumentation::Off` in default builds), which it
    /// enters at `tree.locate.next_file` and `tree.locate.line_starts`. Composed by the edges for execute and project.
    pub fn new(instruments: I) -> Self;
}
```

A worker constructs `FileTree<I>` with `tree_read::service::with_indexes(IndexBuilder::new(instruments))`. Both lazy indexes share that builder. `Default` is implemented polymorphically for `FileTree<I>` where `I: Default + Instruments` (`with_indexes(IndexBuilder::new(I::default()))`). The writer borrows the tree and inherits its instrument type. Neither per-element calls nor the writer constructor accepts configuration.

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
    /// Explicit decoded text or the embedded token’s available logical bytes.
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
pub enum NodeColumn {
    /// Identifies the element.
    Id,
    /// Names its syntax kind.
    Kind,
    /// Identifies its parent.
    Parent,
    /// Names the role it fills.
    Field,
    /// Orders it among siblings.
    Ordinal,
    /// Locates its first byte.
    Start,
    /// Locates its exclusive end.
    End,
    /// Carries its byte interval.
    Span,
    /// Identifies the source file.
    File,
    /// Reads the token spelling.
    Text,
}

/// Where an offset falls in a file.
pub enum Place {
    /// Inside the bytes: a line from one and a character column.
    At {
        /// One-based source line for the finding.
        line: Line,
        /// One-based character column within the line.
        column: LineColumn,
    },
    /// Past the end of the bytes.
    Missing,
}

/// The crate's measuring points, mapped into `PointName` (`tree.locate.next_file`, `tree.locate.line_starts`).
pub(crate) enum TreePoint {
    /// Once per file, around `next_file`.
    NextFile,
    /// Once per file, the line-start fill on the first in-range `place_of`.
    LineStarts,
}

/// An element's kind, the language's numbering; the tree's kind column is a `Vec<KindBits>`, handed out as is.
pub struct KindBits(u16);
/// The field an element fills in its parent.
pub struct FieldCode(u16);
/// A property a parser records on a node.
pub struct PropertyId(u16);
/// An element's place among its parent's children.
pub struct ChildOrdinal(u32);
/// One mask word preserves the bit layout for in-place updates.
#[repr(transparent)]
pub struct MaskWord(u64);
/// A set of kinds as four words of bits.
pub struct KindSet(pub [MaskWord; 4]);
/// A set of fields as two words of bits.
pub struct FieldSet(pub [MaskWord; 2]);

/// Whether a kind is in a tree, in place of a bool.
pub enum Presence {
    /// The tree holds an element of the kind.
    Present,
    /// It holds none.
    Absent,
}

/// A nonzero self-parented position, read by `attached_roots`.
pub struct AttachedRoot {
    /// The field the root fills.
    pub field: FieldCode,
    /// The root.
    pub root: Position,
}

/// What a check reads of an element's neighbours, in one cache line (`#[repr(C, align(64))]`), written by a
/// structured writer (decision 7).
pub struct ElementSets {
    /// The kinds among the element's children.
    pub child_kinds: KindSet,
    /// The fields its children fill.
    pub child_fields: FieldSet,
    /// The parent's kind.
    pub parent_kind: KindBits,
    /// Whether the element is its own parent.
    pub root: Rootedness,
}

/// Whether an element is its own parent, in place of a bool.
pub enum Rootedness {
    /// It has another parent.
    Child,
    /// It is its own parent.
    Root,
}
/// A line number, from one.
pub struct Line(u32);
/// A character column, from one; CRLF and multibyte counted.
pub struct LineColumn(u32);
/// A file's bytes, lent to `place_of`.
pub struct PlaceBytes<'a>(&'a [u8]);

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

/// One embedded segment: its host node, its root and the id after its last element.
pub struct EmbeddedSpan {
    /// The node that holds the segment.
    pub host: Position,
    /// The segment's root element.
    pub root: Position,
    /// The id after the segment's last element.
    pub end: Position,
}

/// Maximum language vocabulary count (1024 codes, 0 through 1023). Buckets grow for codes beyond initial width.
pub const KIND_LIMIT: Count;
/// The field of an element that fills none.
pub const NO_FIELD: FieldCode;
```

ElementSets derives Default using KindBits zero and the default Rootedness::Child variant.
Scalar values support reciprocal From conversions.
ChildOrdinal, KindBits, FieldCode, PropertyId, Line and LineColumn
preserve little-endian bits in public const constructors.
tree_read::service::diagnostic_code_literal validates UTF-8 in const evaluation. PlaceBytes borrows the input slice.

The full listing, with `ElementOrigin`, `EmbeddedMapping`, `EmbeddedSource`, `EmbeddedText`, `Expanded`, `ExpansionId`,
`Extent`, `Flags`, `TOKEN`, `IMPLIED`, `DiagnosticCode`, `DiagnosticMetadata`, `DiagnosticPhase`, `TreeImpact`,
`KindsPresent` and the root re-exports, is `api.txt`.

The file and each embedded segment number opening nodes first and pending tokens next. Keep each embedded root,
first-token boundary and exclusive end; node_count counts file-segment nodes only.

Discard provisional start/end and child/root indexes after every classifier callback, before restoring fields,
and when a writer resumes after lending a finished tree. The writer has exclusive access while appending. Recycle ColumnIndex buffers. Finished reads initialize each requested index once.

ElementSets::default() has empty masks, parent kind zero and root Child; its size and alignment are 64 bytes.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-TREE-01 | A language MUST write its tree in one walk, nodes then tokens within each segment, with child ids placed by parent. | tests `nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order`, `a_node_subtree_ends_after_its_last_descendant_node`, `children_merge_nodes_and_tokens_in_source_order` |
| REQ-TREE-02 | Every read MUST answer a named case (`TokenText`, `PropertyText`, `ElementForm`), never an `Option` or a `bool`. | tests `the_readers_answer_ordinal_kind_ids_property_acceptance_and_errors`, `form_of_answers_as_is_token_did`; `checks/check-plain.py` |
| REQ-TREE-03 | No raw column MUST cross the interface except `kind_codes`, typed `&[KindBits]`; the tree's private engine MUST NOT be reachable. | doctest `NodeTable compile_fail,E0603`; listing check |
| REQ-TREE-04 | A FileTree MUST retain column capacities on reset and meet the fixed-workload allocation comparison at both sizes: the writer's per-file scratch is build 139's (decision 9). | tests `constant_file_allocations`, `writer_growth_on_reused_columns`, `a_second_file_leaves_nothing_of_the_first` |
| REQ-TREE-05 | The start, end and parent probes MUST be built inside the tree on their first ask, once per file, and shared by subsequent interested rules: `starting_at`/`ending_at` answer the elements at an offset, `child_rows` a parent's children and its attached embedded roots. | tests `start_and_end_probes_answer_each_element_at_its_offset`, `parent_probe_includes_each_attached_root_and_concrete_child` |
| REQ-TREE-06 | A line MUST count from one and a column MUST be a character of the line, CRLF and multibyte counted; an offset past the bytes MUST answer `Place::Missing`. | test `finding_columns_count_characters_and_accept_an_eof_span` |
| REQ-TREE-07 | An unlocated node MUST be implied and keep the span `NO_SPAN`. | test `an_unlocated_node_spans_no_span` |
| REQ-TREE-08 | A formatted property write MUST succeed with no open node, replace its key on success and roll back on returned error. | test `property_replaces_only_on_success` |
| REQ-TREE-09 | Prepare a KindsPresent once per clause via FromIterator<KindBits>. intersects MUST zip stored words and return Present on the first nonzero word intersection, otherwise Absent. No per-file mask construction. | upgrades.md §1, fastapi pair-screen instructions and call counts |

Tree tests use a local PointLog for Instruments and a local CallLog for TreeWrite.
Private read and text tests build the same accepted two-element FileTree. Open kind 3,
field 0 at offset 0, write one decoded token of kind 65 and field 1 at 0..1 with text x, then close at offset 1.
The root has position 0 and parent 0. The token has position 1, parent 0 and ordinal 0. Both span 0..1.
Require one file node, two elements, own_end 2, root subtree end 1, one concrete child, no attached roots,
both offset hits in position order, exact kind and field buckets and presence, neither element implied.
TreeText checks AsWritten on the root, Decoded(x) on the token, Unrecorded, Accepted, zero errors and empty iterators.

The write test starts with an empty FileTreeWriter. Enter the root, write and format-replace one property, open and close
implied and unlocated children, write a plain and a decoded token, record one plain and one metadata diagnostic,
set Rejected, close the root and embed a segment with a node under it. Check the formatting result.
The concrete driver checks the two ordered diagnostics, final property, rejection, token bytes and segment host.
The local traversal probe checks enter_node, token and leave_node in order.
The locator test starts with a fresh LocateService. On bytes é followed by LF and x, offset 5 is Missing.
Offset 2 is (1,2) and EOF at 4 is (2,2). After next_file, EOF on x is (1,2).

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
    Given a plain token of the file segment or an embedded token with no available logical range
    When decoded_of reads it
    Then it answers AsWritten and the text is the source bytes at span_of

  Scenario: A WholeHost embedded token
    Given host ABCDEF and logical input xy
    When a plain token covers logical bytes 0..1
    Then decoded_of returns Decoded(x) and span_of returns the physical host span

  Scenario: Property writes
    Given no open node a formatted write succeeds without recording anything
    When an open node receives a second successful write to the same property
    Then its one record reads the replacement text
    And a returned formatting error restores the byte checkpoint and preserves the preceding record

  Scenario: A property the node does not have
    Given a node with no recorded property
    When property_of reads that property
    Then it answers Unrecorded

  Scenario: Form instead of a bool
    Given two nodes and then one token of the same kind
    When form_of reads each
    Then it answers Node, Node, Token

  Scenario: A reused tree allocates per file, never per element
    Given the fixed-vocabulary 4N warmup and N=256 workload in tests.tsv
    When a second file of N and then one of 4N elements is written into it and read
    Then at each size the count is at most the build 139 count on the same warmed workload

  Scenario: Fixed-depth files allocate equally at both sizes
    Given warmed columns for 1024 sequential single-node segments
    When fresh writers emit 256 and 1024 nodes one segment at a time
    Then both complete files take exactly the same number of allocator calls

  Scenario: Reads hand out no owned cell
    Given a written tree of N and of 4N elements
    When kind_of, parent_of, span_of, field_of, children_of, ids_of_kind and decoded_of read each element
    Then no allocation is made and every answer is a Copy value or a borrowed slice

  Scenario: The start and end probes
    Given a written tree whose elements start and end at shared offsets
    When starting_at and ending_at are read at each offset, twice
    Then each answers every element at that offset in element order, the same both times
    And an offset no element starts or ends at answers none

  Scenario: The parent probe
    Given a written tree with two embedded segments attached to one host
    When child_rows reads the host
    Then it answers the host's concrete child and each attached root
    And attached_roots excludes those embedded roots and lists only nonzero self-parents with their fields
    And a position past the tree answers none

  Scenario: An unlocated node
    Given a node opened with enter_unlocated_node and left after a child
    When span_of reads it
    Then it answers NO_SPAN and implied_of answers Yes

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
    Then it answers Missing without filling or emitting LineStarts

  Scenario: The next file keeps the allocation
    Given a LocateService that placed offsets in one file
    When next_file is called and an offset of a second file is placed
    Then the place equals a fresh LocateService's for that file

  Scenario: Every point is entered
    Given a LocateService built with a local PointLog
    When two fixture files are placed
    Then tree.locate.next_file and tree.locate.line_starts are each entered and left in balance
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 33: the writer takes nodes in one pass, child ids by parent (first half django 1.826 -> 0.703, dagster 3.878 -> 1.560) | `tree_write/service.rs`, `numbering/service.rs` | `TreeWrite` (`enter_node`, `token`, `leave_node`) unchanged, implemented by `FileTreeWriter` |
| row 22, tree half: start, end and parent probes set up once per file (the figure, set-ups 557,238 -> 24,973, -5.645 CPU-s, is row 22's whole change; the tree half has no figure of its own) | `tree_read/types.rs`, `tree_read/service.rs` | `starting_at`, `ending_at`, `child_rows`, `attached_roots` read the lazies kept inside `FileTree`; the index is table's `ColumnIndex` |

| Mechanism it must not change | Why |
|---|---|
| M43: the node table's layout | build 139's layout moves unchanged; the listing is the tip's |
| M50 (RELOCATE): start/end probes and attached children, executor FileVersion -> ryo_tree FileTree | built once per file on the first ask, as build 139's lazies; check G3 |
| the one-pass writer | it carries row 33 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_tree` and the program total (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less, or `below floor` |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| total CPU, one worker | dagster 18.167 CPU-s (NF 0.75%), fastapi 1.990 (1.67%), Django 8.195 (1.30%), pandas 10.260 (1.85%) | `median(new) <= median(b139) x (1 + NF)` |
| peak memory, one worker (G2) | fastapi 240.0 MiB, dagster 419.3, Django 386.1, pandas 361.3 (NF 0.00%) | at build 139 or better beyond noise |
| file screen (§1) | fastapi pair screen 2,222,024,569 Ir and 2,788,229 File::pass calls | 1,455,145,815 Ir and 350,349 calls; Python CPU at one worker and ten-worker wall improve beyond noise |
| findings | the 12 workloads of `short-check.sh` | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LocateService::new` | `I: instrumentation::Instruments` (generic, never `dyn`) | the edges, for execute (`ScanEnv::Locate`) and project's cross-file run |
| `FileTree::default` (derived Default) | nothing | a language's walk, execute, project, once per worker |
| `tree_write::service::writer`, `tree_write::service::structured_writer` (writer service) | language kind count (e.g. 4 for 10,000 elements of four kinds); enclosing kind sets only for structured_writer | a language's walk, once per file |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a scheduler, a clock, a measuring tool, a global or static, another crate's service | the kit through `LocateService::new`; nothing else is needed |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code | Tree declares no Cargo features. Its implementation tests are private. |
| `is_token -> bool` | `form_of -> ElementForm` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `tree.locate.next_file` (`TreePoint::NextFile`) | `locate/service.rs`, around `next_file`, once per file | no (pass `&[]` to `leave`) |
| `tree.locate.line_starts` (`TreePoint::LineStarts`) | `locate/service.rs`, the line-start fill on the first in-range place_of including EOF; reject past EOF before entering the point | no (pass `&[]` to `leave`) |

Places with deliberately no point (measured out of process by crate): every `TreeRead` and `TreeText` read on `FileTree`
(per element); every `TreeWrite` call on `FileTreeWriter` (per element); `starting_at`, `ending_at`, `child_rows`,
`attached_roots` and the probes' build (per row); `KindSet` and `ElementSets` (per element); `Locate::place_of` after
the fill (per row). The calls made once per file or worker (`default`, `writer`, `finished`, `classify_written_fields`)
are measured at the calling service's point.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Is the tree its own crate? | yes: `domain/tree`, third in the domain order | Made | a change to the tree's indexes never reopens the measured table contract |
| 2 | Where does the concrete tree live? | here (`FileTree`, `FileTreeWriter`, `KindSet`), not in the store | Made | one layout, no pool; the language needs no outbound crate for its tree |
| 3 | Traits or concrete types? | `TreeRead` and `TreeWrite` stay traits; `FileTree`/`FileTreeWriter` are their one production implementation | Made | operators and the screen stay generic, their tests hand a small tree, every call static |
| 4 | Where do the tree words relations held go? | the eleven words, `ChildOrdinal` and `NodeColumn` are here; `Half` is the table's | Made | each word has one home, below every crate that names it |
| 5 | Bool, bare integer, missing calls | `form_of -> ElementForm`, `kind_codes -> &[KindBits]`, `KIND_LIMIT: Count`; `acceptance_of` and `enter_implied_node` added | Made | no `bool`, no bare integer, no call left without a line |
| 6 | `ElementSets`, on the old SDK surface with no user | carried here beside `KindSet` (owner: "sure.") | Accepted | a public SDK item is not dropped without the owner's word |
| 7 | `ElementSets` public or private | public, as build 139 (`pub use ryo::languages::ElementSets`), its fields typed: `KindSet`, `FieldSet`, `KindBits`, `Rootedness`. Both fixed-size masks hold transparent MaskWord values with reciprocal u64 conversions | Made | a private carry does not compile: `parent_kind` and `root` are written and never read, so `dead_code` with `-D warnings` fails and the lint stays on; a public line is build 139's form, named types for its `u16` and `bool` |
| 8 | Where `Locate` lives | here, the lowest crate execute and project both import; the crate owns the tree and the place of an offset its spans name | Accepted | inbound/lint decision 5 (Accepted): `FindingCoordinates` to domain/tree |
| 9 | What a reused tree promises about allocation | Reset retains column capacities. Writer scratch is per file. Compare the warmed, fixed-vocabulary workload in tests.tsv to build 139 at both sizes. | Made | reading of builder and bucket growth at service.rs:55-92,207 |
| 10 | How `Locate` is held per file | `next_file` clears the line starts and keeps the room; its answers equal a fresh value per file. Execute keeps one per worker; project one clone per file id across a batch | Made | a reading of check_session.rs:1432 (a fresh value per file) and batch.rs:849 (one per file id) |
| 11 | The start and end probes, the attached children and roots | the start and end probes are `ryo_table::ColumnIndex` (L34), each held in a `std::sync::OnceLock` on the finished tree, with provisional reads discarded at callback exit and writer mutation, built on the first `starting_at`/`ending_at` (build 139's `RefCell<Option<Index>>` in FileVersion, its `Sync` form), its buffers kept in the FileTree's `IndexSpare` (in a `std::sync::Mutex`, locked once per build) and taken back by `writer`; no thread-local. `child_rows` and `attached_roots` keep their lists in `OnceLock`s the same way | Made | a reading of file_version.rs:20-21, :71-93 (lazy per-file caches) |
| 12 | What `starting_at`/`ending_at` answer | `impl Iterator<Item = Position> + '_`, the index's borrowed rows mapped to positions, as `child_rows` | Made | structure: table's `ryo_table::row_lookup::service::get` answers `MatchedRows` of `RowNumber`, which no safe code hands out as `&[Position]`; the rows are read in place, with no copy |
| 13 | Test dependencies | Tree tests its implementations directly and mocks imported traits locally. All test code stays private. | Accepted | Owner D8 |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Send + Sync of `FileTree` and `FileTreeWriter` (`FileTree: Send + Sync`) | builder (bead ryo-fmx3.1.13.23.5.5) | held by a compile-time assertion the build adds (test `file_tree_and_writer_are_send_and_sync`); the stub compile proves the moved layout with its `OnceLock` lazies and `Mutex` spare is `Send + Sync` (tests/fit.rs `moved_tree_is_send_and_sync`) |
| main's `Elements` compared by name only | none | main's 36 functions were a per-element model of the old reader; the listing is the tip's (mechanisms.md M43) |
| resolved tree calls | builder | Adapt kind_codes in finish/file_version.rs:32, walk/numbered.rs:151,256 and parse fixtures frozen.rs:191,198,209, routes.rs:114,201 and walked.rs:48,52,119,123. Adapt tree is_token in walked.rs:52, numbered.rs:310, HTML adapter_test.rs:95 and Markdown projection.rs:18,74 and walk_test.rs:82. Keep the executor kind_codes(run) map and language-local Leaf helpers. |
| file screen effect outside Python | gate | TypeScript and Rust effects are unmeasured; hold build 139 cells (upgrades.md §1.6). |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
