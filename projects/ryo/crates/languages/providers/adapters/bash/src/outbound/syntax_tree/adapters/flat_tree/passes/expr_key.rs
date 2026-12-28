//! Canonical structural expression and command key (`SyntaxProperty::ExpressionKey`) for flat Bash ASTs.

use super::super::schemas;
use super::super::types::{BashNode, FactMiss, FlatBashNode, FlatToken, OptionalIdx, SourceText};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use core::cell::RefCell;
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, TokenSignificance};

/// Maximum retained byte capacity for the per-file `ExpressionKey` scratch buffer.
const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

/// One pending work item for iterative canonical Bash key serialization.
enum CanonicalStep {
    /// Serialize a flat AST node.
    Node(BashNode),
    /// Emit a named field prefix before the next AST child.
    AstChildPrefix {
        /// Incoming grammar field role.
        field: Field,
    },
    /// Emit a non-trivia leaf token slice.
    Token {
        /// Inclusive start byte offset.
        start: u32,
        /// Exclusive end byte offset.
        end: u32,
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
    out: &'out mut String,
    /// Explicit worklist stack.
    stack: Vec<CanonicalStep>,
}

impl<'ast, 'out> CanonicalWriter<'ast, 'out> {
    /// Construct a pre-sized writer ready to serialize one Bash AST node into `out`.
    fn new(
        nodes: &'ast [FlatBashNode],
        tokens: &'ast [FlatToken],
        source: SourceText<'ast>,
        out: &'out mut String,
    ) -> Self {
        Self {
            nodes,
            tokens,
            source,
            out,
            stack: Vec::with_capacity(32_usize),
        }
    }

    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.write_fmt(args) {
            debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
        }
    }

    /// Push all significant tokens inside `[gap_start, gap_end)` onto `self.stack`.
    fn push_gap_tokens(&mut self, tok_idx: &mut usize, gap_start: u32, gap_end: u32) {
        while let Some(&tok) = self.tokens.get(*tok_idx) {
            if tok.start >= gap_end {
                break;
            }
            *tok_idx = tok_idx.saturating_add(1_usize);
            if tok.start < gap_start || tok.end > gap_end {
                continue;
            }
            if tok.significance == TokenSignificance::Significant {
                self.stack.push(CanonicalStep::Token {
                    start: tok.start,
                    end: tok.end,
                });
            }
        }
    }

    /// Push serialization steps for every direct token and child of `node` in reverse order.
    fn push_node_children(&mut self, node: BashNode, flat: FlatBashNode) {
        self.stack.push(CanonicalStep::CloseParen);
        let base = self.stack.len();
        let mut tok_idx = self.tokens.partition_point(|tok| tok.start < flat.start);
        let mut prev_end = flat.start;
        let Some(mut child_idx) = node.0.checked_add(1_u32) else {
            return;
        };
        while child_idx < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(child_idx));
            if cflat.start > prev_end {
                self.push_gap_tokens(&mut tok_idx, prev_end, cflat.start);
            }
            while let Some(&tok) = self.tokens.get(tok_idx) {
                if tok.start >= cflat.end {
                    break;
                }
                tok_idx = tok_idx.saturating_add(1_usize);
            }
            self.stack
                .push(CanonicalStep::AstChildPrefix { field: cflat.field });
            self.stack.push(CanonicalStep::Node(BashNode(child_idx)));
            prev_end = prev_end.max(cflat.end);
            child_idx = cflat.subtree_end;
        }
        if flat.end > prev_end {
            self.push_gap_tokens(&mut tok_idx, prev_end, flat.end);
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Write a canonical structural representation of `root`, ignoring comments and whitespace.
    fn write_canonical(&mut self, root: BashNode) {
        self.stack.push(CanonicalStep::Node(root));
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::CloseParen => self.out.push(')'),
                CanonicalStep::AstChildPrefix { field } => {
                    self.out.push(',');
                    if field != Field::None {
                        let name: &'static str = field.into();
                        self.out.push_str(name);
                        self.out.push('=');
                    }
                }
                CanonicalStep::Token { start, end } => {
                    let text = schemas::span_text(start, end, self.source);
                    self.append_fmt(format_args!(",T({}:{text})", text.len()));
                }
                CanonicalStep::Node(node) => {
                    let flat = schemas::require_node(self.nodes, node);
                    if flat.kind == Node::ParenthesizedExpression
                        && let OptionalIdx::At(inner) = schemas::single_child(self.nodes, node)
                    {
                        self.stack.push(CanonicalStep::Node(BashNode(inner)));
                        continue;
                    }
                    let has_children = node
                        .0
                        .checked_add(1_u32)
                        .is_some_and(|first| first < flat.subtree_end);
                    let kind_name: &'static str = flat.kind.into();
                    if schemas::is_leaf(flat.kind) == Flag::Raised || !has_children {
                        let text = schemas::flat_text(flat, self.source);
                        self.append_fmt(format_args!("L({kind_name}:{}:{text})", text.len()));
                        continue;
                    }
                    self.out.push_str("N(");
                    self.out.push_str(kind_name);
                    self.push_node_children(node, flat);
                }
            }
        }
    }
}

/// Zero-alloc `with_fact_bytes` path for `SyntaxProperty::ExpressionKey` using a reusable scratch buffer.
pub(in super::super) fn with_expression_key_bytes<R>(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    node: BashNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    if schemas::u32_to_usize(node.0) >= nodes.len() {
        return FactBytesMatch::Absent;
    }
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let mut writer = CanonicalWriter::new(nodes, tokens, source, &mut buf);
    writer.write_canonical(node);
    let outcome = FactBytesMatch::Found(inspect(buf.as_bytes()));
    if buf.capacity() > EXPR_KEY_SCRATCH_CAP {
        buf.clear();
        buf.shrink_to(EXPR_KEY_SCRATCH_CAP);
    }
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.capacity() {
        *slot = buf;
    }
    outcome
}

/// Compute `SyntaxProperty::ExpressionKey` for any flat Bash AST node.
pub(super) fn expression_key(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    node: BashNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    if schemas::u32_to_usize(node.0) >= nodes.len() {
        return Err(FactMiss::Inapplicable);
    }
    let mut out = String::with_capacity(64_usize);
    let mut writer = CanonicalWriter::new(nodes, tokens, source, &mut out);
    writer.write_canonical(node);
    Ok(SyntaxValue::Text(out.into()))
}
