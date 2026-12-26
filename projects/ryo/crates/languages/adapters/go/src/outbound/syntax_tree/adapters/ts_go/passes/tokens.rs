//! Direct lexical token projection, operator extraction, comment collection, and token-kind bitset.

use super::super::constants::{BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, LINE_COMMENT_PREFIX};
use super::super::schemas;
use super::super::types::{
    BytePos, GoGrammarTables, MappedNode, MappedToken, MappedTsField, SourceText,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use core::num::NonZeroUsize;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeOperator, OperatorTag, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use tree_sitter::Node as TsNode;

/// Resolve the direct operator token of a Go operator-bearing production in O(1).
pub(in super::super) fn operator_of(
    node: TsNode<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
) -> NodeOperator {
    let Some(&MappedNode::Known(kind)) = tables.node_by_id.get(usize::from(node.kind_id())) else {
        return NodeOperator::Absent;
    };

    if matches!(
        kind,
        Node::BinaryExpression | Node::UnaryExpression | Node::AssignmentStatement
    ) {
        if let MappedTsField::Present(op_field) = tables.operator_field_id
            && let Some(op_node) = node.child_by_field_id(op_field.get())
            && let Some(&MappedToken::Known(tok)) =
                tables.token_by_id.get(usize::from(op_node.kind_id()))
        {
            let field = tables
                .field_by_ts_id
                .get(NonZeroUsize::from(op_field).get())
                .copied()
                .unwrap_or(FieldCode::NO_FIELD);
            return NodeOperator::Present {
                kind: syntax_types::kind_bits(Kind::Token(tok)),
                field,
                span: schemas::node_span(op_node, bom),
            };
        }
        return NodeOperator::Absent;
    }

    if !matches!(
        kind,
        Node::IncStatement
            | Node::DecStatement
            | Node::ShortVarDeclaration
            | Node::SendStatement
            | Node::RangeClause
            | Node::ChannelType
            | Node::ConstSpec
            | Node::VarSpec
    ) {
        return NodeOperator::Absent;
    }

    let mut cursor = node.walk();
    if !cursor.goto_first_child() {
        return NodeOperator::Absent;
    }
    loop {
        let child = cursor.node();
        if !child.is_named()
            && let Some(&MappedToken::Known(tok)) =
                tables.token_by_id.get(usize::from(child.kind_id()))
            && is_implicit_operator(kind, tok) == Flag::Raised
        {
            let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                tables
                    .field_by_ts_id
                    .get(NonZeroUsize::from(fid).get())
                    .copied()
                    .unwrap_or(FieldCode::NO_FIELD)
            });
            return NodeOperator::Present {
                kind: syntax_types::kind_bits(Kind::Token(tok)),
                field,
                span: schemas::node_span(child, bom),
            };
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    NodeOperator::Absent
}

/// Extract only the `OperatorTag` for `NodeFacts` construction.
#[inline]
pub(in super::super) fn operator_tag(
    node: TsNode<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
) -> OperatorTag {
    match operator_of(node, bom, tables) {
        NodeOperator::Absent => OperatorTag::Absent,
        NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
    }
}

/// Whether anonymous token `tok` is the canonical operator of `kind`.
const fn is_implicit_operator(kind: Node, tok: Token) -> Flag {
    let matched = (matches!(kind, Node::IncStatement) && matches!(tok, Token::Inc))
        || (matches!(kind, Node::DecStatement) && matches!(tok, Token::Dec))
        || (matches!(kind, Node::ShortVarDeclaration) && matches!(tok, Token::Define))
        || (matches!(kind, Node::SendStatement | Node::ChannelType) && matches!(tok, Token::Arrow))
        || (matches!(kind, Node::RangeClause) && matches!(tok, Token::Define | Token::Assign))
        || (matches!(kind, Node::ConstSpec | Node::VarSpec) && matches!(tok, Token::Assign));
    if matched {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Append direct lexical tokens and trivia owned by `node` matching `selection` in byte order.
pub(in super::super) fn direct_tokens(
    node: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let want_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    let mut prev_end = BytePos(node.start_byte());
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            let child_start = BytePos(child.start_byte());
            if want_ws == Flag::Raised && child_start > prev_end {
                push_whitespace_gap(source, prev_end, child_start, bom, ws_bits, out);
            }
            if child.kind_id() == tables.comment_kind_id.0 {
                let bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
                let keep = match selection {
                    TokenSelection::All => Flag::Raised,
                    TokenSelection::SignificantOnly => Flag::Lowered,
                    TokenSelection::Only(mask) => mask[bits],
                };
                if keep == Flag::Raised {
                    out.push(SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: schemas::node_span(child, bom),
                        significance: TokenSignificance::Trivia,
                    });
                }
            } else if !child.is_named()
                && let Some(&MappedToken::Known(tok)) =
                    tables.token_by_id.get(usize::from(child.kind_id()))
            {
                let bits = syntax_types::kind_bits(Kind::Token(tok));
                let keep = match selection {
                    TokenSelection::All | TokenSelection::SignificantOnly => Flag::Raised,
                    TokenSelection::Only(mask) => mask[bits],
                };
                if keep == Flag::Raised {
                    let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                        tables
                            .field_by_ts_id
                            .get(NonZeroUsize::from(fid).get())
                            .copied()
                            .unwrap_or(FieldCode::NO_FIELD)
                    });
                    out.push(SyntaxToken {
                        kind: bits,
                        field,
                        span: schemas::node_span(child, bom),
                        significance: TokenSignificance::Significant,
                    });
                }
            } else {
                // Direct named child production owns its own subtree tokens.
            }
            prev_end = BytePos(child.end_byte());
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        let node_end = BytePos(node.end_byte());
        if want_ws == Flag::Raised && node_end > prev_end {
            push_whitespace_gap(source, prev_end, node_end, bom, ws_bits, out);
        }
    }
}

/// Emit one whitespace trivia token if `source[from..to]` contains only ASCII whitespace.
fn push_whitespace_gap(
    source: SourceText<'_>,
    from: BytePos,
    to: BytePos,
    bom: Offset,
    ws_bits: KindBits,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(slice) = source.0.get(from.0..to.0) else {
        return;
    };
    if !slice.is_empty()
        && slice
            .bytes()
            .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        let shift = u32::from(bom);
        let start = u32::try_from(from.0)
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        let end = u32::try_from(to.0)
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        out.push(SyntaxToken {
            kind: ws_bits,
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            },
            significance: TokenSignificance::Trivia,
        });
    }
}

/// Collect every Go comment in source byte order lazily on demand.
pub(in super::super) fn collect_comments(
    root: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
) -> Box<[RawComment]> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    let comment_id = tables.comment_kind_id.0;
    loop {
        let node = cursor.node();
        if node.kind_id() == comment_id {
            let span = schemas::node_span(node, bom);
            let body = comment_body_span(node, source, bom, span);
            out.push(RawComment { span, body });
        } else if cursor.goto_first_child() {
            continue;
        } else {
            // Leaf non-comment node; advance to sibling or unwind.
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out.into_boxed_slice();
            }
        }
    }
}

/// Strip `//` or `/*`..`*/` delimiters from a Go comment span to form its body span.
fn comment_body_span(
    node: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    span: ByteSpan,
) -> ByteSpan {
    let shift = u32::from(bom);
    let start = node.start_byte();
    let end = node.end_byte();
    let Some(raw) = source.0.get(start..end) else {
        return span;
    };
    if raw.starts_with(LINE_COMMENT_PREFIX) {
        let trimmed_end = if raw.ends_with('\r') {
            end.saturating_sub(1)
        } else {
            end
        };
        let body_start = u32::try_from(start.saturating_add(LINE_COMMENT_PREFIX.len()))
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        let body_end = u32::try_from(trimmed_end)
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        ByteSpan {
            start: Offset::from(body_start),
            end: Offset::from(body_end.max(body_start)),
        }
    } else if raw.starts_with(BLOCK_COMMENT_OPEN)
        && raw.ends_with(BLOCK_COMMENT_CLOSE)
        && raw.len() >= BLOCK_COMMENT_OPEN.len() + BLOCK_COMMENT_CLOSE.len()
    {
        let body_start = u32::try_from(start.saturating_add(BLOCK_COMMENT_OPEN.len()))
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        let body_end = u32::try_from(end.saturating_sub(BLOCK_COMMENT_CLOSE.len()))
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        ByteSpan {
            start: Offset::from(body_start),
            end: Offset::from(body_end.max(body_start)),
        }
    } else {
        span
    }
}

/// Compute the exact set of lexical token kinds present in `root` when tokens are demanded.
pub(in super::super) fn collect_token_kinds(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
) -> KindMask {
    let mut mask = KindMask::default();
    if source
        .0
        .bytes()
        .any(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut cursor = root.walk();
    let comment_id = tables.comment_kind_id.0;
    loop {
        let node = cursor.node();
        let kind_id = node.kind_id();
        if kind_id == comment_id {
            mask.extend([syntax_types::kind_bits(Kind::Token(Token::Comment))]);
        } else if !node.is_named() {
            if let Some(&MappedToken::Known(tok)) = tables.token_by_id.get(usize::from(kind_id)) {
                mask.extend([syntax_types::kind_bits(Kind::Token(tok))]);
            }
        } else if cursor.goto_first_child() {
            continue;
        } else {
            // Leaf named production; advance.
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return mask;
            }
        }
    }
}
