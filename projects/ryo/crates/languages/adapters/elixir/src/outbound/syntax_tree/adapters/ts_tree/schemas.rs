//! Pure-Rust Elixir vocabulary mapping, flat-node helpers, and bounded storage management.

use super::constants::COMMENTS_RETAIN_CAP;
use super::types::{ExNode, ExSourceText, ExTreeStorage, NodeSlot, SingleMatch};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, KindMask, OperatorTag, SiblingEdges,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{FlatNode, NO_NODE, ParserStorageServicePort as _, SiblingPosition};
use ryo_parser_elixir::{
    ElixirCommentSpan, ElixirField, ElixirFlag, ElixirNodeKind, ElixirOperator, ElixirParseSummary,
    ElixirParserStorage, ElixirTokenKind, ElixirTokenLookup, ElixirWhitespacePresence,
};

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
pub(super) const fn node_from_kind(kind: ElixirNodeKind) -> Node {
    match kind {
        ElixirNodeKind::Source => Node::Source,
        ElixirNodeKind::AccessCall => Node::AccessCall,
        ElixirNodeKind::AfterBlock => Node::AfterBlock,
        ElixirNodeKind::Alias => Node::Alias,
        ElixirNodeKind::AnonymousFunction => Node::AnonymousFunction,
        ElixirNodeKind::Arguments => Node::Arguments,
        ElixirNodeKind::Atom => Node::Atom,
        ElixirNodeKind::BinaryOperator => Node::BinaryOperator,
        ElixirNodeKind::Bitstring => Node::Bitstring,
        ElixirNodeKind::Block => Node::Block,
        ElixirNodeKind::Body => Node::Body,
        ElixirNodeKind::Boolean => Node::Boolean,
        ElixirNodeKind::Call => Node::Call,
        ElixirNodeKind::CatchBlock => Node::CatchBlock,
        ElixirNodeKind::Char => Node::Char,
        ElixirNodeKind::Charlist => Node::Charlist,
        ElixirNodeKind::DoBlock => Node::DoBlock,
        ElixirNodeKind::Dot => Node::Dot,
        ElixirNodeKind::ElseBlock => Node::ElseBlock,
        ElixirNodeKind::EscapeSequence => Node::EscapeSequence,
        ElixirNodeKind::Float => Node::Float,
        ElixirNodeKind::Identifier => Node::Identifier,
        ElixirNodeKind::Integer => Node::Integer,
        ElixirNodeKind::Interpolation => Node::Interpolation,
        ElixirNodeKind::Keyword => Node::Keyword,
        ElixirNodeKind::Keywords => Node::Keywords,
        ElixirNodeKind::List => Node::List,
        ElixirNodeKind::Map => Node::Map,
        ElixirNodeKind::MapContent => Node::MapContent,
        ElixirNodeKind::Nil => Node::Nil,
        ElixirNodeKind::OperatorIdentifier => Node::OperatorIdentifier,
        ElixirNodeKind::Pair => Node::Pair,
        ElixirNodeKind::QuotedAtom => Node::QuotedAtom,
        ElixirNodeKind::QuotedContent => Node::QuotedContent,
        ElixirNodeKind::QuotedKeyword => Node::QuotedKeyword,
        ElixirNodeKind::RescueBlock => Node::RescueBlock,
        ElixirNodeKind::Sigil => Node::Sigil,
        ElixirNodeKind::SigilModifiers => Node::SigilModifiers,
        ElixirNodeKind::SigilName => Node::SigilName,
        ElixirNodeKind::StabClause => Node::StabClause,
        ElixirNodeKind::String => Node::String,
        ElixirNodeKind::Struct => Node::Struct,
        ElixirNodeKind::Tuple => Node::Tuple,
        ElixirNodeKind::UnaryOperator => Node::UnaryOperator,
    }
}

/// Convert [`ElixirNodeKind`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(kind: ElixirNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(node_from_kind(kind)))
}

/// Convert [`ElixirField`] directly to its Ryo [`FieldCode`].
#[inline]
pub(super) const fn flat_field_code(field: ElixirField) -> FieldCode {
    FieldCode(field.code())
}

/// Convert [`SiblingPosition`] directly to its Ryo [`SiblingEdges`].
#[inline]
pub(super) const fn flat_sibling_edges(position: SiblingPosition) -> SiblingEdges {
    match position {
        SiblingPosition::Only => SiblingEdges::Neither,
        SiblingPosition::First => SiblingEdges::NoPrev,
        SiblingPosition::Middle => SiblingEdges::Both,
        SiblingPosition::Last => SiblingEdges::NoNext,
    }
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: ElixirNodeKind) -> Flag {
    match kind.is_leaf() {
        ElixirFlag::Yes => Flag::Raised,
        ElixirFlag::No => Flag::Lowered,
    }
}

/// Map standalone [`ElixirTokenKind`] directly to the domain [`Token`] enum.
#[inline]
pub(super) const fn token_from_parser(tok: ElixirTokenKind) -> Token {
    match tok {
        ElixirTokenKind::Comment => Token::Comment,
        ElixirTokenKind::IdentifierLex => Token::IdentifierLex,
        ElixirTokenKind::AliasLex => Token::AliasLex,
        ElixirTokenKind::AtomLex => Token::AtomLex,
        ElixirTokenKind::KeywordLex => Token::KeywordLex,
        ElixirTokenKind::IntegerLex => Token::IntegerLex,
        ElixirTokenKind::FloatLex => Token::FloatLex,
        ElixirTokenKind::CharLex => Token::CharLex,
        ElixirTokenKind::BooleanLex => Token::BooleanLex,
        ElixirTokenKind::NilLex => Token::NilLex,
        ElixirTokenKind::OperatorIdentifierLex => Token::OperatorIdentifierLex,
        ElixirTokenKind::QuotedContentLex => Token::QuotedContentLex,
        ElixirTokenKind::EscapeSequenceLex => Token::EscapeSequenceLex,
        ElixirTokenKind::SigilNameLex => Token::SigilNameLex,
        ElixirTokenKind::SigilModifiersLex => Token::SigilModifiersLex,
        ElixirTokenKind::KwDo => Token::KwDo,
        ElixirTokenKind::KwEnd => Token::KwEnd,
        ElixirTokenKind::KwFn => Token::KwFn,
        ElixirTokenKind::KwAfter => Token::KwAfter,
        ElixirTokenKind::KwCatch => Token::KwCatch,
        ElixirTokenKind::KwElse => Token::KwElse,
        ElixirTokenKind::KwRescue => Token::KwRescue,
        ElixirTokenKind::KwTrue => Token::KwTrue,
        ElixirTokenKind::KwFalse => Token::KwFalse,
        ElixirTokenKind::KwNil => Token::KwNil,
        ElixirTokenKind::OpPipe => Token::OpPipe,
        ElixirTokenKind::OpMatch => Token::OpMatch,
        ElixirTokenKind::OpEq => Token::OpEq,
        ElixirTokenKind::OpNeq => Token::OpNeq,
        ElixirTokenKind::OpStrictEq => Token::OpStrictEq,
        ElixirTokenKind::OpStrictNeq => Token::OpStrictNeq,
        ElixirTokenKind::OpRegexMatch => Token::OpRegexMatch,
        ElixirTokenKind::OpLt => Token::OpLt,
        ElixirTokenKind::OpGt => Token::OpGt,
        ElixirTokenKind::OpLe => Token::OpLe,
        ElixirTokenKind::OpGe => Token::OpGe,
        ElixirTokenKind::OpAnd => Token::OpAnd,
        ElixirTokenKind::OpOr => Token::OpOr,
        ElixirTokenKind::OpBitAnd => Token::OpBitAnd,
        ElixirTokenKind::OpBitOr => Token::OpBitOr,
        ElixirTokenKind::OpBitXor => Token::OpBitXor,
        ElixirTokenKind::OpBitNot => Token::OpBitNot,
        ElixirTokenKind::OpKwAnd => Token::OpKwAnd,
        ElixirTokenKind::OpKwOr => Token::OpKwOr,
        ElixirTokenKind::OpKwNot => Token::OpKwNot,
        ElixirTokenKind::OpBang => Token::OpBang,
        ElixirTokenKind::OpIn => Token::OpIn,
        ElixirTokenKind::OpNotIn => Token::OpNotIn,
        ElixirTokenKind::OpPlus => Token::OpPlus,
        ElixirTokenKind::OpMinus => Token::OpMinus,
        ElixirTokenKind::OpStar => Token::OpStar,
        ElixirTokenKind::OpSlash => Token::OpSlash,
        ElixirTokenKind::OpPower => Token::OpPower,
        ElixirTokenKind::OpPlusPlus => Token::OpPlusPlus,
        ElixirTokenKind::OpMinusMinus => Token::OpMinusMinus,
        ElixirTokenKind::OpPlus3 => Token::OpPlus3,
        ElixirTokenKind::OpMinus3 => Token::OpMinus3,
        ElixirTokenKind::OpConcat => Token::OpConcat,
        ElixirTokenKind::OpRange => Token::OpRange,
        ElixirTokenKind::OpStep => Token::OpStep,
        ElixirTokenKind::OpLeftArrow => Token::OpLeftArrow,
        ElixirTokenKind::OpArrow => Token::OpArrow,
        ElixirTokenKind::OpFatArrow => Token::OpFatArrow,
        ElixirTokenKind::OpDefault => Token::OpDefault,
        ElixirTokenKind::OpWhen => Token::OpWhen,
        ElixirTokenKind::OpDoubleColon => Token::OpDoubleColon,
        ElixirTokenKind::OpBar => Token::OpBar,
        ElixirTokenKind::OpAmp => Token::OpAmp,
        ElixirTokenKind::OpAt => Token::OpAt,
        ElixirTokenKind::OpCaret => Token::OpCaret,
        ElixirTokenKind::OpDot => Token::OpDot,
        ElixirTokenKind::OpArrowL3 => Token::OpArrowL3,
        ElixirTokenKind::OpArrowR3 => Token::OpArrowR3,
        ElixirTokenKind::OpArrowLTilde => Token::OpArrowLTilde,
        ElixirTokenKind::OpArrowRTilde => Token::OpArrowRTilde,
        ElixirTokenKind::OpLtTilde => Token::OpLtTilde,
        ElixirTokenKind::OpTildeGt => Token::OpTildeGt,
        ElixirTokenKind::OpLtTildeGt => Token::OpLtTildeGt,
        ElixirTokenKind::OpChoice => Token::OpChoice,
        ElixirTokenKind::LParen => Token::LParen,
        ElixirTokenKind::RParen => Token::RParen,
        ElixirTokenKind::LBracket => Token::LBracket,
        ElixirTokenKind::RBracket => Token::RBracket,
        ElixirTokenKind::LBrace => Token::LBrace,
        ElixirTokenKind::RBrace => Token::RBrace,
        ElixirTokenKind::LBitstring => Token::LBitstring,
        ElixirTokenKind::RBitstring => Token::RBitstring,
        ElixirTokenKind::InterpStart => Token::InterpStart,
        ElixirTokenKind::Percent => Token::Percent,
        ElixirTokenKind::Tilde => Token::Tilde,
        ElixirTokenKind::Comma => Token::Comma,
        ElixirTokenKind::Semicolon => Token::Semicolon,
        ElixirTokenKind::Colon => Token::Colon,
        ElixirTokenKind::DoubleQuote => Token::DoubleQuote,
        ElixirTokenKind::SingleQuote => Token::SingleQuote,
        ElixirTokenKind::PunctLex => Token::PunctLex,
        ElixirTokenKind::ErrorLex => Token::ErrorLex,
    }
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
    let mut bits = summary.tokens.bits();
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
        if cflat.field().code() == field.0 {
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
