//! Data carried by the file tree and its readers.

use super::schema::{DecodedTokens, DiagnosticCodeStorage, SegmentRange, TextRecord, Topology};
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset, Position};
use std::slice::Iter;
use std::sync::OnceLock;
mod conversions;

/// Native representation of ordinals, including the full four-byte range.
type ChildOrdinalStorage = u32;
/// The grammar's packed field, kind, property and structural flag storage.
type GrammarWord = u16;

/// A self-parented attached root and its classified field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachedRoot {
    /// Grammar field at the attachment.
    pub field: FieldCode,
    /// Position of the self-parented root.
    pub root: Position,
}

/// Owned per-element field-code column lent for in-place classification.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldColumn(pub Vec<FieldCode>);

impl FieldColumn {
    /// Create an empty field column.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

impl From<Vec<FieldCode>> for FieldColumn {
    fn from(value: Vec<FieldCode>) -> Self {
        Self(value)
    }
}

impl From<FieldColumn> for Vec<FieldCode> {
    fn from(value: FieldColumn) -> Self {
        value.0
    }
}

impl AsRef<[FieldCode]> for FieldColumn {
    fn as_ref(&self) -> &[FieldCode] {
        &self.0
    }
}

impl AsMut<[FieldCode]> for FieldColumn {
    fn as_mut(&mut self) -> &mut [FieldCode] {
        &mut self.0
    }
}

/// Cache-line-sized structural summary for one element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, align(64))]
pub struct ElementSets {
    /// Kinds present among direct children.
    pub child_kinds: KindSet,
    /// Fields filled by direct children.
    pub child_fields: FieldSet,
    /// Kind of the parent element.
    pub parent_kind: KindBits,
    /// Whether the element has a distinct parent.
    pub root: Rootedness,
}

/// A word of presence bits for grammar vocabulary entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskWord(u64);

impl MaskWord {
    /// All-zero presence word.
    pub const ZERO: Self = Self(0);
}

/// Two words of fields encountered in a structured element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSet(pub [MaskWord; 2]);

impl FieldSet {
    /// Empty field presence set.
    pub const EMPTY: Self = Self([MaskWord::ZERO; 2]);
}

/// Four words of kinds encountered in a structured element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindSet(pub [MaskWord; 4]);

impl KindSet {
    /// Empty kind presence set.
    pub const EMPTY: Self = Self([MaskWord::ZERO; 4]);
}

/// Zero-based position of an element among its parent’s children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChildOrdinal(pub ChildOrdinalStorage);

/// Borrowed report created during parsing or validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic<'a> {
    /// First byte of the diagnostic.
    pub start: Offset,
    /// Exclusive byte end.
    pub end: Offset,
    /// Borrowed parser message.
    pub message: NameText<'a>,
    /// Phase, impact and stable code of the diagnostic.
    pub metadata: DiagnosticMetadata,
}

/// Stable diagnostic identifier supplied by a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticCode(pub DiagnosticCodeStorage);

/// Classification and impact of a parser report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticMetadata {
    /// Stage that reported the diagnostic.
    pub phase: DiagnosticPhase,
    /// Effect on the available tree.
    pub impact: TreeImpact,
    /// Stable identifier of the reported issue.
    pub code: DiagnosticCode,
}

/// Parser or validation stage that produced a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiagnosticPhase {
    /// Reported while parsing input.
    Parse,
    /// Reported while validating a parsed tree.
    Validation,
}

/// Distinguish a grammar node from a written token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ElementForm {
    /// Grammar node.
    Node,
    /// Lexical token.
    Token,
}

/// How an element was introduced into the syntax tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementOrigin {
    /// Element written directly from the file.
    File,
    /// Element inferred by the grammar.
    Implied,
    /// Element written in an embedded segment.
    Embedded {
        /// Host element of the embedded segment.
        host: Position,
    },
    /// Element produced by expanding source.
    Expansion {
        /// Position that initiated the expansion.
        call_site: Position,
        /// Identity of the expansion at that site.
        expansion: ExpansionId,
    },
}

/// Map embedded bytes to host source positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmbeddedMapping {
    /// Add this base offset to each embedded position.
    Exact(Offset),
    /// Every position covers the host element’s complete span.
    WholeHost,
}

/// First position allocated for an embedded syntax tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddedRoot(pub Position);

/// Embedded root, its exclusive end and mapping in the host file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddedSource {
    /// Element containing this segment.
    pub host: Position,
    /// First element of the segment.
    pub root: Position,
    /// Exclusive end of its element range.
    pub end: Position,
    /// How embedded byte ranges map into the host.
    pub mapping: EmbeddedMapping,
}

/// Host and position range occupied by an embedded tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddedSpan {
    /// Element containing this segment.
    pub host: Position,
    /// First element of the segment.
    pub root: Position,
    /// Exclusive end of its element range.
    pub end: Position,
}

/// Logical text passed to an embedded parser and its host mapping.
#[derive(Clone, Copy, Debug)]
pub struct EmbeddedText<'a> {
    /// Logical source supplied to the embedded parser.
    pub text: NameText<'a>,
    /// How logical positions map to the host.
    pub mapping: EmbeddedMapping,
}

/// Expansion-site annotation for a syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expanded {
    /// Element introduced by expansion.
    pub element: Position,
    /// Position that initiated the expansion.
    pub call_site: Position,
    /// Identity of its expansion.
    pub expansion: ExpansionId,
}
/// Identity of an expansion within its parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExpansionId(u32);

/// Length of a covered range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Extent(u32);

/// Grammar code naming the field an element fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldCode(pub GrammarWord);

/// Packed structural flags for tree elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Flags(pub(super) GrammarWord);

/// Whether a node was inserted by the grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Implied {
    /// Element was present in the input.
    No,
    /// Element was inferred by the grammar.
    Yes,
}

/// Numeric grammar kind of a node or token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KindBits(pub GrammarWord);

/// Variable-width bitmap of grammar kinds present in one tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindsPresent(pub(crate) Vec<MaskWord>);

impl KindsPresent {
    /// Create an empty grammar-kind bitmap.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// Parser vocabulary code for a scalar node property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropertyId(pub GrammarWord);

/// Result of a grammar membership or set-intersection query.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Presence {
    /// At least one kind matched.
    Present,
    /// No kind matched.
    Absent,
}

/// Text associated with a parser property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyText<'a> {
    /// Borrowed value supplied by the parser.
    Recorded(NameText<'a>),
    /// The parser supplied no value for this property.
    Unrecorded,
}

/// Distinguish a root summary from a child summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rootedness {
    /// Element has a distinct parent.
    Child,
    /// Element identifies itself as parent.
    Root,
}

/// Parser verdict for the complete file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxAcceptance {
    /// The parser accepted the input.
    Accepted,
    /// The parser refused the input.
    Rejected,
    /// The parser supplied no verdict.
    Undetermined,
}

/// Explicit token decoding or unchanged source bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenText<'a> {
    /// Logical spelling supplied by the parser.
    Decoded(NameText<'a>),
    /// Read bytes at the original source span.
    AsWritten,
}

/// Effect of a diagnostic on the remaining syntax tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TreeImpact {
    /// The reported issue preserves the tree.
    Preserved,
    /// Lexical tokens are complete.
    LexicallyComplete,
    /// The tree lacks structure required by the parser.
    Incomplete,
}

/// Structural fields addressable by the query engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeColumn {
    /// Element position.
    Id,
    /// Grammar kind.
    Kind,
    /// Parent position.
    Parent,
    /// Grammar field within the parent.
    Field,
    /// Zero-based order among siblings.
    Ordinal,
    /// First source byte.
    Start,
    /// Exclusive source byte end.
    End,
    /// Complete source byte range.
    Span,
    /// Identity of the source file.
    File,
    /// Source spelling at the element.
    Text,
}

/// Passive columns of a file. `FileColumns::empty()` represents an empty file.
/// Only the writer can populate the columns and establish their matching lengths.
///
/// ```compile_fail,E0616
/// let mut file = ryo_tree::tree_read::types::FileColumns::empty();
/// file.kind.clear();
/// ```
///
/// ```compile_fail,E0603
/// use ryo_tree::tree_read::schema::Topology;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_tree::tree_read::service::TreeReadService;
/// ```
#[repr(C)]
pub struct FileColumns {
    /// Original source byte length for the projected visit.
    pub(crate) source_length: Count,
    /// Union of per-kind fault bits for the original source length.
    pub(crate) invalid: CachedSpanBits,
    /// Bounds by grammar kind, retained across visits.
    pub(crate) bounds: Vec<SpanBounds>,
    /// Projection requested for this worker visit.
    pub(crate) demand: TokenDemand,
    /// Publication state of the current segment.
    pub(crate) tokens: TokenState,
    /// Grammar kind by element position.
    pub(crate) kind: Vec<KindBits>,
    /// Grammar field by element.
    pub(crate) field: Vec<FieldCode>,
    /// Child ordinal by element.
    pub(crate) ordinal: Vec<ChildOrdinal>,
    /// Presence bitset for grammar kinds in the finished file.
    pub(crate) present: KindsPresent,
    /// Explicit token spellings by element position.
    pub(crate) decoded: DecodedTokens,
    /// Values ordered by element and property number.
    pub(crate) properties: Vec<TextRecord<PropertyKey>>,
    /// Shared arena for token, property and diagnostic text.
    pub(crate) texts: ParserText,
    /// Parser reports in occurrence order.
    pub(crate) diagnostics: Vec<TextRecord<ReportRecord>>,
    /// Parser verdict for this file.
    pub(crate) acceptance: SyntaxAcceptance,
    /// Finished embedded segments, in insertion order.
    pub(crate) segments: Vec<SegmentRange>,
    /// Nonzero self-parented positions in source order.
    pub(crate) roots: OnceLock<Vec<AttachedRoot>>,
    /// Position-based storage underlying tree navigation.
    pub(crate) topology: Topology,
    /// Structural summaries by position for a structured walk.
    pub(crate) sets: Vec<ElementSets>,
    /// Kinds requested by the enclosing-ancestor reader.
    pub(crate) enclosing_sets: Vec<KindSet>,
}

impl FileColumns {
    /// Create empty file columns ready for a writer.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            source_length: Count::ZERO,
            invalid: CachedSpanBits::Uncomputed,
            bounds: Vec::new(),
            demand: TokenDemand::WithTokens,
            tokens: TokenState::Materialized,
            kind: Vec::new(),
            field: Vec::new(),
            ordinal: Vec::new(),
            present: KindsPresent::empty(),
            decoded: DecodedTokens::empty(),
            properties: Vec::new(),
            texts: String::new(),
            diagnostics: Vec::new(),
            acceptance: SyntaxAcceptance::Undetermined,
            segments: Vec::new(),
            roots: OnceLock::new(),
            topology: Topology::empty(),
            sets: Vec::new(),
            enclosing_sets: Vec::new(),
        }
    }
}

/// Borrowed grammar columns and file extents after publication.
#[derive(Clone, Copy, Debug)]
pub struct FileSummary<'a> {
    /// Grammar codes in element order.
    pub kinds: &'a [KindBits],
    /// Number of syntax nodes.
    pub nodes: Count,
    /// Number of nodes and tokens, including embedded segments.
    pub elements: Count,
    /// First position beyond the file's own elements.
    pub own_end: Position,
    /// Parser verdict for this file.
    pub acceptance: SyntaxAcceptance,
    /// Number of diagnostics in parser order.
    pub errors: Count,
}

/// The structural values in one borrowed syntax row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Element<'a> {
    /// Grammar code for this element.
    pub kind: KindBits,
    /// Parent position, or this element's own position at a root.
    pub parent: Position,
    /// Source bytes of this element.
    pub span: ByteSpan,
    /// Grammar field or the no-field sentinel.
    pub field: FieldCode,
    /// Written order within the parent.
    pub ordinal: ChildOrdinal,
    /// Exclusive end of the element's descendants.
    pub subtree_end: Position,
    /// Direct syntax children without embedded roots.
    pub children: &'a [Position],
}

/// Borrowed parser diagnostic rows in insertion order.
#[derive(Debug)]
pub struct DiagnosticRows<'a> {
    /// Remaining report records in this file.
    pub(crate) records: Iter<'a, TextRecord<ReportRecord>>,
    /// Text shared by the report records.
    pub(crate) texts: NameText<'a>,
}

/// Boundaries of the embedded language segments in insertion order.
#[derive(Debug)]
pub struct EmbeddedSpans<'a>(pub(crate) Iter<'a, SegmentRange>);

/// Identity of one scalar property written on a node.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PropertyKey {
    /// Node bearing the property.
    pub element: Position,
    /// Name within the grammar's property vocabulary.
    pub property: PropertyId,
}
/// Owned text returned by the parser for one file.
type ParserText = String;

/// Parser report with its message kept in the shared UTF-8 arena.
#[derive(Debug)]
pub(crate) struct ReportRecord {
    /// Source byte range covered by the report.
    pub span: ByteSpan,
    /// Parser-supplied phase, impact and code.
    pub metadata: DiagnosticMetadata,
}

/// Operations on the file tree with independently measured costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileTreePoint {
    /// Cold construction of the root list.
    AttachedRoots,
    /// Supply one fresh file worker.
    Empty,
    /// Materialize a span boundary index on first use.
    OffsetIndex,
    /// Build the ordered kind posting lists.
    Postings,
    /// Publish the bit set of populated kinds.
    Present,
    /// Search a populated property table and borrow the associated text.
    Property,
}

/// Indicates whether a writer still has a pass to finalize.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Completion {
    /// Parser may still append elements.
    Open,
    /// A classifier owns the field vector until it is published or the writer resets.
    Classifying,
    /// Columns were finalized for public reads.
    Finished,
}

/// File-level projection selected before opening a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenDemand {
    /// No active consumer observes tokens.
    NodesOnly,
    /// Project tokens in parser order within each segment.
    WithTokens,
}

/// Whether the current segment has published its token suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenState {
    /// The segment contains its node prefix only.
    Deferred,
    /// All tokens, possibly none, have been published.
    Materialized,
}

/// One token from the live parser, in segment-local byte coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenProjection<'a> {
    /// Absolute node position in this segment.
    pub parent: Position,
    /// Original ordinal among all children of the parent.
    pub ordinal: ChildOrdinal,
    /// Grammar kind.
    pub kind: KindBits,
    /// Grammar field.
    pub field: FieldCode,
    /// Range in the parser input.
    pub span: ByteSpan,
    /// Original or decoded spelling.
    pub text: TokenText<'a>,
}

/// Offset bound including a sentinel beyond any representable source position.
type SpanLimit = u64;

/// Minimum source lengths required by each kind. A reversed range cannot spell text.
#[derive(Clone, Copy)]
pub(crate) struct SpanBounds {
    /// Fault bits for the original visit.
    pub invalid: SpanBits,
    /// Undecoded text in the outer segment.
    pub own_text: SpanLimit,
    /// Undecoded text across segments.
    pub whole_text: SpanLimit,
    /// Located offsets in the outer segment.
    pub own_places: SpanLimit,
    /// Located offsets across segments.
    pub whole_places: SpanLimit,
}

impl SpanBounds {
    /// Create empty span bounds with no recorded offsets.
    pub(crate) const fn empty() -> Self {
        Self {
            invalid: SpanBits::ZERO,
            own_text: 0,
            whole_text: 0,
            own_places: 0,
            whole_places: 0,
        }
    }
}

/// Four independent fault bits for one kind at the consuming source length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpanBits(pub u8);

impl SpanBits {
    /// No span faults recorded.
    pub(crate) const ZERO: Self = Self(0);
}

/// Cached union of per-kind span validity bits for `FileColumns::source_length`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CachedSpanBits {
    /// Validity bits have not been computed since the last span mutation.
    Uncomputed,
    /// Precomputed union of fault bits matching `FileColumns::source_length`.
    Computed(SpanBits),
}

/// Faults for a selected kind, source length and own or whole extent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanValidity {
    /// An as-written spelling exceeds the source.
    pub invalid_text: Presence,
    /// A located endpoint exceeds the source.
    pub invalid_places: Presence,
}
