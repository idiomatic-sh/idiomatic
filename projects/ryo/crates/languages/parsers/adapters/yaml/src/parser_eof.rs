//! Iterative O(depth) EOF trailing-whitespace block-collection span extension and token helpers for YAML 1.2.

use crate::scalar_classify;
use crate::scanner_chars::YamlMatch;
use crate::syntax::{self, Field, NodeFlagEntry, NodeFlags, NodeKind};
use crate::types::{
    YamlDocStartMark, YamlOptionalNode, YamlScanTokenKind, YamlSource, YamlTreeBuffer,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NODE_INDEX_ROOT, NodeIndex, SourceOffset};
use ryo_parser::tree::types::FlatNode;

/// Whether a YAML document ended with an explicit `...` marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlDocEndMark {
    /// No explicit `...` marker.
    Implicit,
    /// Terminated by explicit `...`.
    Explicit,
}

/// Phase of the single-loop trailing-EOF block-collection span extender.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum YamlEofPhase {
    /// Scan direct children of the stream root to locate the last `Document`.
    LastDoc {
        /// Current direct child preorder index under `Stream`.
        child_idx: NodeIndex,
        /// Exclusive subtree end of `Stream`.
        stream_end: NodeIndex,
        /// Last seen direct child under `Stream`.
        last_doc: YamlOptionalNode,
    },
    /// Scan direct children of the last `Document` to locate its trailing body node.
    DocBody {
        /// Preorder index of the last `Document`.
        doc_idx: NodeIndex,
        /// Current direct child preorder index under `Document`.
        child_idx: NodeIndex,
        /// Exclusive subtree end of `Document`.
        doc_end: NodeIndex,
        /// Last seen direct child under `Document`.
        last_body: YamlOptionalNode,
    },
    /// Scan past `Anchor`/`Tag` children of a `BlockValue` wrapper to find its collection child.
    WrapperContent {
        /// Preorder index of the `BlockValue` wrapper.
        wrap_idx: NodeIndex,
        /// Exclusive subtree end of the `BlockValue` wrapper.
        wrap_end: NodeIndex,
        /// Current direct child preorder index inside `wrap_idx`.
        child_idx: NodeIndex,
        /// Enclosing item to extend if this wrapper holds a block collection.
        pending_item: YamlOptionalNode,
    },
    /// Scan direct children of a `BlockMapping` or `BlockSequence` to locate its last item.
    LastItem {
        /// Exclusive subtree end of the enclosing `BlockValue` wrapper.
        wrap_end: NodeIndex,
        /// Current direct child preorder index inside the block collection.
        child_idx: NodeIndex,
        /// Exclusive subtree end of the block collection.
        content_end: NodeIndex,
        /// Last seen direct child inside the block collection.
        last_item: YamlOptionalNode,
    },
    /// Traversal complete.
    Done,
}

/// Cohesive state for single-loop trailing EOF block-collection span extension.
struct YamlEofExtender<'a> {
    /// Full UTF-8 YAML source text.
    source: YamlSource<'a>,
    /// Flat preorder node buffer being extended.
    builder: &'a mut YamlTreeBuffer,
    /// Sparse sorted per-node auxiliary flags.
    node_flags: &'a [NodeFlagEntry],
    /// Total source length in bytes.
    source_len: SourceOffset,
}

/// Whether `kind` can start a YAML node in ordinary position.
#[inline]
pub(crate) const fn token_starts_node(kind: YamlScanTokenKind) -> YamlMatch {
    if matches!(
        kind,
        YamlScanTokenKind::Scalar(..)
            | YamlScanTokenKind::Alias
            | YamlScanTokenKind::Anchor
            | YamlScanTokenKind::Tag
            | YamlScanTokenKind::FlowSequenceStart
            | YamlScanTokenKind::FlowMappingStart
            | YamlScanTokenKind::BlockSequenceStart
            | YamlScanTokenKind::BlockMappingStart
    ) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `kind` can start a YAML node in mapping key/value position (allowing indentless sequences).
#[inline]
pub(crate) const fn token_starts_mapping_entry(kind: YamlScanTokenKind) -> YamlMatch {
    if matches!(token_starts_node(kind), YamlMatch::Matched)
        || matches!(kind, YamlScanTokenKind::BlockEntry)
    {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Compute `NodeFlags` for a `NodeKind::Document` from its start/end markers.
#[inline]
pub(crate) const fn doc_marker_flags(start: YamlDocStartMark, end: YamlDocEndMark) -> NodeFlags {
    match (start, end) {
        (YamlDocStartMark::Explicit, YamlDocEndMark::Explicit) => NodeFlags::DocHasBoth,
        (YamlDocStartMark::Explicit, YamlDocEndMark::Implicit) => NodeFlags::DocHasStart,
        (YamlDocStartMark::Implicit, YamlDocEndMark::Explicit) => NodeFlags::DocHasEnd,
        (YamlDocStartMark::Implicit, YamlDocEndMark::Implicit) => NodeFlags::Plain,
    }
}

#[inline]
fn next_node_index(index: NodeIndex) -> Result<NodeIndex, ParseError> {
    NodeIndex::try_from(u32::from(index).saturating_add(1_u32))
}

/// Look up the direct `Field::Value` child of a mapping pair node in O(1).
#[inline]
fn pair_value_child(nodes: &[FlatNode<NodeKind, Field>], pair_idx: NodeIndex) -> YamlOptionalNode {
    let Ok(pair_pos) = usize::try_from(u32::from(pair_idx)) else {
        return YamlOptionalNode::Absent;
    };
    let Some(&pair_flat) = nodes.get(pair_pos) else {
        return YamlOptionalNode::Absent;
    };
    let Ok(first_idx) = NodeIndex::try_from(u32::from(pair_idx).saturating_add(1_u32)) else {
        return YamlOptionalNode::Absent;
    };
    if first_idx >= pair_flat.subtree_end {
        return YamlOptionalNode::Absent;
    }
    let Ok(first_pos) = usize::try_from(u32::from(first_idx)) else {
        return YamlOptionalNode::Absent;
    };
    let Some(&first_flat) = nodes.get(first_pos) else {
        return YamlOptionalNode::Absent;
    };
    if first_flat.field == Field::Value {
        return YamlOptionalNode::At(first_idx);
    }
    let second_idx = first_flat.subtree_end;
    if second_idx < pair_flat.subtree_end
        && let Ok(second_pos) = usize::try_from(u32::from(second_idx))
        && let Some(&second_flat) = nodes.get(second_pos)
        && second_flat.field == Field::Value
    {
        return YamlOptionalNode::At(second_idx);
    }
    YamlOptionalNode::Absent
}

/// Resolve the single trailing value wrapper child of a `BlockMappingPair` or `BlockSequenceItem` in O(1).
#[inline]
fn item_trailing_child(
    nodes: &[FlatNode<NodeKind, Field>],
    item_idx: NodeIndex,
    item: FlatNode<NodeKind, Field>,
) -> YamlOptionalNode {
    if item.kind == NodeKind::BlockMappingPair {
        pair_value_child(nodes, item_idx)
    } else if item.kind == NodeKind::BlockSequenceItem {
        let Ok(first_child) = next_node_index(item_idx) else {
            return YamlOptionalNode::Absent;
        };
        if first_child < item.subtree_end {
            YamlOptionalNode::At(first_child)
        } else {
            YamlOptionalNode::Absent
        }
    } else {
        YamlOptionalNode::Absent
    }
}

impl YamlEofExtender<'_> {
    /// Extend node at `idx` to `self.source_len` in O(1).
    #[inline]
    fn extend_node(&mut self, idx: NodeIndex) -> Result<(), ParseError> {
        self.builder.extend_node_end(idx, self.source_len)
    }

    /// Advance one step locating the last `Document` child under `Stream`.
    fn step_last_doc(
        &self,
        child_idx: NodeIndex,
        stream_end: NodeIndex,
        last_doc: YamlOptionalNode,
    ) -> Result<YamlEofPhase, ParseError> {
        let nodes = self.builder.nodes();
        if child_idx < stream_end {
            let pos = usize::try_from(u32::from(child_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            let Some(&flat) = nodes.get(pos) else {
                return Ok(YamlEofPhase::Done);
            };
            if flat.subtree_end <= child_idx {
                return Ok(YamlEofPhase::Done);
            }
            return Ok(YamlEofPhase::LastDoc {
                child_idx: flat.subtree_end,
                stream_end,
                last_doc: YamlOptionalNode::At(child_idx),
            });
        }
        let YamlOptionalNode::At(doc_idx) = last_doc else {
            return Ok(YamlEofPhase::Done);
        };
        let doc_pos = usize::try_from(u32::from(doc_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&doc) = nodes.get(doc_pos) else {
            return Ok(YamlEofPhase::Done);
        };
        let doc_flags = syntax::lookup_node_flag(self.node_flags, doc_idx);
        if doc.kind != NodeKind::Document
            || matches!(doc_flags, NodeFlags::DocHasEnd | NodeFlags::DocHasBoth)
            || scalar_classify::tail_is_eof_whitespace(self.source, doc.end)
                == YamlMatch::Unmatched
        {
            return Ok(YamlEofPhase::Done);
        }
        Ok(YamlEofPhase::DocBody {
            doc_idx,
            child_idx: next_node_index(doc_idx)?,
            doc_end: doc.subtree_end,
            last_body: YamlOptionalNode::Absent,
        })
    }

    /// Advance one step locating the trailing body node under the last `Document`.
    fn step_doc_body(
        &mut self,
        doc_idx: NodeIndex,
        child_idx: NodeIndex,
        doc_end: NodeIndex,
        last_body: YamlOptionalNode,
    ) -> Result<YamlEofPhase, ParseError> {
        if child_idx < doc_end {
            let pos = usize::try_from(u32::from(child_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            let Some(&flat) = self.builder.nodes().get(pos) else {
                return Ok(YamlEofPhase::Done);
            };
            if flat.subtree_end <= child_idx {
                return Ok(YamlEofPhase::Done);
            }
            return Ok(YamlEofPhase::DocBody {
                doc_idx,
                child_idx: flat.subtree_end,
                doc_end,
                last_body: YamlOptionalNode::At(child_idx),
            });
        }
        let YamlOptionalNode::At(body_idx) = last_body else {
            return Ok(YamlEofPhase::Done);
        };
        let body_pos = usize::try_from(u32::from(body_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&body) = self.builder.nodes().get(body_pos) else {
            return Ok(YamlEofPhase::Done);
        };
        if body.kind != NodeKind::BlockValue {
            return Ok(YamlEofPhase::Done);
        }
        self.extend_node(doc_idx)?;
        Ok(YamlEofPhase::WrapperContent {
            wrap_idx: body_idx,
            wrap_end: body.subtree_end,
            child_idx: next_node_index(body_idx)?,
            pending_item: YamlOptionalNode::Absent,
        })
    }

    /// Advance one step locating and extending a `BlockValue` wrapper's block collection child.
    fn step_wrapper_content(
        &mut self,
        wrap_idx: NodeIndex,
        wrap_end: NodeIndex,
        child_idx: NodeIndex,
        pending_item: YamlOptionalNode,
    ) -> Result<YamlEofPhase, ParseError> {
        if child_idx >= wrap_end {
            return Ok(YamlEofPhase::Done);
        }
        let child_pos = usize::try_from(u32::from(child_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&child_flat) = self.builder.nodes().get(child_pos) else {
            return Ok(YamlEofPhase::Done);
        };
        if matches!(child_flat.kind, NodeKind::Anchor | NodeKind::Tag) {
            if child_flat.subtree_end <= child_idx {
                return Ok(YamlEofPhase::Done);
            }
            return Ok(YamlEofPhase::WrapperContent {
                wrap_idx,
                wrap_end,
                child_idx: child_flat.subtree_end,
                pending_item,
            });
        }
        if !matches!(
            child_flat.kind,
            NodeKind::BlockMapping | NodeKind::BlockSequence
        ) {
            return Ok(YamlEofPhase::Done);
        }
        if let YamlOptionalNode::At(item_idx) = pending_item {
            self.extend_node(item_idx)?;
        }
        self.extend_node(wrap_idx)?;
        self.extend_node(child_idx)?;
        Ok(YamlEofPhase::LastItem {
            wrap_end,
            child_idx: next_node_index(child_idx)?,
            content_end: child_flat.subtree_end,
            last_item: YamlOptionalNode::Absent,
        })
    }

    /// Advance one step locating the last item inside a `BlockMapping` or `BlockSequence`.
    fn step_last_item(
        &self,
        wrap_end: NodeIndex,
        child_idx: NodeIndex,
        content_end: NodeIndex,
        last_item: YamlOptionalNode,
    ) -> Result<YamlEofPhase, ParseError> {
        let nodes = self.builder.nodes();
        if child_idx < content_end {
            let pos = usize::try_from(u32::from(child_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            let Some(&flat) = nodes.get(pos) else {
                return Ok(YamlEofPhase::Done);
            };
            if flat.subtree_end <= child_idx {
                return Ok(YamlEofPhase::Done);
            }
            return Ok(YamlEofPhase::LastItem {
                wrap_end,
                child_idx: flat.subtree_end,
                content_end,
                last_item: YamlOptionalNode::At(child_idx),
            });
        }
        let YamlOptionalNode::At(item_idx) = last_item else {
            return Ok(YamlEofPhase::Done);
        };
        let item_pos = usize::try_from(u32::from(item_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&item_flat) = nodes.get(item_pos) else {
            return Ok(YamlEofPhase::Done);
        };
        let YamlOptionalNode::At(next_wrap_idx) = item_trailing_child(nodes, item_idx, item_flat)
        else {
            return Ok(YamlEofPhase::Done);
        };
        if wrap_end <= next_wrap_idx {
            return Ok(YamlEofPhase::Done);
        }
        let next_wrap_pos = usize::try_from(u32::from(next_wrap_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&next_wrap) = nodes.get(next_wrap_pos) else {
            return Ok(YamlEofPhase::Done);
        };
        Ok(YamlEofPhase::WrapperContent {
            wrap_idx: next_wrap_idx,
            wrap_end: next_wrap.subtree_end,
            child_idx: next_node_index(next_wrap_idx)?,
            pending_item: YamlOptionalNode::At(item_idx),
        })
    }
}

/// Extend trailing block-collection spans to EOF whitespace in a single flat iterative loop.
pub(crate) fn extend_eof_block_spans(
    source: YamlSource<'_>,
    builder: &mut YamlTreeBuffer,
    node_flags: &[NodeFlagEntry],
) -> Result<(), ParseError> {
    let source_len = SourceOffset::try_from(source.0.len())?;
    let Some(&stream) = builder.nodes().first() else {
        return Ok(());
    };
    let root_end = stream.subtree_end;
    let mut extender = YamlEofExtender {
        source,
        builder,
        node_flags,
        source_len,
    };
    let mut phase = YamlEofPhase::LastDoc {
        child_idx: next_node_index(NODE_INDEX_ROOT)?,
        stream_end: root_end,
        last_doc: YamlOptionalNode::Absent,
    };
    while phase != YamlEofPhase::Done {
        phase = match phase {
            YamlEofPhase::LastDoc {
                child_idx,
                stream_end,
                last_doc,
            } => extender.step_last_doc(child_idx, stream_end, last_doc)?,
            YamlEofPhase::DocBody {
                doc_idx,
                child_idx,
                doc_end,
                last_body,
            } => extender.step_doc_body(doc_idx, child_idx, doc_end, last_body)?,
            YamlEofPhase::WrapperContent {
                wrap_idx,
                wrap_end,
                child_idx,
                pending_item,
            } => extender.step_wrapper_content(wrap_idx, wrap_end, child_idx, pending_item)?,
            YamlEofPhase::LastItem {
                wrap_end,
                child_idx,
                content_end,
                last_item,
            } => extender.step_last_item(wrap_end, child_idx, content_end, last_item)?,
            YamlEofPhase::Done => YamlEofPhase::Done,
        };
    }
    Ok(())
}
