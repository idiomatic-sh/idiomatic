//! Nominal plain data types for the flat-preorder `ts_yaml` syntax-tree adapter.

use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::{ByteSpan, PointName};
use ryo_parser::FlatNode;
use ryo_parser_yaml::{
    YamlBlockScalarInfo, YamlCommentSpan, YamlField, YamlFlagBits, YamlNodeFlagEntry, YamlNodeKind,
    YamlStorage, YamlTokenPresence,
};

/// Borrowed UTF-8 YAML source text.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Borrowed UTF-8 YAML text slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct YamlSlice<'a>(pub(super) &'a str);

/// Borrowed raw YAML byte slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct YamlBytes<'a>(pub(super) &'a [u8]);

/// Reusable contiguous UTF-8 text buffer owned by adapter scratch or pass builders.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct YamlTextBuffer(pub(super) String);

/// Immutable contiguous UTF-8 segment storage frozen inside `PointerTable`.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct FrozenText(pub(super) Box<str>);

/// Single decoded or source Unicode scalar value in YAML scalar folding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct YamlChar(pub(super) char);

/// Single ASCII delimiter byte searched in YAML source bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct TargetByte(pub(super) u8);

/// Fixed 3-byte YAML document boundary marker (`---` or `...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct DocMarker(pub(super) [u8; 3]);

/// Validated 32-bit UTF-8 byte position or length inside YAML source or segment buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct YamlBytePos(pub(super) u32);

/// Byte length or buffer offset inside a scratch string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct ByteLen(pub(super) usize);

/// Stripped block-scalar indentation width in spaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct IndentWidth(pub(super) usize);

/// Count of empty lines or consecutive line breaks during YAML scalar folding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LineCount(pub(super) usize);

/// Index into a mapping entry vector or token output watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct EntryIndex(pub(super) usize);

/// Zero-based sequence element counter during RFC 6901 pointer table construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SeqIndex(pub(super) usize);

/// Parsed YAML 1.2 64-bit signed integer value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct YamlInt(pub(super) i64);

/// Dense 1-bit-per-node auxiliary flag bitset slice from `ryo_parser_yaml`.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct FlagBits<'a>(pub(super) YamlFlagBits<'a>);

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into the flat preorder node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(crate) struct YamlNode(pub(crate) u32);

/// Optional flat node index without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionalIdx {
    /// No node index present.
    Absent,
    /// Valid flat preorder node handle.
    At(YamlNode),
}

/// Checked failure when an internal flat node index or UTF-8 source byte span is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpanError {
    /// Byte span fell outside valid UTF-8 source bounds.
    OutOfBounds,
}

/// Explicit internal invariant failure during RFC 6901 pointer table build or materialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PointerError {
    /// Internal structural invariant failed while building or materializing a pointer.
    Invariant,
}

/// Per-worker reusable `ryo_parser_yaml` storage plus bounded comment and diagnostic scratch for `ts_yaml`.
pub(crate) struct TsYamlStorage {
    /// Reusable standalone pure-Rust YAML 1.2 flat-preorder parser storage.
    pub(crate) parser: YamlStorage,
    /// Reusable bounded raw comments buffer populated lazily on first `comments()` query.
    pub(crate) comments: Vec<RawComment>,
    /// Reusable bounded syntax-error span buffer used during parse validation.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `TsYamlTreeService::comments`.
    Taken,
}

/// Input bundle constructing a borrowed `TsYamlTreeService` for one parsed file.
pub(super) struct TsYamlTreeInput<'ast, I> {
    /// Flat preorder AST nodes for this file.
    pub(super) nodes: &'ast [FlatNode<YamlNodeKind, YamlField>],
    /// Sparse sorted per-node scalar/document auxiliary flags (`Plain` omitted).
    pub(super) node_flags: &'ast [YamlNodeFlagEntry],
    /// Dense 1-bit-per-node auxiliary flag bitset for O(1) scalar decode gating.
    pub(super) node_flag_bits: FlagBits<'ast>,
    /// Precomputed block-scalar metadata sorted by `node_index`.
    pub(super) block_scalars: &'ast [YamlBlockScalarInfo],
    /// Sorted `#` comment spans captured during scanning.
    pub(super) comment_spans: &'ast [YamlCommentSpan],
    /// Exact bitset of lexical tokens observed during parsing.
    pub(super) present_tokens: YamlTokenPresence,
    /// Validated UTF-8 source slice.
    pub(super) source: SourceText<'ast>,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
}

/// Exclusive measurement points owned by `ts_yaml`.
#[derive(Clone, Copy, Debug)]
pub(super) enum TsYamlPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Advertise provider capabilities.
    Capabilities,
    /// Compute provider behavioral identity digest.
    ProviderIdentity,
    /// Parse one YAML file directly into the flat preorder node buffer.
    Parse,
    /// Lazily materialize `#` comments on demand.
    Comments,
    /// Lazily compute RFC 6901 JSON Pointer paths on demand.
    Pointer,
}

impl From<TsYamlPoint> for PointName {
    fn from(point: TsYamlPoint) -> Self {
        match point {
            TsYamlPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            TsYamlPoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            TsYamlPoint::ProviderIdentity => {
                concat!(module_path!(), stringify!(.), stringify!(provider_identity)).into()
            }
            TsYamlPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TsYamlPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TsYamlPoint::Pointer => {
                concat!(module_path!(), stringify!(.), stringify!(pointer)).into()
            }
        }
    }
}

/// Outcome of resolving a node-local YAML syntax property.
#[derive(Clone, Copy, Debug)]
pub(super) enum FactMiss {
    /// Property does not apply to this node or cannot be canonicalized.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
    Overflow,
    /// Internal structural span/index invariant failed.
    Invariant,
}

/// Outcome of searching for a single child node index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChildHit {
    /// Found child handle and kind.
    Found {
        /// Dense preorder handle of the matching child.
        node: YamlNode,
        /// Kind of the matching child node.
        kind: YamlNodeKind,
    },
    /// No matching child exists.
    Absent,
}

/// Unwrapped flat YAML node handle paired with its record.
#[derive(Clone, Copy, Debug)]
pub(super) struct ResolvedNode {
    /// Dense preorder handle of the unwrapped node.
    pub(super) node: YamlNode,
    /// Flat AST node record at `node`.
    pub(super) flat: FlatNode<YamlNodeKind, YamlField>,
}

/// Borrowed or heap-decoded UTF-8 text of a YAML scalar.
#[derive(Clone, Debug)]
pub(super) enum ScalarText<'a> {
    /// Zero-copy slice directly into the source buffer.
    Borrowed(YamlSlice<'a>),
    /// Heap-allocated decoded text for escape sequences, folded flow scalars, or block scalars.
    Owned(YamlTextBuffer),
}

impl From<ScalarText<'_>> for SyntaxValue {
    fn from(decoded: ScalarText<'_>) -> Self {
        match decoded {
            ScalarText::Borrowed(text) => Self::Text(text.0.into()),
            ScalarText::Owned(text) => Self::Text(text.0.into()),
        }
    }
}

/// Hex digit count for YAML double-quoted escape decoding.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct HexDigits(pub(super) u8);

/// Decoded Unicode scalar value from a hex escape.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct EscapedCodePoint(pub(super) u32);

/// Byte offsets of one canonicalized mapping entry `<canonical_key>:<canonical_val>`.
#[derive(Clone, Copy, Debug)]
pub(super) struct CanonicalMapEntry {
    /// Start offset relative to the enclosing mapping's `out_start`.
    pub(super) key_rel_start: ByteLen,
    /// Exclusive end offset of the key portion relative to `out_start`.
    pub(super) key_rel_end: ByteLen,
    /// Exclusive end offset of the full `<key>:<val>` entry relative to `out_start`.
    pub(super) entry_rel_end: ByteLen,
    /// Original source start byte of the entry for deterministic tie-breaking.
    pub(super) source_start: YamlBytePos,
}

/// Active mapping key byte range relative to the enclosing mapping output start.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeySpan {
    /// Inclusive key start byte offset relative to mapping output start.
    pub(super) start: ByteLen,
    /// Exclusive key end byte offset relative to mapping output start.
    pub(super) end: ByteLen,
}

/// Whether a sequence element is the first element emitted inside `[...]`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SeqPos {
    /// First element inside `[...]`, no leading comma.
    First,
    /// Subsequent element inside `[...]`, emit leading `,`.
    Rest,
}

/// One pending work item for strictly iterative O(1)-stack canonical YAML serialization.
#[derive(Clone, Copy)]
pub(super) enum CanonicalStep {
    /// Serialize a flat YAML AST node at this preorder index.
    Node(YamlNode),
    /// Stream the next direct child of a sequence (`child < subtree_end`) without allocating.
    SeqNext {
        /// Preorder handle of the next direct sequence child.
        child: YamlNode,
        /// Exclusive preorder end handle of the enclosing sequence.
        subtree_end: YamlNode,
        /// Whether this is the first emitted element.
        pos: SeqPos,
    },
    /// Stream the next direct entry of a mapping (`child < subtree_end`) without nested loops.
    MapNext {
        /// Preorder handle of the next direct child.
        child: YamlNode,
        /// Exclusive preorder end handle of the enclosing mapping.
        subtree_end: YamlNode,
        /// Mapping's `out` buffer start watermark.
        out_start: ByteLen,
        /// Mapping's `entries` stack watermark.
        entry_base: EntryIndex,
    },
    /// Record start of a mapping entry key.
    MarkKeyStart {
        /// Mapping's `out` buffer start watermark.
        out_start: ByteLen,
    },
    /// Record end of a mapping entry key and emit `:`.
    MarkKeyEnd {
        /// Mapping's `out` buffer start watermark.
        out_start: ByteLen,
    },
    /// Record completed `<canonical_key>:<canonical_val>` entry for sorting at mapping close.
    FinishEntry {
        /// Mapping's `out` buffer start watermark.
        out_start: ByteLen,
        /// Original source start byte offset of the entry.
        source_start: YamlBytePos,
    },
    /// Emit a literal delimiter or typed null marker.
    Literal(YamlSlice<'static>),
}

/// Reusable scratch buffers for iterative order-independent canonical mapping serialization.
pub(super) struct CanonicalScratch {
    /// Main canonical UTF-8 output buffer.
    pub(super) out: YamlTextBuffer,
    /// Stack of completed mapping entry ranges awaiting sorting at mapping close.
    pub(super) entries: Vec<CanonicalMapEntry>,
    /// Reusable temporary buffer holding the unsorted mapping slice during entry reordering.
    pub(super) reorder_buf: YamlTextBuffer,
}

/// Reusable per-file scratch buffers for iterative `expression_key` serialization.
pub(super) struct ExprKeyScratch {
    /// Canonical UTF-8 output, entry ranges, and reorder scratch.
    pub(super) canonical: CanonicalScratch,
    /// Explicit iterative LIFO step stack.
    pub(super) stack: Vec<CanonicalStep>,
    /// Stack of active key byte ranges for currently open nested mapping entries.
    pub(super) active_key_start: Vec<KeySpan>,
}

/// Compact 4-byte dense index into `PointerTable::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct PointerNodeIdx(pub(super) u32);

/// Compact 4-byte encoding of a parent pointer link (`POINTER_PARENT_ROOT` or `PointerNodeIdx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct CompactParent(pub(super) u32);

/// Compact 4-byte encoding of a node's pointer entry stored densely per flat YAML AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct CompactPointerEntry(pub(super) u32);

/// Hash key interning escaped RFC 6901 pointer segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct SegmentHash(pub(super) u64);

/// Compact 8-byte half-open UTF-8 byte range inside `PointerTable::segment_buf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SegmentRange {
    /// Inclusive start byte offset in `segment_buf`.
    pub(super) start: YamlBytePos,
    /// Exclusive end byte offset in `segment_buf`.
    pub(super) end: YamlBytePos,
}

/// Compact 16-byte segment node in the parent-linked RFC 6901 pointer tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PointerNode {
    /// Parent pointer node (or root sentinel).
    pub(super) parent: CompactParent,
    /// Interned escaped `"/<segment>"` slice inside `segment_buf`.
    pub(super) segment: SegmentRange,
    /// Total materialized UTF-8 byte length from root to this node.
    pub(super) total_len: YamlBytePos,
}

/// Immutable O(N) parent-linked RFC 6901 JSON Pointer lookup table indexed directly by `YamlNode`.
pub(super) struct PointerTable {
    /// Contiguous UTF-8 storage for all distinct interned escaped `"/<segment>"` slices.
    pub(super) segment_buf: FrozenText,
    /// Parent-linked segment tree (`O(N)` 16-byte nodes even for depth-N nested sequences).
    pub(super) nodes: Box<[PointerNode]>,
    /// Dense 4-byte slice indexed by preorder `YamlNode(idx)` storing each node's pointer entry.
    pub(super) by_node: Box<[CompactPointerEntry]>,
}

/// Reusable scratch buffers for on-demand pointer materialization without per-call allocation.
pub(super) struct PointerScratch {
    /// Bottom-up segment ranges collected from leaf to root, written in reverse.
    pub(super) segments: Vec<SegmentRange>,
    /// Reused UTF-8 materialization buffer.
    pub(super) output: YamlTextBuffer,
}

/// Closed outcome of looking up one YAML node's RFC 6901 JSON Pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PointerLookup<T> {
    /// Node kind is excluded from the JSON Pointer projection (e.g. anchor, tag, or directive).
    Absent,
    /// Node belongs to a mapping pair whose key cannot be represented as a JSON Pointer segment.
    Unrepresentable,
    /// Exact RFC 6901 JSON Pointer value produced by the caller's inspection closure.
    Found(T),
}

/// Borrowed YAML AST and metadata view for zero-cache lexical token queries.
#[derive(Clone, Copy)]
pub(super) struct TokenView<'a> {
    /// Flat preorder AST nodes.
    pub(super) nodes: &'a [FlatNode<YamlNodeKind, YamlField>],
    /// Sparse sorted per-node scalar/document auxiliary flags.
    pub(super) node_flags: &'a [YamlNodeFlagEntry],
    /// Sorted `#` comment spans captured during parsing.
    pub(super) comments: &'a [YamlCommentSpan],
    /// Borrowed UTF-8 YAML source text.
    pub(super) source: SourceText<'a>,
    /// Compact 4-byte bitset of YAML 1.2 lexical tokens observed during parsing.
    pub(super) present: YamlTokenPresence,
}
