//! Pure-Rust Elixir vocabulary mapping, flat-node helpers, and bounded storage management.

use super::constants::COMMENTS_RETAIN_CAP;
use super::types::{
    ExKeyBuffer, ExNode, ExSourceText, ExTreeStorage, NodeSlot, ScratchCap, SingleMatch,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, KindMask, NodeFacts, OperatorTag, SiblingEdges,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{FlatNode, NO_NODE, SiblingPosition};
use ryo_parser_elixir::{
    ElixirCommentSpan, ElixirField, ElixirFlag, ElixirNodeKind, ElixirOperator, ElixirParseSummary,
    ElixirParserStorage, ElixirTokenKind, ElixirTokenLookup, ElixirWhitespacePresence,
};

/// Wire wrapper converting `ElixirNodeKind` into the domain [`Node`] enum.
struct NodeKindSchema(ElixirNodeKind);

impl From<NodeKindSchema> for Node {
    fn from(schema: NodeKindSchema) -> Self {
        match schema.0 {
            ElixirNodeKind::Source => Self::Source,
            ElixirNodeKind::AccessCall => Self::AccessCall,
            ElixirNodeKind::AfterBlock => Self::AfterBlock,
            ElixirNodeKind::Alias => Self::Alias,
            ElixirNodeKind::AnonymousFunction => Self::AnonymousFunction,
            ElixirNodeKind::Arguments => Self::Arguments,
            ElixirNodeKind::Atom => Self::Atom,
            ElixirNodeKind::BinaryOperator => Self::BinaryOperator,
            ElixirNodeKind::Bitstring => Self::Bitstring,
            ElixirNodeKind::Block => Self::Block,
            ElixirNodeKind::Body => Self::Body,
            ElixirNodeKind::Boolean => Self::Boolean,
            ElixirNodeKind::Call => Self::Call,
            ElixirNodeKind::CatchBlock => Self::CatchBlock,
            ElixirNodeKind::Char => Self::Char,
            ElixirNodeKind::Charlist => Self::Charlist,
            ElixirNodeKind::DoBlock => Self::DoBlock,
            ElixirNodeKind::Dot => Self::Dot,
            ElixirNodeKind::ElseBlock => Self::ElseBlock,
            ElixirNodeKind::EscapeSequence => Self::EscapeSequence,
            ElixirNodeKind::Float => Self::Float,
            ElixirNodeKind::Identifier => Self::Identifier,
            ElixirNodeKind::Integer => Self::Integer,
            ElixirNodeKind::Interpolation => Self::Interpolation,
            ElixirNodeKind::Keyword => Self::Keyword,
            ElixirNodeKind::Keywords => Self::Keywords,
            ElixirNodeKind::List => Self::List,
            ElixirNodeKind::Map => Self::Map,
            ElixirNodeKind::MapContent => Self::MapContent,
            ElixirNodeKind::Nil => Self::Nil,
            ElixirNodeKind::OperatorIdentifier => Self::OperatorIdentifier,
            ElixirNodeKind::Pair => Self::Pair,
            ElixirNodeKind::QuotedAtom => Self::QuotedAtom,
            ElixirNodeKind::QuotedContent => Self::QuotedContent,
            ElixirNodeKind::QuotedKeyword => Self::QuotedKeyword,
            ElixirNodeKind::RescueBlock => Self::RescueBlock,
            ElixirNodeKind::Sigil => Self::Sigil,
            ElixirNodeKind::SigilModifiers => Self::SigilModifiers,
            ElixirNodeKind::SigilName => Self::SigilName,
            ElixirNodeKind::StabClause => Self::StabClause,
            ElixirNodeKind::String => Self::String,
            ElixirNodeKind::Struct => Self::Struct,
            ElixirNodeKind::Tuple => Self::Tuple,
            ElixirNodeKind::UnaryOperator => Self::UnaryOperator,
        }
    }
}

/// Wire wrapper converting `ElixirTokenKind` into the domain [`Token`] enum.
struct TokenKindSchema(ElixirTokenKind);

impl From<TokenKindSchema> for Token {
    fn from(schema: TokenKindSchema) -> Self {
        match schema.0 {
            ElixirTokenKind::Comment => Self::Comment,
            ElixirTokenKind::IdentifierLex => Self::IdentifierLex,
            ElixirTokenKind::AliasLex => Self::AliasLex,
            ElixirTokenKind::AtomLex => Self::AtomLex,
            ElixirTokenKind::KeywordLex => Self::KeywordLex,
            ElixirTokenKind::IntegerLex => Self::IntegerLex,
            ElixirTokenKind::FloatLex => Self::FloatLex,
            ElixirTokenKind::CharLex => Self::CharLex,
            ElixirTokenKind::BooleanLex => Self::BooleanLex,
            ElixirTokenKind::NilLex => Self::NilLex,
            ElixirTokenKind::OperatorIdentifierLex => Self::OperatorIdentifierLex,
            ElixirTokenKind::QuotedContentLex => Self::QuotedContentLex,
            ElixirTokenKind::EscapeSequenceLex => Self::EscapeSequenceLex,
            ElixirTokenKind::SigilNameLex => Self::SigilNameLex,
            ElixirTokenKind::SigilModifiersLex => Self::SigilModifiersLex,
            ElixirTokenKind::KwDo => Self::KwDo,
            ElixirTokenKind::KwEnd => Self::KwEnd,
            ElixirTokenKind::KwFn => Self::KwFn,
            ElixirTokenKind::KwAfter => Self::KwAfter,
            ElixirTokenKind::KwCatch => Self::KwCatch,
            ElixirTokenKind::KwElse => Self::KwElse,
            ElixirTokenKind::KwRescue => Self::KwRescue,
            ElixirTokenKind::KwTrue => Self::KwTrue,
            ElixirTokenKind::KwFalse => Self::KwFalse,
            ElixirTokenKind::KwNil => Self::KwNil,
            ElixirTokenKind::OpPipe => Self::OpPipe,
            ElixirTokenKind::OpMatch => Self::OpMatch,
            ElixirTokenKind::OpEq => Self::OpEq,
            ElixirTokenKind::OpNeq => Self::OpNeq,
            ElixirTokenKind::OpStrictEq => Self::OpStrictEq,
            ElixirTokenKind::OpStrictNeq => Self::OpStrictNeq,
            ElixirTokenKind::OpRegexMatch => Self::OpRegexMatch,
            ElixirTokenKind::OpLt => Self::OpLt,
            ElixirTokenKind::OpGt => Self::OpGt,
            ElixirTokenKind::OpLe => Self::OpLe,
            ElixirTokenKind::OpGe => Self::OpGe,
            ElixirTokenKind::OpAnd => Self::OpAnd,
            ElixirTokenKind::OpOr => Self::OpOr,
            ElixirTokenKind::OpBitAnd => Self::OpBitAnd,
            ElixirTokenKind::OpBitOr => Self::OpBitOr,
            ElixirTokenKind::OpBitXor => Self::OpBitXor,
            ElixirTokenKind::OpBitNot => Self::OpBitNot,
            ElixirTokenKind::OpKwAnd => Self::OpKwAnd,
            ElixirTokenKind::OpKwOr => Self::OpKwOr,
            ElixirTokenKind::OpKwNot => Self::OpKwNot,
            ElixirTokenKind::OpBang => Self::OpBang,
            ElixirTokenKind::OpIn => Self::OpIn,
            ElixirTokenKind::OpNotIn => Self::OpNotIn,
            ElixirTokenKind::OpPlus => Self::OpPlus,
            ElixirTokenKind::OpMinus => Self::OpMinus,
            ElixirTokenKind::OpStar => Self::OpStar,
            ElixirTokenKind::OpSlash => Self::OpSlash,
            ElixirTokenKind::OpPower => Self::OpPower,
            ElixirTokenKind::OpPlusPlus => Self::OpPlusPlus,
            ElixirTokenKind::OpMinusMinus => Self::OpMinusMinus,
            ElixirTokenKind::OpPlus3 => Self::OpPlus3,
            ElixirTokenKind::OpMinus3 => Self::OpMinus3,
            ElixirTokenKind::OpConcat => Self::OpConcat,
            ElixirTokenKind::OpRange => Self::OpRange,
            ElixirTokenKind::OpStep => Self::OpStep,
            ElixirTokenKind::OpLeftArrow => Self::OpLeftArrow,
            ElixirTokenKind::OpArrow => Self::OpArrow,
            ElixirTokenKind::OpFatArrow => Self::OpFatArrow,
            ElixirTokenKind::OpDefault => Self::OpDefault,
            ElixirTokenKind::OpWhen => Self::OpWhen,
            ElixirTokenKind::OpDoubleColon => Self::OpDoubleColon,
            ElixirTokenKind::OpBar => Self::OpBar,
            ElixirTokenKind::OpAmp => Self::OpAmp,
            ElixirTokenKind::OpAt => Self::OpAt,
            ElixirTokenKind::OpCaret => Self::OpCaret,
            ElixirTokenKind::OpDot => Self::OpDot,
            ElixirTokenKind::OpArrowL3 => Self::OpArrowL3,
            ElixirTokenKind::OpArrowR3 => Self::OpArrowR3,
            ElixirTokenKind::OpArrowLTilde => Self::OpArrowLTilde,
            ElixirTokenKind::OpArrowRTilde => Self::OpArrowRTilde,
            ElixirTokenKind::OpLtTilde => Self::OpLtTilde,
            ElixirTokenKind::OpTildeGt => Self::OpTildeGt,
            ElixirTokenKind::OpLtTildeGt => Self::OpLtTildeGt,
            ElixirTokenKind::OpChoice => Self::OpChoice,
            ElixirTokenKind::LParen => Self::LParen,
            ElixirTokenKind::RParen => Self::RParen,
            ElixirTokenKind::LBracket => Self::LBracket,
            ElixirTokenKind::RBracket => Self::RBracket,
            ElixirTokenKind::LBrace => Self::LBrace,
            ElixirTokenKind::RBrace => Self::RBrace,
            ElixirTokenKind::LBitstring => Self::LBitstring,
            ElixirTokenKind::RBitstring => Self::RBitstring,
            ElixirTokenKind::InterpStart => Self::InterpStart,
            ElixirTokenKind::Percent => Self::Percent,
            ElixirTokenKind::Tilde => Self::Tilde,
            ElixirTokenKind::Comma => Self::Comma,
            ElixirTokenKind::Semicolon => Self::Semicolon,
            ElixirTokenKind::Colon => Self::Colon,
            ElixirTokenKind::DoubleQuote => Self::DoubleQuote,
            ElixirTokenKind::SingleQuote => Self::SingleQuote,
            ElixirTokenKind::PunctLex => Self::PunctLex,
            ElixirTokenKind::ErrorLex => Self::ErrorLex,
        }
    }
}

/// Wire wrapper converting `SiblingPosition` into Ryo's [`SiblingEdges`].
struct SiblingSchema(SiblingPosition);

impl From<SiblingSchema> for SiblingEdges {
    fn from(schema: SiblingSchema) -> Self {
        match schema.0 {
            SiblingPosition::Only => Self::Neither,
            SiblingPosition::First => Self::NoPrev,
            SiblingPosition::Middle => Self::Both,
            SiblingPosition::Last => Self::NoNext,
        }
    }
}

/// Construct empty worker-local scratch storage with zero retained heap allocations.
pub(super) const fn new_storage() -> ExTreeStorage {
    ExTreeStorage {
        parser: ElixirParserStorage::empty(),
        comments: Vec::new(),
    }
}

/// Clear and cap bounded scratch buffers between files so worker memory stays strictly bounded.
pub(super) fn reset_storage(storage: &mut ExTreeStorage) {
    storage.parser.reset_storage();
    storage.comments.clear();
    if storage.comments.capacity() > COMMENTS_RETAIN_CAP {
        storage.comments.shrink_to(COMMENTS_RETAIN_CAP);
    }
}

/// Clear a reusable text scratch buffer and cap its retained capacity to `cap`.
#[inline]
pub(super) fn reset_key_buffer(buf: &mut ExKeyBuffer, cap: ScratchCap) {
    buf.0.clear();
    if buf.0.capacity() > cap.0 {
        buf.0.shrink_to(cap.0);
    }
}

/// Downgrade a populated worker-local comments buffer to an immutable slice.
#[inline]
pub(super) fn freeze_comments(buf: &mut Vec<RawComment>) -> &[RawComment] {
    buf.as_slice()
}

/// Validate that the complete original source length fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a `usize` arena node index into a valid non-sentinel `u32` (`< NO_NODE`).
#[inline]
pub(super) fn try_node_index(value: usize) -> Result<u32, WalkError> {
    let Ok(idx) = u32::try_from(value) else {
        return Err(WalkError::Library);
    };
    if idx == NO_NODE {
        return Err(WalkError::Library);
    }
    Ok(idx)
}

/// Convert a `u32` node index or byte offset into `usize` (fails loudly if platform `usize < u32`).
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "Elixir u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Map standalone [`ElixirNodeKind`] directly to the domain [`Node`] enum.
#[inline]
pub(super) fn node_from_kind(kind: ElixirNodeKind) -> Node {
    Node::from(NodeKindSchema(kind))
}

/// Convert [`ElixirNodeKind`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(kind: ElixirNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(node_from_kind(kind)))
}

/// Convert [`ElixirField`] directly to its Ryo [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: ElixirField) -> FieldCode {
    FieldCode(u16::from(field))
}

/// Convert [`SiblingPosition`] directly to its Ryo [`SiblingEdges`].
#[inline]
pub(super) fn flat_sibling_edges(position: SiblingPosition) -> SiblingEdges {
    SiblingEdges::from(SiblingSchema(position))
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: ElixirNodeKind) -> Flag {
    match kind.is_leaf() {
        ElixirFlag::Yes => Flag::Raised,
        ElixirFlag::No => Flag::Lowered,
    }
}

/// Build `NodeFacts` for an already-fetched [`FlatNode`] at `node`.
#[inline]
pub(super) fn flat_facts(
    operators: &[ElixirOperator],
    node: ExNode,
    flat: FlatNode<ElixirNodeKind, ElixirField>,
) -> NodeFacts {
    NodeFacts {
        kind: flat_kind_bits(flat.kind()),
        field: flat_field_code(flat.field()),
        tag: flat_operator_tag(node_op(operators, node)),
        span: flat_span(flat),
    }
}

/// Map standalone [`ElixirTokenKind`] directly to the domain [`Token`] enum.
#[inline]
pub(super) fn token_from_parser(tok: ElixirTokenKind) -> Token {
    Token::from(TokenKindSchema(tok))
}

/// Convert [`ElixirTokenKind`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn token_kind_bits(tok: ElixirTokenKind) -> KindBits {
    syntax_types::kind_bits(Kind::Token(token_from_parser(tok)))
}

/// Resolve the Ryo [`OperatorTag`] carried by an [`ElixirOperator`] in O(1).
#[inline]
pub(super) fn flat_operator_tag(op: ElixirOperator) -> OperatorTag {
    match op.token_kind() {
        ElixirTokenLookup::Present(tok) => OperatorTag::Kind(token_kind_bits(tok)),
        ElixirTokenLookup::Absent => OperatorTag::Absent,
    }
}

/// Look up the [`ElixirOperator`] for `node` from the parallel `operators` slice.
#[inline]
pub(super) fn node_op(operators: &[ElixirOperator], node: ExNode) -> ElixirOperator {
    match operators.get(u32_to_usize(node.0)) {
        Some(&op) => op,
        None => ElixirOperator::None,
    }
}

/// Project [`ElixirParseSummary`] token bitset and whitespace flag into Ryo's [`KindMask`].
pub(super) fn token_kinds_mask(summary: ElixirParseSummary) -> KindMask {
    let mut mask = KindMask::EMPTY;
    let mut bits = u128::from(summary.tokens);
    while bits != 0_u128 {
        let bit = bits.trailing_zeros();
        bits &= bits.wrapping_sub(1_u128);
        if let Some(&tok) = ElixirTokenKind::ALL.get(u32_to_usize(bit)) {
            mask.extend([token_kind_bits(tok)]);
        }
    }
    if summary.whitespace == ElixirWhitespacePresence::Present {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    mask
}

/// Borrow source text slice covered by `flat`.
#[inline]
pub(super) fn flat_text(
    flat: FlatNode<ElixirNodeKind, ElixirField>,
    source: ExSourceText<'_>,
) -> &str {
    let start = u32_to_usize(u32::from(flat.start()));
    let end = u32_to_usize(u32::from(flat.end()));
    let Some(slice) = source.0.get(start..end) else {
        return "";
    };
    slice
}

/// Borrow source text slice covered by `node` inside `nodes`.
#[inline]
pub(super) fn node_text<'ast>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
    source: ExSourceText<'ast>,
) -> &'ast str {
    match nodes.get(u32_to_usize(node.0)) {
        Some(&flat) => flat_text(flat, source),
        None => "",
    }
}

/// Convert a [`FlatNode`] byte range into its full-source [`ByteSpan`].
#[inline]
pub(super) fn flat_span(flat: FlatNode<ElixirNodeKind, ElixirField>) -> ByteSpan {
    ByteSpan {
        start: Offset::from(u32::from(flat.start())),
        end: Offset::from(u32::from(flat.end())),
    }
}

/// Convert an `ExNode` inside `nodes` into its full-source [`ByteSpan`].
#[inline]
pub(super) fn node_span(nodes: &[FlatNode<ElixirNodeKind, ElixirField>], node: ExNode) -> ByteSpan {
    match nodes.get(u32_to_usize(node.0)) {
        Some(&flat) => flat_span(flat),
        None => ByteSpan {
            start: Offset(0_u32),
            end: Offset(0_u32),
        },
    }
}

/// Look up the first direct child of `parent` whose incoming field equals `field`.
#[inline]
pub(super) fn child_by_field(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    parent: ExNode,
    field: ElixirField,
) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let end = u32::from(pflat.subtree_end());
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if cflat.field() == field {
            return NodeSlot::Present(ExNode(idx));
        }
        idx = u32::from(cflat.subtree_end());
    }
    NodeSlot::Absent
}

/// Look up the first direct child of `parent` whose AST kind equals `target_kind`.
#[inline]
pub(super) fn child_by_kind(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    parent: ExNode,
    target_kind: ElixirNodeKind,
) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let end = u32::from(pflat.subtree_end());
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if cflat.kind() == target_kind {
            return NodeSlot::Present(ExNode(idx));
        }
        idx = u32::from(cflat.subtree_end());
    }
    NodeSlot::Absent
}

/// Look up the first direct child of `parent` regardless of field or kind.
#[inline]
pub(super) fn first_child(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    parent: ExNode,
) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let next = parent.0.saturating_add(1_u32);
    if next < u32::from(pflat.subtree_end()) {
        NodeSlot::Present(ExNode(next))
    } else {
        NodeSlot::Absent
    }
}

/// Append all direct child node handles of `parent` into `out`.
#[inline]
pub(super) fn push_children(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    parent: ExNode,
    out: &mut Vec<ExNode>,
) {
    let Some(&flat) = nodes.get(u32_to_usize(parent.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let mut child = parent.0.saturating_add(1_u32);
    while child < end {
        out.push(ExNode(child));
        let Some(&cflat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        child = u32::from(cflat.subtree_end());
    }
}

/// Append all direct child node handles of `parent` matching `field` into `out`.
#[inline]
pub(super) fn push_field_children(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    parent: ExNode,
    field: FieldCode,
    out: &mut Vec<ExNode>,
) {
    let Some(&flat) = nodes.get(u32_to_usize(parent.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let mut child = parent.0.saturating_add(1_u32);
    while child < end {
        let Some(&cflat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if u16::from(cflat.field()) == field.0 {
            out.push(ExNode(child));
        }
        child = u32::from(cflat.subtree_end());
    }
}

/// Find the unique direct child of `parent` with matching `field` code.
#[inline]
pub(super) fn find_field_child(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    parent: ExNode,
    field: FieldCode,
) -> FieldChild<ExNode> {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return FieldChild::Absent;
    };
    let end = u32::from(pflat.subtree_end());
    let mut found = SingleMatch::Absent;
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if u16::from(cflat.field()) == field.0 {
            match found {
                SingleMatch::Absent => found = SingleMatch::Single(ExNode(idx)),
                SingleMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        idx = u32::from(cflat.subtree_end());
    }
    match found {
        SingleMatch::Absent => FieldChild::Absent,
        SingleMatch::Single(node) => FieldChild::Single(node),
    }
}

/// Project pre-lexed `#` comment spans into `RawComment` records in byte order.
pub(super) fn materialize_comments(
    comment_spans: &[ElixirCommentSpan],
    source: ExSourceText<'_>,
    out: &mut Vec<RawComment>,
) {
    out.clear();
    out.reserve(comment_spans.len());
    for &comment in comment_spans {
        let start_u32 = u32::from(comment.start);
        let end_u32 = u32::from(comment.end);
        let start_usize = u32_to_usize(start_u32);
        let body_start = if source
            .0
            .as_bytes()
            .get(start_usize)
            .is_some_and(|&byte| byte == b'#')
        {
            start_u32.saturating_add(1_u32)
        } else {
            start_u32
        };
        out.push(RawComment {
            span: ByteSpan {
                start: Offset::from(start_u32),
                end: Offset::from(end_u32),
            },
            body: ByteSpan {
                start: Offset::from(body_start),
                end: Offset::from(end_u32),
            },
        });
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Whether `kind` can carry an alias-resolved Elixir `QualifiedName`.
#[inline]
pub(super) const fn is_qualified_kind(kind: ElixirNodeKind) -> Flag {
    if matches!(
        kind,
        ElixirNodeKind::Alias
            | ElixirNodeKind::Dot
            | ElixirNodeKind::Call
            | ElixirNodeKind::Identifier
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reset `buf` to `cap` and retain whichever buffer has larger capacity in `slot`.
#[inline]
pub(super) fn restore_key_buffer(mut buf: ExKeyBuffer, cap: ScratchCap, slot: &mut ExKeyBuffer) {
    reset_key_buffer(&mut buf, cap);
    if buf.0.capacity() >= slot.0.capacity() {
        slot.0 = buf.0;
    }
}
