//! Nominal types for the zero-copy `ts_yaml` syntax-tree adapter.

use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::num::NonZeroU16;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset, PointName};
use std::sync::Arc;
use tree_sitter::{Node as TsNode, Parser};

/// Borrowed UTF-8 YAML source text (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Zero-copy `SyntaxTreeServicePort::Node` handle wrapping a `tree_sitter::Node`.
#[derive(Clone, Copy)]
pub(crate) struct YamlNode<'tree> {
    /// Native `tree-sitter-yaml` node handle.
    pub(crate) inner: TsNode<'tree>,
    /// Incoming structural field code from the parent production.
    pub(crate) field: FieldCode,
    /// O(1) sibling boundary edges resolved at traversal or child-enumeration time.
    pub(crate) edges: SiblingEdges,
}

impl PartialEq for YamlNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.inner.id() == other.inner.id()
    }
}

impl Eq for YamlNode<'_> {}

/// Classification of a `tree-sitter-yaml` symbol ID as an AST production.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MappedNode {
    /// Concrete YAML AST production.
    Known(Node),
    /// Non-AST token, trivia, or hidden symbol.
    NotNode,
}

/// Optional `tree-sitter` field ID indexed by Ryo `FieldCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MappedTsField {
    /// No `tree-sitter` field maps to this code.
    Absent,
    /// `tree-sitter` field ID for direct child lookup.
    Present(NonZeroU16),
}

/// Raw `tree-sitter-yaml` symbol ID for `#` comment nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CommentKindId(pub(super) u16);

/// Precomputed O(1) lookup tables mapping `tree-sitter-yaml` symbols and fields to Ryo codes.
#[derive(Debug)]
pub(super) struct YamlGrammarTables {
    /// Map `ts_kind_id -> MappedNode`.
    pub(super) node_by_id: Box<[MappedNode]>,
    /// Map `ts_kind_id -> Flag::Raised` when the production is a pure leaf AST node.
    pub(super) leaf_by_id: Box<[Flag]>,
    /// Map `ts_kind_id -> Token` for unnamed tokens and `comment`.
    pub(super) token_by_id: Box<[Token]>,
    /// Map `ts_field_id -> FieldCode`.
    pub(super) field_by_ts_id: Box<[FieldCode]>,
    /// Map `FieldCode -> MappedTsField`.
    pub(super) ts_field_by_code: Box<[MappedTsField]>,
    /// Raw `tree-sitter` symbol ID of `comment`.
    pub(super) comment_kind_id: CommentKindId,
    /// Raw `tree-sitter` field ID of `key`.
    pub(super) key_field_id: u16,
    /// Raw `tree-sitter` field ID of `value`.
    pub(super) value_field_id: u16,
}

/// Reusable worker-local `tree_sitter::Parser` slot.
pub(crate) enum ParserSlot {
    /// Parser has not been initialized yet on this worker.
    Uninitialized,
    /// Configured `tree-sitter-yaml` parser ready for reuse.
    Ready(Parser),
}

/// Per-worker reusable parser storage for `ts_yaml`.
pub(crate) struct TsYamlStorage {
    /// Lazily initialized `tree-sitter-yaml` parser.
    pub(crate) parser: ParserSlot,
}

/// Input bundle constructing a borrowed `TsYamlTreeService` for one parsed file.
pub(super) struct TsYamlTreeInput<'tree, I> {
    /// Root `stream` node handle.
    pub(super) root: TsNode<'tree>,
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'tree>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Shared O(1) grammar lookup tables.
    pub(super) tables: &'tree Arc<YamlGrammarTables>,
    /// Worker instrumentation kit.
    pub(super) instruments: &'tree I,
}

/// Cursor walk step direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalkStep {
    /// Attempt to descend into the current node's first child.
    Descend,
    /// Advance to the next sibling or unwind to the parent.
    Advance,
}

/// Result of advancing a `TreeCursor` one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CursorStep {
    /// Cursor now rests on an unvisited child or sibling node.
    AtNode,
    /// Cursor finished a parent's children and returned to that parent.
    LeaveParent,
    /// Traversal has returned past the root and finished.
    Done,
}

/// Whether an AST child production has already been seen under the active parent frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SiblingSeen {
    /// No AST child production has been visited under this parent yet.
    None,
    /// At least one AST child production has already been visited under this parent.
    Seen,
}

/// Stack entry recording whether `visitor.leave` must fire when leaving a parent frame.
#[derive(Clone, Copy)]
pub(super) enum FrameLeave<'tree> {
    /// Parent was traversed with `DescendOnly`; no `leave` callback needed.
    None,
    /// Parent received `enter` and requires a matching `leave`.
    Leave(YamlNode<'tree>),
}

/// Parent traversal frame pairing balanced leave handling with preceding-sibling state.
#[derive(Clone, Copy)]
pub(super) struct WalkFrame<'tree> {
    /// Balanced leave action fired when exiting this parent.
    pub(super) leave: FrameLeave<'tree>,
    /// Whether an AST child has already been visited under this parent.
    pub(super) seen_child: SiblingSeen,
}

/// Outcome of entering the root production in `TsYamlPreorderWalkService::run`.
#[derive(Clone, Copy)]
pub(super) enum RootEntry<'tree> {
    /// Traversal should stop immediately without descending into root children.
    Skip,
    /// Traversal should descend with the given root leave action pushed on the stack.
    Descend(FrameLeave<'tree>),
}

/// Exclusive measurement points owned by `ts_yaml`.
#[derive(Clone, Copy, Debug)]
pub(super) enum TsYamlPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one YAML file via `tree-sitter-yaml`.
    Parse,
    /// Lazily collect `#` comments on demand.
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

/// Explicit or auto-detected block scalar indentation width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockIndent {
    /// Auto-detect from first non-empty content line.
    Auto,
    /// Explicit indentation indicator (`1`..=`9`).
    Explicit(usize),
}
