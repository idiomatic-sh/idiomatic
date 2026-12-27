//! Explicit iterative preorder traversal over live `ruff_python_ast` nodes.

use super::super::schemas;
use super::super::types::{
    AnnotationLookup, AnnotationOrigin, AnnotationSource, ParentNode, PyInterestTable, PyNode,
    SpanKey, StringAnnotations, StringContext,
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

/// Interest-filtering child sink pushing frames directly onto the explicit traversal stack.
struct StackSink<'a, 'ast> {
    /// Table of parsed PEP 484 stringized annotations for this file.
    annotations: &'ast StringAnnotations,
    /// Dense per-kind interest table for this walk.
    table: &'a PyInterestTable,
    /// Explicit iterative traversal frame stack.
    stack: &'a mut Vec<WalkFrame<'ast>>,
}

impl<'ast> StackSink<'_, 'ast> {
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

    /// Push a known terminal leaf node if the visitor is interested in visiting it.
    #[inline]
    fn push_known_leaf(&mut self, child: KnownChild<'ast>) {
        if self.table.get(child.kind) != NodeInterest::Visit {
            return;
        }
        let field_code = FieldCode::from(child.field);
        let node = PyNode {
            ast: child.ast,
            parent: ParentNode::Node(child.parent_ast),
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
        self.stack.push(WalkFrame::VisitLeaf { node, facts });
    }

    /// Push a known non-leaf node honoring dense per-kind `NodeInterest`.
    #[inline]
    fn push_known_branch(&mut self, child: KnownChild<'ast>) {
        let interest = self.table.get(child.kind);
        if interest == NodeInterest::SkipSubtree {
            return;
        }
        let field_code = FieldCode::from(child.field);
        let node = PyNode {
            ast: child.ast,
            parent: ParentNode::Node(child.parent_ast),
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

    /// Push direct AST children and any parsed PEP 484 annotation child in reverse LIFO order.
    #[inline]
    fn push_node_children(&mut self, parent: PyNode<'ast>) {
        let base = self.stack.len();
        children::emit_children(parent, self);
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
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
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
            syntax_types::kind_bits(Kind::Node(Node::Name)),
            node.range,
        )
    } else if let Expr::NumberLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprNumberLiteral(node),
            syntax_types::kind_bits(Kind::Node(Node::Constant)),
            node.range,
        )
    } else if let Expr::BooleanLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprBooleanLiteral(node),
            syntax_types::kind_bits(Kind::Node(Node::Constant)),
            node.range,
        )
    } else if let Expr::NoneLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprNoneLiteral(node),
            syntax_types::kind_bits(Kind::Node(Node::Constant)),
            node.range,
        )
    } else if let Expr::EllipsisLiteral(node) = expr {
        FastLeafExpr::Known(
            AnyNodeRef::ExprEllipsisLiteral(node),
            syntax_types::kind_bits(Kind::Node(Node::Constant)),
            node.range,
        )
    } else {
        FastLeafExpr::None
    }
}

impl<'ast> ChildEmit<'ast> for StackSink<'_, 'ast> {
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
            kind: syntax_types::kind_bits(Kind::Extra(Extra::Identifier)),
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
        let (ast, kind, range) = if let Expr::Attribute(node) = expr {
            (
                AnyNodeRef::ExprAttribute(node),
                syntax_types::kind_bits(Kind::Node(Node::Attribute)),
                node.range,
            )
        } else if let Expr::Call(node) = expr {
            (
                AnyNodeRef::ExprCall(node),
                syntax_types::kind_bits(Kind::Node(Node::Call)),
                node.range(),
            )
        } else if let Expr::Subscript(node) = expr {
            (
                AnyNodeRef::ExprSubscript(node),
                syntax_types::kind_bits(Kind::Node(Node::Subscript)),
                node.range,
            )
        } else if let Expr::StringLiteral(node) = expr {
            (
                AnyNodeRef::ExprStringLiteral(node),
                syntax_types::kind_bits(Kind::Node(Node::Constant)),
                node.range,
            )
        } else if let Expr::Tuple(node) = expr {
            (
                AnyNodeRef::ExprTuple(node),
                syntax_types::kind_bits(Kind::Node(Node::Tuple)),
                node.range,
            )
        } else if let Expr::List(node) = expr {
            (
                AnyNodeRef::ExprList(node),
                syntax_types::kind_bits(Kind::Node(Node::List)),
                node.range,
            )
        } else if let Expr::Dict(node) = expr {
            (
                AnyNodeRef::ExprDict(node),
                syntax_types::kind_bits(Kind::Node(Node::Dict)),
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
        let kind = syntax_types::kind_bits(schemas::node_kind(ast, child_strings));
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
                self.stack.push(WalkFrame::VisitLeaf { node, facts });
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
    table: &PyInterestTable,
    visitor: &mut V,
) -> Result<(), WalkError>
where
    V: PreorderVisitorServicePort<PyNode<'ast>>,
{
    let rk = syntax_types::kind_bits(schemas::node_kind(root.ast, root.strings));
    let rint = table.get(rk);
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
    let mut sink = StackSink {
        annotations,
        table,
        stack: &mut stack,
    };
    while let Some(frame) = sink.stack.pop() {
        match frame {
            WalkFrame::Leave(node) => visitor.leave(node),
            WalkFrame::VisitLeaf { node, facts } => visitor.visit_leaf(node, facts)?,
            WalkFrame::Descend(node) => sink.push_node_children(node),
            WalkFrame::EnterAncestor { node, kind } => {
                if visitor.enter_ancestor(node, kind)? == WalkDecision::Descend {
                    sink.stack.push(WalkFrame::Leave(node));
                    sink.push_node_children(node);
                }
            }
            WalkFrame::EnterBranch { node, facts } => {
                if visitor.enter(node, facts)? == WalkDecision::Descend {
                    sink.stack.push(WalkFrame::Leave(node));
                    sink.push_node_children(node);
                }
            }
        }
    }
    Ok(())
}
