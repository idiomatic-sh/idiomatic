//! Strictly iterative draft-to-flat preorder flattener, whitespace-gap detector, and flat-tree validator.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{
    BashBytePos, BashNode, CommentSpan, DraftNode, FlatBashNode, FlatToken, LeafToken, NodeIdx,
    OpToken, ParseFailure, SliceIdx, SourceText, TokenIdx,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SiblingEdges};

/// Work item for strictly iterative draft-to-flat preorder flattening.
#[derive(Clone, Copy)]
enum FlattenStep {
    /// Enter draft node `draft_idx` with resolved `parent_flat` and `edges`.
    Enter {
        /// Index in `draft`.
        draft_idx: NodeIdx,
        /// Flat preorder index of parent (`0` at root).
        parent_flat: NodeIdx,
        /// Precomputed sibling boundary edges.
        edges: SiblingEdges,
    },
    /// Patch `subtree_end` on flat node `flat_idx` once all descendants are emitted.
    Close {
        /// Index in `out`.
        flat_idx: NodeIdx,
    },
}

/// Stateful iterative flattener turning linked `DraftNode`s into contiguous preorder `FlatBashNode`s.
struct DraftFlattener<'a> {
    /// Borrowed linked draft AST arena.
    draft: &'a [DraftNode],
    /// Destination flat preorder node buffer.
    out: &'a mut Vec<FlatBashNode>,
    /// Explicit iterative DFS worklist.
    stack: Vec<FlattenStep>,
    /// Reusable per-node direct child index scratch.
    children: Vec<NodeIdx>,
}

impl DraftFlattener<'_> {
    /// Emit one flat node and push its children onto `self.stack` in reverse order.
    fn enter(
        &mut self,
        draft_idx: NodeIdx,
        parent_flat: NodeIdx,
        edges: SiblingEdges,
    ) -> Result<(), ParseFailure> {
        let Some(&dnode) = self.draft.get(schemas::u32_to_usize(draft_idx.0)) else {
            return Err(ParseFailure::Library);
        };
        let Ok(flat_raw) = u32::try_from(self.out.len()) else {
            return Err(ParseFailure::Library);
        };
        let flat_idx = NodeIdx(flat_raw);
        if flat_idx.0 > 0_u32 {
            let Some(parent) = self.out.get_mut(schemas::u32_to_usize(parent_flat.0)) else {
                return Err(ParseFailure::Library);
            };
            if parent.kind != Node::Program && dnode.end > parent.end {
                parent.end = dnode.end;
            }
        }
        self.out.push(FlatBashNode {
            start: dnode.start,
            end: dnode.end,
            subtree_end: NodeIdx(flat_idx.0.saturating_add(1_u32)),
            parent: parent_flat,
            kind: dnode.kind,
            field: dnode.field,
            edges,
            op: dnode.op,
        });
        if dnode.first_child == NONE_NODE {
            return Ok(());
        }
        self.stack.push(FlattenStep::Close { flat_idx });
        self.children.clear();
        if self.children.capacity() > 64_usize {
            self.children.shrink_to(64_usize);
        }
        let mut child = dnode.first_child;
        while child != NONE_NODE {
            self.children.push(child);
            let Some(&cnode) = self.draft.get(schemas::u32_to_usize(child.0)) else {
                return Err(ParseFailure::Library);
            };
            child = cnode.next_sibling;
        }
        let total = self.children.len();
        for (pos, &cidx) in self.children.iter().enumerate().rev() {
            let c_edges = if total == 1_usize {
                SiblingEdges::Neither
            } else if pos == 0_usize {
                SiblingEdges::NoPrev
            } else if pos.saturating_add(1_usize) == total {
                SiblingEdges::NoNext
            } else {
                SiblingEdges::Both
            };
            self.stack.push(FlattenStep::Enter {
                draft_idx: cidx,
                parent_flat: flat_idx,
                edges: c_edges,
            });
        }
        Ok(())
    }

    /// Patch `subtree_end` and propagate `end` upward to `parent` in O(1).
    fn close(&mut self, flat_idx: NodeIdx) -> Result<(), ParseFailure> {
        let Ok(end_raw) = u32::try_from(self.out.len()) else {
            return Err(ParseFailure::Library);
        };
        let Some(slot) = self.out.get_mut(schemas::u32_to_usize(flat_idx.0)) else {
            return Err(ParseFailure::Library);
        };
        slot.subtree_end = NodeIdx(end_raw);
        let closed_end = slot.end;
        let parent_idx = slot.parent;
        if flat_idx.0 > 0_u32 {
            let Some(parent) = self.out.get_mut(schemas::u32_to_usize(parent_idx.0)) else {
                return Err(ParseFailure::Library);
            };
            if parent.kind != Node::Program && closed_end > parent.end {
                parent.end = closed_end;
            }
        }
        Ok(())
    }
}

/// Active phase of single-loop whitespace-gap detection over `nodes`.
enum GapMode {
    /// Select next node in `nodes`.
    NextNode,
    /// Inspect next direct child of current compound node.
    Children,
    /// Check `[gap_start, gap_end)` for uncovered bytes.
    CheckGap {
        /// Inclusive start.
        gap_start: BashBytePos,
        /// Exclusive end.
        gap_end: BashBytePos,
        /// Current cursor inside gap.
        cursor: BashBytePos,
        /// Whether this is the trailing gap of the compound node.
        is_trailing: Flag,
    },
    /// Skip tokens with `start < limit`.
    SkipTokens {
        /// Exclusive byte offset to skip past.
        limit: BashBytePos,
    },
    /// Scan deferred-heredoc child subtree `[scan_idx, subtree_end)` against `limit`.
    ScanDeferred {
        /// Current scan index.
        scan_idx: NodeIdx,
        /// Exclusive end of child subtree.
        subtree_end: NodeIdx,
        /// Next sibling start limit.
        limit: BashBytePos,
        /// Best inline byte end found so far.
        inline_end: BashBytePos,
    },
}

/// Single-loop detector testing whether any compound flat Bash node contains a whitespace gap.
struct GapDetector<'a> {
    /// Validated flat preorder nodes.
    nodes: &'a [FlatBashNode],
    /// Direct lexical tokens in source order.
    tokens: &'a [FlatToken],
    /// Full source byte length.
    source_len: BashBytePos,
    /// Current node index in `nodes`.
    raw_idx: SliceIdx,
    /// Current compound node copy.
    flat: FlatBashNode,
    /// Clamped node end byte offset.
    node_end: BashBytePos,
    /// Next direct child index.
    child: NodeIdx,
    /// Monotonic token cursor.
    tok_idx: TokenIdx,
    /// End of previously covered region.
    prev_end: BashBytePos,
    /// Furthest deferred-heredoc child end.
    heredoc_cover_end: BashBytePos,
    /// Earliest deferred heredoc body start.
    earliest_heredoc_body: BashBytePos,
    /// Current state machine phase.
    mode: GapMode,
}

impl GapDetector<'_> {
    /// Advance to the next compound node or signal completion.
    fn step_next_node(&mut self) -> Result<Flag, ParseFailure> {
        let Some(&flat) = self.nodes.get(self.raw_idx.0) else {
            return Ok(Flag::Raised);
        };
        let Ok(idx) = u32::try_from(self.raw_idx.0) else {
            return Err(ParseFailure::Library);
        };
        let has_children = idx
            .checked_add(1_u32)
            .is_some_and(|first| first < flat.subtree_end.0);
        if schemas::is_leaf(flat.kind) == Flag::Raised
            || (!has_children && matches!(schemas::leaf_token(flat.kind), LeafToken::Present(_)))
        {
            self.raw_idx.0 = self.raw_idx.0.saturating_add(1_usize);
            return Ok(Flag::Lowered);
        }
        let node_start = if flat.kind == Node::Program {
            BashBytePos(0_u32)
        } else {
            flat.start
        };
        self.flat = flat;
        self.node_end = if flat.kind == Node::Program {
            self.source_len
        } else {
            flat.end
        };
        self.child = NodeIdx(idx.checked_add(1_u32).unwrap_or(flat.subtree_end.0));
        self.tok_idx = TokenIdx(self.tokens.partition_point(|tok| tok.start < node_start));
        self.prev_end = node_start;
        self.heredoc_cover_end = BashBytePos(0_u32);
        self.earliest_heredoc_body = BashBytePos(u32::MAX);
        self.mode = GapMode::Children;
        Ok(Flag::Lowered)
    }

    /// Advance one direct-child inspection step on the active compound node.
    fn step_children(&mut self) {
        if self.child >= self.flat.subtree_end {
            let trailing_end = if self.heredoc_cover_end >= self.node_end
                && self.earliest_heredoc_body < self.node_end
            {
                self.earliest_heredoc_body
            } else {
                self.node_end
            };
            if trailing_end > self.prev_end {
                self.mode = GapMode::CheckGap {
                    gap_start: self.prev_end,
                    gap_end: trailing_end,
                    cursor: self.prev_end,
                    is_trailing: Flag::Raised,
                };
            } else {
                self.raw_idx.0 = self.raw_idx.0.saturating_add(1_usize);
                self.mode = GapMode::NextNode;
            }
            return;
        }
        let cflat = schemas::require_node(self.nodes, BashNode(self.child.0));
        if self.flat.kind == Node::HeredocRedirect && cflat.kind == Node::HeredocBody {
            self.child = cflat.subtree_end;
            self.mode = GapMode::SkipTokens {
                limit: self.prev_end.max(cflat.end),
            };
            return;
        }
        if cflat.start > self.prev_end {
            self.mode = GapMode::CheckGap {
                gap_start: self.prev_end,
                gap_end: cflat.start,
                cursor: self.prev_end,
                is_trailing: Flag::Lowered,
            };
            return;
        }
        let next_child = cflat.subtree_end;
        if next_child < self.flat.subtree_end {
            let next_start = schemas::require_node(self.nodes, BashNode(next_child.0)).start;
            if cflat.end > next_start {
                self.heredoc_cover_end = self.heredoc_cover_end.max(cflat.end);
                self.mode = GapMode::ScanDeferred {
                    scan_idx: self.child,
                    subtree_end: next_child,
                    limit: next_start,
                    inline_end: cflat.start,
                };
                return;
            }
        }
        self.child = next_child;
        self.mode = GapMode::SkipTokens {
            limit: self.prev_end.max(cflat.end),
        };
    }

    /// Run single-loop whitespace-gap detection over `self.nodes`.
    fn run(&mut self) -> Result<Flag, ParseFailure> {
        loop {
            match self.mode {
                GapMode::NextNode => {
                    if self.step_next_node()? == Flag::Raised {
                        return Ok(Flag::Lowered);
                    }
                }
                GapMode::Children => self.step_children(),
                GapMode::CheckGap {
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
                        if cursor < tok.start {
                            return Ok(Flag::Raised);
                        }
                        cursor = cursor.max(tok.end);
                        self.mode = GapMode::CheckGap {
                            gap_start,
                            gap_end,
                            cursor,
                            is_trailing,
                        };
                        continue;
                    }
                    if cursor < gap_end {
                        return Ok(Flag::Raised);
                    }
                    if is_trailing == Flag::Raised {
                        self.raw_idx.0 = self.raw_idx.0.saturating_add(1_usize);
                        self.mode = GapMode::NextNode;
                    } else {
                        self.prev_end = gap_end;
                        self.mode = GapMode::Children;
                    }
                }
                GapMode::SkipTokens { limit } => {
                    if let Some(&tok) = self.tokens.get(self.tok_idx.0)
                        && tok.start < limit
                    {
                        self.tok_idx.0 = self.tok_idx.0.saturating_add(1_usize);
                        continue;
                    }
                    self.prev_end = limit;
                    self.mode = GapMode::Children;
                }
                GapMode::ScanDeferred {
                    mut scan_idx,
                    subtree_end,
                    limit,
                    mut inline_end,
                } => {
                    if scan_idx >= subtree_end {
                        self.child = subtree_end;
                        self.mode = GapMode::SkipTokens { limit: inline_end };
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
                    self.mode = GapMode::ScanDeferred {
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

/// Iteratively flatten linked `draft` arena rooted at `root` into contiguous preorder `out`.
pub(in super::super) fn flatten_draft(
    draft: &[DraftNode],
    root: NodeIdx,
    out: &mut Vec<FlatBashNode>,
    tokens: &[FlatToken],
    source_len: BashBytePos,
    mut token_kinds: KindMask,
) -> Result<KindMask, ParseFailure> {
    out.clear();
    out.reserve(draft.len());
    let mut flattener = DraftFlattener {
        draft,
        out,
        stack: Vec::with_capacity(64_usize),
        children: Vec::with_capacity(16_usize),
    };
    flattener.stack.push(FlattenStep::Enter {
        draft_idx: root,
        parent_flat: NodeIdx(0_u32),
        edges: SiblingEdges::Neither,
    });
    while let Some(step) = flattener.stack.pop() {
        match step {
            FlattenStep::Close { flat_idx } => flattener.close(flat_idx)?,
            FlattenStep::Enter {
                draft_idx,
                parent_flat,
                edges,
            } => flattener.enter(draft_idx, parent_flat, edges)?,
        }
    }
    if let Some(&first_flat) = flattener.out.first() {
        let mut detector = GapDetector {
            nodes: flattener.out,
            tokens,
            source_len,
            raw_idx: SliceIdx(0_usize),
            flat: first_flat,
            node_end: source_len,
            child: NodeIdx(0_u32),
            tok_idx: TokenIdx(0_usize),
            prev_end: BashBytePos(0_u32),
            heredoc_cover_end: BashBytePos(0_u32),
            earliest_heredoc_body: BashBytePos(u32::MAX),
            mode: GapMode::NextNode,
        };
        if detector.run()? == Flag::Raised {
            let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
            token_kinds.extend([ws_bits]);
        }
    }
    Ok(token_kinds)
}

/// Active open ancestor metadata used to verify preorder hierarchy and sibling span ordering.
#[derive(Clone, Copy)]
struct OpenAncestor {
    /// Flat preorder index of the ancestor.
    idx: NodeIdx,
    /// Exclusive preorder subtree end index.
    subtree_end: NodeIdx,
    /// Ancestor byte start.
    start: BashBytePos,
    /// Ancestor byte end.
    end: BashBytePos,
    /// Ancestor AST kind.
    kind: Node,
    /// Whether this ancestor is a `HeredocRedirect` or contains one in its subtree.
    has_heredoc: Flag,
    /// Whether at least one direct child has already been validated under this ancestor.
    has_child: Flag,
    /// Byte start of the most recent direct child.
    last_child_start: BashBytePos,
    /// Byte end of the most recent direct child.
    last_child_end: BashBytePos,
    /// Whether the most recent direct child is or contains a `HeredocRedirect`.
    last_child_has_heredoc: Flag,
}

/// Active ancestor stack used during linear flat-tree validation.
struct AncestorWatermark {
    /// Stack of currently open ancestors.
    stack: Vec<OpenAncestor>,
}

impl AncestorWatermark {
    /// Pop finished ancestors whose `subtree_end <= idx`, propagating heredoc presence upward.
    #[inline]
    fn pop_finished(&mut self, idx: NodeIdx) {
        while let Some(&top) = self.stack.last() {
            if top.subtree_end > idx {
                break;
            }
            let Some(done) = self.stack.pop() else {
                break;
            };
            if done.has_heredoc == Flag::Raised
                && let Some(parent) = self.stack.last_mut()
            {
                parent.has_heredoc = Flag::Raised;
                parent.last_child_has_heredoc = Flag::Raised;
            }
        }
    }
}

/// Validate every flat node span, char boundary, subtree bound, parent link, sibling order, token, and comment.
pub(in super::super) fn validate_flat_tree(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    comment_spans: &[CommentSpan],
    source: SourceText<'_>,
) -> Result<(), WalkError> {
    let node_count = NodeIdx(schemas::checked_u32(nodes.len())?);
    let body_len = BashBytePos(schemas::checked_u32(source.0.len())?);
    let Some(&root) = nodes.first() else {
        return Err(WalkError::Library);
    };
    if root.kind != Node::Program || root.subtree_end != node_count || root.parent != NodeIdx(0_u32)
    {
        return Err(WalkError::Library);
    }

    let mut ancestors = AncestorWatermark {
        stack: Vec::with_capacity(64_usize),
    };
    for (raw_idx, &flat) in nodes.iter().enumerate() {
        let idx = NodeIdx(schemas::checked_u32(raw_idx)?);
        ancestors.pop_finished(idx);
        let Some(min_end_raw) = idx.0.checked_add(1_u32) else {
            return Err(WalkError::Library);
        };
        let min_end = NodeIdx(min_end_raw);
        if flat.start > flat.end
            || flat.end > body_len
            || !source
                .0
                .is_char_boundary(schemas::u32_to_usize(flat.start.0))
            || !source.0.is_char_boundary(schemas::u32_to_usize(flat.end.0))
            || flat.subtree_end < min_end
            || flat.subtree_end > node_count
            || (schemas::is_leaf(flat.kind) == Flag::Raised && flat.subtree_end != min_end)
        {
            return Err(WalkError::Library);
        }
        let is_heredoc = if flat.kind == Node::HeredocRedirect {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if idx.0 > 0_u32 {
            let Some(parent) = ancestors.stack.last_mut() else {
                return Err(WalkError::Library);
            };
            if flat.parent != parent.idx
                || flat.subtree_end > parent.subtree_end
                || (parent.kind != Node::Program
                    && (flat.start < parent.start || flat.end > parent.end))
                || (parent.has_child == Flag::Raised
                    && (flat.start < parent.last_child_start
                        || (parent.last_child_has_heredoc == Flag::Lowered
                            && flat.start < parent.last_child_end)))
            {
                return Err(WalkError::Library);
            }
            parent.has_child = Flag::Raised;
            parent.last_child_start = flat.start;
            parent.last_child_end = flat.end;
            parent.last_child_has_heredoc = is_heredoc;
            if is_heredoc == Flag::Raised {
                parent.has_heredoc = Flag::Raised;
            }
        }
        if let OpToken::Tok { start, end, .. } | OpToken::TestOp { start, end } = flat.op
            && (start > end
                || end > body_len
                || !source.0.is_char_boundary(schemas::u32_to_usize(start.0))
                || !source.0.is_char_boundary(schemas::u32_to_usize(end.0)))
        {
            return Err(WalkError::Library);
        }
        if flat.subtree_end > min_end {
            ancestors.stack.push(OpenAncestor {
                idx,
                subtree_end: flat.subtree_end,
                start: flat.start,
                end: flat.end,
                kind: flat.kind,
                has_heredoc: is_heredoc,
                has_child: Flag::Lowered,
                last_child_start: BashBytePos(0_u32),
                last_child_end: BashBytePos(0_u32),
                last_child_has_heredoc: Flag::Lowered,
            });
        }
    }

    validate_tokens(tokens, source, body_len)?;
    validate_comments(comment_spans, source, body_len)
}

/// Validate that every lexical token lies on valid UTF-8 boundaries in non-decreasing start order.
fn validate_tokens(
    tokens: &[FlatToken],
    source: SourceText<'_>,
    body_len: BashBytePos,
) -> Result<(), WalkError> {
    let mut prev_start = BashBytePos(0_u32);
    for &tok in tokens {
        if tok.start < prev_start
            || tok.start > tok.end
            || tok.end > body_len
            || !source
                .0
                .is_char_boundary(schemas::u32_to_usize(tok.start.0))
            || !source.0.is_char_boundary(schemas::u32_to_usize(tok.end.0))
        {
            return Err(WalkError::Library);
        }
        prev_start = tok.start;
    }
    Ok(())
}

/// Validate that every comment span lies on valid UTF-8 boundaries in non-decreasing start order.
fn validate_comments(
    comment_spans: &[CommentSpan],
    source: SourceText<'_>,
    body_len: BashBytePos,
) -> Result<(), WalkError> {
    let mut prev_start = BashBytePos(0_u32);
    for &comment in comment_spans {
        if comment.start < prev_start
            || comment.start > comment.end
            || comment.end > body_len
            || !source
                .0
                .is_char_boundary(schemas::u32_to_usize(comment.start.0))
            || !source
                .0
                .is_char_boundary(schemas::u32_to_usize(comment.end.0))
        {
            return Err(WalkError::Library);
        }
        prev_start = comment.start;
    }
    Ok(())
}
