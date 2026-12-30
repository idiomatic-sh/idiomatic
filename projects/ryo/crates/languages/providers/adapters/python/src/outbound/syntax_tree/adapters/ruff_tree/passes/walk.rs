//! Explicit iterative preorder traversal over live `ruff_python_ast` nodes.

use super::super::types::{AnnotationLookup, AnnotationOrigin, PyInterestTable, PyNode, SpanKey};
use super::annotations;
use super::children;
use super::children_expr::{self, ChildSink, WalkFrame};
use super::dismantle::StringAnnotations;
use crate::domain::labels::types::Field;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, OperatorTag, WalkDecision,
};
use ryo_language::{ByteSpan, KindBits, Offset};

/// Initial explicit traversal stack capacity for iterative preorder walking.
const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Nesting depth inside `WalkDecision::DescendStructuralOnly` subtrees.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct StructuralDepth(usize);

/// Next preorder traversal event yielded by [`PreorderTraversal::next_step`].
pub(in super::super) enum WalkStep<'ast> {
    /// Traversal stack is exhausted.
    Done,
    /// Post-order exit notification for a previously entered branch node.
    Leave(PyNode<'ast>),
    /// Terminal leaf node requiring a `visit_leaf` callback.
    VisitLeaf {
        /// Borrowed AST node handle.
        node: PyNode<'ast>,
        /// Precomputed structural facts for `visit_leaf`.
        facts: NodeFacts,
    },
    /// Non-leaf ancestor node requiring an `enter_ancestor` callback.
    EnterAncestor {
        /// Borrowed AST node handle.
        node: PyNode<'ast>,
        /// Precomputed vocabulary kind bits.
        kind: KindBits,
    },
    /// Non-leaf branch node requiring an `enter` callback.
    EnterBranch {
        /// Borrowed AST node handle.
        node: PyNode<'ast>,
        /// Precomputed structural facts for `enter`.
        facts: NodeFacts,
    },
}

/// Visitor-free explicit iterative preorder traversal cursor over a live `ruff_python_ast` module.
pub(in super::super) struct PreorderTraversal<'a, 'ast> {
    /// Per-file parsed PEP 484 stringized annotations.
    annotations: &'ast StringAnnotations,
    /// Active per-kind interest table outside structural-only subtrees.
    active_table: &'a PyInterestTable,
    /// Structural-only per-kind interest table inside `DescendStructuralOnly` subtrees.
    structural_table: &'a PyInterestTable,
    /// Currently selected per-kind interest table.
    table: &'a PyInterestTable,
    /// Explicit iterative traversal frame stack.
    stack: Vec<WalkFrame<'ast>>,
    /// Nesting count of open `DescendStructuralOnly` frames.
    structural_only_depth: StructuralDepth,
}

impl<'a, 'ast> PreorderTraversal<'a, 'ast> {
    /// Initialize an iterative preorder traversal cursor rooted at `root`.
    pub(in super::super) fn new(
        root: PyNode<'ast>,
        source_len: Offset,
        annotations: &'ast StringAnnotations,
        active_table: &'a PyInterestTable,
        structural_table: &'a PyInterestTable,
    ) -> Self {
        let rk = root.kind;
        let rint = children_expr::interest_of(active_table, rk);
        let mut stack = if rint == NodeInterest::SkipSubtree {
            Vec::new()
        } else {
            Vec::with_capacity(WALK_STACK_INIT_CAP)
        };
        match rint {
            NodeInterest::DescendOnly => stack.push(WalkFrame::Descend(root)),
            NodeInterest::AncestorsOnly => {
                stack.push(WalkFrame::EnterAncestor {
                    node: root,
                    kind: rk,
                });
            }
            NodeInterest::Visit => {
                let facts = NodeFacts {
                    kind: rk,
                    field: root.field_code,
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset::from(0_u32),
                        end: source_len,
                    },
                };
                stack.push(WalkFrame::EnterBranch { node: root, facts });
            }
            NodeInterest::SkipSubtree => {}
        }
        Self {
            annotations,
            active_table,
            structural_table,
            table: active_table,
            stack,
            structural_only_depth: StructuralDepth(0_usize),
        }
    }

    /// Push direct AST children and any parsed PEP 484 annotation child in reverse LIFO order.
    #[inline]
    fn push_node_children(&mut self, parent: PyNode<'ast>) {
        let base = self.stack.len();
        let mut sink = ChildSink::WalkStack {
            annotations: self.annotations,
            table: self.table,
            stack: &mut self.stack,
        };
        children::emit_children(parent, &mut sink);
        if let AnyNodeRef::ExprStringLiteral(lit) = parent.ast
            && let AnnotationLookup::Found(idx) =
                annotations::lookup(self.annotations, parent.origin, SpanKey::from(lit.range()))
            && let Some(entry) = self.annotations.entries.get(idx.0)
        {
            sink.emit_expr(
                parent.ast,
                parent.strings,
                AnnotationOrigin::SubAst(idx),
                entry.parsed.expr(),
                Field::Value,
            );
        }
        if let Some(pushed) = self.stack.get_mut(base..)
            && pushed.len() > 1_usize
        {
            pushed.reverse();
        }
    }

    /// Advance the explicit stack until the next visitor callback event or traversal completion.
    #[inline]
    pub(in super::super) fn next_step(&mut self) -> WalkStep<'ast> {
        while let Some(frame) = self.stack.pop() {
            match frame {
                WalkFrame::Leave(node) => return WalkStep::Leave(node),
                WalkFrame::LeaveStructural(node) => {
                    self.structural_only_depth.0 =
                        self.structural_only_depth.0.saturating_sub(1_usize);
                    if self.structural_only_depth.0 == 0_usize {
                        self.table = self.active_table;
                    }
                    return WalkStep::Leave(node);
                }
                WalkFrame::VisitLeaf { node, facts } => {
                    return WalkStep::VisitLeaf { node, facts };
                }
                WalkFrame::Descend(node) => self.push_node_children(node),
                WalkFrame::EnterAncestor { node, kind } => {
                    return WalkStep::EnterAncestor { node, kind };
                }
                WalkFrame::EnterBranch { node, facts } => {
                    return WalkStep::EnterBranch { node, facts };
                }
            }
        }
        WalkStep::Done
    }

    /// Apply the visitor's `WalkDecision` for a branch node just returned by `EnterBranch` or `EnterAncestor`.
    #[inline]
    pub(in super::super) fn descend(&mut self, node: PyNode<'ast>, decision: WalkDecision) {
        match decision {
            WalkDecision::Descend => {
                self.stack.push(WalkFrame::Leave(node));
                self.push_node_children(node);
            }
            WalkDecision::DescendStructuralOnly => {
                self.structural_only_depth.0 = self.structural_only_depth.0.saturating_add(1_usize);
                self.table = self.structural_table;
                self.stack.push(WalkFrame::LeaveStructural(node));
                self.push_node_children(node);
            }
            WalkDecision::SkipSubtree => {}
        }
    }
}
