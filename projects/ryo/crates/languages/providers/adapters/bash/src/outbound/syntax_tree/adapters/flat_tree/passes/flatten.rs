//! Strictly iterative draft-to-flat preorder flattener and exact whitespace-trivia gap detector.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{BashNode, DraftNode, FlatBashNode, FlatToken, LeafToken, ParseFailure};
use super::tokens;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SiblingEdges};

/// Work item for strictly iterative draft-to-flat preorder flattening.
#[derive(Clone, Copy)]
enum FlattenStep {
    /// Enter draft node `draft_idx` with resolved `parent_flat` and `edges`.
    Enter {
        /// Index in `draft`.
        draft_idx: u32,
        /// Flat preorder index of parent (`0` at root).
        parent_flat: u32,
        /// Precomputed sibling boundary edges.
        edges: SiblingEdges,
    },
    /// Patch `subtree_end` on flat node `flat_idx` once all descendants are emitted.
    Close {
        /// Index in `out`.
        flat_idx: u32,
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
    children: Vec<u32>,
}

impl DraftFlattener<'_> {
    /// Emit one flat node and push its children onto `self.stack` in reverse order.
    fn enter(
        &mut self,
        draft_idx: u32,
        parent_flat: u32,
        edges: SiblingEdges,
    ) -> Result<(), ParseFailure> {
        let Some(&dnode) = self.draft.get(schemas::u32_to_usize(draft_idx)) else {
            return Err(ParseFailure::Library);
        };
        let Ok(flat_idx) = u32::try_from(self.out.len()) else {
            return Err(ParseFailure::Library);
        };
        if flat_idx > 0_u32 {
            let Some(parent) = self.out.get_mut(schemas::u32_to_usize(parent_flat)) else {
                return Err(ParseFailure::Library);
            };
            if parent.kind != Node::Program && dnode.end > parent.end {
                parent.end = dnode.end;
            }
        }
        self.out.push(FlatBashNode {
            start: dnode.start,
            end: dnode.end,
            subtree_end: flat_idx.saturating_add(1_u32),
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
            let Some(&cnode) = self.draft.get(schemas::u32_to_usize(child)) else {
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
    fn close(&mut self, flat_idx: u32) -> Result<(), ParseFailure> {
        let Ok(end_idx) = u32::try_from(self.out.len()) else {
            return Err(ParseFailure::Library);
        };
        let Some(slot) = self.out.get_mut(schemas::u32_to_usize(flat_idx)) else {
            return Err(ParseFailure::Library);
        };
        slot.subtree_end = end_idx;
        let closed_end = slot.end;
        let parent_idx = slot.parent;
        if flat_idx > 0_u32 {
            let Some(parent) = self.out.get_mut(schemas::u32_to_usize(parent_idx)) else {
                return Err(ParseFailure::Library);
            };
            if parent.kind != Node::Program && closed_end > parent.end {
                parent.end = closed_end;
            }
        }
        Ok(())
    }
}

/// Iteratively flatten linked `draft` arena rooted at `root` into contiguous preorder `out`.
pub(in super::super) fn flatten_draft(
    draft: &[DraftNode],
    root: u32,
    out: &mut Vec<FlatBashNode>,
    tokens: &[FlatToken],
    source_len: u32,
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
        parent_flat: 0_u32,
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
    if has_any_whitespace_gap(flattener.out, tokens, source_len)? == Flag::Raised {
        let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        token_kinds.extend([ws_bits]);
    }
    Ok(token_kinds)
}

/// Detect whether any compound flat node (including childless compounds) contains a whitespace gap.
fn has_any_whitespace_gap(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    source_len: u32,
) -> Result<Flag, ParseFailure> {
    for (raw_idx, &flat) in nodes.iter().enumerate() {
        let Ok(idx) = u32::try_from(raw_idx) else {
            return Err(ParseFailure::Library);
        };
        let has_children = idx
            .checked_add(1_u32)
            .is_some_and(|first| first < flat.subtree_end);
        if schemas::is_leaf(flat.kind) == Flag::Raised
            || (!has_children && matches!(schemas::leaf_token(flat.kind), LeafToken::Present(_)))
        {
            continue;
        }
        let node_start = if flat.kind == Node::Program {
            0_u32
        } else {
            flat.start
        };
        let node_end = if flat.kind == Node::Program {
            source_len
        } else {
            flat.end
        };
        let mut tok_idx = tokens.partition_point(|tok| tok.start < node_start);
        let mut prev_end = node_start;
        let mut heredoc_cover_end = 0_u32;
        let mut earliest_heredoc_body = u32::MAX;
        if let Some(mut child) = idx.checked_add(1_u32) {
            while child < flat.subtree_end {
                let cflat = schemas::require_node(nodes, BashNode(child));
                if flat.kind == Node::HeredocRedirect && cflat.kind == Node::HeredocBody {
                    while let Some(&tok) = tokens.get(tok_idx) {
                        if tok.start >= cflat.end {
                            break;
                        }
                        tok_idx = tok_idx.saturating_add(1_usize);
                    }
                    prev_end = prev_end.max(cflat.end);
                    child = cflat.subtree_end;
                    continue;
                }
                if cflat.start > prev_end
                    && gap_has_whitespace(tokens, &mut tok_idx, prev_end, cflat.start)
                        == Flag::Raised
                {
                    return Ok(Flag::Raised);
                }
                let next_child = cflat.subtree_end;
                let advance_end = if next_child < flat.subtree_end {
                    let next_start = schemas::require_node(nodes, BashNode(next_child)).start;
                    if cflat.end > next_start {
                        let bounds =
                            tokens::deferred_child_bounds(nodes, child, next_child, next_start);
                        heredoc_cover_end = heredoc_cover_end.max(cflat.end);
                        earliest_heredoc_body =
                            earliest_heredoc_body.min(bounds.earliest_body_start);
                        bounds.inline_end
                    } else {
                        cflat.end
                    }
                } else {
                    cflat.end
                };
                while let Some(&tok) = tokens.get(tok_idx) {
                    if tok.start >= advance_end {
                        break;
                    }
                    tok_idx = tok_idx.saturating_add(1_usize);
                }
                prev_end = prev_end.max(advance_end);
                child = next_child;
            }
        }
        let trailing_end = if heredoc_cover_end >= node_end && earliest_heredoc_body < node_end {
            earliest_heredoc_body
        } else {
            node_end
        };
        if trailing_end > prev_end
            && gap_has_whitespace(tokens, &mut tok_idx, prev_end, trailing_end) == Flag::Raised
        {
            return Ok(Flag::Raised);
        }
    }
    Ok(Flag::Lowered)
}

/// Test whether `[gap_start, gap_end)` contains any byte uncovered by `tokens`.
fn gap_has_whitespace(
    tokens: &[FlatToken],
    tok_idx: &mut usize,
    gap_start: u32,
    gap_end: u32,
) -> Flag {
    let mut cursor = gap_start;
    while let Some(&tok) = tokens.get(*tok_idx) {
        if tok.start >= gap_end {
            break;
        }
        *tok_idx = tok_idx.saturating_add(1_usize);
        if tok.end <= gap_start || tok.start < gap_start || tok.end > gap_end {
            continue;
        }
        if cursor < tok.start {
            return Flag::Raised;
        }
        cursor = cursor.max(tok.end);
    }
    if cursor < gap_end {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
