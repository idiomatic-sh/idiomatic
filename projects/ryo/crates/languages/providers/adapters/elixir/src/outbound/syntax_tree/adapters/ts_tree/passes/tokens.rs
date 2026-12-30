//! Direct lexical token, comment-merged whitespace trivia, and operator projection over `FlatNode`.

use super::super::schemas;
use super::super::types::{BomWidth, BytePos, CommentCursor, ExNode, ExSourceText, TokenCursor};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeOperator, SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{FlatNode, ParserSource};
use ryo_parser_elixir::{
    ElixirCommentSpan, ElixirField, ElixirLexKind, ElixirLexToken, ElixirNodeKind, ElixirOperator,
    ElixirTokenKind, ElixirTokenLookup,
};

/// Outcome of locating an operator token within a byte gap.
enum OpSpan {
    /// Matching operator token span found.
    Found(ByteSpan),
    /// No matching operator token in this gap.
    Absent,
}

/// Binary-search `tokens` for `target_tok` strictly inside `[gap_start, gap_end)`.
fn find_op_in_gap(
    tokens: &[ElixirLexToken],
    gap_start: BytePos,
    gap_end: BytePos,
    target_tok: ElixirTokenKind,
    source: ExSourceText<'_>,
) -> OpSpan {
    let idx = tokens.partition_point(|tok| u32::from(tok.start) < gap_start.0);
    let Some(tail) = tokens.get(idx..) else {
        return OpSpan::Absent;
    };
    if target_tok == ElixirTokenKind::OpNotIn {
        for pair in tail.windows(2_usize) {
            let Some(&first) = pair.first() else {
                break;
            };
            let Some(&second) = pair.get(1_usize) else {
                break;
            };
            if u32::from(first.start) >= gap_end.0 {
                break;
            }
            if first.kind == ElixirLexKind::OpKwNot
                && second.kind == ElixirLexKind::OpIn
                && u32::from(second.end) <= gap_end.0
            {
                return OpSpan::Found(ByteSpan {
                    start: Offset::from(u32::from(first.start)),
                    end: Offset::from(u32::from(second.end)),
                });
            }
        }
        return OpSpan::Absent;
    }
    for &tok in tail {
        if u32::from(tok.start) >= gap_end.0 {
            break;
        }
        if u32::from(tok.end) <= gap_end.0
            && ryo_parser_elixir::lex_to_token(tok, ParserSource::from(source.0))
                == ElixirTokenLookup::Present(target_tok)
        {
            return OpSpan::Found(ByteSpan {
                start: Offset::from(u32::from(tok.start)),
                end: Offset::from(u32::from(tok.end)),
            });
        }
    }
    OpSpan::Absent
}

/// Resolve the direct operator token and span for `BinaryOperator`, `UnaryOperator`, `Dot`, or `StabClause`.
pub(in super::super) fn operator_of(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    tokens: &[ElixirLexToken],
    node: ExNode,
    source: ExSourceText<'_>,
) -> NodeOperator {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return NodeOperator::Absent;
    };
    if !matches!(
        flat.kind(),
        ElixirNodeKind::BinaryOperator
            | ElixirNodeKind::UnaryOperator
            | ElixirNodeKind::Dot
            | ElixirNodeKind::StabClause
    ) {
        return NodeOperator::Absent;
    }
    let ElixirTokenLookup::Present(op_tok) = schemas::node_op(operators, node).token_kind() else {
        return NodeOperator::Absent;
    };
    let kind_bits = schemas::token_kind_bits(op_tok);
    let mut cursor = BytePos(u32::from(flat.start()));
    let flat_end = BytePos(u32::from(flat.end()));
    let subtree_end = u32::from(flat.subtree_end());
    let mut child = node.0.saturating_add(1_u32);
    let mut found = OpSpan::Absent;
    while child < subtree_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        let cstart = BytePos(u32::from(cflat.start()));
        if cstart > cursor
            && let OpSpan::Found(span) = find_op_in_gap(tokens, cursor, cstart, op_tok, source)
        {
            found = OpSpan::Found(span);
            break;
        }
        cursor = BytePos(cursor.0.max(u32::from(cflat.end())));
        child = u32::from(cflat.subtree_end());
    }
    if matches!(found, OpSpan::Absent) && flat_end > cursor {
        found = find_op_in_gap(tokens, cursor, flat_end, op_tok, source);
    }
    match found {
        OpSpan::Found(span) => NodeOperator::Present {
            kind: kind_bits,
            field: FieldCode::from(Field::Operator),
            span,
        },
        OpSpan::Absent => NodeOperator::Absent,
    }
}

/// Bundled inputs for direct lexical token projection on one flat Elixir node.
#[derive(Clone, Copy)]
pub(in super::super) struct DirectTokensQuery<'a> {
    /// Flat preorder Elixir AST nodes for the file.
    pub(in super::super) nodes: &'a [FlatNode<ElixirNodeKind, ElixirField>],
    /// Parallel 1-to-1 operator tags for `nodes`.
    pub(in super::super) operators: &'a [ElixirOperator],
    /// Pre-lexed Elixir tokens in byte order.
    pub(in super::super) tokens: &'a [ElixirLexToken],
    /// Pre-lexed full-source `#` comment spans in byte order.
    pub(in super::super) comments: &'a [ElixirCommentSpan],
    /// Target Elixir AST node.
    pub(in super::super) node: ExNode,
    /// Full UTF-8 Elixir source text.
    pub(in super::super) source: ExSourceText<'a>,
    /// Leading BOM byte width (`0` or `3`).
    pub(in super::super) bom_len: BomWidth,
    /// Caller token selection filter.
    pub(in super::super) selection: TokenSelection,
}

/// Determine incoming grammar field for a direct unnamed token inside `parent_kind`.
fn token_field_for_parent(
    parent_kind: ElixirNodeKind,
    tok: ElixirLexToken,
    parent_op: ElixirOperator,
) -> FieldCode {
    if matches!(
        tok.kind,
        ElixirLexKind::StringStart | ElixirLexKind::CharlistStart | ElixirLexKind::SigilOpen
    ) {
        return FieldCode::from(Field::QuotedStart);
    }
    if tok.kind == ElixirLexKind::QuotedEnd {
        return FieldCode::from(Field::QuotedEnd);
    }
    if matches!(
        parent_kind,
        ElixirNodeKind::BinaryOperator
            | ElixirNodeKind::UnaryOperator
            | ElixirNodeKind::Dot
            | ElixirNodeKind::StabClause
    ) && parent_op != ElixirOperator::None
    {
        return FieldCode::from(Field::Operator);
    }
    FieldCode::NO_FIELD
}

/// Monotonic gap emitter projecting direct tokens, `#` comments, and whitespace gaps for one node.
struct GapEmitter<'a, 'out> {
    /// Pre-lexed Elixir tokens in byte order.
    tokens: &'a [ElixirLexToken],
    /// Pre-lexed `#` comment spans in byte order.
    comments: &'a [ElixirCommentSpan],
    /// Full UTF-8 source text.
    source: ExSourceText<'a>,
    /// Parent AST kind.
    parent_kind: ElixirNodeKind,
    /// Parent operator tag (`ElixirOperator::None` when none).
    parent_op: ElixirOperator,
    /// Caller selection filter.
    selection: TokenSelection,
    /// Precomputed whitespace `KindBits`.
    ws_kind: KindBits,
    /// Precomputed flag indicating whether whitespace trivia is accepted by `selection`.
    accept_ws: Flag,
    /// Precomputed comment `KindBits`.
    comment_kind: KindBits,
    /// Current cursor inside `tokens`.
    tok_idx: TokenCursor,
    /// Current cursor inside `comments`.
    cmt_idx: CommentCursor,
    /// Running end offset of the last emitted token/comment inside the current gap.
    prev_end: BytePos,
    /// Destination token buffer.
    out: &'out mut Vec<SyntaxToken>,
}

impl GapEmitter<'_, '_> {
    /// Emit one whitespace trivia gap `[start, end)` if non-empty and selected.
    #[inline]
    fn emit_ws(&mut self, start: BytePos, end: BytePos) {
        if start < end && self.accept_ws == Flag::Raised {
            self.out.push(SyntaxToken {
                kind: self.ws_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(start.0),
                    end: Offset::from(end.0),
                },
                significance: TokenSignificance::Trivia,
            });
        }
    }

    /// Emit all direct tokens, comments, and whitespace gaps inside `[gap_start, gap_end)`.
    fn emit_gap(&mut self, gap_start: BytePos, gap_end: BytePos) {
        if gap_start >= gap_end {
            return;
        }
        while let Some(&tok) = self.tokens.get(self.tok_idx.0) {
            if u32::from(tok.end) <= gap_start.0 {
                self.tok_idx = TokenCursor(self.tok_idx.0.saturating_add(1_usize));
            } else {
                break;
            }
        }
        while let Some(&cmt) = self.comments.get(self.cmt_idx.0) {
            if u32::from(cmt.end) <= gap_start.0 {
                self.cmt_idx = CommentCursor(self.cmt_idx.0.saturating_add(1_usize));
            } else {
                break;
            }
        }

        self.prev_end = gap_start;
        loop {
            let next_tok =
                self.tokens.get(self.tok_idx.0).copied().filter(|tok| {
                    u32::from(tok.start) < gap_end.0 && u32::from(tok.end) <= gap_end.0
                });
            let next_cmt =
                self.comments.get(self.cmt_idx.0).copied().filter(|cmt| {
                    u32::from(cmt.start) < gap_end.0 && u32::from(cmt.end) <= gap_end.0
                });

            match (next_tok, next_cmt) {
                (None, None) => break,
                (Some(tok), None) => {
                    self.emit_one_token(tok, gap_end);
                }
                (None, Some(cmt)) => {
                    self.emit_one_comment(cmt);
                }
                (Some(tok), Some(cmt)) => {
                    if cmt.start < tok.start {
                        self.emit_one_comment(cmt);
                    } else {
                        self.emit_one_token(tok, gap_end);
                    }
                }
            }
        }
        let tail_start = self.prev_end;
        self.emit_ws(tail_start, gap_end);
    }

    /// Emit one `#` comment trivia token plus any preceding whitespace gap.
    fn emit_one_comment(&mut self, cmt: ElixirCommentSpan) {
        self.cmt_idx = CommentCursor(self.cmt_idx.0.saturating_add(1_usize));
        let cmt_start = BytePos(u32::from(cmt.start));
        let cmt_end = BytePos(u32::from(cmt.end));
        let prev = self.prev_end;
        self.emit_ws(prev, cmt_start);
        if self.selection[TokenProbe {
            kind: self.comment_kind,
            significance: TokenSignificance::Trivia,
        }] == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: self.comment_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(cmt_start.0),
                    end: Offset::from(cmt_end.0),
                },
                significance: TokenSignificance::Trivia,
            });
        }
        if cmt_end > self.prev_end {
            self.prev_end = cmt_end;
        }
    }

    /// Emit one direct significant lexical token (combining `not in` when parent op is `NotIn`).
    fn emit_one_token(&mut self, tok: ElixirLexToken, gap_end: BytePos) {
        self.tok_idx = TokenCursor(self.tok_idx.0.saturating_add(1_usize));
        let tok_start = BytePos(u32::from(tok.start));
        let tok_end = BytePos(u32::from(tok.end));
        let prev = self.prev_end;
        self.emit_ws(prev, tok_start);

        if tok.kind == ElixirLexKind::OpKwNot
            && self.parent_op == ElixirOperator::NotIn
            && let Some(&in_tok) = self.tokens.get(self.tok_idx.0)
            && in_tok.kind == ElixirLexKind::OpIn
            && u32::from(in_tok.end) <= gap_end.0
        {
            self.tok_idx = TokenCursor(self.tok_idx.0.saturating_add(1_usize));
            let in_end = BytePos(u32::from(in_tok.end));
            let kind = schemas::token_kind_bits(ElixirTokenKind::OpNotIn);
            if self.selection[TokenProbe {
                kind: kind,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
            {
                self.out.push(SyntaxToken {
                    kind,
                    field: FieldCode::from(Field::Operator),
                    span: ByteSpan {
                        start: Offset::from(tok_start.0),
                        end: Offset::from(in_end.0),
                    },
                    significance: TokenSignificance::Significant,
                });
            }
            if in_end > self.prev_end {
                self.prev_end = in_end;
            }
            return;
        }

        if let ElixirTokenLookup::Present(vocab_tok) =
            ryo_parser_elixir::lex_to_token(tok, ParserSource::from(self.source.0))
        {
            let kind = schemas::token_kind_bits(vocab_tok);
            if self.selection[TokenProbe {
                kind: kind,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
            {
                let field = token_field_for_parent(self.parent_kind, tok, self.parent_op);
                self.out.push(SyntaxToken {
                    kind,
                    field,
                    span: ByteSpan {
                        start: Offset::from(tok_start.0),
                        end: Offset::from(tok_end.0),
                    },
                    significance: TokenSignificance::Significant,
                });
            }
        }
        if tok_end > self.prev_end {
            self.prev_end = tok_end;
        }
    }
}

/// Append direct lexical tokens and trivia owned by `query.node` matching `query.selection`.
pub(in super::super) fn direct_tokens(query: DirectTokensQuery<'_>, out: &mut Vec<SyntaxToken>) {
    let Some(&flat) = query.nodes.get(schemas::u32_to_usize(query.node.0)) else {
        return;
    };
    let node_kind = flat.kind();
    if schemas::flat_is_leaf(node_kind) == Flag::Raised {
        if let ElixirTokenLookup::Present(tok) = ryo_parser_elixir::leaf_token_for_node(node_kind) {
            let kind = schemas::token_kind_bits(tok);
            if query.selection[TokenProbe {
                kind: kind,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
            {
                out.push(SyntaxToken {
                    kind,
                    field: FieldCode::NO_FIELD,
                    span: schemas::flat_span(flat),
                    significance: TokenSignificance::Significant,
                });
            }
        }
        return;
    }

    let flat_start = BytePos(if node_kind == ElixirNodeKind::Source {
        u32::from(flat.start()).max(query.bom_len.0)
    } else {
        u32::from(flat.start())
    });
    let flat_end = BytePos(u32::from(flat.end()));
    let subtree_end = u32::from(flat.subtree_end());
    let tok_start = TokenCursor(
        query
            .tokens
            .partition_point(|tok| u32::from(tok.start) < flat_start.0),
    );
    let cmt_start = CommentCursor(
        query
            .comments
            .partition_point(|cmt| u32::from(cmt.start) < flat_start.0),
    );
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let mut emitter = GapEmitter {
        tokens: query.tokens,
        comments: query.comments,
        source: query.source,
        parent_kind: node_kind,
        parent_op: schemas::node_op(query.operators, query.node),
        selection: query.selection,
        ws_kind,
        accept_ws: query.selection[TokenProbe {
            kind: ws_kind,
            significance: TokenSignificance::Trivia,
        }],
        comment_kind: syntax_types::kind_bits(Kind::Token(Token::Comment)),
        tok_idx: tok_start,
        cmt_idx: cmt_start,
        prev_end: flat_start,
        out,
    };

    let mut cursor = flat_start;
    let mut child = query.node.0.saturating_add(1_u32);
    while child < subtree_end {
        let Some(&cflat) = query.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        let cstart = BytePos(u32::from(cflat.start()));
        if cstart > cursor {
            emitter.emit_gap(cursor, cstart);
        }
        cursor = BytePos(cursor.0.max(u32::from(cflat.end())));
        child = u32::from(cflat.subtree_end());
    }
    if flat_end > cursor {
        emitter.emit_gap(cursor, flat_end);
    }
}
