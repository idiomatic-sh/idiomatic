//! Single-argument frame types and `From` transitions for iterative `Clone` and `Drop` on recursive query-builder types.

use crate::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, FileAnchor, LineAnchor, QueryEdgeKeySpec, Shape,
};
use crate::query_builder::schema::{
    CompareBindingSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
};
use crate::query_builder::types::FactSeries;
use crate::query_builder::types::{
    BranchCount, ContextAxis, ContextPath, FactExpr, KindSelection, NodeTest,
};
use crate::query_builder::types::{FileTest, LiteralText, OrderComparison, RegexPattern};

/// Pre-sized vector seed constructed via `From<usize>` for iterative clone continuation frames.
pub(in crate::query_builder) struct QbCapBuf<T>(pub(in crate::query_builder) Vec<T>);

impl<T> From<usize> for QbCapBuf<T> {
    fn from(cap: usize) -> Self {
        Self(Vec::with_capacity(cap))
    }
}

/// Rebuild input converting a cloned `QbShapeShell` and child `edges` into a concrete `Shape`.
pub(in crate::query_builder) struct QbShapeRebuild(
    /// Cloned non-recursive anchor shell.
    pub(in crate::query_builder) QbShapeShell,
    /// Cloned outgoing context edges.
    pub(in crate::query_builder) Vec<ContextEdge>,
);

impl From<QbShapeRebuild> for Shape {
    fn from(QbShapeRebuild(shell, edges): QbShapeRebuild) -> Self {
        match shell {
            QbShapeShell::Auto { kinds, tests, bind } => Self::Auto(Box::new(AutoAnchor {
                auto_kinds: kinds,
                auto_tests: tests,
                auto_edges: edges,
                auto_bind: bind,
            })),
            QbShapeShell::File { tests, bind } => {
                Self::File(Box::new(FileAnchor { tests, edges, bind }))
            }
        }
    }
}

/// Rebuild input combining two cloned `FactExpr`s under a binary operator.
pub(in crate::query_builder) struct QbBinaryFactBuild(
    /// Binary operator kind.
    pub(in crate::query_builder) QbBinaryFactFrame,
    /// Left operand.
    pub(in crate::query_builder) FactExpr,
    /// Right operand.
    pub(in crate::query_builder) FactExpr,
);

impl From<QbBinaryFactBuild> for FactExpr {
    fn from(QbBinaryFactBuild(op, lhs, rhs): QbBinaryFactBuild) -> Self {
        match op {
            QbBinaryFactFrame::Concat => Self::Concat(Box::new(lhs), Box::new(rhs)),
            QbBinaryFactFrame::Add => Self::Add(Box::new(lhs), Box::new(rhs)),
            QbBinaryFactFrame::Subtract => Self::Subtract(Box::new(lhs), Box::new(rhs)),
        }
    }
}

/// Rebuild input combining two cloned `FactSeries` under a binary operator.
pub(in crate::query_builder) struct QbBinarySeriesBuild(
    /// Binary series operator kind.
    pub(in crate::query_builder) QbBinaryFactSeriesFrame,
    /// Left series operand.
    pub(in crate::query_builder) FactSeries,
    /// Right series operand.
    pub(in crate::query_builder) FactSeries,
);

impl From<QbBinarySeriesBuild> for FactSeries {
    fn from(QbBinarySeriesBuild(op, lhs, rhs): QbBinarySeriesBuild) -> Self {
        match op {
            QbBinaryFactSeriesFrame::Difference => Self::Difference(Box::new(lhs), Box::new(rhs)),
            QbBinaryFactSeriesFrame::PriorMax => Self::PriorMax(Box::new(lhs), Box::new(rhs)),
        }
    }
}

/// Rebuild input wrapping a cloned `FactSeries` into `FactExpr::Maximum` or `DistinctCount`.
pub(in crate::query_builder) struct QbSeriesWrapBuild(
    /// Aggregate wrapper kind.
    pub(in crate::query_builder) QbFactSeriesWrapFrame,
    /// Cloned inner series.
    pub(in crate::query_builder) FactSeries,
);

impl From<QbSeriesWrapBuild> for FactExpr {
    fn from(QbSeriesWrapBuild(wrap, inner): QbSeriesWrapBuild) -> Self {
        match wrap {
            QbFactSeriesWrapFrame::Maximum => Self::Maximum(inner),
            QbFactSeriesWrapFrame::DistinctCount => Self::DistinctCount(inner),
        }
    }
}

/// Non-recursive shell of one `LineAnchor` constructed during iterative cloning.
pub(in crate::query_builder) struct QbLineBuildFrame {
    /// Cloned non-recursive shell of the `LineAnchor` with pre-sized edge buffer.
    pub(in crate::query_builder) shell: LineAnchor,
}

impl From<&LineAnchor> for QbLineBuildFrame {
    fn from(anchor: &LineAnchor) -> Self {
        Self {
            shell: LineAnchor {
                scope: anchor.scope.clone(),
                tests: Vec::from(anchor.tests.as_slice()),
                edges: Vec::with_capacity(anchor.edges.len()),
                bind: anchor.bind.clone(),
            },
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
    pub(in crate::query_builder) seal: BranchCount,
    /// Optional explicit sibling key specification.
    pub(in crate::query_builder) key: QueryEdgeKeySpec,
}

/// Non-recursive anchor shell reconstructed once all child `ContextEdge` targets finish cloning.
pub(in crate::query_builder) enum QbShapeShell {
    /// Shell of an `AutoAnchor`.
    Auto {
        /// Allowed syntax kinds.
        kinds: KindSelection,
        /// Unified tests.
        tests: Vec<NodeTest>,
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

impl From<&AutoAnchor> for QbShapeBuildFrame {
    fn from(anchor: &AutoAnchor) -> Self {
        Self {
            shell: QbShapeShell::Auto {
                kinds: anchor.auto_kinds.clone(),
                tests: Vec::from(anchor.auto_tests.as_slice()),
                bind: anchor.auto_bind.clone(),
            },
        }
    }
}

impl From<&FileAnchor> for QbShapeBuildFrame {
    fn from(anchor: &FileAnchor) -> Self {
        Self {
            shell: QbShapeShell::File {
                tests: Vec::from(anchor.tests.as_slice()),
                bind: anchor.bind.clone(),
            },
        }
    }
}

impl<'a> From<&'a Shape> for QbShapeCloneStep<'a> {
    fn from(shape: &'a Shape) -> Self {
        match shape {
            Shape::Auto(anchor) => Self::Anchor(
                QbShapeBuildFrame::from(anchor.as_ref()),
                anchor.auto_edges.as_slice(),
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
    CountMatches(RegexPattern),
    /// `FactExpr::DistinctMatches`.
    DistinctMatches(RegexPattern),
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
    Capture(RegexPattern),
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
            ComparePredSpec::ReachableCount {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                comparison,
                rhs,
            } => Self::Leaf(ComparePredSpec::ReachableCount {
                edge_relation: edge_relation.clone(),
                src_column: src_column.clone(),
                dst_column: dst_column.clone(),
                from_expr: from_expr.clone(),
                comparison: *comparison,
                rhs: rhs.clone(),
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
