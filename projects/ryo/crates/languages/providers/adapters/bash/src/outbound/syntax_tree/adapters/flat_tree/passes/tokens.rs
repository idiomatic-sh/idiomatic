//! Direct lexical token and whitespace-trivia projection over flat Bash AST nodes.

use super::super::schemas;
use super::super::types::{
    BashBytePos, BashNode, FlatBashNode, FlatToken, LeafToken, NodeIdx, OpToken, TokenIdx,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Active state of the single-loop token projection over one compound Bash node.
enum EmitMode {
    /// Advancing across direct children of the compound node.
    Children,
    /// Emitting direct tokens and whitespace gaps in `[gap_start, gap_end)`.
    Gap {
        /// Inclusive start of gap.
        gap_start: BashBytePos,
        /// Exclusive end of gap.
        gap_end: BashBytePos,
        /// Current cursor inside the gap.
        cursor: BashBytePos,
        /// Whether this is the final trailing gap of the node.
        is_trailing: Flag,
    },
    /// Skipping direct tokens covered by a child up to `limit`.
    SkipUntil {
        /// Exclusive byte offset to skip tokens up to.
        limit: BashBytePos,
    },
    /// Scanning a deferred-heredoc child subtree `[scan_idx, subtree_end)` against `limit`.
    DeferredChild {
        /// Current preorder index inside the child subtree.
        scan_idx: NodeIdx,
        /// Exclusive end of child subtree.
        subtree_end: NodeIdx,
        /// Next sibling's start byte offset.
        limit: BashBytePos,
        /// Best inline byte end found so far.
        inline_end: BashBytePos,
    },
    /// Projection finished.
    Done,
}

/// Stateful single-loop emitter projecting direct tokens and whitespace trivia for one flat Bash node.
struct NodeTokenProjector<'a, 'out> {
    /// Flat preorder Bash AST nodes.
    nodes: &'a [FlatBashNode],
    /// Sorted flat lexical tokens for the file.
    tokens: &'a [FlatToken],
    /// Monotonic cursor inside `tokens`.
    tok_idx: TokenIdx,
    /// Vocabulary kind bits for whitespace trivia.
    ws_kind: KindBits,
    /// Caller's token selection filter.
    selection: TokenSelection,
    /// Output token buffer.
    out: &'out mut Vec<SyntaxToken>,
    /// Owning compound node copy.
    flat: FlatBashNode,
    /// Clamped node end byte offset.
    node_end: BashBytePos,
    /// End of previously emitted region.
    prev_end: BashBytePos,
    /// Furthest deferred-heredoc child end.
    heredoc_cover_end: BashBytePos,
    /// Earliest deferred heredoc body start.
    earliest_heredoc_body: BashBytePos,
    /// Next direct child index.
    child_idx: NodeIdx,
    /// Current state machine phase.
    mode: EmitMode,
}

impl NodeTokenProjector<'_, '_> {
    /// Emit a whitespace trivia gap `start..end` when non-empty and selected.
    #[inline]
    fn push_whitespace_gap(&mut self, start: BashBytePos, end: BashBytePos) {
        if start < end
            && self.selection[TokenProbe {
                kind: self.ws_kind,
                significance: TokenSignificance::Trivia,
            }] == Flag::Raised
        {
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

    /// Advance one step of `EmitMode::Children`.
    fn step_children(&mut self) {
        if self.child_idx >= self.flat.subtree_end {
            let trailing_end = if self.heredoc_cover_end >= self.node_end
                && self.earliest_heredoc_body < self.node_end
            {
                self.earliest_heredoc_body
            } else {
                self.node_end
            };
            self.mode = if trailing_end > self.prev_end {
                EmitMode::Gap {
                    gap_start: self.prev_end,
                    gap_end: trailing_end,
                    cursor: self.prev_end,
                    is_trailing: Flag::Raised,
                }
            } else {
                EmitMode::Done
            };
            return;
        }
        let cflat = schemas::require_node(self.nodes, BashNode(self.child_idx.0));
        if self.flat.kind == Node::HeredocRedirect && cflat.kind == Node::HeredocBody {
            self.child_idx = cflat.subtree_end;
            self.mode = EmitMode::SkipUntil { limit: cflat.end };
            return;
        }
        if cflat.start > self.prev_end {
            self.mode = EmitMode::Gap {
                gap_start: self.prev_end,
                gap_end: cflat.start,
                cursor: self.prev_end,
                is_trailing: Flag::Lowered,
            };
            return;
        }
        let next_idx = cflat.subtree_end;
        if next_idx < self.flat.subtree_end {
            let next_start = schemas::require_node(self.nodes, BashNode(next_idx.0)).start;
            if cflat.end > next_start {
                self.heredoc_cover_end = self.heredoc_cover_end.max(cflat.end);
                self.mode = EmitMode::DeferredChild {
                    scan_idx: self.child_idx,
                    subtree_end: next_idx,
                    limit: next_start,
                    inline_end: cflat.start,
                };
                return;
            }
        }
        self.child_idx = next_idx;
        self.mode = EmitMode::SkipUntil { limit: cflat.end };
    }

    /// Project all direct tokens and whitespace gaps in a single flat loop.
    fn run(&mut self) {
        loop {
            match self.mode {
                EmitMode::Done => break,
                EmitMode::Children => self.step_children(),
                EmitMode::Gap {
                    gap_start,
                    gap_end,
                    mut cursor,
                    is_trailing,
                } => {
                    if let Some(&tok) = self.tokens.get(self.tok_idx.0)
                        && tok.start < gap_end
                    {
                        self.tok_idx.0 = self.tok_idx.0.saturating_add(1_usize);
                        if tok.end <= gap_start || tok.start < gap_start || tok.end > gap_end {
                            continue;
                        }
                        self.push_whitespace_gap(cursor, tok.start);
                        let tok_kind = syntax_types::kind_bits(Kind::Token(tok.kind));
                        if self.selection[TokenProbe {
                            kind: tok_kind,
                            significance: tok.significance,
                        }] == Flag::Raised
                        {
                            self.out.push(SyntaxToken {
                                kind: tok_kind,
                                field: FieldCode::from(tok.field),
                                span: ByteSpan {
                                    start: Offset::from(tok.start.0),
                                    end: Offset::from(tok.end.0),
                                },
                                significance: tok.significance,
                            });
                        }
                        cursor = cursor.max(tok.end);
                        self.mode = EmitMode::Gap {
                            gap_start,
                            gap_end,
                            cursor,
                            is_trailing,
                        };
                        continue;
                    }
                    self.push_whitespace_gap(cursor, gap_end);
                    self.prev_end = self.prev_end.max(gap_end);
                    self.mode = if is_trailing == Flag::Raised {
                        EmitMode::Done
                    } else {
                        EmitMode::Children
                    };
                }
                EmitMode::SkipUntil { limit } => {
                    if let Some(&tok) = self.tokens.get(self.tok_idx.0)
                        && tok.start < limit
                    {
                        self.tok_idx.0 = self.tok_idx.0.saturating_add(1_usize);
                        continue;
                    }
                    self.prev_end = self.prev_end.max(limit);
                    self.mode = EmitMode::Children;
                }
                EmitMode::DeferredChild {
                    mut scan_idx,
                    subtree_end,
                    limit,
                    mut inline_end,
                } => {
                    if scan_idx >= subtree_end {
                        self.child_idx = subtree_end;
                        self.mode = EmitMode::SkipUntil { limit: inline_end };
                        continue;
                    }
                    let dflat = schemas::require_node(self.nodes, BashNode(scan_idx.0));
                    if dflat.kind == Node::HeredocBody {
                        self.earliest_heredoc_body = self.earliest_heredoc_body.min(dflat.start);
                        scan_idx = dflat.subtree_end;
                    } else if dflat.kind == Node::HeredocEnd {
                        scan_idx = dflat.subtree_end;
                    } else {
                        match dflat.op {
                            OpToken::Absent => {}
                            OpToken::Tok { end, .. } | OpToken::TestOp { end, .. } => {
                                if end <= limit {
                                    inline_end = inline_end.max(end);
                                }
                            }
                        }
                        if dflat.end <= limit {
                            inline_end = inline_end.max(dflat.end);
                            scan_idx = dflat.subtree_end;
                        } else {
                            scan_idx.0 = scan_idx.0.saturating_add(1_u32);
                        }
                    }
                    self.mode = EmitMode::DeferredChild {
                        scan_idx,
                        subtree_end,
                        limit,
                        inline_end,
                    };
                }
            }
        }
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
        .is_some_and(|first| first < flat.subtree_end.0);
    if schemas::is_leaf(flat.kind) == Flag::Raised
        || (!has_children && matches!(schemas::leaf_token(flat.kind), LeafToken::Present(_)))
    {
        if let LeafToken::Present(tok_kind) = schemas::leaf_token(flat.kind)
            && selection[TokenProbe {
                kind: tok_kind,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
        {
            out.push(SyntaxToken {
                kind: tok_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(flat.start.0),
                    end: Offset::from(flat.end.0),
                },
                significance: TokenSignificance::Significant,
            });
        }
        return;
    }
    let Some(first_child) = node.0.checked_add(1_u32) else {
        return;
    };
    let node_start = if flat.kind == Node::Program {
        BashBytePos(0_u32)
    } else {
        flat.start
    };
    let node_end = if flat.kind == Node::Program {
        BashBytePos(u32::from(source_len))
    } else {
        flat.end
    };
    let start_tok_idx = tokens.partition_point(|tok| tok.start < node_start);
    let mut projector = NodeTokenProjector {
        nodes,
        tokens,
        tok_idx: TokenIdx(start_tok_idx),
        ws_kind: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
        selection,
        out,
        flat,
        node_end,
        prev_end: node_start,
        heredoc_cover_end: BashBytePos(0_u32),
        earliest_heredoc_body: BashBytePos(u32::MAX),
        child_idx: NodeIdx(first_child),
        mode: EmitMode::Children,
    };
    projector.run();
}
