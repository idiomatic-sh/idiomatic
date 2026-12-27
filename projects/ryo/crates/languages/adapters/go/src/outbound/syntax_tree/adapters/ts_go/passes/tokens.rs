//! Direct lexical token, comment-merged trivia, and operator projection over `FlatGoNode` and `LexToken`.

use super::super::schemas;
use super::super::types::{DecodedNodeKind, FlatGoNode, GoNode, LexToken, OpLookup, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeOperator, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Resolve the operator token and span for binary, unary, inc/dec, assignment, or range nodes.
pub(in super::super) fn operator_of(
    nodes: &[FlatGoNode],
    tokens: &[LexToken],
    node: GoNode,
    bom: Offset,
) -> NodeOperator {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return NodeOperator::Absent;
    };
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return NodeOperator::Absent;
    };
    let OpLookup::Present(op_tok) = schemas::decode_op(flat.op_raw) else {
        return NodeOperator::Absent;
    };
    let shift = u32::from(bom);
    let kind_bits = syntax_types::kind_bits(Kind::Token(op_tok));

    let span = if kind == Node::UnaryExpression {
        let gap_end = nodes
            .get(schemas::u32_to_usize(node.0.saturating_add(1_u32)))
            .map_or(flat.end, |child| child.start);
        find_op_in_gap(tokens, flat.start, gap_end, op_tok, shift)
    } else if matches!(kind, Node::IncStatement | Node::DecStatement) {
        let gap_start = nodes
            .get(schemas::u32_to_usize(node.0.saturating_add(1_u32)))
            .map_or(flat.start, |child| child.end);
        find_op_in_gap(tokens, gap_start, flat.end, op_tok, shift)
    } else if matches!(
        kind,
        Node::BinaryExpression
            | Node::AssignmentStatement
            | Node::ShortVarDeclaration
            | Node::RangeClause
            | Node::VarSpec
            | Node::ConstSpec
    ) {
        let mut cursor = flat.start;
        let mut child = node.0.saturating_add(1_u32);
        let mut found = OpSpan::Absent;
        while child < flat.subtree_end {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if cflat.start > cursor
                && let OpSpan::Found(span) =
                    find_op_in_gap(tokens, cursor, cflat.start, op_tok, shift)
            {
                found = OpSpan::Found(span);
                break;
            }
            cursor = cursor.max(cflat.end);
            child = cflat.subtree_end;
        }
        if matches!(found, OpSpan::Absent) && flat.end > cursor {
            found = find_op_in_gap(tokens, cursor, flat.end, op_tok, shift);
        }
        found
    } else {
        OpSpan::Absent
    };

    if let OpSpan::Found(span) = span {
        let field = if matches!(
            kind,
            Node::BinaryExpression | Node::UnaryExpression | Node::AssignmentStatement
        ) {
            FieldCode::from(Role::Operator)
        } else {
            FieldCode::NO_FIELD
        };
        return NodeOperator::Present {
            kind: kind_bits,
            field,
            span,
        };
    }
    NodeOperator::Absent
}

/// Outcome of locating an operator token within a byte gap.
enum OpSpan {
    /// Matching operator token span found.
    Found(ByteSpan),
    /// No matching operator token in this gap.
    Absent,
}

/// Binary-search `tokens` for `target_tok` strictly inside `[gap_start, gap_end)`.
fn find_op_in_gap(
    tokens: &[LexToken],
    gap_start: u32,
    gap_end: u32,
    target_tok: Token,
    bom_shift: u32,
) -> OpSpan {
    let idx = tokens.partition_point(|tok| tok.start < gap_start);
    let Some(tail) = tokens.get(idx..) else {
        return OpSpan::Absent;
    };
    for &tok in tail {
        if tok.start >= gap_end {
            break;
        }
        if tok.end <= gap_end && schemas::lex_to_token(tok.kind) == OpLookup::Present(target_tok) {
            return OpSpan::Found(ByteSpan {
                start: Offset::from(tok.start.saturating_add(bom_shift)),
                end: Offset::from(tok.end.saturating_add(bom_shift)),
            });
        }
    }
    OpSpan::Absent
}

/// Bundled inputs for direct lexical token projection on a flat Go node.
#[derive(Clone, Copy)]
pub(in super::super) struct DirectTokensQuery<'a> {
    /// Flat preorder Go AST nodes for the file.
    pub nodes: &'a [FlatGoNode],
    /// Pre-lexed Go tokens in byte order.
    pub tokens: &'a [LexToken],
    /// Lazily materialized raw comments (empty when not requested).
    pub comments: &'a [RawComment],
    /// Target Go AST node.
    pub node: GoNode,
    /// Post-BOM UTF-8 Go source text.
    pub source: SourceText<'a>,
    /// Leading BOM byte shift.
    pub bom: Offset,
    /// Caller token selection filter.
    pub selection: TokenSelection,
}

/// Monotonic single-pass direct-token and trivia emitter over a flat Go node's child gaps.
struct GapEmitter<'a, 'out> {
    /// Pre-lexed Go tokens in byte order.
    tokens: &'a [LexToken],
    /// Lazily materialized raw comments.
    comments: &'a [RawComment],
    /// Post-BOM UTF-8 Go source text.
    source: SourceText<'a>,
    /// Leading BOM byte shift.
    bom_shift: u32,
    /// Caller token selection filter.
    selection: TokenSelection,
    /// Whether `Extra::Whitespace` trivia tokens are requested.
    want_ws: Flag,
    /// Whether `Token::Comment` trivia tokens are requested.
    want_comments: Flag,
    /// Precomputed `KindBits` for `Extra::Whitespace`.
    ws_bits: KindBits,
    /// Precomputed `KindBits` for `Token::Comment`.
    comment_bits: KindBits,
    /// Operator token that receives `Role::Operator` field code on this parent node.
    op_field_tok: OpLookup,
    /// Monotonic cursor inside `tokens`.
    tok_idx: usize,
    /// Monotonic cursor inside `comments`.
    com_idx: usize,
    /// Destination token buffer.
    out: &'out mut Vec<SyntaxToken>,
}

/// Whether `selection` includes a significant token with kind `bits`.
#[inline]
fn wants_significant(selection: TokenSelection, bits: KindBits) -> Flag {
    match selection {
        TokenSelection::All | TokenSelection::SignificantOnly => Flag::Raised,
        TokenSelection::Only(mask) => mask[bits],
    }
}

impl GapEmitter<'_, '_> {
    /// Emit one ASCII whitespace trivia token if `source[from..to]` is non-empty ASCII whitespace.
    #[inline]
    fn push_whitespace_gap(&mut self, from: u32, to: u32) {
        if self.want_ws == Flag::Lowered || to <= from {
            return;
        }
        let Some(slice) = self
            .source
            .0
            .get(schemas::u32_to_usize(from)..schemas::u32_to_usize(to))
        else {
            return;
        };
        if slice.is_empty() {
            return;
        }
        for byte in slice.bytes() {
            if !matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
                return;
            }
        }
        self.out.push(SyntaxToken {
            kind: self.ws_bits,
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: Offset::from(from.saturating_add(self.bom_shift)),
                end: Offset::from(to.saturating_add(self.bom_shift)),
            },
            significance: TokenSignificance::Trivia,
        });
    }

    /// Emit one significant token and advance `prev_end`.
    #[inline]
    fn emit_token(&mut self, lt: LexToken, tok: Token, prev_end: u32) -> u32 {
        self.push_whitespace_gap(prev_end, lt.start);
        let bits = syntax_types::kind_bits(Kind::Token(tok));
        if wants_significant(self.selection, bits) == Flag::Raised {
            let field = if self.op_field_tok == OpLookup::Present(tok) {
                FieldCode::from(Role::Operator)
            } else {
                FieldCode::NO_FIELD
            };
            self.out.push(SyntaxToken {
                kind: bits,
                field,
                span: ByteSpan {
                    start: Offset::from(lt.start.saturating_add(self.bom_shift)),
                    end: Offset::from(lt.end.saturating_add(self.bom_shift)),
                },
                significance: TokenSignificance::Significant,
            });
        }
        prev_end.max(lt.end)
    }

    /// Emit one comment trivia token and advance `prev_end`.
    #[inline]
    fn emit_comment(&mut self, c_start: u32, c_end: u32, span: ByteSpan, prev_end: u32) -> u32 {
        self.push_whitespace_gap(prev_end, c_start);
        if self.want_comments == Flag::Raised {
            self.out.push(SyntaxToken {
                kind: self.comment_bits,
                field: FieldCode::NO_FIELD,
                span,
                significance: TokenSignificance::Trivia,
            });
        }
        prev_end.max(c_end)
    }

    /// Stream every direct token, comment, and whitespace gap across `flat` in one flat loop.
    fn run_gaps(&mut self, nodes: &[FlatGoNode], parent_idx: u32, flat: FlatGoNode) {
        let mut child = parent_idx.saturating_add(1_u32);
        let mut gap_start = flat.start;
        let mut gap_end = flat.end;
        let mut next_cursor = flat.end;
        let mut in_gap = Flag::Lowered;
        let mut prev_end = flat.start;

        loop {
            if in_gap == Flag::Lowered {
                if child < flat.subtree_end {
                    let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
                        break;
                    };
                    child = cflat.subtree_end;
                    if cflat.start > gap_start {
                        gap_end = cflat.start;
                        next_cursor = gap_start.max(cflat.end);
                        prev_end = gap_start;
                        in_gap = Flag::Raised;
                        continue;
                    }
                    gap_start = gap_start.max(cflat.end);
                    continue;
                }
                if flat.end > gap_start {
                    gap_end = flat.end;
                    next_cursor = flat.end;
                    prev_end = gap_start;
                    in_gap = Flag::Raised;
                    continue;
                }
                break;
            }

            if let Some(&lt) = self.tokens.get(self.tok_idx)
                && lt.start < gap_end
                && (lt.start < gap_start
                    || lt.end > gap_end
                    || schemas::lex_to_token(lt.kind) == OpLookup::Absent)
            {
                self.tok_idx = self.tok_idx.saturating_add(1_usize);
                continue;
            }

            if let Some(&com) = self.comments.get(self.com_idx) {
                let c_start = u32::from(com.span.start).saturating_sub(self.bom_shift);
                let c_end = u32::from(com.span.end).saturating_sub(self.bom_shift);
                if c_start < gap_start || (c_start < gap_end && c_end > gap_end) {
                    self.com_idx = self.com_idx.saturating_add(1_usize);
                    continue;
                }
            }

            let tok_cand = self.tokens.get(self.tok_idx).and_then(|&lt| {
                if lt.start < gap_end
                    && let OpLookup::Present(tok) = schemas::lex_to_token(lt.kind)
                {
                    Some((lt, tok))
                } else {
                    None
                }
            });
            let com_cand = self.comments.get(self.com_idx).and_then(|&com| {
                let c_start = u32::from(com.span.start).saturating_sub(self.bom_shift);
                let c_end = u32::from(com.span.end).saturating_sub(self.bom_shift);
                (c_start < gap_end && c_end <= gap_end).then_some((c_start, c_end, com.span))
            });

            match (tok_cand, com_cand) {
                (Some((lt, tok)), None) => {
                    self.tok_idx = self.tok_idx.saturating_add(1_usize);
                    prev_end = self.emit_token(lt, tok, prev_end);
                }
                (None, Some((c_start, c_end, span))) => {
                    self.com_idx = self.com_idx.saturating_add(1_usize);
                    prev_end = self.emit_comment(c_start, c_end, span, prev_end);
                }
                (Some((lt, tok)), Some((c_start, c_end, span))) => {
                    if lt.start <= c_start {
                        self.tok_idx = self.tok_idx.saturating_add(1_usize);
                        prev_end = self.emit_token(lt, tok, prev_end);
                    } else {
                        self.com_idx = self.com_idx.saturating_add(1_usize);
                        prev_end = self.emit_comment(c_start, c_end, span, prev_end);
                    }
                }
                (None, None) => {
                    self.push_whitespace_gap(prev_end, gap_end);
                    gap_start = next_cursor;
                    in_gap = Flag::Lowered;
                }
            }
        }
    }
}

/// Build special quote/leaf tokens for string literals and single-token statements (`[Option; 2]`).
fn special_leaf_tokens(
    kind: Node,
    flat: FlatGoNode,
    shift: u32,
    selection: TokenSelection,
) -> SpecialLeafTokens {
    if kind == Node::InterpretedStringLiteral || kind == Node::RawStringLiteral {
        if flat.end >= flat.start.saturating_add(2_u32) {
            let delim = if kind == Node::InterpretedStringLiteral {
                Token::DoubleQuote
            } else {
                Token::Backtick
            };
            let bits = syntax_types::kind_bits(Kind::Token(delim));
            if wants_significant(selection, bits) == Flag::Raised {
                return SpecialLeafTokens::Pair(
                    SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(flat.start.saturating_add(shift)),
                            end: Offset::from(
                                flat.start.saturating_add(1_u32).saturating_add(shift),
                            ),
                        },
                        significance: TokenSignificance::Significant,
                    },
                    SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(
                                flat.end.saturating_sub(1_u32).saturating_add(shift),
                            ),
                            end: Offset::from(flat.end.saturating_add(shift)),
                        },
                        significance: TokenSignificance::Significant,
                    },
                );
            }
        }
        return SpecialLeafTokens::HandledEmpty;
    }
    if matches!(
        kind,
        Node::EmptyStatement | Node::FallthroughStatement | Node::Dot
    ) {
        let tok = if kind == Node::EmptyStatement {
            Token::Semicolon
        } else if kind == Node::FallthroughStatement {
            Token::Fallthrough
        } else {
            Token::Period
        };
        let bits = syntax_types::kind_bits(Kind::Token(tok));
        if wants_significant(selection, bits) == Flag::Raised {
            return SpecialLeafTokens::Single(SyntaxToken {
                kind: bits,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(flat.start.saturating_add(shift)),
                    end: Offset::from(flat.end.saturating_add(shift)),
                },
                significance: TokenSignificance::Significant,
            });
        }
        return SpecialLeafTokens::HandledEmpty;
    }
    SpecialLeafTokens::NotSpecial
}

/// Pure result of classifying special leaf/string-delimiter direct tokens.
enum SpecialLeafTokens {
    /// Emit two quote delimiter tokens.
    Pair(SyntaxToken, SyntaxToken),
    /// Emit one leaf token.
    Single(SyntaxToken),
    /// Node was a special string/leaf node, filtered out by `selection`.
    HandledEmpty,
    /// Regular interior or non-special leaf node.
    NotSpecial,
}

/// Append direct lexical tokens and trivia owned by `query.node` matching `query.selection`.
pub(in super::super) fn direct_tokens(query: DirectTokensQuery<'_>, out: &mut Vec<SyntaxToken>) {
    let DirectTokensQuery {
        nodes,
        tokens,
        comments,
        node,
        source,
        bom,
        selection,
    } = query;
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return;
    };
    let shift = u32::from(bom);
    match special_leaf_tokens(kind, flat, shift, selection) {
        SpecialLeafTokens::Pair(open, close) => {
            out.push(open);
            out.push(close);
            return;
        }
        SpecialLeafTokens::Single(tok) => {
            out.push(tok);
            return;
        }
        SpecialLeafTokens::HandledEmpty => return,
        SpecialLeafTokens::NotSpecial => {}
    }
    if schemas::is_leaf_node(kind) == Flag::Raised {
        return;
    }

    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
    let want_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    let want_comments = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[comment_bits],
    };
    let op_field_tok = if matches!(
        kind,
        Node::BinaryExpression | Node::UnaryExpression | Node::AssignmentStatement
    ) {
        schemas::decode_op(flat.op_raw)
    } else {
        OpLookup::Absent
    };
    let tok_idx = tokens.partition_point(|tok| tok.start < flat.start);
    let com_idx = if want_comments == Flag::Raised || want_ws == Flag::Raised {
        let shifted_start = Offset::from(flat.start.saturating_add(shift));
        comments.partition_point(|com| com.span.start < shifted_start)
    } else {
        comments.len()
    };
    let mut emitter = GapEmitter {
        tokens,
        comments,
        source,
        bom_shift: shift,
        selection,
        want_ws,
        want_comments,
        ws_bits,
        comment_bits,
        op_field_tok,
        tok_idx,
        com_idx,
        out,
    };
    emitter.run_gaps(nodes, node.0, flat);
}
