//! Leaf scalar, alias, and directive lowering helpers for flat YAML 1.2 AST construction.

use super::super::schemas;
use super::super::types::{
    BlockChomp, BlockScalarInfo, BlockStyle, FlatField, FlatKind, FlatYamlNode, NodeFlags,
};
use super::scalar_schema;
use oxc_yaml_parser::ast::{Chomping, Content, Directive, Plain};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;

/// Map `oxc_yaml_parser::ast::Chomping` to `BlockChomp`.
#[inline]
const fn map_chomp(chomping: Chomping) -> BlockChomp {
    match chomping {
        Chomping::Strip => BlockChomp::Strip,
        Chomping::Clip => BlockChomp::Clip,
        Chomping::Keep => BlockChomp::Keep,
    }
}

/// Cohesive target buffers for emitting flat leaf/directive nodes without multi-mut parameter threading.
pub(super) struct LeafSink<'ast, 'buf> {
    /// Post-BOM UTF-8 YAML source text.
    pub(super) source: &'ast str,
    /// Flat preorder AST node buffer.
    pub(super) nodes: &'buf mut Vec<FlatYamlNode>,
    /// Precomputed block-scalar metadata buffer.
    pub(super) block_scalars: &'buf mut Vec<BlockScalarInfo>,
}

impl LeafSink<'_, '_> {
    /// Append one `FlatYamlNode` and return its preorder index.
    #[inline]
    pub(super) fn push_node(
        &mut self,
        start: u32,
        end: u32,
        kind: FlatKind,
        field: FlatField,
        edges: SiblingEdges,
        flags: NodeFlags,
    ) -> u32 {
        let idx = schemas::usize_to_u32(self.nodes.len());
        self.nodes.push(FlatYamlNode {
            start,
            end,
            subtree_end: idx.saturating_add(1_u32),
            kind,
            field,
            edges,
            flags,
        });
        idx
    }

    /// Append one leaf `FlatYamlNode` without returning its index.
    #[inline]
    pub(super) fn push_leaf(
        &mut self,
        start: u32,
        end: u32,
        kind: FlatKind,
        field: FlatField,
        edges: SiblingEdges,
        flags: NodeFlags,
    ) {
        let idx = schemas::usize_to_u32(self.nodes.len());
        self.nodes.push(FlatYamlNode {
            start,
            end,
            subtree_end: idx.saturating_add(1_u32),
            kind,
            field,
            edges,
            flags,
        });
    }

    /// Emit a `%YAML` directive (`yaml-directive` -> `yaml-version`).
    fn lower_yaml_directive(&mut self, dir: &Directive<'_>, ver: &str, edges: SiblingEdges) {
        let dir_idx = self.push_node(
            dir.span.start,
            dir.span.end,
            FlatKind::YamlDirective,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        let (v_start, v_end) =
            scalar_schema::find_subslice_span(self.source, dir.span.start, dir.span.end, ver);
        let ver_idx = self.push_node(
            v_start,
            v_end,
            FlatKind::YamlVersion,
            FlatField::None,
            SiblingEdges::Neither,
            NodeFlags::Plain,
        );
        if let Some(parent) = self.nodes.get_mut(schemas::u32_to_usize(dir_idx)) {
            parent.subtree_end = ver_idx.saturating_add(1_u32);
        }
    }

    /// Emit a `%TAG` directive (`tag-directive` -> `tag-handle`, `tag-prefix`).
    fn lower_tag_directive(
        &mut self,
        dir: &Directive<'_>,
        handle: &str,
        prefix: &str,
        edges: SiblingEdges,
    ) {
        let dir_idx = self.push_node(
            dir.span.start,
            dir.span.end,
            FlatKind::TagDirective,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        let (h_start, h_end) =
            scalar_schema::find_subslice_span(self.source, dir.span.start, dir.span.end, handle);
        self.push_leaf(
            h_start,
            h_end,
            FlatKind::TagHandle,
            FlatField::None,
            SiblingEdges::NoPrev,
            NodeFlags::Plain,
        );
        let (p_start, p_end) =
            scalar_schema::find_subslice_span(self.source, h_end, dir.span.end, prefix);
        let p_idx = self.push_node(
            p_start,
            p_end,
            FlatKind::TagPrefix,
            FlatField::None,
            SiblingEdges::NoNext,
            NodeFlags::Plain,
        );
        if let Some(parent) = self.nodes.get_mut(schemas::u32_to_usize(dir_idx)) {
            parent.subtree_end = p_idx.saturating_add(1_u32);
        }
    }

    /// Emit a `%YAML`, `%TAG`, or reserved directive and its leaf children.
    pub(super) fn lower_directive(&mut self, dir: &Directive<'_>, edges: SiblingEdges) {
        if dir.name == "YAML"
            && let Some(&ver) = dir.parameters.first()
        {
            self.lower_yaml_directive(dir, ver, edges);
            return;
        }
        if dir.name == "TAG"
            && let Some(&handle) = dir.parameters.first()
            && let Some(&prefix) = dir.parameters.get(1_usize)
        {
            self.lower_tag_directive(dir, handle, prefix, edges);
            return;
        }
        let start = dir.span.start;
        let end = dir.span.end;
        let dir_idx = self.push_node(
            start,
            end,
            FlatKind::ReservedDirective,
            FlatField::None,
            edges,
            NodeFlags::Plain,
        );
        let total = dir.parameters.len().saturating_add(1_usize);
        let name_end = start
            .saturating_add(1_u32)
            .saturating_add(schemas::usize_to_u32(dir.name.len()))
            .min(end);
        let mut cursor = name_end;
        self.push_leaf(
            start,
            name_end,
            FlatKind::DirectiveName,
            FlatField::None,
            scalar_schema::sibling_edges_at(0_usize, total),
            NodeFlags::Plain,
        );
        for (p_i, &param) in dir.parameters.iter().enumerate() {
            let (p_start, p_end) =
                scalar_schema::find_subslice_span(self.source, cursor, end, param);
            cursor = p_end;
            self.push_leaf(
                p_start,
                p_end,
                FlatKind::DirectiveParameter,
                FlatField::None,
                scalar_schema::sibling_edges_at(p_i.saturating_add(1_usize), total),
                NodeFlags::Plain,
            );
        }
        let total_nodes = schemas::usize_to_u32(self.nodes.len());
        if let Some(parent) = self.nodes.get_mut(schemas::u32_to_usize(dir_idx)) {
            parent.subtree_end = total_nodes;
        }
    }

    /// Emit a `PlainScalar` wrapper and its typed YAML 1.2 Core Schema scalar leaf.
    fn lower_plain(&mut self, plain: &Plain, edges: SiblingEdges) {
        let start = plain.span.start;
        let end = plain.span.end;
        let (leaf_kind, flags) = if plain.multiline {
            (FlatKind::StringScalar, NodeFlags::Multiline)
        } else {
            let lo = schemas::u32_to_usize(start);
            let hi = schemas::u32_to_usize(end);
            let slice = if let Some(bytes) = self.source.as_bytes().get(lo..hi) {
                bytes
            } else {
                &[]
            };
            (
                scalar_schema::classify_plain_scalar(slice),
                NodeFlags::Plain,
            )
        };
        let wrap_idx = self.push_node(
            start,
            end,
            FlatKind::PlainScalar,
            FlatField::None,
            edges,
            flags,
        );
        let leaf_idx = self.push_node(
            start,
            end,
            leaf_kind,
            FlatField::None,
            SiblingEdges::Neither,
            flags,
        );
        if let Some(wrap) = self.nodes.get_mut(schemas::u32_to_usize(wrap_idx)) {
            wrap.subtree_end = leaf_idx.saturating_add(1_u32);
        }
    }

    /// Emit a single- or double-quoted scalar and any `EscapeSequence` children.
    fn lower_quoted(&mut self, start: u32, end: u32, kind: FlatKind, edges: SiblingEdges) {
        let idx = self.push_node(start, end, kind, FlatField::None, edges, NodeFlags::Plain);
        let flags = if kind == FlatKind::SingleQuoteScalar {
            scalar_schema::push_single_quote_escapes(self.source, start, end, self.nodes)
        } else {
            scalar_schema::push_double_quote_escapes(self.source, start, end, self.nodes)
        };
        let end_idx = schemas::usize_to_u32(self.nodes.len());
        if let Some(slot) = self.nodes.get_mut(schemas::u32_to_usize(idx)) {
            slot.subtree_end = end_idx;
            slot.flags = flags;
        }
    }

    /// Lower a scalar or alias `Content` directly into `self.nodes`.
    pub(super) fn lower_scalar_or_alias(&mut self, content: &Content<'_>, edges: SiblingEdges) {
        match content {
            Content::Plain(plain) => self.lower_plain(plain, edges),
            Content::QuoteSingle(single) => {
                self.lower_quoted(
                    single.span.start,
                    single.span.end,
                    FlatKind::SingleQuoteScalar,
                    edges,
                );
            }
            Content::QuoteDouble(double) => {
                self.lower_quoted(
                    double.span.start,
                    double.span.end,
                    FlatKind::DoubleQuoteScalar,
                    edges,
                );
            }
            Content::BlockLiteral(block) | Content::BlockFolded(block) => {
                let style = if matches!(content, Content::BlockFolded(_)) {
                    BlockStyle::Folded
                } else {
                    BlockStyle::Literal
                };
                let idx = self.push_node(
                    block.span.start,
                    block.span.end,
                    FlatKind::BlockScalar,
                    FlatField::None,
                    edges,
                    NodeFlags::Plain,
                );
                self.block_scalars.push(BlockScalarInfo {
                    node_idx: idx,
                    style,
                    chomp: map_chomp(block.chomping),
                    content_indent: block.content_indent,
                    content_start: block.content_start,
                    content_end: block.content_end,
                });
            }
            Content::Alias(alias) => {
                let alias_idx = self.push_node(
                    alias.span.start,
                    alias.span.end,
                    FlatKind::Alias,
                    FlatField::None,
                    edges,
                    NodeFlags::Plain,
                );
                let name_start = alias.span.start.saturating_add(1_u32).min(alias.span.end);
                let name_idx = self.push_node(
                    name_start,
                    alias.span.end,
                    FlatKind::AliasName,
                    FlatField::None,
                    SiblingEdges::Neither,
                    NodeFlags::Plain,
                );
                if let Some(slot) = self.nodes.get_mut(schemas::u32_to_usize(alias_idx)) {
                    slot.subtree_end = name_idx.saturating_add(1_u32);
                }
            }
            Content::Mapping(_)
            | Content::Sequence(_)
            | Content::FlowMapping(_)
            | Content::FlowSequence(_) => {}
        }
    }
}
