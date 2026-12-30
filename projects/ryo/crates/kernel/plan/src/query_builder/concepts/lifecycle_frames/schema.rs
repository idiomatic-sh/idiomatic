//! Single-argument frame types and `From` transitions for iterative `Clone` and `Drop` on recursive query-builder types.

use crate::query_builder::types::{
    CaptureBinding, CompareBindingSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
    ContextAxis, ContextEdge, ContextPath, EdgeSeal, ElementAnchor, FactExpr, FactSeries,
    FileAnchor, FileTest, KindSelection, LexicalTest, LineAnchor, LineEdgeAxis, LiteralText,
    NodeAnchor, NodeTest, OrderComparison, QueryEdgeKeySpec, QueryInt, QueryRegex, Shape,
    TokenAnchor,
};
use std::mem;

/// Non-recursive header of one `LineEdge` preserved across iterative cloning.
#[derive(Clone, Copy)]
pub(in crate::query_builder) struct QbLineEdgeHeader {
    /// Preceding or following line axis.
    pub(in crate::query_builder) axis: LineEdgeAxis,
    /// Quantifier seal.
    pub(in crate::query_builder) seal: EdgeSeal,
}

/// Deferred assembly frame for iterative `LineAnchor::clone`.
pub(in crate::query_builder) struct QbLineBuildFrame {
    /// Cloned non-recursive shell of the `LineAnchor`.
    pub(in crate::query_builder) shell: LineAnchor,
    /// Cloned headers of outgoing neighbor edges.
    pub(in crate::query_builder) edge_headers: Vec<QbLineEdgeHeader>,
}

impl From<&LineAnchor> for QbLineBuildFrame {
    fn from(anchor: &LineAnchor) -> Self {
        let edge_headers = anchor
            .edges
            .iter()
            .map(|edge| QbLineEdgeHeader {
                axis: edge.axis,
                seal: edge.seal,
            })
            .collect();
        Self {
            shell: LineAnchor {
                scope: anchor.scope.clone(),
                tests: Vec::from(anchor.tests.as_slice()),
                edges: Vec::with_capacity(anchor.edges.len()),
                bind: anchor.bind.clone(),
            },
            edge_headers,
        }
    }
}

/// Non-recursive header of one `ContextEdge` preserved across iterative cloning.
pub(in crate::query_builder) struct QbContextEdgeHeader {
    /// Navigation axis.
    pub(in crate::query_builder) axis: ContextAxis,
    /// Traversal path modifier.
    pub(in crate::query_builder) path: ContextPath,
    /// Quantifier seal.
    pub(in crate::query_builder) seal: EdgeSeal,
    /// Optional explicit sibling key specification.
    pub(in crate::query_builder) key: QueryEdgeKeySpec,
}

/// Non-recursive anchor shell reconstructed once all child `ContextEdge` targets finish cloning.
pub(in crate::query_builder) enum QbShapeShell {
    /// Shell of a `NodeAnchor`.
    Node {
        /// Allowed syntax kinds.
        kinds: KindSelection,
        /// Structural tests.
        tests: Vec<NodeTest>,
        /// Capture binding.
        bind: CaptureBinding,
    },
    /// Shell of an `ElementAnchor`.
    Element {
        /// Allowed syntax kinds.
        kinds: KindSelection,
        /// Structural tests.
        tests: Vec<NodeTest>,
        /// Capture binding.
        bind: CaptureBinding,
    },
    /// Shell of a `TokenAnchor`.
    Token {
        /// Allowed token kinds.
        kinds: KindSelection,
        /// Lexical tests.
        tests: Vec<LexicalTest>,
        /// Capture binding.
        bind: CaptureBinding,
    },
    /// Shell of a `FileAnchor`.
    File {
        /// Whole-file tests.
        tests: Vec<FileTest>,
        /// Capture binding.
        bind: CaptureBinding,
    },
}

/// Deferred assembly frame for iterative `Shape` cloning.
pub(in crate::query_builder) struct QbShapeBuildFrame {
    /// Cloned non-recursive shell of the anchor.
    pub(in crate::query_builder) shell: QbShapeShell,
    /// Cloned headers of outgoing context edges.
    pub(in crate::query_builder) edge_headers: Vec<QbContextEdgeHeader>,
}

/// Classification of one `Shape` node during iterative cloning.
pub(in crate::query_builder) enum QbShapeCloneStep<'a> {
    /// Self-contained `Line` anchor cloned via `LineAnchor::clone`.
    Line(Shape),
    /// Anchor with zero or more `ContextEdge` children.
    Anchor(QbShapeBuildFrame, &'a [ContextEdge]),
}

impl From<&ContextEdge> for QbContextEdgeHeader {
    fn from(edge: &ContextEdge) -> Self {
        Self {
            axis: edge.axis.clone(),
            path: edge.path.clone(),
            seal: edge.seal,
            key: edge.key.clone(),
        }
    }
}

impl From<&NodeAnchor> for QbShapeBuildFrame {
    fn from(anchor: &NodeAnchor) -> Self {
        let edge_headers = anchor
            .node_edges
            .iter()
            .map(QbContextEdgeHeader::from)
            .collect();
        Self {
            shell: QbShapeShell::Node {
                kinds: anchor.node_kinds.clone(),
                tests: Vec::from(anchor.node_tests.as_slice()),
                bind: anchor.node_bind.clone(),
            },
            edge_headers,
        }
    }
}

impl From<&ElementAnchor> for QbShapeBuildFrame {
    fn from(anchor: &ElementAnchor) -> Self {
        let edge_headers = anchor
            .element_edges
            .iter()
            .map(QbContextEdgeHeader::from)
            .collect();
        Self {
            shell: QbShapeShell::Element {
                kinds: anchor.element_kinds.clone(),
                tests: Vec::from(anchor.element_tests.as_slice()),
                bind: anchor.element_bind.clone(),
            },
            edge_headers,
        }
    }
}

impl From<&TokenAnchor> for QbShapeBuildFrame {
    fn from(anchor: &TokenAnchor) -> Self {
        let edge_headers = anchor
            .token_edges
            .iter()
            .map(QbContextEdgeHeader::from)
            .collect();
        Self {
            shell: QbShapeShell::Token {
                kinds: anchor.token_kinds.clone(),
                tests: Vec::from(anchor.token_tests.as_slice()),
                bind: anchor.token_bind.clone(),
            },
            edge_headers,
        }
    }
}

impl From<&FileAnchor> for QbShapeBuildFrame {
    fn from(anchor: &FileAnchor) -> Self {
        let edge_headers = anchor.edges.iter().map(QbContextEdgeHeader::from).collect();
        Self {
            shell: QbShapeShell::File {
                tests: Vec::from(anchor.tests.as_slice()),
                bind: anchor.bind.clone(),
            },
            edge_headers,
        }
    }
}

impl<'a> From<&'a Shape> for QbShapeCloneStep<'a> {
    fn from(shape: &'a Shape) -> Self {
        match shape {
            Shape::Node(anchor) => Self::Anchor(
                QbShapeBuildFrame::from(anchor.as_ref()),
                anchor.node_edges.as_slice(),
            ),
            Shape::Element(anchor) => Self::Anchor(
                QbShapeBuildFrame::from(anchor.as_ref()),
                anchor.element_edges.as_slice(),
            ),
            Shape::Token(anchor) => Self::Anchor(
                QbShapeBuildFrame::from(anchor.as_ref()),
                anchor.token_edges.as_slice(),
            ),
            Shape::File(anchor) => Self::Anchor(
                QbShapeBuildFrame::from(anchor.as_ref()),
                anchor.edges.as_slice(),
            ),
            Shape::Line(anchor) => Self::Line(Shape::Line(Box::new(anchor.as_ref().clone()))),
        }
    }
}

/// Unary `FactExpr` constructor deferred on the clone worklist.
pub(in crate::query_builder) enum QbUnaryFactFrame {
    /// `FactExpr::StripPrefix`.
    StripPrefix(LiteralText),
    /// `FactExpr::StripSuffix`.
    StripSuffix(LiteralText),
    /// `FactExpr::Lower`.
    Lower,
    /// `FactExpr::NaturalKey`.
    NaturalKey,
    /// `FactExpr::CharLen`.
    CharLen,
    /// `FactExpr::CountMatches`.
    CountMatches(QueryRegex),
    /// `FactExpr::DistinctMatches`.
    DistinctMatches(QueryRegex),
    /// `FactExpr::FirstInFile`.
    FirstInFile,
    /// `FactExpr::PrevInFile`.
    PrevInFile,
    /// `FactExpr::PriorCountInFile`.
    PriorCountInFile,
    /// `FactExpr::CountInFile`.
    CountInFile,
}

/// Binary `FactExpr` constructor deferred on the clone worklist.
#[derive(Clone, Copy)]
pub(in crate::query_builder) enum QbBinaryFactFrame {
    /// `FactExpr::Concat`.
    Concat,
    /// `FactExpr::Add`.
    Add,
    /// `FactExpr::Subtract`.
    Subtract,
}

/// Wrapper converting a cloned `FactSeries` into a `FactExpr`.
#[derive(Clone, Copy)]
pub(in crate::query_builder) enum QbFactSeriesWrapFrame {
    /// `FactExpr::Maximum`.
    Maximum,
    /// `FactExpr::DistinctCount`.
    DistinctCount,
}

/// Binary `FactSeries` constructor deferred on the clone worklist.
#[derive(Clone, Copy)]
pub(in crate::query_builder) enum QbBinaryFactSeriesFrame {
    /// `FactSeries::Difference`.
    Difference,
    /// `FactSeries::PriorMax`.
    PriorMax,
}

/// Single-argument input for wrapping one cloned `FactExpr` with a `QbUnaryFactFrame`.
pub(in crate::query_builder) struct QbUnaryFactBuild {
    /// Unary operator kind.
    pub(in crate::query_builder) op: QbUnaryFactFrame,
    /// Cloned inner operand.
    pub(in crate::query_builder) inner: FactExpr,
}

impl From<QbUnaryFactBuild> for FactExpr {
    fn from(build: QbUnaryFactBuild) -> Self {
        match build.op {
            QbUnaryFactFrame::StripPrefix(lit) => Self::StripPrefix(Box::new(build.inner), lit),
            QbUnaryFactFrame::StripSuffix(lit) => Self::StripSuffix(Box::new(build.inner), lit),
            QbUnaryFactFrame::Lower => Self::Lower(Box::new(build.inner)),
            QbUnaryFactFrame::NaturalKey => Self::NaturalKey(Box::new(build.inner)),
            QbUnaryFactFrame::CharLen => Self::CharLen(Box::new(build.inner)),
            QbUnaryFactFrame::CountMatches(re) => Self::CountMatches(Box::new(build.inner), re),
            QbUnaryFactFrame::DistinctMatches(re) => {
                Self::DistinctMatches(Box::new(build.inner), re)
            }
            QbUnaryFactFrame::FirstInFile => Self::FirstInFile(Box::new(build.inner)),
            QbUnaryFactFrame::PrevInFile => Self::PrevInFile(Box::new(build.inner)),
            QbUnaryFactFrame::PriorCountInFile => Self::PriorCountInFile(Box::new(build.inner)),
            QbUnaryFactFrame::CountInFile => Self::CountInFile(Box::new(build.inner)),
        }
    }
}

/// Classification of one `FactExpr` node during iterative cloning.
pub(in crate::query_builder) enum QbFactCloneStep<'a> {
    /// Leaf node cloned directly.
    Leaf(FactExpr),
    /// Unary node deferring a wrapper and visiting one child.
    Unary(QbUnaryFactFrame, &'a FactExpr),
    /// Binary node deferring an operator and visiting left and right children.
    Binary(QbBinaryFactFrame, &'a FactExpr, &'a FactExpr),
    /// Tuple node deferring element count and visiting items.
    Tuple(usize, &'a [FactExpr]),
    /// Aggregate node deferring a wrapper and visiting one `FactSeries`.
    SeriesWrap(QbFactSeriesWrapFrame, &'a FactSeries),
}

impl<'a> From<&'a FactExpr> for QbFactCloneStep<'a> {
    fn from(val: &'a FactExpr) -> Self {
        match val {
            FactExpr::Path(query) => Self::Leaf(FactExpr::Path(query.clone())),
            FactExpr::Text(lit) => Self::Leaf(FactExpr::Text(lit.clone())),
            FactExpr::TextSet(set) => Self::Leaf(FactExpr::TextSet(Vec::from(set.as_slice()))),
            FactExpr::TupleSet(rows) => Self::Leaf(FactExpr::TupleSet(Vec::from(rows.as_slice()))),
            FactExpr::Number(num) => Self::Leaf(FactExpr::Number(*num)),
            FactExpr::Read(cap, prop) => Self::Leaf(FactExpr::Read(cap.clone(), *prop)),
            FactExpr::Between(lhs, rhs) => Self::Leaf(FactExpr::Between(lhs.clone(), rhs.clone())),
            FactExpr::LeadingGap(cap) => Self::Leaf(FactExpr::LeadingGap(cap.clone())),
            FactExpr::TrailingGap(cap) => Self::Leaf(FactExpr::TrailingGap(cap.clone())),
            FactExpr::AncestorCount(cap, kinds) => Self::Leaf(FactExpr::AncestorCount(
                cap.clone(),
                Vec::from(kinds.as_slice()),
            )),
            FactExpr::ChildCount(cap, kinds) => Self::Leaf(FactExpr::ChildCount(
                cap.clone(),
                Vec::from(kinds.as_slice()),
            )),
            FactExpr::Tuple(items) => Self::Tuple(items.len(), items.as_slice()),
            FactExpr::StripPrefix(inner, lit) => {
                Self::Unary(QbUnaryFactFrame::StripPrefix(lit.clone()), inner)
            }
            FactExpr::StripSuffix(inner, lit) => {
                Self::Unary(QbUnaryFactFrame::StripSuffix(lit.clone()), inner)
            }
            FactExpr::Lower(inner) => Self::Unary(QbUnaryFactFrame::Lower, inner),
            FactExpr::NaturalKey(inner) => Self::Unary(QbUnaryFactFrame::NaturalKey, inner),
            FactExpr::CharLen(inner) => Self::Unary(QbUnaryFactFrame::CharLen, inner),
            FactExpr::CountMatches(inner, re) => {
                Self::Unary(QbUnaryFactFrame::CountMatches(re.clone()), inner)
            }
            FactExpr::DistinctMatches(inner, re) => {
                Self::Unary(QbUnaryFactFrame::DistinctMatches(re.clone()), inner)
            }
            FactExpr::FirstInFile(inner) => Self::Unary(QbUnaryFactFrame::FirstInFile, inner),
            FactExpr::PrevInFile(inner) => Self::Unary(QbUnaryFactFrame::PrevInFile, inner),
            FactExpr::PriorCountInFile(inner) => {
                Self::Unary(QbUnaryFactFrame::PriorCountInFile, inner)
            }
            FactExpr::CountInFile(inner) => Self::Unary(QbUnaryFactFrame::CountInFile, inner),
            FactExpr::Concat(lhs, rhs) => Self::Binary(QbBinaryFactFrame::Concat, lhs, rhs),
            FactExpr::Add(lhs, rhs) => Self::Binary(QbBinaryFactFrame::Add, lhs, rhs),
            FactExpr::Subtract(lhs, rhs) => Self::Binary(QbBinaryFactFrame::Subtract, lhs, rhs),
            FactExpr::Maximum(series) => Self::SeriesWrap(QbFactSeriesWrapFrame::Maximum, series),
            FactExpr::DistinctCount(series) => {
                Self::SeriesWrap(QbFactSeriesWrapFrame::DistinctCount, series)
            }
        }
    }
}

/// Classification of one `FactSeries` node during iterative cloning.
pub(in crate::query_builder) enum QbFactSeriesCloneStep<'a> {
    /// Leaf series cloned directly.
    Leaf(FactSeries),
    /// Binary series deferring an operator and visiting left and right children.
    Binary(QbBinaryFactSeriesFrame, &'a FactSeries, &'a FactSeries),
    /// Value wrapper visiting one `FactExpr`.
    Value(&'a FactExpr),
}

impl<'a> From<&'a FactSeries> for QbFactSeriesCloneStep<'a> {
    fn from(series: &'a FactSeries) -> Self {
        match series {
            FactSeries::Start(cap) => Self::Leaf(FactSeries::Start(cap.clone())),
            FactSeries::Column(cap, prop) => Self::Leaf(FactSeries::Column(cap.clone(), *prop)),
            FactSeries::Difference(lhs, rhs) => {
                Self::Binary(QbBinaryFactSeriesFrame::Difference, lhs, rhs)
            }
            FactSeries::PriorMax(lhs, rhs) => {
                Self::Binary(QbBinaryFactSeriesFrame::PriorMax, lhs, rhs)
            }
            FactSeries::Value(expr) => Self::Value(expr),
        }
    }
}

/// Owned node queued for iterative dismantling while dropping `FactExpr` or `FactSeries`.
pub(in crate::query_builder) enum QbFactDropItem {
    /// Stage-1 scalar expression.
    Expr(FactExpr),
    /// Stage-1 window series expression.
    Series(FactSeries),
}

/// Direct recursive children extracted from one `QbFactDropItem` in a single non-looping step.
pub(in crate::query_builder) enum QbFactUnpackedDrop {
    /// Leaf or already-trivial node.
    Leaf,
    /// Single child to push onto the drop stack.
    One(QbFactDropItem),
    /// Two children to push onto the drop stack.
    Two(QbFactDropItem, QbFactDropItem),
    /// Tuple elements to push onto the drop stack.
    Many(Vec<FactExpr>),
}

impl From<QbFactDropItem> for QbFactUnpackedDrop {
    fn from(mut item: QbFactDropItem) -> Self {
        match &mut item {
            QbFactDropItem::Expr(val) => match val {
                FactExpr::Tuple(items) => Self::Many(mem::take(items)),
                FactExpr::StripPrefix(inner, _)
                | FactExpr::StripSuffix(inner, _)
                | FactExpr::Lower(inner)
                | FactExpr::NaturalKey(inner)
                | FactExpr::CharLen(inner)
                | FactExpr::CountMatches(inner, _)
                | FactExpr::DistinctMatches(inner, _)
                | FactExpr::FirstInFile(inner)
                | FactExpr::PrevInFile(inner)
                | FactExpr::PriorCountInFile(inner)
                | FactExpr::CountInFile(inner) => Self::One(QbFactDropItem::Expr(mem::replace(
                    inner.as_mut(),
                    FactExpr::Number(QueryInt(0_i64)),
                ))),
                FactExpr::Concat(lhs, rhs)
                | FactExpr::Add(lhs, rhs)
                | FactExpr::Subtract(lhs, rhs) => Self::Two(
                    QbFactDropItem::Expr(mem::replace(
                        lhs.as_mut(),
                        FactExpr::Number(QueryInt(0_i64)),
                    )),
                    QbFactDropItem::Expr(mem::replace(
                        rhs.as_mut(),
                        FactExpr::Number(QueryInt(0_i64)),
                    )),
                ),
                FactExpr::Maximum(series) | FactExpr::DistinctCount(series) => {
                    Self::One(QbFactDropItem::Series(mem::replace(
                        series,
                        FactSeries::Value(Box::new(FactExpr::Number(QueryInt(0_i64)))),
                    )))
                }
                FactExpr::Path(_)
                | FactExpr::Text(_)
                | FactExpr::TextSet(_)
                | FactExpr::TupleSet(_)
                | FactExpr::Number(_)
                | FactExpr::Read(..)
                | FactExpr::Between(..)
                | FactExpr::LeadingGap(_)
                | FactExpr::TrailingGap(_)
                | FactExpr::AncestorCount(..)
                | FactExpr::ChildCount(..) => Self::Leaf,
            },
            QbFactDropItem::Series(series) => match series {
                FactSeries::Difference(lhs, rhs) | FactSeries::PriorMax(lhs, rhs) => Self::Two(
                    QbFactDropItem::Series(mem::replace(
                        lhs.as_mut(),
                        FactSeries::Value(Box::new(FactExpr::Number(QueryInt(0_i64)))),
                    )),
                    QbFactDropItem::Series(mem::replace(
                        rhs.as_mut(),
                        FactSeries::Value(Box::new(FactExpr::Number(QueryInt(0_i64)))),
                    )),
                ),
                FactSeries::Value(inner) => Self::One(QbFactDropItem::Expr(mem::replace(
                    inner.as_mut(),
                    FactExpr::Number(QueryInt(0_i64)),
                ))),
                FactSeries::Start(_) | FactSeries::Column(..) => Self::Leaf,
            },
        }
    }
}

/// Unary `CompareValueExpr` operator without an extra text operand.
#[derive(Clone, Copy)]
pub(in crate::query_builder) enum QbCmpUnaryOp {
    /// `CompareValueExpr::Lower`.
    Lower,
    /// `CompareValueExpr::CharLen`.
    CharLen,
    /// `CompareValueExpr::NaturalKey`.
    NaturalKey,
}

/// Unary `CompareValueExpr` operator carrying a literal or regex operand.
pub(in crate::query_builder) enum QbCmpUnaryArg {
    /// `CompareValueExpr::Capture`.
    Capture(QueryRegex),
    /// `CompareValueExpr::StripPrefix`.
    StripPrefix(LiteralText),
    /// `CompareValueExpr::StripSuffix`.
    StripSuffix(LiteralText),
}

/// Binary `CompareValueExpr` operator.
#[derive(Clone, Copy)]
pub(in crate::query_builder) enum QbCmpBinaryOp {
    /// `CompareValueExpr::Concat`.
    Concat,
    /// `CompareValueExpr::Add`.
    Add,
    /// `CompareValueExpr::Subtract`.
    Subtract,
}

/// Classification of one `CompareValueExpr` node during iterative cloning.
pub(in crate::query_builder) enum QbCmpExprStep<'a> {
    /// Leaf expression cloned directly.
    Leaf(CompareValueExpr),
    /// Tuple expression visiting its items.
    Tuple(&'a [CompareValueExpr]),
    /// Unary operator without extra payload.
    Unary(QbCmpUnaryOp, &'a CompareValueExpr),
    /// Unary operator with literal/regex payload.
    UnaryArg(QbCmpUnaryArg, &'a CompareValueExpr),
    /// Binary operator visiting left and right children.
    Binary(QbCmpBinaryOp, &'a CompareValueExpr, &'a CompareValueExpr),
}

impl<'a> From<&'a CompareValueExpr> for QbCmpExprStep<'a> {
    fn from(expr: &'a CompareValueExpr) -> Self {
        match expr {
            CompareValueExpr::Column { alias, column } => Self::Leaf(CompareValueExpr::Column {
                alias: alias.clone(),
                column: column.clone(),
            }),
            CompareValueExpr::Text(lit) => Self::Leaf(CompareValueExpr::Text(lit.clone())),
            CompareValueExpr::Number(num) => Self::Leaf(CompareValueExpr::Number(*num)),
            CompareValueExpr::TextSet(items) => {
                Self::Leaf(CompareValueExpr::TextSet(Vec::from(items.as_slice())))
            }
            CompareValueExpr::NumberSet(items) => {
                Self::Leaf(CompareValueExpr::NumberSet(Vec::from(items.as_slice())))
            }
            CompareValueExpr::TupleSet(rows) => {
                Self::Leaf(CompareValueExpr::TupleSet(Vec::from(rows.as_slice())))
            }
            CompareValueExpr::Tuple(items) => Self::Tuple(items.as_slice()),
            CompareValueExpr::Lower(inner) => Self::Unary(QbCmpUnaryOp::Lower, inner),
            CompareValueExpr::CharLen(inner) => Self::Unary(QbCmpUnaryOp::CharLen, inner),
            CompareValueExpr::NaturalKey(inner) => Self::Unary(QbCmpUnaryOp::NaturalKey, inner),
            CompareValueExpr::Capture(inner, re) => {
                Self::UnaryArg(QbCmpUnaryArg::Capture(re.clone()), inner)
            }
            CompareValueExpr::StripPrefix(inner, lit) => {
                Self::UnaryArg(QbCmpUnaryArg::StripPrefix(lit.clone()), inner)
            }
            CompareValueExpr::StripSuffix(inner, lit) => {
                Self::UnaryArg(QbCmpUnaryArg::StripSuffix(lit.clone()), inner)
            }
            CompareValueExpr::Concat(lhs, rhs) => Self::Binary(QbCmpBinaryOp::Concat, lhs, rhs),
            CompareValueExpr::Add(lhs, rhs) => Self::Binary(QbCmpBinaryOp::Add, lhs, rhs),
            CompareValueExpr::Subtract(lhs, rhs) => Self::Binary(QbCmpBinaryOp::Subtract, lhs, rhs),
        }
    }
}

/// Non-recursive header of `ComparePredSpec::Count` preserved across iterative cloning.
pub(in crate::query_builder) struct QbCmpCountHeader {
    /// Inner relation binding.
    pub(in crate::query_builder) binding: CompareBindingSpec,
    /// Distinct-column selector.
    pub(in crate::query_builder) distinct: CompareDistinctSpec,
    /// Numeric comparison operator.
    pub(in crate::query_builder) comparison: OrderComparison,
    /// Right-hand numeric expression.
    pub(in crate::query_builder) rhs: CompareValueExpr,
}

/// Classification of one `ComparePredSpec` node during iterative cloning.
pub(in crate::query_builder) enum QbCmpPredStep<'a> {
    /// Leaf predicate cloned directly.
    Leaf(ComparePredSpec),
    /// Logical conjunction.
    And(&'a ComparePredSpec, &'a ComparePredSpec),
    /// Logical disjunction.
    Or(&'a ComparePredSpec, &'a ComparePredSpec),
    /// Correlated antijoin.
    NotExists(CompareBindingSpec, &'a ComparePredSpec),
    /// Correlated semijoin.
    Exists(CompareBindingSpec, &'a ComparePredSpec),
    /// Correlated group-count predicate.
    Count(Box<QbCmpCountHeader>, &'a ComparePredSpec),
}

impl<'a> From<&'a ComparePredSpec> for QbCmpPredStep<'a> {
    fn from(pred: &'a ComparePredSpec) -> Self {
        match pred {
            ComparePredSpec::True => Self::Leaf(ComparePredSpec::True),
            ComparePredSpec::Compare {
                left,
                comparison,
                right,
            } => Self::Leaf(ComparePredSpec::Compare {
                left: left.clone(),
                comparison: *comparison,
                right: right.clone(),
            }),
            ComparePredSpec::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => Self::Leaf(ComparePredSpec::Cyclic {
                edge_relation: edge_relation.clone(),
                src_column: src_column.clone(),
                dst_column: dst_column.clone(),
                from_expr: from_expr.clone(),
                to_expr: to_expr.clone(),
            }),
            ComparePredSpec::And(lhs, rhs) => Self::And(lhs, rhs),
            ComparePredSpec::Or(lhs, rhs) => Self::Or(lhs, rhs),
            ComparePredSpec::NotExists { binding, predicate } => {
                Self::NotExists(binding.clone(), predicate)
            }
            ComparePredSpec::Exists { binding, predicate } => {
                Self::Exists(binding.clone(), predicate)
            }
            ComparePredSpec::Count {
                binding,
                distinct,
                predicate,
                comparison,
                rhs,
            } => Self::Count(
                Box::new(QbCmpCountHeader {
                    binding: binding.clone(),
                    distinct: distinct.clone(),
                    comparison: *comparison,
                    rhs: rhs.clone(),
                }),
                predicate,
            ),
        }
    }
}
