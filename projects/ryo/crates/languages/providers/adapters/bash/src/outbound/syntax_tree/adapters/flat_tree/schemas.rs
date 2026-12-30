//! Pure flat-node helpers, checked coordinate conversions, and bounded storage management.

use super::constants::{
    COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP,
    NODES_RETAIN_CAP, TOKENS_RETAIN_CAP,
};
use super::types::{
    BashBytePos, BashNode, BashTextSlice, CommentSpan, FlatBashNode, FlatTreeStorage, LeafToken,
    NodeIdx, OpToken, OperatorLookup, OptionalIdx, SourceText,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, OperatorTag,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Construct empty worker-local pure-Rust parser and flat-AST storage with zero initial heap.
pub(super) const fn new_storage<F>() -> FlatTreeStorage<F> {
    FlatTreeStorage {
        nodes: Vec::new(),
        tokens: Vec::new(),
        draft: Vec::new(),
        frames: Vec::new(),
        comment_spans: Vec::new(),
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Clear and cap all bounded worker storage buffers between files.
pub(super) fn reset_storage<F>(storage: &mut FlatTreeStorage<F>) {
    storage.nodes.clear();
    if storage.nodes.capacity() > NODES_RETAIN_CAP {
        storage.nodes.shrink_to(NODES_RETAIN_CAP);
    }
    storage.tokens.clear();
    if storage.tokens.capacity() > TOKENS_RETAIN_CAP {
        storage.tokens.shrink_to(TOKENS_RETAIN_CAP);
    }
    storage.draft.clear();
    if storage.draft.capacity() > DRAFT_RETAIN_CAP {
        storage.draft.shrink_to(DRAFT_RETAIN_CAP);
    }
    storage.frames.clear();
    if storage.frames.capacity() > FRAMES_RETAIN_CAP {
        storage.frames.shrink_to(FRAMES_RETAIN_CAP);
    }
    storage.comment_spans.clear();
    if storage.comment_spans.capacity() > COMMENTS_RETAIN_CAP {
        storage.comment_spans.shrink_to(COMMENTS_RETAIN_CAP);
    }
    storage.comments.clear();
    if storage.comments.capacity() > COMMENTS_RETAIN_CAP {
        storage.comments.shrink_to(COMMENTS_RETAIN_CAP);
    }
    storage.diagnostics.clear();
    if storage.diagnostics.capacity() > DIAGNOSTICS_RETAIN_CAP {
        storage.diagnostics.shrink_to(DIAGNOSTICS_RETAIN_CAP);
    }
}

/// Checked conversion from `usize` byte length or node index to `u32`.
#[inline]
pub(super) fn checked_u32(value: usize) -> Result<u32, WalkError> {
    match u32::try_from(value) {
        Ok(narrow) => Ok(narrow),
        Err(_) => Err(WalkError::Library),
    }
}

/// Validate that the full source byte length fits in `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    checked_u32(total_bytes).map(Offset::from)
}

/// Convert a validated `u32` index or byte offset into `usize`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "Bash u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert a validated `usize` byte offset (bounded by `validate_source_len`) into `Offset`.
#[inline]
pub(super) fn to_offset(byte_pos: usize) -> Offset {
    if let Ok(narrow) = u32::try_from(byte_pos) {
        return Offset::from(narrow);
    }
    assert!(
        u32::try_from(byte_pos).is_ok(),
        "Bash offset {byte_pos} exceeded u32::MAX despite open_tree length check"
    );
    std::process::abort()
}

/// Convert a validated `usize` byte position into `BashBytePos`.
#[inline]
pub(super) fn to_byte_pos(byte_pos: usize) -> BashBytePos {
    BashBytePos(to_offset(byte_pos).0)
}

/// Raw byte range converted into a checked `ByteSpan`.
pub(super) struct ByteRangeSpanSchema {
    /// Inclusive start byte offset.
    pub(super) start: usize,
    /// Exclusive end byte offset.
    pub(super) end: usize,
}

impl From<ByteRangeSpanSchema> for ByteSpan {
    fn from(schema: ByteRangeSpanSchema) -> Self {
        Self {
            start: to_offset(schema.start),
            end: to_offset(schema.end),
        }
    }
}

/// Look up a validated `FlatBashNode` by `BashNode`, failing loudly if out of bounds.
#[inline]
pub(super) fn require_node(nodes: &[FlatBashNode], node: BashNode) -> FlatBashNode {
    let idx = u32_to_usize(node.0);
    if let Some(&flat) = nodes.get(idx) {
        return flat;
    }
    assert!(
        idx < nodes.len(),
        "invalid BashNode({idx}) outside validated arena length {}",
        nodes.len()
    );
    std::process::abort()
}

/// Vocabulary `KindBits` of a concrete Bash AST `Node`.
#[inline]
pub(super) fn node_kind_bits(kind: Node) -> KindBits {
    syntax_types::kind_bits(Kind::Node(kind))
}

/// Whether `kind` is guaranteed to have zero child AST productions.
#[inline]
pub(super) const fn is_leaf(kind: Node) -> Flag {
    if matches!(
        kind,
        Node::AnsiCString
            | Node::ExtglobPattern
            | Node::FileDescriptor
            | Node::HeredocContent
            | Node::HeredocEnd
            | Node::HeredocStart
            | Node::RawString
            | Node::Regex
            | Node::SpecialVariableName
            | Node::StringContent
            | Node::TestOperator
            | Node::VariableName
            | Node::Word
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lexical `Token` kind emitted inside `tokens()` for a leaf AST node carrying lexical content.
#[inline]
pub(super) fn leaf_token(kind: Node) -> LeafToken {
    let tok = match kind {
        Node::Word => Token::WordLex,
        Node::RawString => Token::RawStringLex,
        Node::AnsiCString => Token::AnsiCStringLex,
        Node::StringContent => Token::StringContentLex,
        Node::VariableName => Token::VariableNameLex,
        Node::SpecialVariableName => Token::SpecialVariableNameLex,
        Node::TestOperator => Token::TestOperatorLex,
        Node::Regex => Token::RegexLex,
        Node::ExtglobPattern => Token::ExtglobPatternLex,
        Node::FileDescriptor => Token::FileDescriptorLex,
        Node::HeredocStart => Token::HeredocStartLex,
        Node::HeredocContent => Token::HeredocContentLex,
        Node::HeredocEnd => Token::HeredocEndLex,
        Node::Number => Token::NumberLex,
        Node::Program
        | Node::ArithmeticExpansion
        | Node::Array
        | Node::BinaryExpression
        | Node::BraceExpression
        | Node::CStyleForStatement
        | Node::CaseItem
        | Node::CaseStatement
        | Node::Command
        | Node::CommandName
        | Node::CommandSubstitution
        | Node::CompoundStatement
        | Node::Concatenation
        | Node::DeclarationCommand
        | Node::DoGroup
        | Node::ElifClause
        | Node::ElseClause
        | Node::Expansion
        | Node::FileRedirect
        | Node::ForStatement
        | Node::FunctionDefinition
        | Node::HeredocBody
        | Node::HeredocRedirect
        | Node::HerestringRedirect
        | Node::IfStatement
        | Node::List
        | Node::NegatedCommand
        | Node::ParenthesizedExpression
        | Node::Pipeline
        | Node::PostfixExpression
        | Node::ProcessSubstitution
        | Node::RedirectedStatement
        | Node::SimpleExpansion
        | Node::String
        | Node::Subscript
        | Node::Subshell
        | Node::TernaryExpression
        | Node::TestCommand
        | Node::TranslatedString
        | Node::UnaryExpression
        | Node::UnsetCommand
        | Node::VariableAssignment
        | Node::VariableAssignments
        | Node::WhileStatement => return LeafToken::Absent,
    };
    LeafToken::Present(syntax_types::kind_bits(Kind::Token(tok)))
}

/// Half-open UTF-8 byte span of `flat`, returning `0..source_len` on the root `Program`.
#[inline]
pub(super) fn flat_span(flat: FlatBashNode, source_len: Offset) -> ByteSpan {
    if flat.kind == Node::Program {
        return ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        };
    }
    ByteSpan {
        start: Offset::from(flat.start.0),
        end: Offset::from(flat.end.0),
    }
}

/// Borrow the validated UTF-8 source slice covered by `flat`, failing loudly on invariant break.
#[inline]
pub(super) fn flat_text(flat: FlatBashNode, source: SourceText<'_>) -> BashTextSlice<'_> {
    span_text(flat.start, flat.end, source)
}

/// Borrow the validated UTF-8 source slice covered by `start..end`, failing loudly on invariant break.
#[inline]
pub(super) fn span_text(
    start: BashBytePos,
    end: BashBytePos,
    source: SourceText<'_>,
) -> BashTextSlice<'_> {
    let start_idx = u32_to_usize(start.0);
    let end_idx = u32_to_usize(end.0);
    if let Some(slice) = source.0.get(start_idx..end_idx) {
        return BashTextSlice(slice);
    }
    assert!(
        source.0.get(start_idx..end_idx).is_some(),
        "invalid validated Bash byte span {start_idx}..{end_idx} in source of length {}",
        source.0.len()
    );
    std::process::abort()
}

/// Resolve the direct operator descriptor of `flat`.
#[inline]
pub(super) fn operator_lookup(flat: FlatBashNode) -> OperatorLookup {
    match flat.op {
        OpToken::Absent => OperatorLookup::Absent,
        OpToken::Tok {
            kind,
            field,
            start,
            end,
        } => OperatorLookup::Found {
            kind: syntax_types::kind_bits(Kind::Token(kind)),
            field: FieldCode::from(field),
            start,
            end,
        },
        OpToken::TestOp { start, end } => OperatorLookup::Found {
            kind: node_kind_bits(Node::TestOperator),
            field: FieldCode::from(Field::Operator),
            start,
            end,
        },
    }
}

/// Optional operator vocabulary tag for `NodeFacts::tag`.
#[inline]
pub(super) fn operator_tag(flat: FlatBashNode) -> OperatorTag {
    match operator_lookup(flat) {
        OperatorLookup::Absent => OperatorTag::Absent,
        OperatorLookup::Found { kind, .. } => OperatorTag::Kind(kind),
    }
}

/// Direct operator token descriptor for `SyntaxTreeServicePort::operator`.
#[inline]
pub(super) fn node_operator(flat: FlatBashNode) -> NodeOperator {
    match operator_lookup(flat) {
        OperatorLookup::Absent => NodeOperator::Absent,
        OperatorLookup::Found {
            kind,
            field,
            start,
            end,
        } => NodeOperator::Present {
            kind,
            field,
            span: ByteSpan {
                start: Offset::from(start.0),
                end: Offset::from(end.0),
            },
        },
    }
}

/// Build `NodeFacts` for an already-fetched `FlatBashNode`.
#[inline]
pub(super) fn node_facts(flat: FlatBashNode, source_len: Offset) -> NodeFacts {
    NodeFacts {
        kind: node_kind_bits(flat.kind),
        field: FieldCode::from(flat.field),
        tag: operator_tag(flat),
        span: flat_span(flat, source_len),
    }
}

/// Find the first direct child of `parent` matching `field`.
#[inline]
pub(super) fn first_child_by_field(
    nodes: &[FlatBashNode],
    parent: BashNode,
    field: Field,
) -> OptionalIdx {
    let flat = require_node(nodes, parent);
    if is_leaf(flat.kind) == Flag::Raised {
        return OptionalIdx::Absent;
    }
    let Some(mut child) = parent.0.checked_add(1_u32) else {
        return OptionalIdx::Absent;
    };
    while child < flat.subtree_end.0 {
        let cflat = require_node(nodes, BashNode(child));
        if cflat.field == field {
            return OptionalIdx::At(NodeIdx(child));
        }
        child = cflat.subtree_end.0;
    }
    OptionalIdx::Absent
}

/// Find the single direct child of `parent` matching `field`, distinguishing absent vs multiple.
#[inline]
pub(super) fn field_child(
    nodes: &[FlatBashNode],
    parent: BashNode,
    field: FieldCode,
) -> FieldChild<BashNode> {
    let flat = require_node(nodes, parent);
    if is_leaf(flat.kind) == Flag::Raised {
        return FieldChild::Absent;
    }
    let Some(mut child) = parent.0.checked_add(1_u32) else {
        return FieldChild::Absent;
    };
    let mut found = FieldChild::Absent;
    while child < flat.subtree_end.0 {
        let cflat = require_node(nodes, BashNode(child));
        if FieldCode::from(cflat.field) == field {
            match found {
                FieldChild::Absent => found = FieldChild::Single(BashNode(child)),
                FieldChild::Single(_) | FieldChild::Multiple => return FieldChild::Multiple,
            }
        }
        child = cflat.subtree_end.0;
    }
    found
}

/// Return the sole direct child of `parent` when `parent` has exactly one direct child.
#[inline]
pub(super) fn single_child(nodes: &[FlatBashNode], parent: BashNode) -> OptionalIdx {
    let flat = require_node(nodes, parent);
    let Some(first) = parent.0.checked_add(1_u32) else {
        return OptionalIdx::Absent;
    };
    if first >= flat.subtree_end.0 {
        return OptionalIdx::Absent;
    }
    let first_flat = require_node(nodes, BashNode(first));
    if first_flat.subtree_end == flat.subtree_end {
        OptionalIdx::At(NodeIdx(first))
    } else {
        OptionalIdx::Absent
    }
}

/// Return the first direct child of `parent`, if any.
#[inline]
pub(super) fn first_child(nodes: &[FlatBashNode], parent: BashNode) -> OptionalIdx {
    let flat = require_node(nodes, parent);
    let Some(first) = parent.0.checked_add(1_u32) else {
        return OptionalIdx::Absent;
    };
    if first < flat.subtree_end.0 {
        OptionalIdx::At(NodeIdx(first))
    } else {
        OptionalIdx::Absent
    }
}

/// Check whether `node` has a direct child sharing its exact byte span.
#[inline]
pub(super) fn has_same_span_child(
    nodes: &[FlatBashNode],
    node: BashNode,
    flat: FlatBashNode,
) -> Flag {
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return Flag::Lowered;
    };
    while child < flat.subtree_end.0 {
        let cflat = require_node(nodes, BashNode(child));
        if cflat.start == flat.start && cflat.end == flat.end {
            return Flag::Raised;
        }
        child = cflat.subtree_end.0;
    }
    Flag::Lowered
}

/// Count consecutive trailing backslashes immediately preceding `pos` in `bytes`.
fn preceding_backslashes(bytes: &[u8], mut scan: usize) -> usize {
    let mut count = 0_usize;
    while scan > 0_usize && bytes.get(scan.saturating_sub(1_usize)) == Some(&b'\\') {
        count = count.saturating_add(1_usize);
        scan = scan.saturating_sub(1_usize);
    }
    count
}

/// Resolve the physical end offset of the Bash logical line containing `offset`
/// by following explicit backslash-newline (`\` + `\n` / `\r\n`) continuations.
pub(super) fn logical_line_end(source: SourceText<'_>, offset: Offset) -> Offset {
    let bytes = source.0.as_bytes();
    let len = bytes.len();
    let mut pos = u32_to_usize(u32::from(offset)).min(len);
    let mut backslashes = preceding_backslashes(bytes, pos);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'\\' {
            backslashes = backslashes.saturating_add(1_usize);
            pos = pos.saturating_add(1_usize);
        } else if byte == b'\n' || byte == b'\r' {
            if backslashes.is_multiple_of(2_usize) {
                return to_offset(pos);
            }
            backslashes = 0_usize;
            if byte == b'\r' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'\n') {
                pos = pos.saturating_add(2_usize);
            } else {
                pos = pos.saturating_add(1_usize);
            }
        } else {
            backslashes = 0_usize;
            pos = pos.saturating_add(1_usize);
        }
    }
    to_offset(pos)
}

/// Populate `out` with `# ...` Bash comments in byte order, stripping the leading `#` from `body`.
pub(super) fn collect_comments_into<'ast>(
    comment_spans: &[CommentSpan],
    source: SourceText<'_>,
    out: &'ast mut Vec<RawComment>,
) -> &'ast [RawComment] {
    out.clear();
    out.reserve(comment_spans.len());
    for &comment in comment_spans {
        let text = span_text(comment.start, comment.end, source);
        let body_start = if text.0.starts_with('#') {
            comment.start.0.saturating_add(1_u32)
        } else {
            comment.start.0
        };
        out.push(RawComment {
            span: ByteSpan {
                start: Offset::from(comment.start.0),
                end: Offset::from(comment.end.0),
            },
            body: ByteSpan {
                start: Offset::from(body_start),
                end: Offset::from(comment.end.0),
            },
        });
    }
    out.as_slice()
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Append all direct AST children of `node` into `out`.
pub(super) fn push_children(nodes: &[FlatBashNode], node: BashNode, out: &mut Vec<BashNode>) {
    let flat = require_node(nodes, node);
    if is_leaf(flat.kind) == Flag::Raised {
        return;
    }
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return;
    };
    while child < flat.subtree_end.0 {
        out.push(BashNode(child));
        child = require_node(nodes, BashNode(child)).subtree_end.0;
    }
}

/// Append direct AST children of `node` matching `field` into `out`.
pub(super) fn push_field_children(
    nodes: &[FlatBashNode],
    node: BashNode,
    field: FieldCode,
    out: &mut Vec<BashNode>,
) {
    let flat = require_node(nodes, node);
    if is_leaf(flat.kind) == Flag::Raised {
        return;
    }
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return;
    };
    while child < flat.subtree_end.0 {
        let cflat = require_node(nodes, BashNode(child));
        if FieldCode::from(cflat.field) == field {
            out.push(BashNode(child));
        }
        child = cflat.subtree_end.0;
    }
}
