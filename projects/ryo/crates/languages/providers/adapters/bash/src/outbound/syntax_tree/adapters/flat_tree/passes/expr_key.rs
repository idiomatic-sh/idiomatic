//! Canonical structural expression and command key (`SyntaxProperty::ExpressionKey`) for flat Bash ASTs.

use super::super::constants::EXPR_KEY_NODE_OPEN;
use super::super::schemas;
use super::super::types::{
    BashBytePos, BashNode, FactMiss, FlatBashNode, FlatToken, NodeIdx, OptionalIdx, OwnedText,
    SourceText, TokenIdx,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;

/// Shared traversal context for one compound node's child/gap emission.
#[derive(Clone, Copy)]
struct CompoundCursor {
    /// Owning compound node's exclusive byte end.
    node_end: BashBytePos,
    /// Owning compound node's exclusive preorder subtree end.
    subtree_end: NodeIdx,
    /// Next direct child preorder index.
    child_idx: NodeIdx,
    /// Monotonic token cursor.
    tok_idx: TokenIdx,
}

/// One pending work item for single-loop iterative canonical Bash key serialization.
enum CanonicalStep {
    /// Serialize a flat AST node.
    Node(BashNode),
    /// Emit direct tokens and direct AST children in source order.
    Children {
        /// Owning compound cursor.
        cur: CompoundCursor,
        /// Byte offset of previously emitted region.
        prev_end: BashBytePos,
    },
    /// Emit direct significant tokens in `[gap_start, gap_end)`.
    Gap {
        /// Owning compound cursor.
        cur: CompoundCursor,
        /// Inclusive gap start.
        gap_start: BashBytePos,
        /// Exclusive gap end.
        gap_end: BashBytePos,
        /// Whether this is the trailing gap of the compound node.
        is_trailing: Flag,
    },
    /// Skip direct tokens covered by child up to `limit`.
    SkipTokens {
        /// Owning compound cursor.
        cur: CompoundCursor,
        /// Exclusive byte offset to skip past.
        limit: BashBytePos,
    },
    /// Emit the closing `)` of a compound `N(...)` node.
    CloseParen,
}

/// Stateful iterative writer building a canonical structural `ExpressionKey` for Bash.
struct CanonicalWriter<'ast, 'out> {
    /// Flat preorder Bash AST nodes.
    nodes: &'ast [FlatBashNode],
    /// Sorted flat lexical tokens.
    tokens: &'ast [FlatToken],
    /// Source text for leaf/token spelling slices.
    source: SourceText<'ast>,
    /// Output canonical key buffer.
    out: &'out mut OwnedText,
    /// Explicit worklist stack.
    stack: Vec<CanonicalStep>,
}

impl CanonicalWriter<'_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
        }
    }

    /// Process one `CanonicalStep::Node`.
    fn step_node(&mut self, node: BashNode) {
        let flat = schemas::require_node(self.nodes, node);
        if flat.kind == Node::ParenthesizedExpression
            && let OptionalIdx::At(inner) = schemas::single_child(self.nodes, node)
        {
            self.stack.push(CanonicalStep::Node(BashNode(inner.0)));
            return;
        }
        let has_children = node
            .0
            .checked_add(1_u32)
            .is_some_and(|first| first < flat.subtree_end.0);
        let kind_name: &'static str = flat.kind.into();
        if schemas::is_leaf(flat.kind) == Flag::Raised || !has_children {
            let text = schemas::flat_text(flat, self.source);
            self.append_fmt(format_args!("L({kind_name}:{}:{})", text.0.len(), text.0));
            return;
        }
        self.out.0.push_str(EXPR_KEY_NODE_OPEN);
        self.out.0.push_str(kind_name);
        self.stack.push(CanonicalStep::CloseParen);
        let tok_idx = TokenIdx(self.tokens.partition_point(|tok| tok.start < flat.start));
        if let Some(first_child) = node.0.checked_add(1_u32) {
            self.stack.push(CanonicalStep::Children {
                cur: CompoundCursor {
                    node_end: flat.end,
                    subtree_end: flat.subtree_end,
                    child_idx: NodeIdx(first_child),
                    tok_idx,
                },
                prev_end: flat.start,
            });
        }
    }

    /// Process one `CanonicalStep::Children`.
    fn step_children(&mut self, cur: CompoundCursor, prev_end: BashBytePos) {
        if cur.child_idx >= cur.subtree_end {
            if cur.node_end > prev_end {
                self.stack.push(CanonicalStep::Gap {
                    cur,
                    gap_start: prev_end,
                    gap_end: cur.node_end,
                    is_trailing: Flag::Raised,
                });
            }
            return;
        }
        let cflat = schemas::require_node(self.nodes, BashNode(cur.child_idx.0));
        if cflat.start > prev_end {
            self.stack.push(CanonicalStep::Gap {
                cur,
                gap_start: prev_end,
                gap_end: cflat.start,
                is_trailing: Flag::Lowered,
            });
            return;
        }
        self.out.0.push(',');
        if cflat.field != Field::None {
            let name: &'static str = cflat.field.into();
            self.out.0.push_str(name);
            self.out.0.push('=');
        }
        let mut next_cur = cur;
        next_cur.child_idx = cflat.subtree_end;
        self.stack.push(CanonicalStep::SkipTokens {
            cur: next_cur,
            limit: prev_end.max(cflat.end),
        });
        self.stack
            .push(CanonicalStep::Node(BashNode(cur.child_idx.0)));
    }

    /// Write a canonical structural representation of `root` in a single flat worklist loop.
    fn write_canonical(&mut self, root: BashNode) {
        self.stack.push(CanonicalStep::Node(root));
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::CloseParen => self.out.0.push(')'),
                CanonicalStep::Node(node) => self.step_node(node),
                CanonicalStep::Children { cur, prev_end } => self.step_children(cur, prev_end),
                CanonicalStep::Gap {
                    mut cur,
                    gap_start,
                    gap_end,
                    is_trailing,
                } => {
                    if let Some(&tok) = self.tokens.get(cur.tok_idx.0)
                        && tok.start < gap_end
                    {
                        cur.tok_idx.0 = cur.tok_idx.0.saturating_add(1_usize);
                        if tok.start >= gap_start
                            && tok.end <= gap_end
                            && tok.significance == TokenSignificance::Significant
                        {
                            let text = schemas::span_text(tok.start, tok.end, self.source);
                            self.append_fmt(format_args!(",T({}:{})", text.0.len(), text.0));
                        }
                        self.stack.push(CanonicalStep::Gap {
                            cur,
                            gap_start,
                            gap_end,
                            is_trailing,
                        });
                    } else if is_trailing == Flag::Lowered {
                        self.stack.push(CanonicalStep::Children {
                            cur,
                            prev_end: gap_end,
                        });
                    } else {
                        // Trailing gap finished.
                    }
                }
                CanonicalStep::SkipTokens { mut cur, limit } => {
                    if let Some(&tok) = self.tokens.get(cur.tok_idx.0)
                        && tok.start < limit
                    {
                        cur.tok_idx.0 = cur.tok_idx.0.saturating_add(1_usize);
                        self.stack.push(CanonicalStep::SkipTokens { cur, limit });
                    } else {
                        self.stack.push(CanonicalStep::Children {
                            cur,
                            prev_end: limit,
                        });
                    }
                }
            }
        }
    }
}

/// Write canonical `ExpressionKey` into reusable `out` without heap churn; returns `Flag::Raised` if valid.
pub(in super::super) fn write_expression_key(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    node: BashNode,
    source: SourceText<'_>,
    out: &mut OwnedText,
) -> Flag {
    if schemas::u32_to_usize(node.0) >= nodes.len() {
        return Flag::Lowered;
    }
    out.0.clear();
    let mut writer = CanonicalWriter {
        nodes,
        tokens,
        source,
        out,
        stack: Vec::with_capacity(32_usize),
    };
    writer.write_canonical(node);
    Flag::Raised
}

/// Compute `SyntaxProperty::ExpressionKey` for any flat Bash AST node.
pub(super) fn expression_key(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    node: BashNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut out = OwnedText(String::with_capacity(64_usize));
    if write_expression_key(nodes, tokens, node, source, &mut out) == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Text(out.0.into()))
}
