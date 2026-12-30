//! Canonical structural expression and pattern key (`SyntaxProperty::ExpressionKey`) for Haskell.

use super::super::constants::NODE_KEY_PREFIX;
use super::super::schemas;
use super::super::types::{HsNode, KeyBuffer, NodeSlot, SourceText};
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_parser::FlatNode;
use ryo_parser_haskell::{HaskellField, HaskellNodeKind};

/// Maximum retained capacity for the per-file `ExpressionKey` scratch buffer.
pub(in super::super) const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

/// One pending work item for single-loop iterative canonical Haskell key serialization.
enum CanonicalStep {
    /// Serialize an AST node (unwrapping redundant `parens` wrappers iteratively).
    Node(HsNode),
    /// Advance through direct AST children in `idx..end`, closing with `)` when exhausted.
    ScanChildren {
        /// Next direct child preorder index.
        idx: HsNode,
        /// Exclusive subtree end index of the parent node.
        end: HsNode,
    },
}

/// Iterative serializer writing a canonical structural key for a flat Haskell AST subtree.
struct CanonicalWriter<'ast, 'out> {
    /// Validated flat preorder nodes.
    nodes: &'ast [FlatNode<HaskellNodeKind, HaskellField>],
    /// Source text for leaf node slices.
    source: SourceText<'ast>,
    /// Destination key buffer.
    out: &'out mut KeyBuffer,
    /// Explicit serialization worklist.
    stack: Vec<CanonicalStep>,
}

impl CanonicalWriter<'_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
        }
    }

    /// Drain `self.stack` into `self.out`, ignoring comments, spacing, and outer `parens`.
    fn write_all(&mut self) {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::ScanChildren { idx, end } => {
                    if idx.0 >= end.0 {
                        self.out.0.push(')');
                        continue;
                    }
                    let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx.0)) else {
                        self.out.0.push(')');
                        continue;
                    };
                    let field_name = schemas::field_kebab_name(cflat.field());
                    self.out.0.push(',');
                    if !field_name.0.is_empty() {
                        self.out.0.push_str(field_name.0);
                        self.out.0.push('=');
                    }
                    self.stack.push(CanonicalStep::ScanChildren {
                        idx: HsNode(u32::from(cflat.subtree_end())),
                        end,
                    });
                    self.stack.push(CanonicalStep::Node(idx));
                }
                CanonicalStep::Node(node) => {
                    let flat = schemas::require_node(self.nodes, node);
                    if flat.kind() == HaskellNodeKind::Parens {
                        let inner = match schemas::child_by_field(
                            self.nodes,
                            node,
                            HaskellField::Expression,
                        ) {
                            NodeSlot::Present(child) => NodeSlot::Present(child),
                            NodeSlot::Absent => {
                                schemas::child_by_field(self.nodes, node, HaskellField::Pattern)
                            }
                        };
                        if let NodeSlot::Present(inner_node) = inner {
                            self.stack.push(CanonicalStep::Node(inner_node));
                            continue;
                        }
                    }
                    let kind_name = schemas::node_kebab_name(flat.kind());
                    if schemas::flat_is_leaf(flat.kind()) == Flag::Raised {
                        let text = schemas::flat_text(flat, self.source);
                        self.append_fmt(format_args!(
                            "L({}:{}:{})",
                            kind_name.0,
                            text.0.len(),
                            text.0
                        ));
                        continue;
                    }
                    self.out.0.push_str(NODE_KEY_PREFIX);
                    self.out.0.push_str(kind_name.0);
                    self.stack.push(CanonicalStep::ScanChildren {
                        idx: HsNode(node.0.saturating_add(1_u32)),
                        end: HsNode(u32::from(flat.subtree_end())),
                    });
                }
            }
        }
    }
}

/// Write `SyntaxProperty::ExpressionKey` directly into reusable `buf` without extra heap copies.
pub(in super::super) fn write_expression_key(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
    buf: &mut KeyBuffer,
) {
    buf.0.clear();
    let mut writer = CanonicalWriter {
        nodes,
        source,
        out: buf,
        stack: Vec::with_capacity(32_usize),
    };
    writer.stack.push(CanonicalStep::Node(node));
    writer.write_all();
}

/// Return a reusable expression-key buffer to `slot` with a bounded capacity cap.
#[inline]
pub(in super::super) fn restore_key_buffer(mut buf: KeyBuffer, slot: &mut KeyBuffer) {
    if buf.0.capacity() > EXPR_KEY_SCRATCH_CAP {
        buf.0.clear();
        buf.0.shrink_to(EXPR_KEY_SCRATCH_CAP);
    }
    if buf.0.capacity() >= slot.0.capacity() {
        slot.0 = buf.0;
    }
}

/// Compute `SyntaxProperty::ExpressionKey` for any flat Haskell AST node.
pub(super) fn expression_key(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
) -> SyntaxValue {
    let mut out = KeyBuffer(String::with_capacity(64_usize));
    write_expression_key(nodes, node, source, &mut out);
    SyntaxValue::Text(out.0.into())
}
