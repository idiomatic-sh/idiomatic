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
use ryo_parser::tree::errors::SiblingPosition;
use ryo_parser::tree::schema::NO_NODE;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_elixir::{
    CommentSpan, Field, LexFlag, Lookup, NodeKind, Operator, ParseSummary, Storage,
    Token as ParserToken, WhitespacePresence,
};

/// Wire wrapper converting `NodeKind` into the domain [`Node`] enum.
struct NodeKindSchema(NodeKind);

impl From<NodeKindSchema> for Node {
    fn from(schema: NodeKindSchema) -> Self {
        match schema.0 {
            NodeKind::Source => Self::Source,
            NodeKind::AccessCall => Self::AccessCall,
            NodeKind::AfterBlock => Self::AfterBlock,
            NodeKind::Alias => Self::Alias,
            NodeKind::AnonymousFunction => Self::AnonymousFunction,
            NodeKind::Arguments => Self::Arguments,
            NodeKind::Atom => Self::Atom,
            NodeKind::BinaryOperator => Self::BinaryOperator,
            NodeKind::Bitstring => Self::Bitstring,
            NodeKind::Block => Self::Block,
            NodeKind::Body => Self::Body,
            NodeKind::Boolean => Self::Boolean,
            NodeKind::Call => Self::Call,
            NodeKind::CatchBlock => Self::CatchBlock,
            NodeKind::Char => Self::Char,
            NodeKind::Charlist => Self::Charlist,
            NodeKind::DoBlock => Self::DoBlock,
            NodeKind::Dot => Self::Dot,
            NodeKind::ElseBlock => Self::ElseBlock,
            NodeKind::EscapeSequence => Self::EscapeSequence,
            NodeKind::Float => Self::Float,
            NodeKind::Identifier => Self::Identifier,
            NodeKind::Integer => Self::Integer,
            NodeKind::Interpolation => Self::Interpolation,
            NodeKind::Keyword => Self::Keyword,
            NodeKind::Keywords => Self::Keywords,
            NodeKind::List => Self::List,
            NodeKind::Map => Self::Map,
            NodeKind::MapContent => Self::MapContent,
            NodeKind::Nil => Self::Nil,
            NodeKind::OperatorIdentifier => Self::OperatorIdentifier,
            NodeKind::Pair => Self::Pair,
            NodeKind::QuotedAtom => Self::QuotedAtom,
            NodeKind::QuotedContent => Self::QuotedContent,
            NodeKind::QuotedKeyword => Self::QuotedKeyword,
            NodeKind::RescueBlock => Self::RescueBlock,
            NodeKind::Sigil => Self::Sigil,
            NodeKind::SigilModifiers => Self::SigilModifiers,
            NodeKind::SigilName => Self::SigilName,
            NodeKind::StabClause => Self::StabClause,
            NodeKind::String => Self::String,
            NodeKind::Struct => Self::Struct,
            NodeKind::Tuple => Self::Tuple,
            NodeKind::UnaryOperator => Self::UnaryOperator,
        }
    }
}

/// Wire wrapper converting `Token` into the domain [`Token`] enum.
struct TokenKindSchema(ParserToken);

impl From<TokenKindSchema> for Token {
    fn from(schema: TokenKindSchema) -> Self {
        match schema.0 {
            ParserToken::Comment => Self::Comment,
            ParserToken::IdentifierLex => Self::IdentifierLex,
            ParserToken::AliasLex => Self::AliasLex,
            ParserToken::AtomLex => Self::AtomLex,
            ParserToken::KeywordLex => Self::KeywordLex,
            ParserToken::IntegerLex => Self::IntegerLex,
            ParserToken::FloatLex => Self::FloatLex,
            ParserToken::CharLex => Self::CharLex,
            ParserToken::BooleanLex => Self::BooleanLex,
            ParserToken::NilLex => Self::NilLex,
            ParserToken::OperatorIdentifierLex => Self::OperatorIdentifierLex,
            ParserToken::QuotedContentLex => Self::QuotedContentLex,
            ParserToken::EscapeSequenceLex => Self::EscapeSequenceLex,
            ParserToken::SigilNameLex => Self::SigilNameLex,
            ParserToken::SigilModifiersLex => Self::SigilModifiersLex,
            ParserToken::KwDo => Self::KwDo,
            ParserToken::KwEnd => Self::KwEnd,
            ParserToken::KwFn => Self::KwFn,
            ParserToken::KwAfter => Self::KwAfter,
            ParserToken::KwCatch => Self::KwCatch,
            ParserToken::KwElse => Self::KwElse,
            ParserToken::KwRescue => Self::KwRescue,
            ParserToken::KwTrue => Self::KwTrue,
            ParserToken::KwFalse => Self::KwFalse,
            ParserToken::KwNil => Self::KwNil,
            ParserToken::OpPipe => Self::OpPipe,
            ParserToken::OpMatch => Self::OpMatch,
            ParserToken::OpEq => Self::OpEq,
            ParserToken::OpNeq => Self::OpNeq,
            ParserToken::OpStrictEq => Self::OpStrictEq,
            ParserToken::OpStrictNeq => Self::OpStrictNeq,
            ParserToken::OpRegexMatch => Self::OpRegexMatch,
            ParserToken::OpLt => Self::OpLt,
            ParserToken::OpGt => Self::OpGt,
            ParserToken::OpLe => Self::OpLe,
            ParserToken::OpGe => Self::OpGe,
            ParserToken::OpAnd => Self::OpAnd,
            ParserToken::OpOr => Self::OpOr,
            ParserToken::OpBitAnd => Self::OpBitAnd,
            ParserToken::OpBitOr => Self::OpBitOr,
            ParserToken::OpBitXor => Self::OpBitXor,
            ParserToken::OpBitNot => Self::OpBitNot,
            ParserToken::OpKwAnd => Self::OpKwAnd,
            ParserToken::OpKwOr => Self::OpKwOr,
            ParserToken::OpKwNot => Self::OpKwNot,
            ParserToken::OpBang => Self::OpBang,
            ParserToken::OpIn => Self::OpIn,
            ParserToken::OpNotIn => Self::OpNotIn,
            ParserToken::OpPlus => Self::OpPlus,
            ParserToken::OpMinus => Self::OpMinus,
            ParserToken::OpStar => Self::OpStar,
            ParserToken::OpSlash => Self::OpSlash,
            ParserToken::OpPower => Self::OpPower,
            ParserToken::OpPlusPlus => Self::OpPlusPlus,
            ParserToken::OpMinusMinus => Self::OpMinusMinus,
            ParserToken::OpPlus3 => Self::OpPlus3,
            ParserToken::OpMinus3 => Self::OpMinus3,
            ParserToken::OpConcat => Self::OpConcat,
            ParserToken::OpRange => Self::OpRange,
            ParserToken::OpStep => Self::OpStep,
            ParserToken::OpLeftArrow => Self::OpLeftArrow,
            ParserToken::OpArrow => Self::OpArrow,
            ParserToken::OpFatArrow => Self::OpFatArrow,
            ParserToken::OpDefault => Self::OpDefault,
            ParserToken::OpWhen => Self::OpWhen,
            ParserToken::OpDoubleColon => Self::OpDoubleColon,
            ParserToken::OpBar => Self::OpBar,
            ParserToken::OpAmp => Self::OpAmp,
            ParserToken::OpAt => Self::OpAt,
            ParserToken::OpCaret => Self::OpCaret,
            ParserToken::OpDot => Self::OpDot,
            ParserToken::OpArrowL3 => Self::OpArrowL3,
            ParserToken::OpArrowR3 => Self::OpArrowR3,
            ParserToken::OpArrowLTilde => Self::OpArrowLTilde,
            ParserToken::OpArrowRTilde => Self::OpArrowRTilde,
            ParserToken::OpLtTilde => Self::OpLtTilde,
            ParserToken::OpTildeGt => Self::OpTildeGt,
            ParserToken::OpLtTildeGt => Self::OpLtTildeGt,
            ParserToken::OpChoice => Self::OpChoice,
            ParserToken::LParen => Self::LParen,
            ParserToken::RParen => Self::RParen,
            ParserToken::LBracket => Self::LBracket,
            ParserToken::RBracket => Self::RBracket,
            ParserToken::LBrace => Self::LBrace,
            ParserToken::RBrace => Self::RBrace,
            ParserToken::LBitstring => Self::LBitstring,
            ParserToken::RBitstring => Self::RBitstring,
            ParserToken::InterpStart => Self::InterpStart,
            ParserToken::Percent => Self::Percent,
            ParserToken::Tilde => Self::Tilde,
            ParserToken::Comma => Self::Comma,
            ParserToken::Semicolon => Self::Semicolon,
            ParserToken::Colon => Self::Colon,
            ParserToken::DoubleQuote => Self::DoubleQuote,
            ParserToken::SingleQuote => Self::SingleQuote,
            ParserToken::PunctLex => Self::PunctLex,
            ParserToken::ErrorLex => Self::ErrorLex,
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
pub(super) fn new_storage() -> ExTreeStorage {
    ExTreeStorage {
        parser: Storage::empty(),
        comments: Vec::new(),
    }
}

/// Clear and cap bounded scratch buffers between files so worker memory stays strictly bounded.
pub(super) fn reset_storage(storage: &mut ExTreeStorage) {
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

/// Map standalone [`NodeKind`] directly to the domain [`Node`] enum.
#[inline]
pub(super) fn node_from_kind(kind: NodeKind) -> Node {
    Node::from(NodeKindSchema(kind))
}

/// Convert [`NodeKind`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(kind: NodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(node_from_kind(kind)))
}

/// Convert [`Field`] directly to its Ryo [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: Field) -> FieldCode {
    FieldCode(u16::from(field))
}

/// Convert [`SiblingPosition`] directly to its Ryo [`SiblingEdges`].
#[inline]
pub(super) fn flat_sibling_edges(position: SiblingPosition) -> SiblingEdges {
    SiblingEdges::from(SiblingSchema(position))
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: NodeKind) -> Flag {
    match kind.is_leaf() {
        LexFlag::Yes => Flag::Raised,
        LexFlag::No => Flag::Lowered,
    }
}

/// Build `NodeFacts` for an already-fetched [`FlatNode`] at `node`.
#[inline]
pub(super) fn flat_facts(
    operators: &[Operator],
    node: ExNode,
    flat: FlatNode<NodeKind, Field>,
) -> NodeFacts {
    NodeFacts {
        kind: flat_kind_bits(flat.kind()),
        field: flat_field_code(flat.field()),
        tag: flat_operator_tag(node_op(operators, node)),
        span: flat_span(flat),
    }
}

/// Map standalone [`Token`] directly to the domain [`Token`] enum.
#[inline]
pub(super) fn token_from_parser(tok: ParserToken) -> Token {
    Token::from(TokenKindSchema(tok))
}

/// Convert [`Token`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn token_kind_bits(tok: ParserToken) -> KindBits {
    syntax_types::kind_bits(Kind::Token(token_from_parser(tok)))
}

/// Resolve the Ryo [`OperatorTag`] carried by an [`Operator`] in O(1).
#[inline]
pub(super) fn flat_operator_tag(op: Operator) -> OperatorTag {
    match op.token_kind() {
        Lookup::Present(tok) => OperatorTag::Kind(token_kind_bits(tok)),
        Lookup::Absent => OperatorTag::Absent,
    }
}

/// Look up the [`Operator`] for `node` from the parallel `operators` slice.
#[inline]
pub(super) fn node_op(operators: &[Operator], node: ExNode) -> Operator {
    match operators.get(u32_to_usize(node.0)) {
        Some(&op) => op,
        None => Operator::None,
    }
}

/// Project [`ParseSummary`] token bitset and whitespace flag into Ryo's [`KindMask`].
pub(super) fn token_kinds_mask(summary: ParseSummary) -> KindMask {
    let mut mask = KindMask::EMPTY;
    let mut bits = u128::from(summary.tokens);
    while bits != 0_u128 {
        let bit = bits.trailing_zeros();
        bits &= bits.wrapping_sub(1_u128);
        if let Some(&tok) = ParserToken::ALL.get(u32_to_usize(bit)) {
            mask.extend([token_kind_bits(tok)]);
        }
    }
    if summary.whitespace == WhitespacePresence::Present {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    mask
}

/// Borrow source text slice covered by `flat`.
#[inline]
pub(super) fn flat_text(flat: FlatNode<NodeKind, Field>, source: ExSourceText<'_>) -> &str {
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
    nodes: &[FlatNode<NodeKind, Field>],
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
pub(super) fn flat_span(flat: FlatNode<NodeKind, Field>) -> ByteSpan {
    ByteSpan {
        start: Offset::from(u32::from(flat.start())),
        end: Offset::from(u32::from(flat.end())),
    }
}

/// Convert an `ExNode` inside `nodes` into its full-source [`ByteSpan`].
#[inline]
pub(super) fn node_span(nodes: &[FlatNode<NodeKind, Field>], node: ExNode) -> ByteSpan {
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
    nodes: &[FlatNode<NodeKind, Field>],
    parent: ExNode,
    field: Field,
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
    nodes: &[FlatNode<NodeKind, Field>],
    parent: ExNode,
    target_kind: NodeKind,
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
pub(super) fn first_child(nodes: &[FlatNode<NodeKind, Field>], parent: ExNode) -> NodeSlot {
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
    nodes: &[FlatNode<NodeKind, Field>],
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
    nodes: &[FlatNode<NodeKind, Field>],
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
    nodes: &[FlatNode<NodeKind, Field>],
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
    comment_spans: &[CommentSpan],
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
pub(super) const fn is_qualified_kind(kind: NodeKind) -> Flag {
    if matches!(
        kind,
        NodeKind::Alias | NodeKind::Dot | NodeKind::Call | NodeKind::Identifier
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
