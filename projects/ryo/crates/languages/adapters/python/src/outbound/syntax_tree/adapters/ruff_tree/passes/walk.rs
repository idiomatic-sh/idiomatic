//! Explicit iterative preorder traversal over live `ruff_python_ast` nodes.

use super::super::schemas;
use super::super::types::{
    AnnotationLookup, AnnotationOrigin, AnnotationSource, KnownEmit, ParentNode, PyInterestTable,
    PyNode, SpanKey, StringAnnotations, StringContext,
};
use super::children;
use super::children_expr::ChildEmit;
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{AnyNodeRef, Expr, Identifier};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, OperatorTag, WalkDecision,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Initial explicit traversal stack capacity for iterative preorder walking.
const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Explicit enter/leave frame for iterative preorder traversal with zero AST-depth recursion.
enum WalkFrame<'ast> {
    /// Terminal leaf node interested in `visit_leaf`.
    VisitLeaf {
        /// Borrowed AST node handle.
        node: PyNode<'ast>,
        /// Precomputed structural facts for `visit_leaf`.
        facts: NodeFacts,
    },
    /// Non-leaf node interested in `enter` / `leave`.
    EnterBranch {
        /// Borrowed AST node handle.
        node: PyNode<'ast>,
        /// Precomputed structural facts for `enter`.
        facts: NodeFacts,
    },
    /// Non-leaf ancestor node interested in `enter_ancestor` / `leave`.
    EnterAncestor {
        /// Borrowed AST node handle.
        node: PyNode<'ast>,
        /// Precomputed vocabulary kind bits.
        kind: KindBits,
    },
    /// Non-leaf node skipped by visitor callbacks whose descendants must still be visited.
    Descend(PyNode<'ast>),
    /// Post-order notification closing an entered non-leaf node.
    Leave(PyNode<'ast>),
    /// Post-order notification closing a `DescendStructuralOnly` non-leaf node.
    LeaveStructural(PyNode<'ast>),
}

/// Bundled child descriptor with compile-time known vocabulary `KindBits` and `TextRange`.
#[derive(Clone, Copy)]
struct KnownChild<'ast> {
    /// Direct enclosing AST parent.
    parent_ast: AnyNodeRef<'ast>,
    /// Inherited string interpolation context.
    child_strings: StringContext,
    /// Owning main module or parsed PEP 484 stringized annotation.
    origin: AnnotationOrigin,
    /// Child AST reference.
    ast: AnyNodeRef<'ast>,
    /// Incoming ASDL field role under `parent_ast`.
    field: Field,
    /// Pre-mapped vocabulary kind code.
    kind: KindBits,
    /// Raw byte span within `origin`.
    range: TextRange,
}

/// Closed error propagation state for inline leading-leaf dispatch inside `StackSink`.
enum WalkStatus {
    /// Traversal is healthy and may continue dispatching visitors.
    Ok,
    /// A visitor callback returned `Err`; abort traversal and propagate this error.
    Err(WalkError),
}

/// Interest-filtering child sink pushing frames directly onto the explicit traversal stack.
struct StackSink<'a, 'ast, V> {
    /// Table of parsed PEP 484 stringized annotations for this file.
    annotations: &'ast StringAnnotations,
    /// Dense per-kind interest table for this walk.
    table: &'a PyInterestTable,
    /// Explicit iterative traversal frame stack.
    stack: &'a mut Vec<WalkFrame<'ast>>,
    /// Engine-owned preorder visitor invoked inline for leading leaf children.
    visitor: &'a mut V,
    /// Stack height at the start of the active `push_node_children` expansion.
    children_base: usize,
    /// Sticky visitor error captured during inline leading-leaf dispatch.
    status: WalkStatus,
}

impl<'ast, V> StackSink<'_, 'ast, V>
where
    V: PreorderVisitorServicePort<PyNode<'ast>>,
{
    /// Resolve main-file byte span for a child within `origin`.
    #[inline]
    fn child_span(&self, origin: AnnotationOrigin, range: TextRange) -> ByteSpan {
        if let AnnotationOrigin::SubAst(idx) = origin
            && let Some(entry) = self.annotations.entries.get(idx.0)
            && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
        {
            return *outer_span;
        }
        ByteSpan {
            start: Offset::from(range.start().to_u32()),
            end: Offset::from(range.end().to_u32()),
        }
    }

    /// Dispatch a leaf inline when no preceding sibling pushed a frame, else queue on the stack.
    #[inline]
    fn dispatch_leaf(&mut self, node: PyNode<'ast>, facts: NodeFacts) {
        if matches!(self.status, WalkStatus::Err(_)) {
            return;
        }
        if self.stack.len() == self.children_base {
            if let Err(err) = self.visitor.visit_leaf(node, facts) {
                self.status = WalkStatus::Err(err);
            }
        } else {
            self.stack.push(WalkFrame::VisitLeaf { node, facts });
        }
    }

    /// Push or inline-dispatch a known terminal leaf node if the visitor is interested in visiting it.
    #[inline]
    fn push_known_leaf(&mut self, child: KnownChild<'ast>) {
        if matches!(self.status, WalkStatus::Err(_))
            || self.table.get(child.kind) != NodeInterest::Visit
        {
            return;
        }
        let field_code = FieldCode::from(child.field);
        let node = PyNode {
            ast: child.ast,
            parent: ParentNode::Node(child.parent_ast),
            kind: child.kind,
            field: child.field,
            field_code,
            strings: child.child_strings,
            origin: child.origin,
        };
        let facts = NodeFacts {
            kind: child.kind,
            field: field_code,
            tag: OperatorTag::Absent,
            span: self.child_span(child.origin, child.range),
        };
        self.dispatch_leaf(node, facts);
    }

    /// Push a known non-leaf node honoring dense per-kind `NodeInterest`.
    #[inline]
    fn push_known_branch(&mut self, child: KnownChild<'ast>) {
        if matches!(self.status, WalkStatus::Err(_)) {
            return;
        }
        let interest = self.table.get(child.kind);
        if interest == NodeInterest::SkipSubtree {
            return;
        }
        let field_code = FieldCode::from(child.field);
        let node = PyNode {
            ast: child.ast,
            parent: ParentNode::Node(child.parent_ast),
            kind: child.kind,
            field: child.field,
            field_code,
            strings: child.child_strings,
            origin: child.origin,
        };
        match interest {
            NodeInterest::DescendOnly => self.stack.push(WalkFrame::Descend(node)),
            NodeInterest::AncestorsOnly => self.stack.push(WalkFrame::EnterAncestor {
                node,
                kind: child.kind,
            }),
            NodeInterest::Visit => {
                let facts = NodeFacts {
                    kind: child.kind,
                    field: field_code,
                    tag: OperatorTag::Absent,
                    span: self.child_span(child.origin, child.range),
                };
                self.stack.push(WalkFrame::EnterBranch { node, facts });
            }
            NodeInterest::SkipSubtree => {}
        }
    }

    /// Push a known `ExprCall` branch without computing `node.range()` unless visited.
    #[inline]
    fn push_call_branch(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        node: &'ast ruff_python_ast::ExprCall,
        field: Field,
    ) {
        let kind = const { syntax_types::kind_bits(Kind::Node(Node::Call)) };
        let interest = self.table.get(kind);
        if interest == NodeInterest::SkipSubtree {
            return;
        }
        let field_code = FieldCode::from(field);
        let py_node = PyNode {
            ast: AnyNodeRef::ExprCall(node),
            parent: ParentNode::Node(parent_ast),
            kind,
            field,
            field_code,
            strings: child_strings,
            origin,
        };
        match interest {
            NodeInterest::DescendOnly => self.stack.push(WalkFrame::Descend(py_node)),
            NodeInterest::AncestorsOnly => self.stack.push(WalkFrame::EnterAncestor {
                node: py_node,
                kind,
            }),
            NodeInterest::Visit => {
                let facts = NodeFacts {
                    kind,
                    field: field_code,
                    tag: OperatorTag::Absent,
                    span: self.child_span(origin, node.range()),
                };
                self.stack.push(WalkFrame::EnterBranch {
                    node: py_node,
                    facts,
                });
            }
            NodeInterest::SkipSubtree => {}
        }
    }

    /// Push direct AST children and any parsed PEP 484 annotation child in reverse LIFO order.
    #[inline]
    fn push_node_children(&mut self, parent: PyNode<'ast>) -> Result<(), WalkError> {
        let base = self.stack.len();
        self.children_base = base;
        children::emit_children(parent, self);
        if let WalkStatus::Err(err) = core::mem::replace(&mut self.status, WalkStatus::Ok) {
            return Err(err);
        }
        if let AnyNodeRef::ExprStringLiteral(lit) = parent.ast
            && let AnnotationLookup::Found(idx) = super::annotations::lookup(
                self.annotations,
                parent.origin,
                SpanKey::from(lit.range()),
            )
            && let Some(entry) = self.annotations.entries.get(idx.0)
        {
            self.emit_expr(
                parent.ast,
                parent.strings,
                AnnotationOrigin::SubAst(idx),
                entry.parsed.expr(),
                Field::Value,
            );
            if let WalkStatus::Err(err) = core::mem::replace(&mut self.status, WalkStatus::Ok) {
                return Err(err);
            }
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
        Ok(())
    }
}

/// Closed classification of fast-path terminal leaf expressions (zero bare `Option`).
enum FastLeafExpr<'ast> {
    /// Expression is not one of the fast-path leaf variants.
    None,
    /// Expression is a terminal leaf with pre-known AST ref, vocabulary kind, and span.
    Known(AnyNodeRef<'ast>, KindBits, TextRange),
}

/// Classify high-frequency terminal leaf expressions without general schema dispatch.
#[inline]
fn classify_leaf_expr(expr: &Expr) -> FastLeafExpr<'_> {
    if let Expr::Name(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprName(node),
            const { syntax_types::kind_bits(Kind::Node(Node::Name)) },
            node.range,
        )
    } else if let Expr::NumberLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprNumberLiteral(node),
            const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            node.range,
        )
    } else if let Expr::BooleanLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprBooleanLiteral(node),
            const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            node.range,
        )
    } else if let Expr::NoneLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprNoneLiteral(node),
            const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            node.range,
        )
    } else if let Expr::EllipsisLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprEllipsisLiteral(node),
            const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            node.range,
        )
    } else {
        FastLeafExpr::None
    }
}

impl<'ast, V> ChildEmit<'ast> for StackSink<'_, 'ast, V>
where
    V: PreorderVisitorServicePort<PyNode<'ast>>,
{
    #[inline]
    fn emit_known(&mut self, child: KnownEmit<'ast>) {
        if matches!(self.status, WalkStatus::Err(_)) {
            return;
        }
        let interest = self.table.get(child.kind);
        if interest == NodeInterest::SkipSubtree {
            return;
        }
        if child.leaf == Flag::Raised && interest != NodeInterest::Visit {
            return;
        }
        let field_code = FieldCode::from(child.field);
        let node = PyNode {
            ast: child.ast,
            parent: ParentNode::Node(child.parent_ast),
            kind: child.kind,
            field: child.field,
            field_code,
            strings: child.child_strings,
            origin: child.origin,
        };
        match interest {
            NodeInterest::DescendOnly => self.stack.push(WalkFrame::Descend(node)),
            NodeInterest::AncestorsOnly => self.stack.push(WalkFrame::EnterAncestor {
                node,
                kind: child.kind,
            }),
            NodeInterest::Visit if child.leaf == Flag::Raised => {
                let facts = NodeFacts {
                    kind: child.kind,
                    field: field_code,
                    tag: OperatorTag::Absent,
                    span: self.child_span(child.origin, child.ast.range()),
                };
                self.dispatch_leaf(node, facts);
            }
            NodeInterest::Visit => {
                let facts = NodeFacts {
                    kind: child.kind,
                    field: field_code,
                    tag: OperatorTag::Absent,
                    span: self.child_span(child.origin, child.ast.range()),
                };
                self.stack.push(WalkFrame::EnterBranch { node, facts });
            }
            NodeInterest::SkipSubtree => {}
        }
    }

    #[inline]
    fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    ) {
        self.push_known_leaf(KnownChild {
            parent_ast,
            child_strings,
            origin,
            ast: AnyNodeRef::Identifier(ident),
            field,
            kind: const { syntax_types::kind_bits(Kind::Extra(Extra::Identifier)) },
            range: ident.range,
        });
    }

    #[inline]
    fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    ) {
        if matches!(self.status, WalkStatus::Err(_)) {
            return;
        }
        if let FastLeafExpr::Known(ast, kind, range) = classify_leaf_expr(expr) {
            self.push_known_leaf(KnownChild {
                parent_ast,
                child_strings,
                origin,
                ast,
                field,
                kind,
                range,
            });
            return;
        }
        if let Expr::Call(node) = expr {
            self.push_call_branch(parent_ast, child_strings, origin, node, field);
            return;
        }
        let (ast, kind, range) = if let Expr::Attribute(node) = expr {
            (
                AnyNodeRef::ExprAttribute(node),
                const { syntax_types::kind_bits(Kind::Node(Node::Attribute)) },
                node.range,
            )
        } else if let Expr::Subscript(node) = expr {
            (
                AnyNodeRef::ExprSubscript(node),
                const { syntax_types::kind_bits(Kind::Node(Node::Subscript)) },
                node.range,
            )
        } else if let Expr::StringLiteral(node) = expr {
            (
                AnyNodeRef::ExprStringLiteral(node),
                const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
                node.range,
            )
        } else if let Expr::Tuple(node) = expr {
            (
                AnyNodeRef::ExprTuple(node),
                const { syntax_types::kind_bits(Kind::Node(Node::Tuple)) },
                node.range,
            )
        } else if let Expr::List(node) = expr {
            (
                AnyNodeRef::ExprList(node),
                const { syntax_types::kind_bits(Kind::Node(Node::List)) },
                node.range,
            )
        } else if let Expr::Dict(node) = expr {
            (
                AnyNodeRef::ExprDict(node),
                const { syntax_types::kind_bits(Kind::Node(Node::Dict)) },
                node.range,
            )
        } else {
            self.emit(
                parent_ast,
                child_strings,
                origin,
                AnyNodeRef::from(expr),
                field,
            );
            return;
        };
        self.push_known_branch(KnownChild {
            parent_ast,
            child_strings,
            origin,
            ast,
            field,
            kind,
            range,
        });
    }

    #[inline]
    fn emit(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
    ) {
        if matches!(self.status, WalkStatus::Err(_)) {
            return;
        }
        let kind = schemas::node_kind_bits(ast, child_strings);
        let interest = self.table.get(kind);
        if interest == NodeInterest::SkipSubtree {
            return;
        }
        let leaf = schemas::is_leaf(ast);
        if leaf == Flag::Raised && interest != NodeInterest::Visit {
            return;
        }
        let field_code = FieldCode::from(field);
        let node = PyNode {
            ast,
            parent: ParentNode::Node(parent_ast),
            kind,
            field,
            field_code,
            strings: child_strings,
            origin,
        };
        match interest {
            NodeInterest::DescendOnly => self.stack.push(WalkFrame::Descend(node)),
            NodeInterest::AncestorsOnly => self.stack.push(WalkFrame::EnterAncestor { node, kind }),
            NodeInterest::Visit if leaf == Flag::Raised => {
                let facts = NodeFacts {
                    kind,
                    field: field_code,
                    tag: schemas::operator_tag(ast),
                    span: self.child_span(origin, ast.range()),
                };
                self.dispatch_leaf(node, facts);
            }
            NodeInterest::Visit => {
                let facts = NodeFacts {
                    kind,
                    field: field_code,
                    tag: schemas::operator_tag(ast),
                    span: self.child_span(origin, ast.range()),
                };
                self.stack.push(WalkFrame::EnterBranch { node, facts });
            }
            NodeInterest::SkipSubtree => {}
        }
    }
}

/// Explicit iterative preorder traversal over a live `ruff_python_ast` module.
pub(in super::super) fn walk_preorder<'ast, V>(
    root: PyNode<'ast>,
    source_len: Offset,
    annotations: &'ast StringAnnotations,
    active_table: &PyInterestTable,
    structural_table: &PyInterestTable,
    visitor: &mut V,
) -> Result<(), WalkError>
where
    V: PreorderVisitorServicePort<PyNode<'ast>>,
{
    let rk = root.kind;
    let rint = active_table.get(rk);
    if rint == NodeInterest::SkipSubtree {
        return Ok(());
    }
    let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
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
    let mut structural_only_depth = 0_usize;
    let mut sink = StackSink {
        annotations,
        table: active_table,
        stack: &mut stack,
        visitor,
        children_base: 0_usize,
        status: WalkStatus::Ok,
    };
    while let Some(frame) = sink.stack.pop() {
        match frame {
            WalkFrame::Leave(node) => sink.visitor.leave(node),
            WalkFrame::LeaveStructural(node) => {
                structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                if structural_only_depth == 0_usize {
                    sink.table = active_table;
                }
                sink.visitor.leave(node);
            }
            WalkFrame::VisitLeaf { node, facts } => sink.visitor.visit_leaf(node, facts)?,
            WalkFrame::Descend(node) => sink.push_node_children(node)?,
            WalkFrame::EnterAncestor { node, kind } => {
                match sink.visitor.enter_ancestor(node, kind)? {
                    WalkDecision::Descend => {
                        sink.stack.push(WalkFrame::Leave(node));
                        sink.push_node_children(node)?;
                    }
                    WalkDecision::DescendStructuralOnly => {
                        structural_only_depth = structural_only_depth.saturating_add(1_usize);
                        sink.table = structural_table;
                        sink.stack.push(WalkFrame::LeaveStructural(node));
                        sink.push_node_children(node)?;
                    }
                    WalkDecision::SkipSubtree => {}
                }
            }
            WalkFrame::EnterBranch { node, facts } => match sink.visitor.enter(node, facts)? {
                WalkDecision::Descend => {
                    sink.stack.push(WalkFrame::Leave(node));
                    sink.push_node_children(node)?;
                }
                WalkDecision::DescendStructuralOnly => {
                    structural_only_depth = structural_only_depth.saturating_add(1_usize);
                    sink.table = structural_table;
                    sink.stack.push(WalkFrame::LeaveStructural(node));
                    sink.push_node_children(node)?;
                }
                WalkDecision::SkipSubtree => {}
            },
        }
    }
    Ok(())
}
