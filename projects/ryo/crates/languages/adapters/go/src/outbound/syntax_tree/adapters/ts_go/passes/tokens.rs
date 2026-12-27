//! Direct lexical token projection and operator extraction for `tree-sitter-go`.

use super::super::schemas;
use super::super::types::{
    BytePos, GoGrammarTables, MappedNode, MappedToken, MappedTsField, SourceText,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use core::num::NonZeroUsize;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeOperator, OperatorTag, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use tree_sitter::{Node as TsNode, TreeCursor};

/// Resolve the direct operator token of a Go operator-bearing production in O(1) reusing `cursor`.
pub(in super::super) fn operator_of<'ast>(
    node: TsNode<'ast>,
    bom: Offset,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'ast>,
) -> NodeOperator {
    let Some(&MappedNode::Known(kind)) = tables.node_by_id.get(usize::from(node.kind_id())) else {
        return NodeOperator::Absent;
    };

    if matches!(
        kind,
        Node::BinaryExpression | Node::UnaryExpression | Node::AssignmentStatement
    ) {
        if let MappedTsField::Present(op_field) = tables.fields.operator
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

    cursor.reset(node);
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

/// Outcome of fast cursor-free `OperatorTag` extraction for a known Go `Node` kind.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum OperatorTagFast {
    /// Operator tag resolved in O(1) without touching a `TreeCursor`.
    Resolved(OperatorTag),
    /// Implicit operator must be scanned from direct unnamed children with a reusable cursor.
    ScanImplicit,
}

/// Extract `OperatorTag` without borrowing a `TreeCursor` for 99% of Go AST kinds.
#[inline]
pub(in super::super) fn operator_tag_fast(
    node: TsNode<'_>,
    kind: Node,
    tables: &GoGrammarTables,
) -> OperatorTagFast {
    if matches!(
        kind,
        Node::BinaryExpression | Node::UnaryExpression | Node::AssignmentStatement
    ) {
        if let MappedTsField::Present(op_field) = tables.fields.operator
            && let Some(op_node) = node.child_by_field_id(op_field.get())
            && let Some(&MappedToken::Known(tok)) =
                tables.token_by_id.get(usize::from(op_node.kind_id()))
        {
            return OperatorTagFast::Resolved(OperatorTag::Kind(syntax_types::kind_bits(
                Kind::Token(tok),
            )));
        }
        return OperatorTagFast::Resolved(OperatorTag::Absent);
    }
    if kind == Node::ShortVarDeclaration {
        return OperatorTagFast::Resolved(OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(
            Token::Define,
        ))));
    }
    if kind == Node::IncStatement {
        return OperatorTagFast::Resolved(OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(
            Token::Inc,
        ))));
    }
    if kind == Node::DecStatement {
        return OperatorTagFast::Resolved(OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(
            Token::Dec,
        ))));
    }
    if kind == Node::SendStatement {
        return OperatorTagFast::Resolved(OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(
            Token::Arrow,
        ))));
    }
    if matches!(
        kind,
        Node::RangeClause | Node::ChannelType | Node::ConstSpec | Node::VarSpec
    ) {
        return OperatorTagFast::ScanImplicit;
    }
    OperatorTagFast::Resolved(OperatorTag::Absent)
}

/// Scan direct unnamed children of `RangeClause`/`ChannelType`/`ConstSpec`/`VarSpec` for an implicit operator.
#[inline]
pub(in super::super) fn scan_implicit_operator_tag<'ast>(
    node: TsNode<'ast>,
    kind: Node,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'ast>,
) -> OperatorTag {
    cursor.reset(node);
    if !cursor.goto_first_child() {
        return OperatorTag::Absent;
    }
    loop {
        let child = cursor.node();
        if !child.is_named()
            && let Some(&MappedToken::Known(tok)) =
                tables.token_by_id.get(usize::from(child.kind_id()))
            && is_implicit_operator(kind, tok) == Flag::Raised
        {
            return OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(tok)));
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    OperatorTag::Absent
}

/// Whether anonymous token `tok` is the canonical operator of `kind`.
const fn is_implicit_operator(kind: Node, tok: Token) -> Flag {
    let matched = (matches!(kind, Node::IncStatement) && matches!(tok, Token::Inc))
        || (matches!(kind, Node::DecStatement) && matches!(tok, Token::Dec))
        || (matches!(kind, Node::ShortVarDeclaration) && matches!(tok, Token::Define))
        || (matches!(kind, Node::SendStatement | Node::ChannelType) && matches!(tok, Token::Arrow))
        || (matches!(kind, Node::RangeClause) && matches!(tok, Token::Define | Token::Assign))
        || (matches!(kind, Node::ConstSpec | Node::VarSpec) && matches!(tok, Token::Assign));
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Append direct lexical tokens and trivia owned by `node` matching `selection` in byte order.
pub(in super::super) fn direct_tokens<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
    selection: TokenSelection,
    cursor: &mut TreeCursor<'ast>,
    out: &mut Vec<SyntaxToken>,
) {
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let want_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    let mut prev_end = BytePos(node.start_byte());
    cursor.reset(node);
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
        out.push(SyntaxToken {
            kind: ws_bits,
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: schemas::to_offset(from.0, bom),
                end: schemas::to_offset(to.0, bom),
            },
            significance: TokenSignificance::Trivia,
        });
    }
}
