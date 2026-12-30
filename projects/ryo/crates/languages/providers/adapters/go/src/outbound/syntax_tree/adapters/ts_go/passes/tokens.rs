//! Direct lexical token, comment-merged trivia, and operator projection over flat Go nodes and tokens.

use super::super::schemas;
use super::super::types::{GoCommentIndex, GoNode, GoTokenIndex, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeOperator, SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{FlatNode, ParserSource, SourceOffset};
use ryo_parser_go::{GoField, GoLexToken, GoNodeKind, GoOperator, GoTokenKind};

/// Resolve the operator token and span for binary, unary, inc/dec, assignment, or range nodes.
pub(in super::super) fn operator_of(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    operators: &[GoOperator],
    tokens: &[GoLexToken],
    node: GoNode,
) -> NodeOperator {
    let idx = schemas::u32_to_usize(node.0);
    let Some(&flat) = nodes.get(idx) else {
        return NodeOperator::Absent;
    };
    let Some(&GoOperator::Token(op_tok)) = operators.get(idx) else {
        return NodeOperator::Absent;
    };
    let kind = flat.kind();
    let kind_bits = syntax_types::kind_bits(Kind::Token(schemas::go_token_to_token(op_tok)));
    let flat_start = Offset::from(u32::from(flat.start()));
    let flat_end = Offset::from(u32::from(flat.end()));

    let span = if kind == GoNodeKind::UnaryExpression {
        let gap_end = match nodes.get(schemas::u32_to_usize(node.0.saturating_add(1_u32))) {
            Some(&child) => Offset::from(u32::from(child.start())),
            None => flat_end,
        };
        find_op_in_gap(
            tokens,
            ByteSpan {
                start: flat_start,
                end: gap_end,
            },
            op_tok,
        )
    } else if matches!(kind, GoNodeKind::IncStatement | GoNodeKind::DecStatement) {
        let gap_start = match nodes.get(schemas::u32_to_usize(node.0.saturating_add(1_u32))) {
            Some(&child) => Offset::from(u32::from(child.end())),
            None => flat_start,
        };
        find_op_in_gap(
            tokens,
            ByteSpan {
                start: gap_start,
                end: flat_end,
            },
            op_tok,
        )
    } else if matches!(
        kind,
        GoNodeKind::BinaryExpression
            | GoNodeKind::AssignmentStatement
            | GoNodeKind::ShortVarDeclaration
            | GoNodeKind::RangeClause
            | GoNodeKind::VarSpec
            | GoNodeKind::ConstSpec
    ) {
        let end = u32::from(flat.subtree_end());
        let mut cursor = flat_start;
        let mut child = node.0.saturating_add(1_u32);
        let mut found = OpSpan::Absent;
        while child < end {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let c_start = Offset::from(u32::from(cflat.start()));
            if c_start > cursor
                && let OpSpan::Found(span) = find_op_in_gap(
                    tokens,
                    ByteSpan {
                        start: cursor,
                        end: c_start,
                    },
                    op_tok,
                )
            {
                found = OpSpan::Found(span);
                break;
            }
            let c_end = Offset::from(u32::from(cflat.end()));
            cursor = cursor.max(c_end);
            child = u32::from(cflat.subtree_end());
        }
        if matches!(found, OpSpan::Absent) && flat_end > cursor {
            found = find_op_in_gap(
                tokens,
                ByteSpan {
                    start: cursor,
                    end: flat_end,
                },
                op_tok,
            );
        }
        found
    } else {
        OpSpan::Absent
    };

    if let OpSpan::Found(span) = span {
        let field = if matches!(
            kind,
            GoNodeKind::BinaryExpression
                | GoNodeKind::UnaryExpression
                | GoNodeKind::AssignmentStatement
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

/// Binary-search `tokens` for `target_tok` strictly inside `[gap.start, gap.end)`.
fn find_op_in_gap(tokens: &[GoLexToken], gap: ByteSpan, target_tok: GoTokenKind) -> OpSpan {
    let gap_start = u32::from(gap.start);
    let gap_end = u32::from(gap.end);
    let idx = tokens.partition_point(|tok| u32::from(tok.start) < gap_start);
    let Some(tail) = tokens.get(idx..) else {
        return OpSpan::Absent;
    };
    for &tok in tail {
        let t_start = u32::from(tok.start);
        let t_end = u32::from(tok.end);
        if t_start >= gap_end {
            break;
        }
        if t_end <= gap_end && tok.kind.to_token_kind() == GoOperator::Token(target_tok) {
            return OpSpan::Found(ByteSpan {
                start: Offset::from(t_start),
                end: Offset::from(t_end),
            });
        }
    }
    OpSpan::Absent
}

/// Bundled inputs for direct lexical token projection on a flat Go node.
#[derive(Clone, Copy)]
pub(in super::super) struct DirectTokensQuery<'a> {
    /// Flat preorder Go AST nodes for the file.
    pub nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// 1-to-1 preorder operator tags aligned with `nodes`.
    pub operators: &'a [GoOperator],
    /// Pre-lexed Go tokens in byte order.
    pub tokens: &'a [GoLexToken],
    /// Lazily materialized raw comments (empty when not requested).
    pub comments: &'a [RawComment],
    /// Target Go AST node.
    pub node: GoNode,
    /// Full UTF-8 Go source text.
    pub source: SourceText<'a>,
    /// Caller token selection filter.
    pub selection: TokenSelection,
}

/// Next significant token and comment candidates inside the active byte gap.
struct GoGapCandidates {
    /// Next significant lexical token candidate.
    token: TokenCandidate,
    /// Next comment trivia candidate.
    comment: CommentCandidate,
}

/// Monotonic single-pass direct-token and trivia emitter over a flat Go node's child gaps.
struct GapEmitter<'a, 'out> {
    /// Pre-lexed Go tokens in byte order.
    tokens: &'a [GoLexToken],
    /// Lazily materialized raw comments.
    comments: &'a [RawComment],
    /// Full UTF-8 Go source text.
    source: SourceText<'a>,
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
    op_field_tok: GoOperator,
    /// Monotonic cursor inside `tokens`.
    tok_idx: GoTokenIndex,
    /// Monotonic cursor inside `comments`.
    com_idx: GoCommentIndex,
    /// Destination token buffer.
    out: &'out mut Vec<SyntaxToken>,
}

impl GapEmitter<'_, '_> {
    /// Emit one ASCII whitespace trivia token if `source[gap.start..gap.end]` is non-empty ASCII whitespace.
    #[inline]
    fn push_whitespace_gap(&mut self, gap: ByteSpan) {
        let from = u32::from(gap.start);
        let to = u32::from(gap.end);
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
            span: gap,
            significance: TokenSignificance::Trivia,
        });
    }

    /// Emit one significant token and advance `prev_end`.
    #[inline]
    fn emit_token(&mut self, lt: GoLexToken, tok: GoTokenKind, prev_end: Offset) -> Offset {
        let start = Offset::from(u32::from(lt.start));
        let end = Offset::from(u32::from(lt.end));
        self.push_whitespace_gap(ByteSpan {
            start: prev_end,
            end: start,
        });
        let bits = syntax_types::kind_bits(Kind::Token(schemas::go_token_to_token(tok)));
        if self.selection[TokenProbe {
            kind: bits,
            significance: TokenSignificance::Significant,
        }] == Flag::Raised
        {
            let field = if self.op_field_tok == GoOperator::Token(tok) {
                FieldCode::from(Role::Operator)
            } else {
                FieldCode::NO_FIELD
            };
            self.out.push(SyntaxToken {
                kind: bits,
                field,
                span: ByteSpan { start, end },
                significance: TokenSignificance::Significant,
            });
        }
        prev_end.max(end)
    }

    /// Emit one comment trivia token and advance `prev_end`.
    #[inline]
    fn emit_comment(&mut self, span: ByteSpan, prev_end: Offset) -> Offset {
        self.push_whitespace_gap(ByteSpan {
            start: prev_end,
            end: span.start,
        });
        if self.want_comments == Flag::Raised {
            self.out.push(SyntaxToken {
                kind: self.comment_bits,
                field: FieldCode::NO_FIELD,
                span,
                significance: TokenSignificance::Trivia,
            });
        }
        prev_end.max(span.end)
    }

    /// Peek the next significant token and comment candidates inside the active gap ending at `gap_end`.
    #[inline]
    fn next_candidates(&self, gap_end: Offset) -> GoGapCandidates {
        let gap_end_u32 = u32::from(gap_end);
        let token = match self.tokens.get(self.tok_idx.0) {
            Some(&lt) if u32::from(lt.start) < gap_end_u32 => match lt.kind.to_token_kind() {
                GoOperator::Token(tok) => TokenCandidate::Ready(lt, tok),
                GoOperator::None => TokenCandidate::None,
            },
            Some(_) | None => TokenCandidate::None,
        };
        let comment = match self.comments.get(self.com_idx.0) {
            Some(&com) if com.span.start < gap_end && com.span.end <= gap_end => {
                CommentCandidate::Ready(com.span)
            }
            Some(_) | None => CommentCandidate::None,
        };
        GoGapCandidates { token, comment }
    }

    /// Stream every direct token, comment, and whitespace gap across `flat` in one flat loop.
    fn run_gaps(
        &mut self,
        nodes: &[FlatNode<GoNodeKind, GoField>],
        parent: GoNode,
        flat: FlatNode<GoNodeKind, GoField>,
    ) {
        let flat_start = Offset::from(u32::from(flat.start()));
        let flat_end = Offset::from(u32::from(flat.end()));
        let subtree_end = u32::from(flat.subtree_end());
        let mut child = parent.0.saturating_add(1_u32);
        let mut gap_start = flat_start;
        let mut gap_end = flat_end;
        let mut next_cursor = flat_end;
        let mut in_gap = Flag::Lowered;
        let mut prev_end = flat_start;

        loop {
            if in_gap == Flag::Lowered {
                if child < subtree_end {
                    let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
                        break;
                    };
                    let c_start = Offset::from(u32::from(cflat.start()));
                    let c_end = Offset::from(u32::from(cflat.end()));
                    child = u32::from(cflat.subtree_end());
                    if c_start > gap_start {
                        gap_end = c_start;
                        next_cursor = gap_start.max(c_end);
                        prev_end = gap_start;
                        in_gap = Flag::Raised;
                        continue;
                    }
                    gap_start = gap_start.max(c_end);
                    continue;
                }
                if flat_end > gap_start {
                    gap_end = flat_end;
                    next_cursor = flat_end;
                    prev_end = gap_start;
                    in_gap = Flag::Raised;
                    continue;
                }
                break;
            }

            if let Some(&lt) = self.tokens.get(self.tok_idx.0) {
                let lt_start = Offset::from(u32::from(lt.start));
                let lt_end = Offset::from(u32::from(lt.end));
                if lt_start < gap_end
                    && (lt_start < gap_start
                        || lt_end > gap_end
                        || lt.kind.to_token_kind() == GoOperator::None)
                {
                    self.tok_idx = GoTokenIndex(self.tok_idx.0.saturating_add(1_usize));
                    continue;
                }
            }

            if let Some(&com) = self.comments.get(self.com_idx.0)
                && (com.span.start < gap_start
                    || (com.span.start < gap_end && com.span.end > gap_end))
            {
                self.com_idx = GoCommentIndex(self.com_idx.0.saturating_add(1_usize));
                continue;
            }

            let candidates = self.next_candidates(gap_end);
            match (candidates.token, candidates.comment) {
                (TokenCandidate::Ready(lt, tok), CommentCandidate::None) => {
                    self.tok_idx = GoTokenIndex(self.tok_idx.0.saturating_add(1_usize));
                    prev_end = self.emit_token(lt, tok, prev_end);
                }
                (TokenCandidate::None, CommentCandidate::Ready(span)) => {
                    self.com_idx = GoCommentIndex(self.com_idx.0.saturating_add(1_usize));
                    prev_end = self.emit_comment(span, prev_end);
                }
                (TokenCandidate::Ready(lt, tok), CommentCandidate::Ready(span)) => {
                    if Offset::from(u32::from(lt.start)) <= span.start {
                        self.tok_idx = GoTokenIndex(self.tok_idx.0.saturating_add(1_usize));
                        prev_end = self.emit_token(lt, tok, prev_end);
                    } else {
                        self.com_idx = GoCommentIndex(self.com_idx.0.saturating_add(1_usize));
                        prev_end = self.emit_comment(span, prev_end);
                    }
                }
                (TokenCandidate::None, CommentCandidate::None) => {
                    self.push_whitespace_gap(ByteSpan {
                        start: prev_end,
                        end: gap_end,
                    });
                    gap_start = next_cursor;
                    in_gap = Flag::Lowered;
                }
            }
        }
    }
}

/// Next token candidate inside the active byte gap.
enum TokenCandidate {
    /// Significant lexical token ready to emit.
    Ready(GoLexToken, GoTokenKind),
    /// No significant lexical token remains in the active gap.
    None,
}

/// Next comment candidate inside the active byte gap.
enum CommentCandidate {
    /// Comment trivia ready to emit.
    Ready(ByteSpan),
    /// No comment trivia remains in the active gap.
    None,
}

/// Build special quote/leaf tokens for string literals and single-token statements.
fn special_leaf_tokens(
    kind: GoNodeKind,
    flat: FlatNode<GoNodeKind, GoField>,
    selection: TokenSelection,
) -> SpecialLeafTokens {
    let start = u32::from(flat.start());
    let end = u32::from(flat.end());
    if kind == GoNodeKind::InterpretedStringLiteral || kind == GoNodeKind::RawStringLiteral {
        if end >= start.saturating_add(2_u32) {
            let delim = if kind == GoNodeKind::InterpretedStringLiteral {
                Token::DoubleQuote
            } else {
                Token::Backtick
            };
            let bits = syntax_types::kind_bits(Kind::Token(delim));
            if selection[TokenProbe {
                kind: bits,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
            {
                return SpecialLeafTokens::Pair(
                    SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(start.saturating_add(1_u32)),
                        },
                        significance: TokenSignificance::Significant,
                    },
                    SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(end.saturating_sub(1_u32)),
                            end: Offset::from(end),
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
        GoNodeKind::EmptyStatement | GoNodeKind::FallthroughStatement | GoNodeKind::Dot
    ) {
        let tok = if kind == GoNodeKind::EmptyStatement {
            Token::Semicolon
        } else if kind == GoNodeKind::FallthroughStatement {
            Token::Fallthrough
        } else {
            Token::Period
        };
        let bits = syntax_types::kind_bits(Kind::Token(tok));
        if selection[TokenProbe {
            kind: bits,
            significance: TokenSignificance::Significant,
        }] == Flag::Raised
        {
            return SpecialLeafTokens::Single(SyntaxToken {
                kind: bits,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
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
        operators,
        tokens,
        comments,
        node,
        source,
        selection,
    } = query;
    let idx = schemas::u32_to_usize(node.0);
    let Some(&flat) = nodes.get(idx) else {
        return;
    };
    let kind = flat.kind();
    match special_leaf_tokens(kind, flat, selection) {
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
    if schemas::flat_is_leaf(kind) == Flag::Raised {
        return;
    }

    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
    let want_ws = selection[TokenProbe {
        kind: ws_bits,
        significance: TokenSignificance::Trivia,
    }];
    let want_comments = selection[TokenProbe {
        kind: comment_bits,
        significance: TokenSignificance::Trivia,
    }];
    let op_field_tok = if matches!(
        kind,
        GoNodeKind::BinaryExpression
            | GoNodeKind::UnaryExpression
            | GoNodeKind::AssignmentStatement
    ) {
        match operators.get(idx) {
            Some(&op) => op,
            None => GoOperator::None,
        }
    } else {
        GoOperator::None
    };
    let flat_start_off: SourceOffset = flat.start();
    let tok_idx = GoTokenIndex(tokens.partition_point(|tok| tok.start < flat_start_off));
    let com_idx = GoCommentIndex(
        if want_comments == Flag::Raised || want_ws == Flag::Raised {
            let start_off = Offset::from(u32::from(flat_start_off));
            comments.partition_point(|com| com.span.start < start_off)
        } else {
            comments.len()
        },
    );
    let mut emitter = GapEmitter {
        tokens,
        comments,
        source,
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
    emitter.run_gaps(nodes, node, flat);
}

/// Report whether `selection` requires lazily scanning Go comments before direct token projection.
#[inline]
pub(in super::super) fn selection_needs_comments(selection: TokenSelection) -> Flag {
    let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    if selection[TokenProbe {
        kind: comment_bits,
        significance: TokenSignificance::Trivia,
    }] == Flag::Raised
        || selection[TokenProbe {
            kind: ws_bits,
            significance: TokenSignificance::Trivia,
        }] == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Scan all raw comments in `source` into `buf` in ascending byte order.
pub(in super::super) fn scan_comments_into(source: SourceText<'_>, buf: &mut Vec<RawComment>) {
    for comment in ryo_parser_go::scan_comments(ParserSource::from(source.0)) {
        buf.push(RawComment {
            span: ByteSpan {
                start: Offset::from(u32::from(comment.span.start)),
                end: Offset::from(u32::from(comment.span.end)),
            },
            body: ByteSpan {
                start: Offset::from(u32::from(comment.body.start)),
                end: Offset::from(u32::from(comment.body.end)),
            },
        });
    }
}
