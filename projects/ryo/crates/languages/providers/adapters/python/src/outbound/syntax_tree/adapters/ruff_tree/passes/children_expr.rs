//! Zero-alloc direct child enumeration for Python expressions, strings, and patterns.

use super::super::schemas;
use super::super::types::{
    AnnotationOrigin, KnownEmit, ParentNode, PyInterestTable, PyNode, StringContext,
};
use super::dismantle::{AnnotationSource, StringAnnotations};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{AnyNodeRef, Expr, ExprCall, Identifier};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, OperatorTag,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Explicit enter/leave frame for iterative preorder traversal with zero AST-depth recursion.
pub(super) enum WalkFrame<'ast> {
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

/// Look up the dense per-kind `NodeInterest` entry inside `table`.
#[inline]
pub(super) fn interest_of(table: &PyInterestTable, kind: KindBits) -> NodeInterest {
    match table.0.get(usize::from(u16::from(kind))) {
        Some(&interest) => interest,
        None => NodeInterest::SkipSubtree,
    }
}

/// Resolve main-file byte span for a child node within `origin`.
#[inline]
pub(super) fn child_span(
    annotations: &StringAnnotations,
    origin: AnnotationOrigin,
    range: TextRange,
) -> ByteSpan {
    if let AnnotationOrigin::SubAst(idx) = origin
        && let Some(entry) = annotations.entries.get(idx.0)
        && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
    {
        return *outer_span;
    }
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
    }
}

/// Closed outcome of preparing one `WalkFrame` for `ChildSink::WalkStack`.
enum WalkFramePush<'ast> {
    /// Subtree is skipped or uninterested leaf; push nothing onto the stack.
    Skip,
    /// Push this traversal frame onto the explicit stack.
    Push(WalkFrame<'ast>),
}

/// Build a `WalkFrame` for a guaranteed terminal leaf child.
#[inline]
fn build_leaf_frame<'ast>(
    annotations: &StringAnnotations,
    table: &PyInterestTable,
    node: PyNode<'ast>,
    tag: OperatorTag,
    range: TextRange,
) -> WalkFramePush<'ast> {
    if interest_of(table, node.kind) != NodeInterest::Visit {
        return WalkFramePush::Skip;
    }
    let facts = NodeFacts {
        kind: node.kind,
        field: node.field_code,
        tag,
        span: child_span(annotations, node.origin, range),
    };
    WalkFramePush::Push(WalkFrame::VisitLeaf { node, facts })
}

/// Build a `WalkFrame` for a non-leaf branch child.
#[inline]
fn build_branch_frame<'ast>(
    annotations: &StringAnnotations,
    table: &PyInterestTable,
    node: PyNode<'ast>,
    tag: OperatorTag,
    range: TextRange,
) -> WalkFramePush<'ast> {
    match interest_of(table, node.kind) {
        NodeInterest::SkipSubtree => WalkFramePush::Skip,
        NodeInterest::DescendOnly => WalkFramePush::Push(WalkFrame::Descend(node)),
        NodeInterest::AncestorsOnly => WalkFramePush::Push(WalkFrame::EnterAncestor {
            node,
            kind: node.kind,
        }),
        NodeInterest::Visit => {
            let facts = NodeFacts {
                kind: node.kind,
                field: node.field_code,
                tag,
                span: child_span(annotations, node.origin, range),
            };
            WalkFramePush::Push(WalkFrame::EnterBranch { node, facts })
        }
    }
}

/// Build a leaf or branch walk frame for one general AST child node.
#[inline]
fn build_general_walk_frame<'ast>(
    annotations: &'ast StringAnnotations,
    table: &PyInterestTable,
    node: PyNode<'ast>,
) -> WalkFramePush<'ast> {
    if schemas::is_leaf(node.ast) == Flag::Raised {
        build_leaf_frame(
            annotations,
            table,
            node,
            schemas::operator_tag(node.ast),
            node.ast.range(),
        )
    } else {
        build_branch_frame(
            annotations,
            table,
            node,
            schemas::operator_tag(node.ast),
            node.ast.range(),
        )
    }
}

/// Closed fast-path classification for high-frequency Python expression variants.
enum FastExpr<'ast> {
    /// Expression with compile-time known vocabulary kind, leaf-ness, and byte range.
    Known {
        /// Borrowed child AST reference.
        ast: AnyNodeRef<'ast>,
        /// Compile-time known vocabulary kind bits.
        kind: KindBits,
        /// Raw byte range within the owning parsed buffer.
        range: TextRange,
        /// Raised when this expression is a guaranteed terminal leaf.
        leaf: Flag,
    },
    /// Call expression whose `range()` is deferred unless visited.
    Call(&'ast ExprCall),
    /// General expression requiring full schema classification.
    General,
}

/// Classify high-frequency `Expr` variants without dynamic schema dispatch.
#[inline]
fn classify_fast_expr(expr: &Expr) -> FastExpr<'_> {
    if let Expr::Name(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprName(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Name)) },
            range: node.range,
            leaf: Flag::Raised,
        }
    } else if let Expr::NumberLiteral(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprNumberLiteral(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            range: node.range,
            leaf: Flag::Raised,
        }
    } else if let Expr::BooleanLiteral(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprBooleanLiteral(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            range: node.range,
            leaf: Flag::Raised,
        }
    } else if let Expr::NoneLiteral(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprNoneLiteral(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            range: node.range,
            leaf: Flag::Raised,
        }
    } else if let Expr::EllipsisLiteral(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprEllipsisLiteral(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            range: node.range,
            leaf: Flag::Raised,
        }
    } else if let Expr::Call(node) = expr {
        FastExpr::Call(node)
    } else if let Expr::Attribute(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprAttribute(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Attribute)) },
            range: node.range,
            leaf: Flag::Lowered,
        }
    } else if let Expr::Subscript(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprSubscript(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Subscript)) },
            range: node.range,
            leaf: Flag::Lowered,
        }
    } else if let Expr::StringLiteral(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprStringLiteral(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Constant)) },
            range: node.range,
            leaf: Flag::Lowered,
        }
    } else if let Expr::Tuple(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprTuple(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Tuple)) },
            range: node.range,
            leaf: Flag::Lowered,
        }
    } else if let Expr::List(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprList(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::List)) },
            range: node.range,
            leaf: Flag::Lowered,
        }
    } else if let Expr::Dict(node) = expr {
        FastExpr::Known {
            ast: AnyNodeRef::ExprDict(node),
            kind: const { syntax_types::kind_bits(Kind::Node(Node::Dict)) },
            range: node.range,
            leaf: Flag::Lowered,
        }
    } else {
        FastExpr::General
    }
}

/// Closed zero-alloc destination for direct child enumeration across all `ruff_tree` passes.
pub(super) enum ChildSink<'a, 'ast> {
    /// Collect every direct child in source order.
    All(&'a mut Vec<PyNode<'ast>>),
    /// Collect only direct children matching `wanted`.
    Filtered {
        /// Target vocabulary field code to keep.
        wanted: FieldCode,
        /// Destination child vector.
        out: &'a mut Vec<PyNode<'ast>>,
    },
    /// Capture at most one direct child matching `wanted` without heap allocation.
    SingleField {
        /// Target vocabulary field code to match.
        wanted: FieldCode,
        /// Accumulated singleton-or-multiple lookup result.
        found: FieldChild<PyNode<'ast>>,
    },
    /// Collect non-empty direct child byte spans and track monotonicity.
    Spans {
        /// Destination byte-span scratch buffer.
        child_spans: &'a mut Vec<ByteSpan>,
        /// Start offset of the previously pushed child span.
        prev_start: Offset,
        /// Raised while pushed child starts remain monotonically non-decreasing.
        sorted: Flag,
    },
    /// Filter direct children against `table` and push frames onto the preorder traversal stack.
    WalkStack {
        /// Per-file parsed PEP 484 stringized annotations for decoded span mapping.
        annotations: &'ast StringAnnotations,
        /// Dense per-kind interest table active for this frame.
        table: &'a PyInterestTable,
        /// Explicit iterative traversal frame stack.
        stack: &'a mut Vec<WalkFrame<'ast>>,
    },
}

impl<'ast> ChildSink<'_, 'ast> {
    /// Emit one general direct child production into the active sink variant.
    #[inline]
    pub(super) fn emit(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
    ) {
        match self {
            Self::All(out) => out.push(PyNode {
                ast,
                parent: ParentNode::Node(parent_ast),
                kind: schemas::node_kind_bits(ast, child_strings),
                field,
                field_code: FieldCode::from(field),
                strings: child_strings,
                origin,
            }),
            Self::Filtered { wanted, out } => {
                let field_code = FieldCode::from(field);
                if field_code == *wanted {
                    out.push(PyNode {
                        ast,
                        parent: ParentNode::Node(parent_ast),
                        kind: schemas::node_kind_bits(ast, child_strings),
                        field,
                        field_code,
                        strings: child_strings,
                        origin,
                    });
                }
            }
            Self::SingleField { wanted, found } => {
                let field_code = FieldCode::from(field);
                if field_code == *wanted {
                    *found = match *found {
                        FieldChild::Absent => FieldChild::Single(PyNode {
                            ast,
                            parent: ParentNode::Node(parent_ast),
                            kind: schemas::node_kind_bits(ast, child_strings),
                            field,
                            field_code,
                            strings: child_strings,
                            origin,
                        }),
                        FieldChild::Single(_) | FieldChild::Multiple => FieldChild::Multiple,
                    };
                }
            }
            Self::Spans {
                child_spans,
                prev_start,
                sorted,
            } => {
                let range = ast.range();
                let lo = Offset::from(range.start().to_u32());
                let hi = Offset::from(range.end().to_u32());
                if lo < hi {
                    if lo < *prev_start {
                        *sorted = Flag::Lowered;
                    }
                    *prev_start = lo;
                    child_spans.push(ByteSpan { start: lo, end: hi });
                }
            }
            Self::WalkStack {
                annotations,
                table,
                stack,
            } => {
                let kind = schemas::node_kind_bits(ast, child_strings);
                if interest_of(table, kind) == NodeInterest::SkipSubtree {
                    return;
                }
                let node = PyNode {
                    ast,
                    parent: ParentNode::Node(parent_ast),
                    kind,
                    field,
                    field_code: FieldCode::from(field),
                    strings: child_strings,
                    origin,
                };
                if let WalkFramePush::Push(frame) =
                    build_general_walk_frame(annotations, table, node)
                {
                    stack.push(frame);
                }
            }
        }
    }

    /// Emit one child whose vocabulary `KindBits` and leaf-ness are compile-time known (`OperatorTag::Absent`).
    #[inline]
    pub(super) fn emit_known(&mut self, child: KnownEmit<'ast>) {
        match self {
            Self::All(out) => out.push(PyNode::from(child)),
            Self::Filtered { wanted, out } => {
                if FieldCode::from(child.field) == *wanted {
                    out.push(PyNode::from(child));
                }
            }
            Self::SingleField { wanted, found } => {
                if FieldCode::from(child.field) == *wanted {
                    *found = match *found {
                        FieldChild::Absent => FieldChild::Single(PyNode::from(child)),
                        FieldChild::Single(_) | FieldChild::Multiple => FieldChild::Multiple,
                    };
                }
            }
            Self::Spans {
                child_spans,
                prev_start,
                sorted,
            } => {
                let range = child.ast.range();
                let lo = Offset::from(range.start().to_u32());
                let hi = Offset::from(range.end().to_u32());
                if lo < hi {
                    if lo < *prev_start {
                        *sorted = Flag::Lowered;
                    }
                    *prev_start = lo;
                    child_spans.push(ByteSpan { start: lo, end: hi });
                }
            }
            Self::WalkStack {
                annotations,
                table,
                stack,
            } => {
                let node = PyNode::from(child);
                let pushed = if child.leaf == Flag::Raised {
                    build_leaf_frame(
                        annotations,
                        table,
                        node,
                        OperatorTag::Absent,
                        child.ast.range(),
                    )
                } else {
                    build_branch_frame(
                        annotations,
                        table,
                        node,
                        OperatorTag::Absent,
                        child.ast.range(),
                    )
                };
                if let WalkFramePush::Push(frame) = pushed {
                    stack.push(frame);
                }
            }
        }
    }

    /// Emit one `Identifier` child with compile-time known leaf/kind/tag metadata.
    #[inline]
    pub(super) fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    ) {
        let kind = const { syntax_types::kind_bits(Kind::Extra(Extra::Identifier)) };
        match self {
            Self::Spans {
                child_spans,
                prev_start,
                sorted,
            } => {
                let lo = Offset::from(ident.range.start().to_u32());
                let hi = Offset::from(ident.range.end().to_u32());
                if lo < hi {
                    if lo < *prev_start {
                        *sorted = Flag::Lowered;
                    }
                    *prev_start = lo;
                    child_spans.push(ByteSpan { start: lo, end: hi });
                }
            }
            Self::WalkStack {
                annotations,
                table,
                stack,
            } => {
                let node = PyNode {
                    ast: AnyNodeRef::Identifier(ident),
                    parent: ParentNode::Node(parent_ast),
                    kind,
                    field,
                    field_code: FieldCode::from(field),
                    strings: child_strings,
                    origin,
                };
                if let WalkFramePush::Push(frame) =
                    build_leaf_frame(annotations, table, node, OperatorTag::Absent, ident.range)
                {
                    stack.push(frame);
                }
            }
            Self::All(_) | Self::Filtered { .. } | Self::SingleField { .. } => {
                self.emit_known(KnownEmit {
                    parent_ast,
                    child_strings,
                    origin,
                    ast: AnyNodeRef::Identifier(ident),
                    field,
                    kind,
                    leaf: Flag::Raised,
                });
            }
        }
    }

    /// Emit one `Expr` child with fast specialization for high-frequency expression variants.
    #[inline]
    pub(super) fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    ) {
        match self {
            Self::Spans {
                child_spans,
                prev_start,
                sorted,
            } => {
                let range = expr.range();
                let lo = Offset::from(range.start().to_u32());
                let hi = Offset::from(range.end().to_u32());
                if lo < hi {
                    if lo < *prev_start {
                        *sorted = Flag::Lowered;
                    }
                    *prev_start = lo;
                    child_spans.push(ByteSpan { start: lo, end: hi });
                }
            }
            Self::WalkStack {
                annotations,
                table,
                stack,
            } => match classify_fast_expr(expr) {
                FastExpr::Known {
                    ast,
                    kind,
                    range,
                    leaf,
                } => {
                    let node = PyNode {
                        ast,
                        parent: ParentNode::Node(parent_ast),
                        kind,
                        field,
                        field_code: FieldCode::from(field),
                        strings: child_strings,
                        origin,
                    };
                    let pushed = if leaf == Flag::Raised {
                        build_leaf_frame(annotations, table, node, OperatorTag::Absent, range)
                    } else {
                        build_branch_frame(annotations, table, node, OperatorTag::Absent, range)
                    };
                    if let WalkFramePush::Push(frame) = pushed {
                        stack.push(frame);
                    }
                }
                FastExpr::Call(call) => {
                    let kind = const { syntax_types::kind_bits(Kind::Node(Node::Call)) };
                    if interest_of(table, kind) == NodeInterest::SkipSubtree {
                        return;
                    }
                    let node = PyNode {
                        ast: AnyNodeRef::ExprCall(call),
                        parent: ParentNode::Node(parent_ast),
                        kind,
                        field,
                        field_code: FieldCode::from(field),
                        strings: child_strings,
                        origin,
                    };
                    if let WalkFramePush::Push(frame) = build_branch_frame(
                        annotations,
                        table,
                        node,
                        OperatorTag::Absent,
                        call.range(),
                    ) {
                        stack.push(frame);
                    }
                }
                FastExpr::General => {
                    self.emit(
                        parent_ast,
                        child_strings,
                        origin,
                        AnyNodeRef::from(expr),
                        field,
                    );
                }
            },
            Self::All(_) | Self::Filtered { .. } | Self::SingleField { .. } => {
                self.emit(
                    parent_ast,
                    child_strings,
                    origin,
                    AnyNodeRef::from(expr),
                    field,
                );
            }
        }
    }
}
