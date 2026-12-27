//! Canonical structural expression and pattern key (`SyntaxProperty::ExpressionKey`) for Haskell.

use super::super::schemas;
use super::super::types::{HsFlatNode, HsNode, KeyBuffer, NodeSlot, SourceText};
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_parser_haskell::{HaskellField, HaskellNodeKind};

/// One pending work item for iterative canonical Haskell key serialization.
enum CanonicalStep {
    /// Serialize an AST node (unwrapping redundant `parens` wrappers iteratively).
    Node(HsNode),
    /// Emit a comma and optional field-name prefix before an AST child.
    AstChildPrefix {
        /// Optional grammar field name, empty when unnamed.
        field_name: &'static str,
    },
    /// Emit the closing `)` of a compound `N(...)` node.
    CloseParen,
}

/// Iterative serializer writing a canonical structural key for a flat Haskell AST subtree.
struct CanonicalWriter<'ast> {
    /// Validated flat preorder nodes.
    nodes: &'ast [HsFlatNode],
    /// Source text for leaf node slices.
    source: SourceText<'ast>,
    /// Destination key buffer.
    out: KeyBuffer,
    /// Explicit serialization worklist.
    stack: Vec<CanonicalStep>,
}

impl CanonicalWriter<'_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
        }
    }

    /// Push serialization steps for direct AST children of `node` onto `self.stack` in source pop order.
    fn push_ast_child_steps(&mut self, node: HsNode) {
        self.stack.push(CanonicalStep::CloseParen);
        let base = self.stack.len();
        let pflat = schemas::require_node(self.nodes, node);
        let subtree_end = u32::from(pflat.subtree_end());
        let mut idx = node.0.saturating_add(1_u32);
        while idx < subtree_end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            let field_name = schemas::field_kebab_name(cflat.field());
            self.stack
                .push(CanonicalStep::AstChildPrefix { field_name });
            self.stack.push(CanonicalStep::Node(HsNode(idx)));
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Drain `self.stack` into `self.out`, ignoring comments, spacing, and outer `parens`.
    fn write_all(&mut self) {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::CloseParen => self.out.0.push(')'),
                CanonicalStep::AstChildPrefix { field_name } => {
                    self.out.0.push(',');
                    if !field_name.is_empty() {
                        self.out.0.push_str(field_name);
                        self.out.0.push('=');
                    }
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
                        self.append_fmt(format_args!("L({kind_name}:{}:{text})", text.len()));
                        continue;
                    }
                    self.out.0.push_str("N(");
                    self.out.0.push_str(kind_name);
                    self.push_ast_child_steps(node);
                }
            }
        }
    }
}

/// Compute `SyntaxProperty::ExpressionKey` for any flat Haskell AST node.
pub(super) fn expression_key(
    nodes: &[HsFlatNode],
    node: HsNode,
    source: SourceText<'_>,
) -> SyntaxValue {
    let mut writer = CanonicalWriter {
        nodes,
        source,
        out: KeyBuffer(String::with_capacity(64_usize)),
        stack: Vec::with_capacity(32_usize),
    };
    writer.stack.push(CanonicalStep::Node(node));
    writer.write_all();
    SyntaxValue::Text(writer.out.0.into())
}
