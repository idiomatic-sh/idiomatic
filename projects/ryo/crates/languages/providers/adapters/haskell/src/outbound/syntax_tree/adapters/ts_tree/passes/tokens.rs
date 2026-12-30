//! Direct lexical token, comment trivia, and whitespace projection for flat Haskell nodes.

use super::super::constants::{
    BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, EMPTY_TEXT, KW_INFIX, KW_INFIXL, KW_INFIXR,
    LINE_COMMENT_PREFIX,
};
use super::super::schemas;
use super::super::types::{HsNode, LeafToken, NodeSlot, OperatorLookup, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeOperator, OperatorTag, SyntaxToken, TokenProbe, TokenSelection,
    TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::FlatNode;
use ryo_parser_haskell::{
    HaskellCommentKind, HaskellCommentSpan, HaskellField, HaskellLexKind, HaskellLexToken,
    HaskellNodeKind,
};

/// Cohesive token emitter appending selected tokens, comments, and whitespace gaps into `out`.
struct TokenEmitter<'a> {
    /// Vocabulary kind for Haskell whitespace trivia.
    ws_kind: KindBits,
    /// Active token filter.
    selection: TokenSelection,
    /// Destination token buffer.
    out: &'a mut Vec<SyntaxToken>,
}

impl TokenEmitter<'_> {
    /// Emit a whitespace trivia gap `start..end` when non-empty and selected.
    fn push_whitespace_gap(&mut self, start: Offset, end: Offset) {
        if start < end
            && self.selection[TokenProbe {
                kind: self.ws_kind,
                significance: TokenSignificance::Trivia,
            }] == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: self.ws_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan { start, end },
                significance: TokenSignificance::Trivia,
            });
        }
    }

    /// Emit one lexical or comment token if accepted by `self.selection`.
    fn push_token(
        &mut self,
        start: Offset,
        end: Offset,
        kind: KindBits,
        significance: TokenSignificance,
    ) {
        if self.selection[TokenProbe {
            kind: kind,
            significance: significance,
        }] == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan { start, end },
                significance,
            });
        }
    }

    /// Emit all tokens, comments, and whitespace gaps strictly inside the gap `gap_start..gap_end`
    /// (between direct AST children of a compound node).
    fn emit_gap(
        &mut self,
        tokens: &[HaskellLexToken],
        comments: &[HaskellCommentSpan],
        gap_start: Offset,
        gap_end: Offset,
    ) {
        if gap_start >= gap_end {
            return;
        }
        let gap_start_u32 = u32::from(gap_start);
        let gap_end_u32 = u32::from(gap_end);
        let mut ti = tokens.partition_point(|tok| u32::from(tok.start) < gap_start_u32);
        let mut ci = comments.partition_point(|com| u32::from(com.start) < gap_start_u32);
        let mut prev_end = gap_start;

        loop {
            let next_tok = tokens.get(ti).filter(|tok| {
                tok.kind != HaskellLexKind::Eof
                    && u32::from(tok.start) < gap_end_u32
                    && u32::from(tok.end) <= gap_end_u32
            });
            let next_com = comments.get(ci).filter(|com| {
                com.kind != HaskellCommentKind::Pragma
                    && u32::from(com.start) < gap_end_u32
                    && u32::from(com.end) <= gap_end_u32
            });

            match (next_tok, next_com) {
                (None, None) => break,
                (Some(tok), None) => {
                    let t_start = Offset(u32::from(tok.start));
                    let t_end = Offset(u32::from(tok.end));
                    self.push_whitespace_gap(prev_end, t_start);
                    let kind = syntax_types::kind_bits(Kind::Token(
                        schemas::haskell_token_to_token(tok.kind.to_token_kind()),
                    ));
                    self.push_token(t_start, t_end, kind, TokenSignificance::Significant);
                    if t_end > prev_end {
                        prev_end = t_end;
                    }
                    ti = ti.saturating_add(1_usize);
                }
                (None, Some(com)) => {
                    let c_start = Offset(u32::from(com.start));
                    let c_end = Offset(u32::from(com.end));
                    self.push_whitespace_gap(prev_end, c_start);
                    let kind = comment_kind_bits(com.kind);
                    self.push_token(c_start, c_end, kind, TokenSignificance::Trivia);
                    if c_end > prev_end {
                        prev_end = c_end;
                    }
                    ci = ci.saturating_add(1_usize);
                }
                (Some(tok), Some(com)) => {
                    let t_start = Offset(u32::from(tok.start));
                    let t_end = Offset(u32::from(tok.end));
                    let c_start = Offset(u32::from(com.start));
                    let c_end = Offset(u32::from(com.end));
                    if t_start <= c_start {
                        self.push_whitespace_gap(prev_end, t_start);
                        let kind = syntax_types::kind_bits(Kind::Token(
                            schemas::haskell_token_to_token(tok.kind.to_token_kind()),
                        ));
                        self.push_token(t_start, t_end, kind, TokenSignificance::Significant);
                        if t_end > prev_end {
                            prev_end = t_end;
                        }
                        ti = ti.saturating_add(1_usize);
                    } else {
                        self.push_whitespace_gap(prev_end, c_start);
                        let kind = comment_kind_bits(com.kind);
                        self.push_token(c_start, c_end, kind, TokenSignificance::Trivia);
                        if c_end > prev_end {
                            prev_end = c_end;
                        }
                        ci = ci.saturating_add(1_usize);
                    }
                }
            }
        }
        self.push_whitespace_gap(prev_end, gap_end);
    }
}

/// Map `HaskellCommentKind` to its vocabulary `KindBits`.
#[inline]
fn comment_kind_bits(kind: HaskellCommentKind) -> KindBits {
    let tok = match kind {
        HaskellCommentKind::Comment => Token::Comment,
        HaskellCommentKind::Haddock => Token::Haddock,
        HaskellCommentKind::Cpp => Token::Cpp,
        HaskellCommentKind::Pragma => Token::PragmaLex,
    };
    syntax_types::kind_bits(Kind::Token(tok))
}

/// Append direct lexical tokens and trivia owned by `node` matching `selection`.
pub(in super::super) fn push_node_tokens(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    tokens: &[HaskellLexToken],
    comments: &[HaskellCommentSpan],
    node: HsNode,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let flat = schemas::require_node(nodes, node);
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));

    if schemas::flat_is_leaf(flat.kind()) == Flag::Raised {
        if let LeafToken::Present(tok_kind) = schemas::leaf_token(flat.kind())
            && selection[TokenProbe {
                kind: tok_kind,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
        {
            out.push(SyntaxToken {
                kind: tok_kind,
                field: FieldCode::NO_FIELD,
                span: schemas::flat_span(flat),
                significance: TokenSignificance::Significant,
            });
        }
        return;
    }

    let mut emitter = TokenEmitter {
        ws_kind,
        selection,
        out,
    };
    let mut prev_end = Offset(u32::from(flat.start()));
    let flat_end = Offset(u32::from(flat.end()));
    let subtree_end = u32::from(flat.subtree_end());
    let mut idx = node.0.saturating_add(1_u32);
    while idx < subtree_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
            break;
        };
        let c_start = Offset(u32::from(cflat.start()));
        let c_end = Offset(u32::from(cflat.end()));
        if c_start > prev_end {
            emitter.emit_gap(tokens, comments, prev_end, c_start);
        }
        if c_end > prev_end {
            prev_end = c_end;
        }
        idx = u32::from(cflat.subtree_end());
    }
    if flat_end > prev_end {
        emitter.emit_gap(tokens, comments, prev_end, flat_end);
    }
}

/// Resolve the direct operator node or keyword token of `Infix`, `LeftSection`, `RightSection`, `Negation`, or `Fixity`.
fn operator_child(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
) -> OperatorLookup {
    let flat = schemas::require_node(nodes, node);
    if matches!(
        flat.kind(),
        HaskellNodeKind::Infix | HaskellNodeKind::LeftSection | HaskellNodeKind::RightSection
    ) {
        if let NodeSlot::Present(op_node) =
            schemas::child_by_field(nodes, node, HaskellField::Operator)
        {
            let op_flat = schemas::require_node(nodes, op_node);
            return OperatorLookup::Found {
                kind: schemas::flat_kind_bits(op_flat.kind()),
                field: FieldCode::from(Field::Operator),
                span: schemas::flat_span(op_flat),
            };
        }
        return OperatorLookup::Absent;
    }
    let start_u32 = u32::from(flat.start());
    let end_u32 = u32::from(flat.end());
    if flat.kind() == HaskellNodeKind::Negation {
        let end = start_u32.saturating_add(1_u32).min(end_u32);
        return OperatorLookup::Found {
            kind: syntax_types::kind_bits(Kind::Token(Token::Minus)),
            field: FieldCode::from(Field::Minus),
            span: ByteSpan {
                start: Offset(start_u32),
                end: Offset(end),
            },
        };
    }
    if flat.kind() == HaskellNodeKind::Fixity {
        let text = schemas::flat_text(flat, source).0;
        let (tok, len) = if text.starts_with(KW_INFIXL) {
            (Token::KwInfixl, 6_u32)
        } else if text.starts_with(KW_INFIXR) {
            (Token::KwInfixr, 6_u32)
        } else if text.starts_with(KW_INFIX) {
            (Token::KwInfix, 5_u32)
        } else {
            return OperatorLookup::Absent;
        };
        return OperatorLookup::Found {
            kind: syntax_types::kind_bits(Kind::Token(tok)),
            field: FieldCode::from(Field::Associativity),
            span: ByteSpan {
                start: Offset(start_u32),
                end: Offset(start_u32.saturating_add(len).min(end_u32)),
            },
        };
    }
    OperatorLookup::Absent
}

/// Optional operator vocabulary tag for `NodeFacts::tag`.
#[inline]
pub(in super::super) fn operator_tag(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
) -> OperatorTag {
    match operator_child(nodes, node, source) {
        OperatorLookup::Absent => OperatorTag::Absent,
        OperatorLookup::Found { kind, .. } => OperatorTag::Kind(kind),
    }
}

/// Build `NodeFacts` directly from a validated flat preorder Haskell node and its index.
#[inline]
pub(in super::super) fn flat_node_facts(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    source: SourceText<'_>,
    node: HsNode,
    flat: FlatNode<HaskellNodeKind, HaskellField>,
) -> NodeFacts {
    NodeFacts {
        kind: schemas::flat_kind_bits(flat.kind()),
        field: schemas::flat_field_code(flat.field()),
        tag: operator_tag(nodes, node, source),
        span: schemas::flat_span(flat),
    }
}

/// Whether `kind` can carry a Haskell `QualifiedName` fact.
#[inline]
pub(in super::super) const fn is_qualified_kind(kind: HaskellNodeKind) -> Flag {
    if matches!(
        kind,
        HaskellNodeKind::Variable
            | HaskellNodeKind::Constructor
            | HaskellNodeKind::Operator
            | HaskellNodeKind::ConstructorOperator
            | HaskellNodeKind::Qualified
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Direct operator token descriptor for `SyntaxTreeServicePort::operator`.
#[inline]
pub(in super::super) fn node_operator(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
) -> NodeOperator {
    match operator_child(nodes, node, source) {
        OperatorLookup::Absent => NodeOperator::Absent,
        OperatorLookup::Found { kind, field, span } => NodeOperator::Present { kind, field, span },
    }
}

/// Materialize all comments, haddock comments, and pragmas in byte order with stripped outer delimiters.
pub(in super::super) fn collect_comments_into(
    comment_spans: &[HaskellCommentSpan],
    source: SourceText<'_>,
    out: &mut Vec<RawComment>,
) {
    out.clear();
    for &item in comment_spans {
        if item.kind == HaskellCommentKind::Cpp {
            continue;
        }
        let item_start = u32::from(item.start);
        let item_end = u32::from(item.end);
        let start = schemas::u32_to_usize(item_start);
        let end = schemas::u32_to_usize(item_end);
        let text = if let Some(slice) = source.0.get(start..end) {
            slice
        } else {
            EMPTY_TEXT
        };
        let (body_start, body_end) = if text.starts_with(LINE_COMMENT_PREFIX) {
            (item_start.saturating_add(2_u32), item_end)
        } else if text.starts_with(BLOCK_COMMENT_OPEN)
            && text.ends_with(BLOCK_COMMENT_CLOSE)
            && text.len() >= 4_usize
        {
            (
                item_start.saturating_add(2_u32),
                item_end.saturating_sub(2_u32),
            )
        } else {
            (item_start, item_end)
        };
        out.push(RawComment {
            span: ByteSpan {
                start: Offset(item_start),
                end: Offset(item_end),
            },
            body: ByteSpan {
                start: Offset(body_start),
                end: Offset(body_end),
            },
        });
    }
}
