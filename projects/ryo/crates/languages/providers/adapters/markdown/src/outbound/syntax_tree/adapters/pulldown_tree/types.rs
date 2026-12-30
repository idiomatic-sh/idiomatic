//! Plain data types for the `pulldown-cmark` syntax-tree adapter.

use crate::domain::nodes::types::Node;
use core::borrow::Borrow;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeOperator, SyntaxToken};
use ryo_language::{ByteSpan, FieldCode, Offset, PointName};

/// Disjoint measurement points owned by the `pulldown-cmark` adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MarkdownPoint {
    /// Per-worker parser storage allocation.
    Storage,
    /// Immutable provider capability reporting.
    Capabilities,
    /// Behavioral identity digest reporting.
    ProviderIdentity,
    /// Document parsing with `pulldown-cmark`.
    Parse,
    /// Lazy lexical token extraction.
    Tokens,
    /// Lazy HTML comment table extraction.
    Comments,
}

impl From<MarkdownPoint> for PointName {
    fn from(point: MarkdownPoint) -> Self {
        match point {
            MarkdownPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            MarkdownPoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            MarkdownPoint::ProviderIdentity => {
                concat!(module_path!(), stringify!(.), stringify!(provider_identity)).into()
            }
            MarkdownPoint::Parse => {
                concat!(module_path!(), stringify!(.), stringify!(parse)).into()
            }
            MarkdownPoint::Tokens => {
                concat!(module_path!(), stringify!(.), stringify!(tokens)).into()
            }
            MarkdownPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
        }
    }
}

/// Borrowed UTF-8 Markdown source text after any leading BOM.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MdSource<'a>(pub &'a str);

/// Borrowed slice into `MdStorage::text_buf` or raw Markdown source.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MdSlice<'a>(pub &'a str);

/// Reusable contiguous string buffer owned by worker storage.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct MdTextBuffer(pub String);

/// Accumulated plain text inside an enclosing heading, link, or image container.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct PlainTextBuffer(pub String);

/// Case-folded and whitespace-collapsed `CommonMark` reference or footnote label.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NormalizedLabel(pub String);

impl Borrow<str> for NormalizedLabel {
    #[inline]
    fn borrow(&self) -> &str {
        self.0.as_str()
    }
}

/// Borrowed HTML element tag name slice extracted from raw HTML.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HtmlTagName<'a>(pub &'a str);

/// Byte offset inside the BOM-stripped UTF-8 Markdown source.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SourcePos(pub usize);

/// Full validated byte length of the UTF-8 Markdown source including any leading BOM.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceLen(pub Offset);

/// Arithmetic overflow when converting a byte offset into a BOM-shifted `Offset`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OffsetOverflow(pub SourcePos);

/// Byte offset inside `MdStorage::text_buf`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextBytePos(pub u32);

/// Dense index into `MdStorage::tokens`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MdTokenIndex(pub u32);

/// Zero-copy opaque handle identifying one node in `MdStorage::nodes`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MdNode(pub u32);

/// Integer fact value stored on a Markdown AST node record.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NumericVal(pub i64);

/// Reference-use count stored on link/footnote definitions and reference maps.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RefCount(pub i64);

/// Step counter tracking linear-time traversal work in tests.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepCount(pub usize);

/// Nesting depth of `DescendStructuralOnly` frames during preorder traversal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StructuralDepth(pub usize);

/// Starting ordinal of an ordered Markdown list (`u64` from `pulldown-cmark`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ListOrdinal(pub u64);

/// Delimiter byte length (`1` for emphasis, `2` for strong emphasis).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DelimLen(pub usize);

/// Number of columns declared in a GFM table header.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TableColumns(pub usize);

/// Number of enclosing `Blockquote` ancestors during token extraction.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BlockquoteDepth(pub usize);

/// Total count of nodes in the parsed Markdown arena.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MdNodeCount(pub usize);

/// Slice-local byte position during HTML comment or line scanning.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LocalPos(pub usize);

/// Optional dense node handle into `MdStorage::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NodeLink {
    /// No linked node (root parent, leaf child, or boundary sibling).
    None,
    /// Dense handle into `MdStorage::nodes`.
    Node(MdNode),
}

/// Optional byte range inside `MdStorage::text_buf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextRange {
    /// Fact text is absent for this node.
    Absent,
    /// Half-open UTF-8 byte range inside `MdStorage::text_buf`.
    Present {
        /// Inclusive byte start.
        start: TextBytePos,
        /// Exclusive byte end.
        end: TextBytePos,
    },
}

/// Optional integer fact stored directly on a node record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumericFact {
    /// No numeric value applies to this node.
    Absent,
    /// Integer value (heading level 1..6, ordered list number, table column/cell count, fence width).
    Value(NumericVal),
}

/// Optional reference-read count stored on definition nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadCount {
    /// Not a reference definition node.
    Absent,
    /// Exact number of references resolving to this definition.
    Count(RefCount),
}

/// Dense range of direct lexical tokens in `MdStorage::tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenRange {
    /// Inclusive start index in `MdStorage::tokens`.
    pub start: MdTokenIndex,
    /// Exclusive end index in `MdStorage::tokens`.
    pub end: MdTokenIndex,
}

/// Contiguous bucketed direct tokens paired with per-node owner ranges.
#[derive(Debug)]
pub(super) struct BucketedTokens {
    /// Contiguous direct tokens grouped by owner node index.
    pub tokens: Box<[SyntaxToken]>,
    /// Per-node slice ranges into `tokens`, indexed by `MdNode.0`.
    pub ranges: Box<[TokenRange]>,
}

/// Flat arena record for one Markdown AST production.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MdNodeRecord {
    /// Markdown AST production kind.
    pub kind: Node,
    /// Incoming grammar field role from parent.
    pub field: FieldCode,
    /// Half-open UTF-8 byte span in original file bytes (including BOM shift).
    pub span: ByteSpan,
    /// Direct syntax delimiter or form operator when present.
    pub operator: NodeOperator,
    /// Primary name text (`StaticName` fact) in `MdStorage::text_buf`.
    pub static_name: TextRange,
    /// Secondary decoded text (`StringDecoded` fact) in `MdStorage::text_buf`.
    pub decoded_text: TextRange,
    /// Qualified or reference label (`QualifiedName` fact) in `MdStorage::text_buf`.
    pub qualified_name: TextRange,
    /// Optional numeric fact (`NumericValue`).
    pub numeric_value: NumericFact,
    /// Optional reference-read count (`BindingReads`) on definitions.
    pub binding_reads: ReadCount,
    /// First direct child production.
    pub first_child: NodeLink,
    /// Last direct child production.
    pub last_child: NodeLink,
    /// Preceding sibling production in parent's child list.
    pub prev_sibling: NodeLink,
    /// Following sibling production in parent's child list.
    pub next_sibling: NodeLink,
}

/// Lazily materialized per-node direct lexical tokens and token-kind bitset.
#[derive(Debug)]
pub(super) struct LazyMdTokens {
    /// Contiguous direct tokens grouped by owner node index.
    pub tokens: Box<[SyntaxToken]>,
    /// Per-node slice ranges into `tokens`, indexed by `MdNode.0`.
    pub ranges: Box<[TokenRange]>,
    /// Exact bitset of lexical token kinds present in the document.
    pub token_kinds: KindMask,
    /// Test-only sibling-step counter for linear blank-line ownership verification.
    #[cfg(test)]
    pub blank_line_steps: StepCount,
}

/// Unsorted direct token tagged with its owning `MdNode` during parsing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OwnedToken {
    /// Owning production handle in `MdStorage::nodes`.
    pub owner: MdNode,
    /// Lexical token record.
    pub token: SyntaxToken,
}

/// Active container frame tracked while building the arena from `pulldown-cmark` events.
#[derive(Debug)]
pub(crate) struct OpenFrame {
    /// Node handle in `MdStorage::nodes`.
    pub node: MdNode,
    /// Node kind.
    pub kind: Node,
    /// Accumulated plain text for headings, links, and images.
    pub plain_text: PlainTextBuffer,
}

/// Verbatim byte interval whose internal blank lines are content, not structural blank lines.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VerbatimSpan {
    /// Inclusive start byte offset in BOM-stripped source.
    pub start: SourcePos,
    /// Exclusive end byte offset in BOM-stripped source.
    pub end: SourcePos,
}

/// Deferred link reference definition gathered from `pulldown-cmark::RefDefs`.
#[derive(Debug)]
pub(crate) struct PendingLinkDef {
    /// Normalized case-folded label.
    pub label: NormalizedLabel,
    /// Interned destination URL range inside `MdStorage::text_buf`.
    pub dest: TextRange,
    /// Start byte offset in BOM-stripped source.
    pub start: SourcePos,
    /// Exclusive end byte offset in BOM-stripped source.
    pub end: SourcePos,
}

/// Reusable worker-local parse arena retained across Markdown files.
#[derive(Debug)]
pub(crate) struct MdStorage {
    /// Flat preorder node records for the current file.
    pub(crate) nodes: Vec<MdNodeRecord>,
    /// Interned fact text buffer for the current file.
    pub(crate) text_buf: MdTextBuffer,
    /// Scratch open-node stack during `pulldown-cmark` event streaming.
    pub(crate) open_stack: Vec<OpenFrame>,
    /// Verbatim ranges (code blocks, HTML blocks, front matter) for blank-line filtering.
    pub(crate) verbatim_spans: Vec<VerbatimSpan>,
    /// Reference-use counts keyed by lowercased `CommonMark` link label.
    pub(crate) link_ref_counts: FxHashMap<NormalizedLabel, RefCount>,
    /// Reference-use counts keyed by lowercased footnote label.
    pub(crate) footnote_ref_counts: FxHashMap<NormalizedLabel, RefCount>,
    /// Deferred link definitions from `pulldown-cmark::RefDefs`.
    pub(crate) link_defs: Vec<PendingLinkDef>,
    /// Test-only sibling-step counter for linear link-definition insertion verification.
    #[cfg(test)]
    pub(crate) link_def_steps: StepCount,
}

/// Inputs bundled to construct a borrowed `MdTreeService` through `TreeSession`.
pub(super) struct MdTreeInput<'a, I> {
    /// Borrowed flat node records.
    pub nodes: &'a [MdNodeRecord],
    /// Borrowed verbatim block spans for lazy blank-line filtering.
    pub verbatim_spans: &'a [VerbatimSpan],
    /// Borrowed interned fact text buffer.
    pub text_buf: MdSlice<'a>,
    /// Borrowed UTF-8 Markdown source text after optional BOM.
    pub source: MdSource<'a>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Exact absent AST production-kind bitset for this file.
    pub absent_nodes: KindMask,
    /// Exclusive worker instrumentation kit.
    pub instruments: &'a I,
}

/// Balanced leave action tracked on the preorder traversal stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameLeave {
    /// No `enter` callback was emitted for this ancestor.
    None,
    /// Call `visitor.leave(node)` when leaving this ancestor.
    Leave(MdNode),
    /// Restore `DescendStructuralOnly` depth and call `visitor.leave(node)` when leaving this ancestor.
    LeaveStructural(MdNode),
}

/// Explicit traversal stack frame for zero-allocation preorder walk over `MdNodeRecord`s.
#[derive(Clone, Copy, Debug)]
pub(super) struct WalkFrame {
    /// Next sibling node to visit after returning from this parent.
    pub next: NodeLink,
    /// Leave notification to emit when closing this parent.
    pub leave: FrameLeave,
}

/// Outcome of scanning a single-child field lookup.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleFieldMatch {
    /// No direct child matched the requested field.
    Absent,
    /// Exactly one direct child matched so far.
    Single(MdNode),
}

/// Local outcome when resolving an optional syntax property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Property does not apply to this node or token.
    Inapplicable,
}

/// Whether the parser is currently inside a verbatim leaf block whose inner text events are body lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VerbatimMode {
    /// Normal structural parsing.
    Normal,
    /// Inside `FencedCodeBlock` or `IndentedCodeBlock`.
    CodeBlock,
    /// Inside `HtmlBlock`.
    HtmlBlock,
    /// Inside `FrontMatter`.
    FrontMatter,
}

/// Classification of an HTML snippet's leading tag name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HtmlTagMatch<'a> {
    /// No opening HTML element tag (comment, declaration, processing instruction, or closing tag).
    None,
    /// Opening element tag name slice (e.g. `div`, `br`).
    Element(HtmlTagName<'a>),
}

/// Split structural byte positions of an ATX heading line (`CommonMark` §4.2).
pub(super) struct AtxParts {
    /// Start byte of opening `#` sequence (relative to `source`).
    pub(super) open_start: SourcePos,
    /// Exclusive end byte of opening `#` sequence.
    pub(super) open_end: SourcePos,
    /// Start byte of trimmed heading content.
    pub(super) content_start: SourcePos,
    /// Exclusive end byte of trimmed heading content.
    pub(super) content_end: SourcePos,
    /// Optional closing `#` sequence span (both equal when open ATX).
    pub(super) close_start: SourcePos,
    /// Exclusive end byte of optional closing `#` sequence.
    pub(super) close_end: SourcePos,
}

/// Opening line structural spans for a `FencedCodeBlock`.
pub(super) struct FenceOpenParts {
    /// Start of opening fence sequence.
    pub(super) fence_start: SourcePos,
    /// Exclusive end of opening fence sequence.
    pub(super) fence_end: SourcePos,
    /// Start of trimmed info string (equals `info_end` when absent).
    pub(super) info_start: SourcePos,
    /// Exclusive end of trimmed info string.
    pub(super) info_end: SourcePos,
    /// Exclusive end of the opening fence line (after `\n` if present).
    pub(super) after_open_line: SourcePos,
}
