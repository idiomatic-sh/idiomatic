//! Nominal types for the flat-preorder `ts_yaml` syntax-tree adapter.

use oxc_yaml_parser::Allocator;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SiblingEdges, TokenSignificance,
};
use ryo_language::{ByteSpan, KindBits, Offset, PointName};

/// Borrowed UTF-8 YAML source text (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Compact 1-byte YAML 1.2 AST production kind stored inside [`FlatYamlNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum FlatKind {
    /// Root YAML stream (`stream`).
    Stream,
    /// Single YAML document (`document`).
    Document,
    /// Block-style node wrapper carrying optional anchor/tag (`block-node`).
    BlockValue,
    /// Flow-style node wrapper carrying optional anchor/tag (`flow-node`).
    FlowValue,
    /// Block mapping (`block-mapping`).
    BlockMapping,
    /// Block mapping entry with `key` and `value` fields (`block-mapping-pair`).
    BlockMappingPair,
    /// Block sequence (`block-sequence`).
    BlockSequence,
    /// Block sequence entry (`block-sequence-item`).
    BlockSequenceItem,
    /// Literal (`|`) or folded (`>`) block scalar (`block-scalar`).
    BlockScalar,
    /// Flow mapping `{ ... }` (`flow-mapping`).
    FlowMapping,
    /// Flow mapping entry with `key` and `value` fields (`flow-pair`).
    FlowPair,
    /// Flow sequence `[ ... ]` (`flow-sequence`).
    FlowSequence,
    /// Unquoted plain scalar wrapper (`plain-scalar`).
    PlainScalar,
    /// Single-quoted scalar `'...'` (`single-quote-scalar`).
    SingleQuoteScalar,
    /// Double-quoted scalar `"..."` (`double-quote-scalar`).
    DoubleQuoteScalar,
    /// Boolean plain scalar (`boolean-scalar`).
    BooleanScalar,
    /// Floating-point plain scalar (`float-scalar`).
    FloatScalar,
    /// Integer plain scalar (`integer-scalar`).
    IntegerScalar,
    /// Null plain scalar (`null-scalar`).
    NullScalar,
    /// String plain scalar (`string-scalar`).
    StringScalar,
    /// Escape sequence inside a quoted scalar (`escape-sequence`).
    EscapeSequence,
    /// Alias reference `*name` (`alias`).
    Alias,
    /// Alias identifier (`alias-name`).
    AliasName,
    /// Anchor definition `&name` (`anchor`).
    Anchor,
    /// Anchor identifier (`anchor-name`).
    AnchorName,
    /// Explicit YAML tag `!tag` (`tag`).
    Tag,
    /// `%YAML` directive (`yaml-directive`).
    YamlDirective,
    /// Version argument of `%YAML` (`yaml-version`).
    YamlVersion,
    /// `%TAG` directive (`tag-directive`).
    TagDirective,
    /// Handle argument of `%TAG` (`tag-handle`).
    TagHandle,
    /// Prefix argument of `%TAG` (`tag-prefix`).
    TagPrefix,
    /// Reserved directive (`reserved-directive`).
    ReservedDirective,
    /// Reserved directive name (`directive-name`).
    DirectiveName,
    /// Reserved directive parameter (`directive-parameter`).
    DirectiveParameter,
}

/// Compact 1-byte structural field role stored inside [`FlatYamlNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum FlatField {
    /// Unnamed positional child.
    None,
    /// Mapping pair key child (`block-mapping-pair.key`, `flow-pair.key`).
    Key,
    /// Mapping pair value child (`block-mapping-pair.value`, `flow-pair.value`).
    Value,
}

/// Compact 1-byte auxiliary scalar/document metadata stored inside [`FlatYamlNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum NodeFlags {
    /// No special decoding or marker flag.
    Plain,
    /// Quoted scalar contains escape sequences (`\` or `''`) needing on-demand decoding.
    Escaped,
    /// Plain scalar spans multiple lines and requires YAML 1.2 line folding.
    Multiline,
    /// Document contains an explicit `---` start marker.
    DocHasStart,
    /// Document contains an explicit `...` end marker.
    DocHasEnd,
    /// Document contains both `---` and `...` markers.
    DocHasBoth,
}

/// Compact 16-byte flat preorder YAML AST node stored in a single contiguous worker buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatYamlNode {
    /// Post-BOM inclusive start byte offset in source text.
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset in source text.
    pub(super) end: u32,
    /// Exclusive preorder node index marking the end of this node's subtree.
    pub(super) subtree_end: u32,
    /// Concrete YAML AST production kind.
    pub(super) kind: FlatKind,
    /// Incoming structural field from the parent production.
    pub(super) field: FlatField,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(super) edges: SiblingEdges,
    /// Auxiliary scalar/document metadata.
    pub(super) flags: NodeFlags,
}

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into the flat preorder node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlNode(pub(crate) u32);

/// Post-BOM byte range of a `#` comment preserved during parsing for lazy `comments()` and token scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommentSpan {
    /// Post-BOM inclusive start byte offset (at `#`).
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset.
    pub(super) end: u32,
}

/// Precomputed YAML 1.2 block-scalar header and content geometry indexed by flat node index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockScalarInfo {
    /// Preorder index of the `FlatKind::BlockScalar` node.
    pub(super) node_idx: u32,
    /// Block scalar folding style (`|` literal vs `>` folded).
    pub(super) style: BlockStyle,
    /// Block scalar chomping indicator (`-` strip, default clip, `+` keep).
    pub(super) chomp: BlockChomp,
    /// Column the content lines are indented to (including any explicit `1..=9` indicator).
    pub(super) content_indent: u32,
    /// Post-BOM byte offset immediately after the header line break.
    pub(super) content_start: u32,
    /// Post-BOM byte offset immediately after the last non-empty content character.
    pub(super) content_end: u32,
}

/// One lazily materialized YAML lexical token in post-BOM source byte order.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScannedYamlToken {
    /// Post-BOM inclusive start byte offset.
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset.
    pub(super) end: u32,
    /// Vocabulary kind bits for this lexical token.
    pub(super) kind: KindBits,
    /// Whether this token is significant or comment/whitespace trivia.
    pub(super) significance: TokenSignificance,
}

/// Lazily materialized lexical tokens and exact `KindMask` for one YAML file.
pub(super) struct LazyYamlTokens {
    /// All lexical tokens and comments in source byte order.
    pub(super) tokens: Box<[ScannedYamlToken]>,
    /// Exact bitset of lexical token kinds (including whitespace) present in the file.
    pub(super) token_kinds: KindMask,
}

/// Reusable worker-local `oxc_yaml_parser::Allocator` slot.
pub(crate) enum AllocatorSlot {
    /// Arena has not been initialized yet on this worker.
    Uninitialized,
    /// Reusable bump arena ready for the next YAML parse.
    Ready(Allocator),
}

/// Reusable flat-AST output buffers populated during iterative lowering.
pub(crate) struct FlatTreeBuffers {
    /// Reusable flat preorder YAML AST node arena shrunk to a bounded cap between files.
    pub(crate) nodes: Vec<FlatYamlNode>,
    /// Reusable side-table of block scalar metadata sorted by `node_idx`.
    pub(crate) block_scalars: Vec<BlockScalarInfo>,
    /// Reusable post-BOM `#` comment spans captured during parsing.
    pub(crate) comment_spans: Vec<CommentSpan>,
}

/// Per-worker reusable parser arena and bounded flat-AST storage for `ts_yaml`.
pub(crate) struct TsYamlStorage {
    /// Lazily initialized bump arena reused across files up to `ALLOCATOR_RETAIN_BYTES`.
    pub(crate) allocator: AllocatorSlot,
    /// Reusable flat preorder AST, block-scalar, and comment-span buffers.
    pub(crate) flat: FlatTreeBuffers,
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
    pub(super) nodes: &'ast [FlatYamlNode],
    /// Precomputed block-scalar metadata sorted by `node_idx`.
    pub(super) block_scalars: &'ast [BlockScalarInfo],
    /// Post-BOM `#` comment spans captured during parsing.
    pub(super) comment_spans: &'ast [CommentSpan],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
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
    /// Parse and lower one YAML file into the flat preorder node buffer.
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
    /// Property does not apply to this node.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
    Overflow,
}

/// Outcome of searching for a single child node index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChildHit {
    /// Found child at `(node_idx, kind)`.
    Found(u32, FlatKind),
    /// No matching child exists.
    Absent,
}

/// Borrowed or heap-decoded UTF-8 text of a YAML scalar.
#[derive(Clone, Debug)]
pub(super) enum ScalarText<'a> {
    /// Zero-copy slice directly into the source buffer.
    Borrowed(&'a str),
    /// Heap-allocated decoded text for escape sequences or block scalars.
    Owned(String),
}

impl ScalarText<'_> {
    /// View the decoded scalar text as a UTF-8 string slice.
    #[inline]
    pub(super) fn as_str(&self) -> &str {
        match self {
            Self::Borrowed(text) => text,
            Self::Owned(text) => text.as_str(),
        }
    }

    /// Convert into a `SyntaxValue::Text` without an intermediate allocation for borrowed slices.
    #[inline]
    pub(super) fn into_syntax_value(
        self,
    ) -> ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue {
        match self {
            Self::Borrowed(text) => {
                ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue::Text(text.into())
            }
            Self::Owned(text) => {
                ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue::Text(text.into())
            }
        }
    }
}

/// Hex digit count for YAML double-quoted escape decoding.
#[derive(Clone, Copy, Debug)]
pub(super) struct HexDigits(pub(super) u8);

/// Decoded Unicode scalar value from a hex escape.
#[derive(Clone, Copy, Debug)]
pub(super) struct EscapedCodePoint(pub(super) u32);

/// YAML block scalar folding style (`|` literal vs `>` folded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockStyle {
    /// Literal block scalar `|`.
    Literal,
    /// Folded block scalar `>`.
    Folded,
}

/// YAML block scalar chomping indicator (`-` strip, `+` keep, default clip).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockChomp {
    /// Strip all trailing line breaks (`-`).
    Strip,
    /// Retain a single trailing line break (default).
    Clip,
    /// Keep all trailing line breaks (`+`).
    Keep,
}
