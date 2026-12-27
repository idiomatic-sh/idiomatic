//! Iterative O(N) lowering from `oxc_yaml_parser::ast::Root` into a flat preorder node buffer.

use super::super::constants::{BYTES_PER_NODE_ESTIMATE, LOWER_STACK_INIT_CAP, MIN_NODE_CAP};
use super::super::schemas;
use super::super::types::{
    CommentSpan, FlatField, FlatKind, FlatTreeBuffers, FlatYamlNode, NodeFlags,
};
use super::lower_scalars::LeafSink;
use super::scalar_schema;
use oxc_yaml_parser::ast::{
    Content, Directive, Document, FlowMapping, FlowSequence, FlowSequenceEntry, MappingItem,
    Node as OxcNode, Root, SequenceItem,
};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;

/// Whether a trailing block document/container should extend its end byte to EOF.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EofExtend {
    /// Keep the exact AST end byte.
    None,
    /// Extend end byte to `eof_end`.
    To(u32),
}

/// One pending iterative work item on the lowering stack.
#[derive(Clone, Copy)]
enum LowerStep<'ast> {
    /// Patch `subtree_end` on an open ancestor node after all its descendants are emitted.
    CloseNode(u32),
    /// Lower one YAML document.
    Document {
        /// Borrowed `oxc_yaml_parser` document.
        doc: &'ast Document<'ast>,
        /// Precomputed sibling edges inside `Stream`.
        edges: SiblingEdges,
        /// Optional EOF extension for a trailing block document without `...`.
        eof_ext: EofExtend,
    },
    /// Lower one `%YAML`, `%TAG`, or reserved directive.
    Directive {
        /// Borrowed directive AST node.
        dir: &'ast Directive<'ast>,
        /// Precomputed sibling edges inside `Document`.
        edges: SiblingEdges,
    },
    /// Lower one `oxc_yaml_parser::ast::Node` wrapped in `BlockValue` or `FlowValue`.
    Node {
        /// Borrowed YAML node.
        node: &'ast OxcNode<'ast>,
        /// Structural field role under parent.
        field: FlatField,
        /// Precomputed sibling edges under parent.
        edges: SiblingEdges,
        /// Optional EOF extension propagated only to root block collections.
        eof_ext: EofExtend,
    },
    /// Lower one block mapping pair (`BlockMappingPair`).
    BlockPair {
        /// Borrowed mapping entry.
        item: &'ast MappingItem<'ast>,
        /// Precomputed sibling edges inside `BlockMapping`.
        edges: SiblingEdges,
        /// Optional EOF extension propagated when this pair's value is a trailing block collection.
        eof_ext: EofExtend,
    },
    /// Lower one flow mapping/sequence pair (`FlowPair`).
    FlowPair {
        /// Borrowed mapping entry.
        item: &'ast MappingItem<'ast>,
        /// Precomputed sibling edges inside `FlowMapping` or `FlowSequence`.
        edges: SiblingEdges,
    },
    /// Lower one block sequence item (`BlockSequenceItem`).
    SeqItem {
        /// Borrowed sequence entry.
        item: &'ast SequenceItem<'ast>,
        /// Precomputed sibling edges inside `BlockSequence`.
        edges: SiblingEdges,
        /// Optional EOF extension propagated when this item's child is a trailing block collection.
        eof_ext: EofExtend,
    },
    /// Lower one `oxc_yaml_parser::ast::Content` production directly (inside its wrapper).
    Content {
        /// Borrowed content enum.
        content: &'ast Content<'ast>,
        /// Precomputed sibling edges inside the enclosing `BlockValue`/`FlowValue`.
        edges: SiblingEdges,
        /// Optional EOF extension propagated only to root block collections.
        eof_ext: EofExtend,
    },
    /// Emit a two-node `Anchor` (`&name` -> `AnchorName`).
    Anchor {
        /// Start byte offset (at `&`).
        start: u32,
        /// End byte offset.
        end: u32,
        /// Precomputed sibling edges inside the enclosing wrapper.
        edges: SiblingEdges,
    },
    /// Emit a leaf `Tag` (`!tag`).
    Tag {
        /// Start byte offset (at `!`).
        start: u32,
        /// End byte offset.
        end: u32,
        /// Precomputed sibling edges inside the enclosing wrapper.
        edges: SiblingEdges,
    },
}

/// Cohesive iterative lowering state transforming `oxc_yaml_parser::ast::Root` into `FlatTreeBuffers`.
struct FlatLowerer<'ast, 'buf> {
    /// Target leaf/node emission sink.
    sink: LeafSink<'ast, 'buf>,
    /// Explicit LIFO lowering worklist (zero recursion).
    work: Vec<LowerStep<'ast>>,
}

/// Apply optional `EofExtend` to an existing post-BOM exclusive `end` byte offset.
#[inline]
const fn apply_eof_extend(end: u32, eof_ext: EofExtend) -> u32 {
    match eof_ext {
        EofExtend::None => end,
        EofExtend::To(eof) => eof,
    }
}

/// Whether `content` is a YAML block collection (`block-mapping` or `block-sequence`) closed by `_bl`.
#[inline]
const fn is_block_collection(content: &Content<'_>) -> Flag {
    if matches!(content, Content::Mapping(_) | Content::Sequence(_)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `content` is a YAML block production wrapped in `FlatKind::BlockValue`.
#[inline]
const fn is_block_content(content: &Content<'_>) -> Flag {
    if matches!(
        content,
        Content::Mapping(_)
            | Content::Sequence(_)
            | Content::BlockLiteral(_)
            | Content::BlockFolded(_)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `content` is a synthesized empty plain scalar emitted for property-only nodes (`&a` / `!!str`).
#[inline]
fn is_empty_synthesized_plain(content: &Content<'_>) -> Flag {
    if let Content::Plain(plain) = content
        && plain.span.start == plain.span.end
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Compute `NodeFlags` recording `---` and `...` markers on a `FlatKind::Document`.
#[inline]
const fn document_marker_flags(doc: &Document<'_>) -> NodeFlags {
    match (doc.directives_end_marker, doc.document_end_marker) {
        (Some(_), Some(_)) => NodeFlags::DocHasBoth,
        (Some(_), None) => NodeFlags::DocHasStart,
        (None, Some(_)) => NodeFlags::DocHasEnd,
        (None, None) => NodeFlags::Plain,
    }
}

impl<'ast> FlatLowerer<'ast, '_> {
    /// Lower one `Document` node and enqueue its directives and optional root value.
    fn lower_document(
        &mut self,
        doc: &'ast Document<'ast>,
        edges: SiblingEdges,
        eof_ext: EofExtend,
    ) {
        let doc_end = apply_eof_extend(doc.span.end, eof_ext);
        let doc_idx = self.sink.push_node(
            doc.span.start,
            doc_end,
            FlatKind::Document,
            FlatField::None,
            edges,
            document_marker_flags(doc),
        );
        self.work.push(LowerStep::CloseNode(doc_idx));

        let dir_count = doc.head.directives.len();
        let has_body = usize::from(doc.body.content.is_some());
        let total = dir_count.saturating_add(has_body);

        if let Some(root_node) = doc.body.content.as_deref() {
            let body_eof = if is_block_content(&root_node.content) == Flag::Raised
                && !matches!(
                    root_node.content,
                    Content::BlockLiteral(_) | Content::BlockFolded(_)
                ) {
                eof_ext
            } else {
                EofExtend::None
            };
            self.work.push(LowerStep::Node {
                node: root_node,
                field: FlatField::None,
                edges: scalar_schema::sibling_edges_at(dir_count, total),
                eof_ext: body_eof,
            });
        }

        for (idx, dir) in doc.head.directives.iter().enumerate().rev() {
            self.work.push(LowerStep::Directive {
                dir,
                edges: scalar_schema::sibling_edges_at(idx, total),
            });
        }
    }

    /// Lower one `oxc_yaml_parser::ast::Node` into a `BlockValue`/`FlowValue` wrapper and enqueue its properties + content.
    fn lower_node(
        &mut self,
        node: &'ast OxcNode<'ast>,
        field: FlatField,
        edges: SiblingEdges,
        eof_ext: EofExtend,
    ) {
        let wrapper_kind = if is_block_content(&node.content) == Flag::Raised {
            FlatKind::BlockValue
        } else {
            FlatKind::FlowValue
        };
        let wrap_end = apply_eof_extend(node.span.end, eof_ext);
        let wrap_idx = self.sink.push_node(
            node.span.start,
            wrap_end,
            wrapper_kind,
            field,
            edges,
            NodeFlags::Plain,
        );
        self.work.push(LowerStep::CloseNode(wrap_idx));

        let emit_content = is_empty_synthesized_plain(&node.content) == Flag::Lowered;
        let has_anchor = usize::from(node.props.anchor.is_some());
        let has_tag = usize::from(node.props.tag.is_some());
        let prop_count = has_anchor.saturating_add(has_tag);
        let total = prop_count.saturating_add(usize::from(emit_content));

        if emit_content {
            self.work.push(LowerStep::Content {
                content: &node.content,
                edges: scalar_schema::sibling_edges_at(prop_count, total),
                eof_ext,
            });
        }
        match (node.props.anchor, node.props.tag) {
            (Some(anchor), Some(tag)) => {
                if anchor.span.start <= tag.span.start {
                    self.work.push(LowerStep::Tag {
                        start: tag.span.start,
                        end: tag.span.end,
                        edges: scalar_schema::sibling_edges_at(1_usize, total),
                    });
                    self.work.push(LowerStep::Anchor {
                        start: anchor.span.start,
                        end: anchor.span.end,
                        edges: scalar_schema::sibling_edges_at(0_usize, total),
                    });
                } else {
                    self.work.push(LowerStep::Anchor {
                        start: anchor.span.start,
                        end: anchor.span.end,
                        edges: scalar_schema::sibling_edges_at(1_usize, total),
                    });
                    self.work.push(LowerStep::Tag {
                        start: tag.span.start,
                        end: tag.span.end,
                        edges: scalar_schema::sibling_edges_at(0_usize, total),
                    });
                }
            }
            (Some(anchor), None) => {
                self.work.push(LowerStep::Anchor {
                    start: anchor.span.start,
                    end: anchor.span.end,
                    edges: scalar_schema::sibling_edges_at(0_usize, total),
                });
            }
            (None, Some(tag)) => {
                self.work.push(LowerStep::Tag {
                    start: tag.span.start,
                    end: tag.span.end,
                    edges: scalar_schema::sibling_edges_at(0_usize, total),
                });
            }
            (None, None) => {}
        }
    }

    /// Lower one `MappingItem` as either `BlockMappingPair` or `FlowPair`.
    fn lower_pair(
        &mut self,
        item: &'ast MappingItem<'ast>,
        pair_kind: FlatKind,
        edges: SiblingEdges,
        eof_ext: EofExtend,
    ) {
        let key_node = item.key.as_ref().and_then(|key| key.content.as_deref());
        let val_node = item.value.as_ref().and_then(|val| val.content.as_deref());
        let val_eof = if pair_kind == FlatKind::BlockMappingPair
            && let Some(val) = val_node
            && is_block_collection(&val.content) == Flag::Raised
        {
            eof_ext
        } else {
            EofExtend::None
        };
        let pair_end = apply_eof_extend(item.span.end, val_eof);
        let pair_idx = self.sink.push_node(
            item.span.start,
            pair_end,
            pair_kind,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        self.work.push(LowerStep::CloseNode(pair_idx));

        match (key_node, val_node) {
            (Some(key), Some(val)) => {
                self.work.push(LowerStep::Node {
                    node: val,
                    field: FlatField::Value,
                    edges: SiblingEdges::NoNext,
                    eof_ext: val_eof,
                });
                self.work.push(LowerStep::Node {
                    node: key,
                    field: FlatField::Key,
                    edges: SiblingEdges::NoPrev,
                    eof_ext: EofExtend::None,
                });
            }
            (Some(key), None) => {
                self.work.push(LowerStep::Node {
                    node: key,
                    field: FlatField::Key,
                    edges: SiblingEdges::Neither,
                    eof_ext: EofExtend::None,
                });
            }
            (None, Some(val)) => {
                self.work.push(LowerStep::Node {
                    node: val,
                    field: FlatField::Value,
                    edges: SiblingEdges::Neither,
                    eof_ext: val_eof,
                });
            }
            (None, None) => {}
        }
    }

    /// Lower one `SequenceItem` as `BlockSequenceItem`.
    fn lower_seq_item(
        &mut self,
        item: &'ast SequenceItem<'ast>,
        edges: SiblingEdges,
        eof_ext: EofExtend,
    ) {
        let child_node = item.content.as_deref();
        let child_eof = if let Some(child) = child_node
            && is_block_collection(&child.content) == Flag::Raised
        {
            eof_ext
        } else {
            EofExtend::None
        };
        let item_end = apply_eof_extend(item.span.end, child_eof);
        let item_idx = self.sink.push_node(
            item.span.start,
            item_end,
            FlatKind::BlockSequenceItem,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        if let Some(child) = child_node {
            self.work.push(LowerStep::CloseNode(item_idx));
            self.work.push(LowerStep::Node {
                node: child,
                field: FlatField::None,
                edges: SiblingEdges::Neither,
                eof_ext: child_eof,
            });
        }
    }

    /// Enqueue children of a `FlowMapping` (`{ ... }`).
    fn lower_flow_mapping(&mut self, flow_map: &'ast FlowMapping<'ast>, edges: SiblingEdges) {
        let map_idx = self.sink.push_node(
            flow_map.span.start,
            flow_map.span.end,
            FlatKind::FlowMapping,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        self.work.push(LowerStep::CloseNode(map_idx));
        let len = flow_map.children.len();
        for (idx, item) in flow_map.children.iter().enumerate().rev() {
            let child_edges = scalar_schema::sibling_edges_at(idx, len);
            if item.value.is_none()
                && let Some(key) = &item.key
                && !key.explicit
                && let Some(node) = key.content.as_deref()
            {
                self.work.push(LowerStep::Node {
                    node,
                    field: FlatField::None,
                    edges: child_edges,
                    eof_ext: EofExtend::None,
                });
            } else {
                self.work.push(LowerStep::FlowPair {
                    item,
                    edges: child_edges,
                });
            }
        }
    }

    /// Enqueue children of a `FlowSequence` (`[ ... ]`).
    fn lower_flow_sequence(&mut self, flow_seq: &'ast FlowSequence<'ast>, edges: SiblingEdges) {
        let seq_idx = self.sink.push_node(
            flow_seq.span.start,
            flow_seq.span.end,
            FlatKind::FlowSequence,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        self.work.push(LowerStep::CloseNode(seq_idx));
        let len = flow_seq.children.len();
        for (idx, entry) in flow_seq.children.iter().enumerate().rev() {
            let child_edges = scalar_schema::sibling_edges_at(idx, len);
            match entry {
                FlowSequenceEntry::Item(node) => {
                    self.work.push(LowerStep::Node {
                        node,
                        field: FlatField::None,
                        edges: child_edges,
                        eof_ext: EofExtend::None,
                    });
                }
                FlowSequenceEntry::Pair(item) => {
                    self.work.push(LowerStep::FlowPair {
                        item,
                        edges: child_edges,
                    });
                }
            }
        }
    }

    /// Lower one `Content` enum, dispatching collections to the worklist and scalars directly.
    fn lower_content(
        &mut self,
        content: &'ast Content<'ast>,
        edges: SiblingEdges,
        eof_ext: EofExtend,
    ) {
        match content {
            Content::Mapping(mapping) => {
                let end = apply_eof_extend(mapping.span.end, eof_ext);
                let map_idx = self.sink.push_node(
                    mapping.span.start,
                    end,
                    FlatKind::BlockMapping,
                    FlatField::None,
                    edges,
                    NodeFlags::Plain,
                );
                self.work.push(LowerStep::CloseNode(map_idx));
                let len = mapping.children.len();
                for (idx, item) in mapping.children.iter().enumerate().rev() {
                    let pair_eof = if idx.saturating_add(1_usize) == len {
                        eof_ext
                    } else {
                        EofExtend::None
                    };
                    self.work.push(LowerStep::BlockPair {
                        item,
                        edges: scalar_schema::sibling_edges_at(idx, len),
                        eof_ext: pair_eof,
                    });
                }
            }
            Content::Sequence(seq) => {
                let end = apply_eof_extend(seq.span.end, eof_ext);
                let seq_idx = self.sink.push_node(
                    seq.span.start,
                    end,
                    FlatKind::BlockSequence,
                    FlatField::None,
                    edges,
                    NodeFlags::Plain,
                );
                self.work.push(LowerStep::CloseNode(seq_idx));
                let len = seq.children.len();
                for (idx, item) in seq.children.iter().enumerate().rev() {
                    let item_eof = if idx.saturating_add(1_usize) == len {
                        eof_ext
                    } else {
                        EofExtend::None
                    };
                    self.work.push(LowerStep::SeqItem {
                        item,
                        edges: scalar_schema::sibling_edges_at(idx, len),
                        eof_ext: item_eof,
                    });
                }
            }
            Content::FlowMapping(flow_map) => self.lower_flow_mapping(flow_map, edges),
            Content::FlowSequence(flow_seq) => self.lower_flow_sequence(flow_seq, edges),
            Content::Plain(_)
            | Content::QuoteSingle(_)
            | Content::QuoteDouble(_)
            | Content::BlockLiteral(_)
            | Content::BlockFolded(_)
            | Content::Alias(_) => self.sink.lower_scalar_or_alias(content, edges),
        }
    }

    /// Execute one worklist item on the iterative lowering stack.
    #[inline]
    fn step(&mut self, item: LowerStep<'ast>) {
        match item {
            LowerStep::CloseNode(idx) => {
                let end_idx = schemas::usize_to_u32(self.sink.nodes.len());
                if let Some(slot) = self.sink.nodes.get_mut(schemas::u32_to_usize(idx)) {
                    slot.subtree_end = end_idx;
                }
            }
            LowerStep::Document {
                doc,
                edges,
                eof_ext,
            } => self.lower_document(doc, edges, eof_ext),
            LowerStep::Directive { dir, edges } => self.sink.lower_directive(dir, edges),
            LowerStep::Node {
                node,
                field,
                edges,
                eof_ext,
            } => self.lower_node(node, field, edges, eof_ext),
            LowerStep::BlockPair {
                item,
                edges,
                eof_ext,
            } => {
                self.lower_pair(item, FlatKind::BlockMappingPair, edges, eof_ext);
            }
            LowerStep::FlowPair { item, edges } => {
                self.lower_pair(item, FlatKind::FlowPair, edges, EofExtend::None);
            }
            LowerStep::SeqItem {
                item,
                edges,
                eof_ext,
            } => self.lower_seq_item(item, edges, eof_ext),
            LowerStep::Content {
                content,
                edges,
                eof_ext,
            } => self.lower_content(content, edges, eof_ext),
            LowerStep::Anchor { start, end, edges } => {
                let anc_idx = self.sink.push_node(
                    start,
                    end,
                    FlatKind::Anchor,
                    FlatField::None,
                    edges,
                    NodeFlags::Plain,
                );
                let name_start = start.saturating_add(1_u32).min(end);
                let name_idx = self.sink.push_node(
                    name_start,
                    end,
                    FlatKind::AnchorName,
                    FlatField::None,
                    SiblingEdges::Neither,
                    NodeFlags::Plain,
                );
                if let Some(slot) = self.sink.nodes.get_mut(schemas::u32_to_usize(anc_idx)) {
                    slot.subtree_end = name_idx.saturating_add(1_u32);
                }
            }
            LowerStep::Tag { start, end, edges } => {
                self.sink.push_leaf(
                    start,
                    end,
                    FlatKind::Tag,
                    FlatField::None,
                    edges,
                    NodeFlags::Plain,
                );
            }
        }
    }
}

/// Lower `root` into `flat.nodes`, `flat.block_scalars`, and `flat.comment_spans` in one iterative O(N) pass.
pub(in super::super) fn lower_root_into(source: &str, root: &Root<'_>, flat: &mut FlatTreeBuffers) {
    let estimated = (source.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
    if flat.nodes.capacity() < estimated {
        flat.nodes
            .reserve(estimated.saturating_sub(flat.nodes.len()));
    }
    if !root.comments.is_empty() {
        flat.comment_spans.reserve(root.comments.len());
        for comment in &root.comments {
            flat.comment_spans.push(CommentSpan {
                start: comment.span.start,
                end: comment.span.end,
            });
        }
    }

    let source_len = schemas::usize_to_u32(source.len());
    flat.nodes.push(FlatYamlNode {
        start: 0_u32,
        end: source_len,
        subtree_end: 1_u32,
        kind: FlatKind::Stream,
        field: FlatField::None,
        edges: SiblingEdges::Neither,
        flags: NodeFlags::Plain,
    });

    let mut lowerer = FlatLowerer {
        sink: LeafSink {
            source,
            nodes: &mut flat.nodes,
            block_scalars: &mut flat.block_scalars,
        },
        work: Vec::with_capacity(LOWER_STACK_INIT_CAP),
    };
    lowerer.work.push(LowerStep::CloseNode(0_u32));

    let doc_count = root.children.len();
    for (idx, doc) in root.children.iter().enumerate().rev() {
        let is_last = idx.saturating_add(1_usize) == doc_count;
        let eof_ext = if is_last
            && doc.document_end_marker.is_none()
            && let Some(body) = doc.body.content.as_deref()
            && is_block_content(&body.content) == Flag::Raised
            && scalar_schema::tail_is_eof_whitespace(source, doc.span.end) == Flag::Raised
        {
            EofExtend::To(source_len)
        } else {
            EofExtend::None
        };
        lowerer.work.push(LowerStep::Document {
            doc,
            edges: scalar_schema::sibling_edges_at(idx, doc_count),
            eof_ext,
        });
    }

    while let Some(step) = lowerer.work.pop() {
        lowerer.step(step);
    }
}

#[cfg(test)]
#[path = "lower_test.rs"]
mod tests;
