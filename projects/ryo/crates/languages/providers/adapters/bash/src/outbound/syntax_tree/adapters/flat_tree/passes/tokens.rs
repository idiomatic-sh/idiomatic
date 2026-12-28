//! Direct lexical token and whitespace-trivia projection over flat Bash AST nodes.

use super::super::schemas;
use super::super::types::{BashNode, FlatBashNode, FlatToken, LeafToken, OpToken};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Stateful sink emitting direct lexical and whitespace-trivia tokens for one flat Bash node.
struct TokenEmitter<'a, 'out> {
    /// Sorted flat lexical tokens for the file.
    tokens: &'a [FlatToken],
    /// Monotonic cursor inside `tokens`.
    tok_idx: usize,
    /// Vocabulary kind bits for whitespace trivia.
    ws_kind: KindBits,
    /// Caller's token selection filter.
    selection: TokenSelection,
    /// Output token buffer.
    out: &'out mut Vec<SyntaxToken>,
}

impl TokenEmitter<'_, '_> {
    /// Emit a whitespace trivia gap `start..end` when non-empty and selected.
    #[inline]
    fn push_whitespace_gap(&mut self, start: u32, end: u32) {
        if start < end
            && self
                .selection
                .accepts(self.ws_kind, TokenSignificance::Trivia)
                == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: self.ws_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                },
                significance: TokenSignificance::Trivia,
            });
        }
    }

    /// Emit all direct tokens lying strictly inside `[gap_start, gap_end)` with whitespace gaps.
    fn emit_gap(&mut self, gap_start: u32, gap_end: u32) {
        let mut cursor = gap_start;
        while let Some(&tok) = self.tokens.get(self.tok_idx) {
            if tok.start >= gap_end {
                break;
            }
            self.tok_idx = self.tok_idx.saturating_add(1_usize);
            if tok.end <= gap_start || tok.start < gap_start || tok.end > gap_end {
                continue;
            }
            self.push_whitespace_gap(cursor, tok.start);
            let tok_kind = syntax_types::kind_bits(Kind::Token(tok.kind));
            if self.selection.accepts(tok_kind, tok.significance) == Flag::Raised {
                self.out.push(SyntaxToken {
                    kind: tok_kind,
                    field: FieldCode::from(tok.field),
                    span: ByteSpan {
                        start: Offset::from(tok.start),
                        end: Offset::from(tok.end),
                    },
                    significance: tok.significance,
                });
            }
            cursor = cursor.max(tok.end);
        }
        self.push_whitespace_gap(cursor, gap_end);
    }

    /// Advance `self.tok_idx` past all tokens ending at or before `pos`.
    #[inline]
    fn skip_past(&mut self, pos: u32) {
        while let Some(&tok) = self.tokens.get(self.tok_idx) {
            if tok.start >= pos {
                break;
            }
            self.tok_idx = self.tok_idx.saturating_add(1_usize);
        }
    }
}

/// Inline byte end and earliest deferred `HeredocBody` start for a child subtree extending past a sibling.
#[derive(Clone, Copy)]
pub(super) struct DeferredChildBounds {
    /// Exclusive byte end of the child's inline tokens/descendants preceding `limit`.
    pub(super) inline_end: u32,
    /// Inclusive byte start of the earliest `HeredocBody` inside the child, or `u32::MAX` if none.
    pub(super) earliest_body_start: u32,
}

/// Compute inline bounds for `child_idx` when a deferred `HeredocRedirect` inside it extends past `limit`.
pub(super) fn deferred_child_bounds(
    nodes: &[FlatBashNode],
    child_idx: u32,
    subtree_end: u32,
    limit: u32,
) -> DeferredChildBounds {
    let mut inline_end = schemas::require_node(nodes, BashNode(child_idx)).start;
    let mut earliest_body_start = u32::MAX;
    let mut idx = child_idx;
    while idx < subtree_end {
        let flat = schemas::require_node(nodes, BashNode(idx));
        if flat.kind == Node::HeredocBody {
            earliest_body_start = earliest_body_start.min(flat.start);
            idx = flat.subtree_end;
            continue;
        }
        if flat.kind == Node::HeredocEnd {
            idx = flat.subtree_end;
            continue;
        }
        match flat.op {
            OpToken::Absent => {}
            OpToken::Tok { end, .. } | OpToken::TestOp { end, .. } => {
                if end <= limit {
                    inline_end = inline_end.max(end);
                }
            }
        }
        if flat.end <= limit {
            inline_end = inline_end.max(flat.end);
            idx = flat.subtree_end;
        } else {
            idx = idx.saturating_add(1_u32);
        }
    }
    DeferredChildBounds {
        inline_end,
        earliest_body_start,
    }
}

/// Append direct lexical tokens and trivia owned by `node` matching `selection`.
pub(in super::super) fn push_node_tokens(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    node: BashNode,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let flat = schemas::require_node(nodes, node);
    let has_children = node
        .0
        .checked_add(1_u32)
        .is_some_and(|first| first < flat.subtree_end);
    if schemas::is_leaf(flat.kind) == Flag::Raised
        || (!has_children && matches!(schemas::leaf_token(flat.kind), LeafToken::Present(_)))
    {
        if let LeafToken::Present(tok_kind) = schemas::leaf_token(flat.kind)
            && selection.accepts(tok_kind, TokenSignificance::Significant) == Flag::Raised
        {
            out.push(SyntaxToken {
                kind: tok_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(flat.start),
                    end: Offset::from(flat.end),
                },
                significance: TokenSignificance::Significant,
            });
        }
        return;
    }

    let node_start = if flat.kind == Node::Program {
        0_u32
    } else {
        flat.start
    };
    let node_end = if flat.kind == Node::Program {
        u32::from(source_len)
    } else {
        flat.end
    };
    let start_tok_idx = tokens.partition_point(|tok| tok.start < node_start);
    let mut emitter = TokenEmitter {
        tokens,
        tok_idx: start_tok_idx,
        ws_kind: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
        selection,
        out,
    };

    let mut prev_end = node_start;
    let mut heredoc_cover_end = 0_u32;
    let mut earliest_heredoc_body = u32::MAX;
    let Some(mut child_idx) = node.0.checked_add(1_u32) else {
        return;
    };
    while child_idx < flat.subtree_end {
        let cflat = schemas::require_node(nodes, BashNode(child_idx));
        let skip_intervening_line =
            flat.kind == Node::HeredocRedirect && cflat.kind == Node::HeredocBody;
        if skip_intervening_line {
            emitter.skip_past(cflat.end);
            prev_end = prev_end.max(cflat.end);
            child_idx = cflat.subtree_end;
            continue;
        }
        if cflat.start > prev_end {
            emitter.emit_gap(prev_end, cflat.start);
        }
        let next_idx = cflat.subtree_end;
        let advance_end = if next_idx < flat.subtree_end {
            let next_start = schemas::require_node(nodes, BashNode(next_idx)).start;
            if cflat.end > next_start {
                let bounds = deferred_child_bounds(nodes, child_idx, next_idx, next_start);
                heredoc_cover_end = heredoc_cover_end.max(cflat.end);
                earliest_heredoc_body = earliest_heredoc_body.min(bounds.earliest_body_start);
                bounds.inline_end
            } else {
                cflat.end
            }
        } else {
            cflat.end
        };
        emitter.skip_past(advance_end);
        prev_end = prev_end.max(advance_end);
        child_idx = next_idx;
    }
    let trailing_end = if heredoc_cover_end >= node_end && earliest_heredoc_body < node_end {
        earliest_heredoc_body
    } else {
        node_end
    };
    if trailing_end > prev_end {
        emitter.emit_gap(prev_end, trailing_end);
    }
}
