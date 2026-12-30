// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive stack-independent iterative Clone and Drop lifecycle implementations for all 12 recursive query-builder AST types.
//! Stack-independent iterative `Clone` and `Drop` implementations for all 12 recursive `query_builder` types.

use crate::query_builder::concepts::lifecycle_frames::schema::{
    QbBinaryFactFrame, QbBinaryFactSeriesFrame, QbCmpBinaryOp, QbCmpCountHeader, QbCmpExprStep,
    QbCmpPredStep, QbCmpUnaryArg, QbCmpUnaryOp, QbFactCloneStep, QbFactDropItem,
    QbFactSeriesCloneStep, QbFactSeriesWrapFrame, QbFactUnpackedDrop, QbLineBuildFrame,
    QbShapeBuildFrame, QbShapeCloneStep, QbShapeShell, QbUnaryFactBuild, QbUnaryFactFrame,
};
use crate::query_builder::types::{
    CaptureBinding, CompareBindingSpec, ComparePredSpec, CompareValueExpr, ContextEdge,
    ElementAnchor, FactExpr, FactSeries, FileAnchor, KindSelection, LineAnchor, LineEdge,
    NodeAnchor, QueryInt, Shape, TokenAnchor,
};
use std::mem;

/// Worklist step for iterative `LineAnchor::clone`.
enum QbLineCloneWork<'a> {
    /// Visit a line anchor and schedule its neighbors.
    Visit(&'a LineAnchor),
    /// Pop cloned neighbors and attach them to the line shell.
    Finish(QbLineBuildFrame),
}

/// Worklist step for iterative `Shape` / anchor cloning.
enum QbShapeCloneWork<'a> {
    /// Visit a `Shape` and schedule its `ContextEdge` targets.
    Visit(&'a Shape),
    /// Pop cloned child targets and attach them to the anchor shell.
    Finish(QbShapeBuildFrame),
}

/// Unified post-order worklist step for mutual `FactExpr` <-> `FactSeries` cloning.
enum QbFactCloneWork<'a> {
    /// Visit a `FactExpr` node.
    VisitExpr(&'a FactExpr),
    /// Visit a `FactSeries` node.
    VisitSeries(&'a FactSeries),
    /// Wrap the top cloned `FactExpr` with a unary constructor.
    MakeUnary(QbUnaryFactFrame),
    /// Combine the top two cloned `FactExpr`s with a binary constructor.
    MakeBinary(QbBinaryFactFrame),
    /// Collect the top `usize` cloned `FactExpr`s into `FactExpr::Tuple`.
    MakeTuple(usize),
    /// Wrap the top cloned `FactSeries` into `FactExpr::Maximum` or `DistinctCount`.
    MakeSeriesWrap(QbFactSeriesWrapFrame),
    /// Combine the top two cloned `FactSeries` with a binary constructor.
    MakeBinarySeries(QbBinaryFactSeriesFrame),
    /// Wrap the top cloned `FactExpr` into `FactSeries::Value`.
    MakeSeriesValue,
}

/// Explicit post-order frame for iterative `CompareValueExpr::clone`.
enum QbCmpExprCloneWork<'a> {
    /// Visit `expr` and push its clone onto `out`.
    Visit(&'a CompareValueExpr),
    /// Combine the top `usize` cloned items into `CompareValueExpr::Tuple`.
    MakeTuple(usize),
    /// Wrap the top cloned item in a unary `CompareValueExpr`.
    MakeUnary(QbCmpUnaryOp),
    /// Wrap the top cloned item in a unary `CompareValueExpr` with argument.
    MakeUnaryArg(QbCmpUnaryArg),
    /// Combine the top two cloned items into a binary `CompareValueExpr`.
    MakeBinary(QbCmpBinaryOp),
}

/// Explicit post-order frame for iterative `ComparePredSpec::clone`.
enum QbCmpPredCloneWork<'a> {
    /// Visit `pred` and push its clone onto `out`.
    Visit(&'a ComparePredSpec),
    /// Combine the top two cloned predicates into `And`.
    MakeAnd,
    /// Combine the top two cloned predicates into `Or`.
    MakeOr,
    /// Wrap the top cloned predicate in `NotExists`.
    MakeNotExists(CompareBindingSpec),
    /// Wrap the top cloned predicate in `Exists`.
    MakeExists(CompareBindingSpec),
    /// Wrap the top cloned predicate in `Count`.
    MakeCount(Box<QbCmpCountHeader>),
}

impl Clone for LineEdge {
    fn clone(&self) -> Self {
        Self {
            axis: self.axis,
            seal: self.seal,
            target: Box::new(self.target.as_ref().clone()),
        }
    }
}

impl Clone for LineAnchor {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return QbLineBuildFrame::from(self).shell;
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        work.push(QbLineCloneWork::Visit(self));
        while let Some(step) = work.pop() {
            match step {
                QbLineCloneWork::Visit(anchor) => {
                    let frame = QbLineBuildFrame::from(anchor);
                    work.push(QbLineCloneWork::Finish(frame));
                    work.extend(
                        anchor
                            .edges
                            .iter()
                            .rev()
                            .map(|edge| QbLineCloneWork::Visit(edge.target.as_ref())),
                    );
                }
                QbLineCloneWork::Finish(mut frame) => {
                    let start = out.len().saturating_sub(frame.edge_headers.len());
                    frame.shell.edges.extend(
                        frame.edge_headers.into_iter().zip(out.drain(start..)).map(
                            |(header, target)| LineEdge {
                                axis: header.axis,
                                seal: header.seal,
                                target: Box::new(target),
                            },
                        ),
                    );
                    out.push(frame.shell);
                }
            }
        }
        match out.pop() {
            Some(built) => built,
            None => QbLineBuildFrame::from(self).shell,
        }
    }
}

impl Clone for ContextEdge {
    fn clone(&self) -> Self {
        Self {
            axis: self.axis.clone(),
            path: self.path.clone(),
            seal: self.seal,
            key: self.key.clone(),
            target: self.target.clone(),
        }
    }
}

impl Clone for Shape {
    fn clone(&self) -> Self {
        let mut work = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        work.push(QbShapeCloneWork::Visit(self));
        while let Some(step) = work.pop() {
            match step {
                QbShapeCloneWork::Visit(shape) => match QbShapeCloneStep::from(shape) {
                    QbShapeCloneStep::Line(built) => out.push(built),
                    QbShapeCloneStep::Anchor(frame, edges) => {
                        work.push(QbShapeCloneWork::Finish(frame));
                        work.extend(
                            edges
                                .iter()
                                .rev()
                                .map(|edge| QbShapeCloneWork::Visit(&edge.target)),
                        );
                    }
                },
                QbShapeCloneWork::Finish(frame) => {
                    let start = out.len().saturating_sub(frame.edge_headers.len());
                    let edges: Vec<ContextEdge> = frame
                        .edge_headers
                        .into_iter()
                        .zip(out.drain(start..))
                        .map(|(header, target)| ContextEdge {
                            axis: header.axis,
                            path: header.path,
                            seal: header.seal,
                            key: header.key,
                            target,
                        })
                        .collect();
                    let rebuilt = match frame.shell {
                        QbShapeShell::Node { kinds, tests, bind } => {
                            Self::Node(Box::new(NodeAnchor {
                                node_kinds: kinds,
                                node_tests: tests,
                                node_edges: edges,
                                node_bind: bind,
                            }))
                        }
                        QbShapeShell::Element { kinds, tests, bind } => {
                            Self::Element(Box::new(ElementAnchor {
                                element_kinds: kinds,
                                element_tests: tests,
                                element_edges: edges,
                                element_bind: bind,
                            }))
                        }
                        QbShapeShell::Token { kinds, tests, bind } => {
                            Self::Token(Box::new(TokenAnchor {
                                token_kinds: kinds,
                                token_tests: tests,
                                token_edges: edges,
                                token_bind: bind,
                            }))
                        }
                        QbShapeShell::File { tests, bind } => {
                            Self::File(Box::new(FileAnchor { tests, edges, bind }))
                        }
                    };
                    out.push(rebuilt);
                }
            }
        }
        match out.pop() {
            Some(built) => built,
            None => Self::File(Box::new(FileAnchor {
                tests: Vec::new(),
                edges: Vec::new(),
                bind: CaptureBinding::Anonymous,
            })),
        }
    }
}

impl Clone for NodeAnchor {
    fn clone(&self) -> Self {
        let frame = QbShapeBuildFrame::from(self);
        let edges: Vec<ContextEdge> = if self.node_edges.is_empty() {
            Vec::new()
        } else {
            frame
                .edge_headers
                .into_iter()
                .zip(self.node_edges.iter())
                .map(|(header, edge)| ContextEdge {
                    axis: header.axis,
                    path: header.path,
                    seal: header.seal,
                    key: header.key,
                    target: edge.target.clone(),
                })
                .collect()
        };
        match frame.shell {
            QbShapeShell::Node { kinds, tests, bind } => Self {
                node_kinds: kinds,
                node_tests: tests,
                node_edges: edges,
                node_bind: bind,
            },
            QbShapeShell::Element { .. }
            | QbShapeShell::Token { .. }
            | QbShapeShell::File { .. } => Self {
                node_kinds: KindSelection::Any,
                node_tests: Vec::new(),
                node_edges: edges,
                node_bind: CaptureBinding::Anonymous,
            },
        }
    }
}

impl Clone for ElementAnchor {
    fn clone(&self) -> Self {
        let frame = QbShapeBuildFrame::from(self);
        let edges: Vec<ContextEdge> = if self.element_edges.is_empty() {
            Vec::new()
        } else {
            frame
                .edge_headers
                .into_iter()
                .zip(self.element_edges.iter())
                .map(|(header, edge)| ContextEdge {
                    axis: header.axis,
                    path: header.path,
                    seal: header.seal,
                    key: header.key,
                    target: edge.target.clone(),
                })
                .collect()
        };
        match frame.shell {
            QbShapeShell::Element { kinds, tests, bind } => Self {
                element_kinds: kinds,
                element_tests: tests,
                element_edges: edges,
                element_bind: bind,
            },
            QbShapeShell::Node { .. } | QbShapeShell::Token { .. } | QbShapeShell::File { .. } => {
                Self {
                    element_kinds: KindSelection::Any,
                    element_tests: Vec::new(),
                    element_edges: edges,
                    element_bind: CaptureBinding::Anonymous,
                }
            }
        }
    }
}

impl Clone for TokenAnchor {
    fn clone(&self) -> Self {
        let frame = QbShapeBuildFrame::from(self);
        let edges: Vec<ContextEdge> = if self.token_edges.is_empty() {
            Vec::new()
        } else {
            frame
                .edge_headers
                .into_iter()
                .zip(self.token_edges.iter())
                .map(|(header, edge)| ContextEdge {
                    axis: header.axis,
                    path: header.path,
                    seal: header.seal,
                    key: header.key,
                    target: edge.target.clone(),
                })
                .collect()
        };
        match frame.shell {
            QbShapeShell::Token { kinds, tests, bind } => Self {
                token_kinds: kinds,
                token_tests: tests,
                token_edges: edges,
                token_bind: bind,
            },
            QbShapeShell::Node { .. }
            | QbShapeShell::Element { .. }
            | QbShapeShell::File { .. } => Self {
                token_kinds: KindSelection::Any,
                token_tests: Vec::new(),
                token_edges: edges,
                token_bind: CaptureBinding::Anonymous,
            },
        }
    }
}

impl Clone for FileAnchor {
    fn clone(&self) -> Self {
        let frame = QbShapeBuildFrame::from(self);
        let edges: Vec<ContextEdge> = if self.edges.is_empty() {
            Vec::new()
        } else {
            frame
                .edge_headers
                .into_iter()
                .zip(self.edges.iter())
                .map(|(header, edge)| ContextEdge {
                    axis: header.axis,
                    path: header.path,
                    seal: header.seal,
                    key: header.key,
                    target: edge.target.clone(),
                })
                .collect()
        };
        match frame.shell {
            QbShapeShell::File { tests, bind } => Self { tests, edges, bind },
            QbShapeShell::Node { .. }
            | QbShapeShell::Element { .. }
            | QbShapeShell::Token { .. } => Self {
                tests: Vec::new(),
                edges,
                bind: CaptureBinding::Anonymous,
            },
        }
    }
}

impl Clone for FactExpr {
    fn clone(&self) -> Self {
        if let QbFactCloneStep::Leaf(built) = QbFactCloneStep::from(self) {
            return built;
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut vals: Vec<Self> = Vec::with_capacity(8_usize);
        let mut series_out: Vec<FactSeries> = Vec::with_capacity(4_usize);
        work.push(QbFactCloneWork::VisitExpr(self));
        while let Some(step) = work.pop() {
            match step {
                QbFactCloneWork::VisitExpr(node) => match QbFactCloneStep::from(node) {
                    QbFactCloneStep::Leaf(built) => vals.push(built),
                    QbFactCloneStep::Unary(op, child) => {
                        work.push(QbFactCloneWork::MakeUnary(op));
                        work.push(QbFactCloneWork::VisitExpr(child));
                    }
                    QbFactCloneStep::Binary(op, lhs, rhs) => {
                        work.push(QbFactCloneWork::MakeBinary(op));
                        work.push(QbFactCloneWork::VisitExpr(rhs));
                        work.push(QbFactCloneWork::VisitExpr(lhs));
                    }
                    QbFactCloneStep::Tuple(count, items) => {
                        work.push(QbFactCloneWork::MakeTuple(count));
                        work.extend(items.iter().rev().map(QbFactCloneWork::VisitExpr));
                    }
                    QbFactCloneStep::SeriesWrap(op, inner) => {
                        work.push(QbFactCloneWork::MakeSeriesWrap(op));
                        work.push(QbFactCloneWork::VisitSeries(inner));
                    }
                },
                QbFactCloneWork::VisitSeries(node) => match QbFactSeriesCloneStep::from(node) {
                    QbFactSeriesCloneStep::Leaf(built) => series_out.push(built),
                    QbFactSeriesCloneStep::Binary(op, lhs, rhs) => {
                        work.push(QbFactCloneWork::MakeBinarySeries(op));
                        work.push(QbFactCloneWork::VisitSeries(rhs));
                        work.push(QbFactCloneWork::VisitSeries(lhs));
                    }
                    QbFactSeriesCloneStep::Value(inner) => {
                        work.push(QbFactCloneWork::MakeSeriesValue);
                        work.push(QbFactCloneWork::VisitExpr(inner));
                    }
                },
                QbFactCloneWork::MakeUnary(op) => {
                    if let Some(inner) = vals.pop() {
                        vals.push(Self::from(QbUnaryFactBuild { op, inner }));
                    }
                }
                QbFactCloneWork::MakeBinary(op) => {
                    if let (Some(rhs), Some(lhs)) = (vals.pop(), vals.pop()) {
                        vals.push(match op {
                            QbBinaryFactFrame::Concat => Self::Concat(Box::new(lhs), Box::new(rhs)),
                            QbBinaryFactFrame::Add => Self::Add(Box::new(lhs), Box::new(rhs)),
                            QbBinaryFactFrame::Subtract => {
                                Self::Subtract(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                QbFactCloneWork::MakeTuple(count) => {
                    let base = vals.len().saturating_sub(count);
                    let items = vals.split_off(base);
                    vals.push(Self::Tuple(items));
                }
                QbFactCloneWork::MakeSeriesWrap(op) => {
                    if let Some(inner) = series_out.pop() {
                        vals.push(match op {
                            QbFactSeriesWrapFrame::Maximum => Self::Maximum(inner),
                            QbFactSeriesWrapFrame::DistinctCount => Self::DistinctCount(inner),
                        });
                    }
                }
                QbFactCloneWork::MakeBinarySeries(op) => {
                    if let (Some(rhs), Some(lhs)) = (series_out.pop(), series_out.pop()) {
                        series_out.push(match op {
                            QbBinaryFactSeriesFrame::Difference => {
                                FactSeries::Difference(Box::new(lhs), Box::new(rhs))
                            }
                            QbBinaryFactSeriesFrame::PriorMax => {
                                FactSeries::PriorMax(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                QbFactCloneWork::MakeSeriesValue => {
                    if let Some(inner) = vals.pop() {
                        series_out.push(FactSeries::Value(Box::new(inner)));
                    }
                }
            }
        }
        match vals.pop() {
            Some(built) => built,
            None => Self::Number(QueryInt(0_i64)),
        }
    }
}

impl Clone for FactSeries {
    fn clone(&self) -> Self {
        if let QbFactSeriesCloneStep::Leaf(built) = QbFactSeriesCloneStep::from(self) {
            return built;
        }
        let mut work = Vec::with_capacity(8_usize);
        let mut vals: Vec<FactExpr> = Vec::with_capacity(4_usize);
        let mut series_out: Vec<Self> = Vec::with_capacity(8_usize);
        work.push(QbFactCloneWork::VisitSeries(self));
        while let Some(step) = work.pop() {
            match step {
                QbFactCloneWork::VisitExpr(node) => match QbFactCloneStep::from(node) {
                    QbFactCloneStep::Leaf(built) => vals.push(built),
                    QbFactCloneStep::Unary(op, child) => {
                        work.push(QbFactCloneWork::MakeUnary(op));
                        work.push(QbFactCloneWork::VisitExpr(child));
                    }
                    QbFactCloneStep::Binary(op, lhs, rhs) => {
                        work.push(QbFactCloneWork::MakeBinary(op));
                        work.push(QbFactCloneWork::VisitExpr(rhs));
                        work.push(QbFactCloneWork::VisitExpr(lhs));
                    }
                    QbFactCloneStep::Tuple(count, items) => {
                        work.push(QbFactCloneWork::MakeTuple(count));
                        work.extend(items.iter().rev().map(QbFactCloneWork::VisitExpr));
                    }
                    QbFactCloneStep::SeriesWrap(op, inner) => {
                        work.push(QbFactCloneWork::MakeSeriesWrap(op));
                        work.push(QbFactCloneWork::VisitSeries(inner));
                    }
                },
                QbFactCloneWork::VisitSeries(node) => match QbFactSeriesCloneStep::from(node) {
                    QbFactSeriesCloneStep::Leaf(built) => series_out.push(built),
                    QbFactSeriesCloneStep::Binary(op, lhs, rhs) => {
                        work.push(QbFactCloneWork::MakeBinarySeries(op));
                        work.push(QbFactCloneWork::VisitSeries(rhs));
                        work.push(QbFactCloneWork::VisitSeries(lhs));
                    }
                    QbFactSeriesCloneStep::Value(inner) => {
                        work.push(QbFactCloneWork::MakeSeriesValue);
                        work.push(QbFactCloneWork::VisitExpr(inner));
                    }
                },
                QbFactCloneWork::MakeUnary(op) => {
                    if let Some(inner) = vals.pop() {
                        vals.push(FactExpr::from(QbUnaryFactBuild { op, inner }));
                    }
                }
                QbFactCloneWork::MakeBinary(op) => {
                    if let (Some(rhs), Some(lhs)) = (vals.pop(), vals.pop()) {
                        vals.push(match op {
                            QbBinaryFactFrame::Concat => {
                                FactExpr::Concat(Box::new(lhs), Box::new(rhs))
                            }
                            QbBinaryFactFrame::Add => FactExpr::Add(Box::new(lhs), Box::new(rhs)),
                            QbBinaryFactFrame::Subtract => {
                                FactExpr::Subtract(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                QbFactCloneWork::MakeTuple(count) => {
                    let base = vals.len().saturating_sub(count);
                    let items = vals.split_off(base);
                    vals.push(FactExpr::Tuple(items));
                }
                QbFactCloneWork::MakeSeriesWrap(op) => {
                    if let Some(inner) = series_out.pop() {
                        vals.push(match op {
                            QbFactSeriesWrapFrame::Maximum => FactExpr::Maximum(inner),
                            QbFactSeriesWrapFrame::DistinctCount => FactExpr::DistinctCount(inner),
                        });
                    }
                }
                QbFactCloneWork::MakeBinarySeries(op) => {
                    if let (Some(rhs), Some(lhs)) = (series_out.pop(), series_out.pop()) {
                        series_out.push(match op {
                            QbBinaryFactSeriesFrame::Difference => {
                                Self::Difference(Box::new(lhs), Box::new(rhs))
                            }
                            QbBinaryFactSeriesFrame::PriorMax => {
                                Self::PriorMax(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
                QbFactCloneWork::MakeSeriesValue => {
                    if let Some(inner) = vals.pop() {
                        series_out.push(Self::Value(Box::new(inner)));
                    }
                }
            }
        }
        match series_out.pop() {
            Some(built) => built,
            None => Self::Value(Box::new(FactExpr::Number(QueryInt(0_i64)))),
        }
    }
}

impl Clone for CompareValueExpr {
    fn clone(&self) -> Self {
        let mut frames = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        frames.push(QbCmpExprCloneWork::Visit(self));
        while let Some(frame) = frames.pop() {
            match frame {
                QbCmpExprCloneWork::Visit(node) => match QbCmpExprStep::from(node) {
                    QbCmpExprStep::Leaf(built) => out.push(built),
                    QbCmpExprStep::Tuple(items) => {
                        frames.push(QbCmpExprCloneWork::MakeTuple(items.len()));
                        frames.extend(items.iter().rev().map(QbCmpExprCloneWork::Visit));
                    }
                    QbCmpExprStep::Unary(op, inner) => {
                        frames.push(QbCmpExprCloneWork::MakeUnary(op));
                        frames.push(QbCmpExprCloneWork::Visit(inner));
                    }
                    QbCmpExprStep::UnaryArg(arg, inner) => {
                        frames.push(QbCmpExprCloneWork::MakeUnaryArg(arg));
                        frames.push(QbCmpExprCloneWork::Visit(inner));
                    }
                    QbCmpExprStep::Binary(op, lhs, rhs) => {
                        frames.push(QbCmpExprCloneWork::MakeBinary(op));
                        frames.push(QbCmpExprCloneWork::Visit(rhs));
                        frames.push(QbCmpExprCloneWork::Visit(lhs));
                    }
                },
                QbCmpExprCloneWork::MakeTuple(count) => {
                    let base = out.len().saturating_sub(count);
                    let items = out.split_off(base);
                    out.push(Self::Tuple(items));
                }
                QbCmpExprCloneWork::MakeUnary(op) => {
                    if let Some(inner) = out.pop() {
                        out.push(match op {
                            QbCmpUnaryOp::Lower => Self::Lower(Box::new(inner)),
                            QbCmpUnaryOp::CharLen => Self::CharLen(Box::new(inner)),
                            QbCmpUnaryOp::NaturalKey => Self::NaturalKey(Box::new(inner)),
                        });
                    }
                }
                QbCmpExprCloneWork::MakeUnaryArg(arg) => {
                    if let Some(inner) = out.pop() {
                        out.push(match arg {
                            QbCmpUnaryArg::Capture(re) => Self::Capture(Box::new(inner), re),
                            QbCmpUnaryArg::StripPrefix(lit) => {
                                Self::StripPrefix(Box::new(inner), lit)
                            }
                            QbCmpUnaryArg::StripSuffix(lit) => {
                                Self::StripSuffix(Box::new(inner), lit)
                            }
                        });
                    }
                }
                QbCmpExprCloneWork::MakeBinary(op) => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(match op {
                            QbCmpBinaryOp::Concat => Self::Concat(Box::new(lhs), Box::new(rhs)),
                            QbCmpBinaryOp::Add => Self::Add(Box::new(lhs), Box::new(rhs)),
                            QbCmpBinaryOp::Subtract => Self::Subtract(Box::new(lhs), Box::new(rhs)),
                        });
                    }
                }
            }
        }
        match out.pop() {
            Some(built) => built,
            None => Self::Number(QueryInt(0_i64)),
        }
    }
}

impl Clone for ComparePredSpec {
    fn clone(&self) -> Self {
        let mut frames = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        frames.push(QbCmpPredCloneWork::Visit(self));
        while let Some(frame) = frames.pop() {
            match frame {
                QbCmpPredCloneWork::Visit(node) => match QbCmpPredStep::from(node) {
                    QbCmpPredStep::Leaf(built) => out.push(built),
                    QbCmpPredStep::And(lhs, rhs) => {
                        frames.extend([
                            QbCmpPredCloneWork::MakeAnd,
                            QbCmpPredCloneWork::Visit(rhs),
                            QbCmpPredCloneWork::Visit(lhs),
                        ]);
                    }
                    QbCmpPredStep::Or(lhs, rhs) => {
                        frames.extend([
                            QbCmpPredCloneWork::MakeOr,
                            QbCmpPredCloneWork::Visit(rhs),
                            QbCmpPredCloneWork::Visit(lhs),
                        ]);
                    }
                    QbCmpPredStep::NotExists(binding, pred) => {
                        frames.extend([
                            QbCmpPredCloneWork::MakeNotExists(binding),
                            QbCmpPredCloneWork::Visit(pred),
                        ]);
                    }
                    QbCmpPredStep::Exists(binding, pred) => {
                        frames.extend([
                            QbCmpPredCloneWork::MakeExists(binding),
                            QbCmpPredCloneWork::Visit(pred),
                        ]);
                    }
                    QbCmpPredStep::Count(hdr, pred) => {
                        frames.extend([
                            QbCmpPredCloneWork::MakeCount(hdr),
                            QbCmpPredCloneWork::Visit(pred),
                        ]);
                    }
                },
                QbCmpPredCloneWork::MakeAnd => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::And(Box::new(lhs), Box::new(rhs)));
                    }
                }
                QbCmpPredCloneWork::MakeOr => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Or(Box::new(lhs), Box::new(rhs)));
                    }
                }
                QbCmpPredCloneWork::MakeNotExists(binding) => {
                    if let Some(predicate) = out.pop() {
                        out.push(Self::NotExists {
                            binding,
                            predicate: Box::new(predicate),
                        });
                    }
                }
                QbCmpPredCloneWork::MakeExists(binding) => {
                    if let Some(predicate) = out.pop() {
                        out.push(Self::Exists {
                            binding,
                            predicate: Box::new(predicate),
                        });
                    }
                }
                QbCmpPredCloneWork::MakeCount(hdr) => {
                    if let Some(predicate) = out.pop() {
                        out.push(Self::Count {
                            binding: hdr.binding,
                            distinct: hdr.distinct,
                            predicate: Box::new(predicate),
                            comparison: hdr.comparison,
                            rhs: hdr.rhs,
                        });
                    }
                }
            }
        }
        match out.pop() {
            Some(built) => built,
            None => Self::True,
        }
    }
}

impl Drop for LineEdge {
    fn drop(&mut self) {
        if self.target.edges.is_empty() {
            return;
        }
        let mut stack: Vec<Self> = Vec::with_capacity(self.target.edges.len());
        stack.append(&mut self.target.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

impl Drop for LineAnchor {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<LineEdge> = Vec::with_capacity(self.edges.len());
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

impl Drop for ContextEdge {
    fn drop(&mut self) {
        let mut stack: Vec<Self> = Vec::with_capacity(8_usize);
        match &mut self.target {
            Shape::Node(a) => stack.append(&mut a.node_edges),
            Shape::Element(a) => stack.append(&mut a.element_edges),
            Shape::Token(a) => stack.append(&mut a.token_edges),
            Shape::File(a) => stack.append(&mut a.edges),
            Shape::Line(_) => return,
        }
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Node(a) => stack.append(&mut a.node_edges),
                Shape::Element(a) => stack.append(&mut a.element_edges),
                Shape::Token(a) => stack.append(&mut a.token_edges),
                Shape::File(a) => stack.append(&mut a.edges),
                Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for NodeAnchor {
    fn drop(&mut self) {
        if self.node_edges.is_empty() {
            return;
        }
        let mut stack: Vec<ContextEdge> = Vec::with_capacity(self.node_edges.len());
        stack.append(&mut self.node_edges);
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Node(a) => stack.append(&mut a.node_edges),
                Shape::Element(a) => stack.append(&mut a.element_edges),
                Shape::Token(a) => stack.append(&mut a.token_edges),
                Shape::File(a) => stack.append(&mut a.edges),
                Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for ElementAnchor {
    fn drop(&mut self) {
        if self.element_edges.is_empty() {
            return;
        }
        let mut stack: Vec<ContextEdge> = Vec::with_capacity(self.element_edges.len());
        stack.append(&mut self.element_edges);
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Node(a) => stack.append(&mut a.node_edges),
                Shape::Element(a) => stack.append(&mut a.element_edges),
                Shape::Token(a) => stack.append(&mut a.token_edges),
                Shape::File(a) => stack.append(&mut a.edges),
                Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for TokenAnchor {
    fn drop(&mut self) {
        if self.token_edges.is_empty() {
            return;
        }
        let mut stack: Vec<ContextEdge> = Vec::with_capacity(self.token_edges.len());
        stack.append(&mut self.token_edges);
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Node(a) => stack.append(&mut a.node_edges),
                Shape::Element(a) => stack.append(&mut a.element_edges),
                Shape::Token(a) => stack.append(&mut a.token_edges),
                Shape::File(a) => stack.append(&mut a.edges),
                Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for FileAnchor {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<ContextEdge> = Vec::with_capacity(self.edges.len());
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Shape::Node(a) => stack.append(&mut a.node_edges),
                Shape::Element(a) => stack.append(&mut a.element_edges),
                Shape::Token(a) => stack.append(&mut a.token_edges),
                Shape::File(a) => stack.append(&mut a.edges),
                Shape::Line(_) => {}
            }
        }
    }
}

impl Drop for Shape {
    fn drop(&mut self) {
        let mut stack: Vec<ContextEdge> = Vec::with_capacity(8_usize);
        match self {
            Self::Node(a) => stack.append(&mut a.node_edges),
            Self::Element(a) => stack.append(&mut a.element_edges),
            Self::Token(a) => stack.append(&mut a.token_edges),
            Self::File(a) => stack.append(&mut a.edges),
            Self::Line(a) => {
                if !a.edges.is_empty() {
                    let mut line_stack = Vec::with_capacity(a.edges.len());
                    line_stack.append(&mut a.edges);
                    while let Some(mut edge) = line_stack.pop() {
                        line_stack.append(&mut edge.target.edges);
                    }
                }
                return;
            }
        }
        while let Some(mut edge) = stack.pop() {
            match &mut edge.target {
                Self::Node(a) => stack.append(&mut a.node_edges),
                Self::Element(a) => stack.append(&mut a.element_edges),
                Self::Token(a) => stack.append(&mut a.token_edges),
                Self::File(a) => stack.append(&mut a.edges),
                Self::Line(_) => {}
            }
        }
    }
}

impl Drop for FactExpr {
    fn drop(&mut self) {
        let trivial = match self {
            Self::Tuple(items) => items.is_empty(),
            Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::Lower(inner)
            | Self::NaturalKey(inner)
            | Self::CharLen(inner)
            | Self::CountMatches(inner, _)
            | Self::DistinctMatches(inner, _)
            | Self::FirstInFile(inner)
            | Self::PrevInFile(inner)
            | Self::PriorCountInFile(inner)
            | Self::CountInFile(inner) => matches!(**inner, Self::Number(_)),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                matches!(**lhs, Self::Number(_)) && matches!(**rhs, Self::Number(_))
            }
            Self::Maximum(series) | Self::DistinctCount(series) => {
                matches!(series, FactSeries::Start(_) | FactSeries::Column(..))
                    || matches!(series, FactSeries::Value(inner) if matches!(**inner, FactExpr::Number(_)))
            }
            Self::Path(_)
            | Self::Text(_)
            | Self::TextSet(_)
            | Self::TupleSet(_)
            | Self::Number(_)
            | Self::Read(..)
            | Self::Between(..)
            | Self::LeadingGap(_)
            | Self::TrailingGap(_)
            | Self::AncestorCount(..)
            | Self::ChildCount(..) => true,
        };
        if trivial {
            return;
        }
        let root = mem::replace(self, Self::Number(QueryInt(0_i64)));
        let mut stack = Vec::with_capacity(8_usize);
        stack.push(QbFactDropItem::Expr(root));
        while let Some(item) = stack.pop() {
            match QbFactUnpackedDrop::from(item) {
                QbFactUnpackedDrop::Leaf => {}
                QbFactUnpackedDrop::One(child) => stack.push(child),
                QbFactUnpackedDrop::Two(first, second) => {
                    stack.push(first);
                    stack.push(second);
                }
                QbFactUnpackedDrop::Many(items) => {
                    stack.extend(items.into_iter().map(QbFactDropItem::Expr));
                }
            }
        }
    }
}

impl Drop for FactSeries {
    fn drop(&mut self) {
        let trivial = match self {
            Self::Difference(lhs, rhs) | Self::PriorMax(lhs, rhs) => {
                let lhs_trivial = matches!(**lhs, Self::Start(_) | Self::Column(..))
                    || matches!(**lhs, Self::Value(ref e) if matches!(**e, FactExpr::Number(_)));
                let rhs_trivial = matches!(**rhs, Self::Start(_) | Self::Column(..))
                    || matches!(**rhs, Self::Value(ref e) if matches!(**e, FactExpr::Number(_)));
                lhs_trivial && rhs_trivial
            }
            Self::Value(inner) => matches!(**inner, FactExpr::Number(_)),
            Self::Start(_) | Self::Column(..) => true,
        };
        if trivial {
            return;
        }
        let root = mem::replace(
            self,
            Self::Value(Box::new(FactExpr::Number(QueryInt(0_i64)))),
        );
        let mut stack = Vec::with_capacity(8_usize);
        stack.push(QbFactDropItem::Series(root));
        while let Some(item) = stack.pop() {
            match QbFactUnpackedDrop::from(item) {
                QbFactUnpackedDrop::Leaf => {}
                QbFactUnpackedDrop::One(child) => stack.push(child),
                QbFactUnpackedDrop::Two(first, second) => {
                    stack.push(first);
                    stack.push(second);
                }
                QbFactUnpackedDrop::Many(items) => {
                    stack.extend(items.into_iter().map(QbFactDropItem::Expr));
                }
            }
        }
    }
}

impl Drop for CompareValueExpr {
    fn drop(&mut self) {
        let mut stack = match self {
            Self::Tuple(items) if !items.is_empty() => mem::take(items),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs)
                if !matches!(**lhs, Self::Number(_)) || !matches!(**rhs, Self::Number(_)) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **lhs, Self::Number(QueryInt(0_i64))));
                out.push(mem::replace(&mut **rhs, Self::Number(QueryInt(0_i64))));
                out
            }
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner)
                if !matches!(**inner, Self::Number(_)) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **inner, Self::Number(QueryInt(0_i64))));
                out
            }
            Self::Column { .. }
            | Self::Text(_)
            | Self::Number(_)
            | Self::TextSet(_)
            | Self::NumberSet(_)
            | Self::TupleSet(_)
            | Self::Tuple(_)
            | Self::Concat(..)
            | Self::Add(..)
            | Self::Subtract(..)
            | Self::Capture(..)
            | Self::Lower(_)
            | Self::StripPrefix(..)
            | Self::StripSuffix(..)
            | Self::CharLen(_)
            | Self::NaturalKey(_) => return,
        };
        while let Some(mut cur) = stack.pop() {
            match &mut cur {
                Self::Tuple(items) => stack.append(items),
                Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                    stack.push(mem::replace(&mut **lhs, Self::Number(QueryInt(0_i64))));
                    stack.push(mem::replace(&mut **rhs, Self::Number(QueryInt(0_i64))));
                }
                Self::Capture(inner, _)
                | Self::Lower(inner)
                | Self::StripPrefix(inner, _)
                | Self::StripSuffix(inner, _)
                | Self::CharLen(inner)
                | Self::NaturalKey(inner) => {
                    stack.push(mem::replace(&mut **inner, Self::Number(QueryInt(0_i64))));
                }
                Self::Column { .. }
                | Self::Text(_)
                | Self::Number(_)
                | Self::TextSet(_)
                | Self::NumberSet(_)
                | Self::TupleSet(_) => {}
            }
        }
    }
}

impl Drop for ComparePredSpec {
    fn drop(&mut self) {
        let mut stack = match self {
            Self::And(lhs, rhs) | Self::Or(lhs, rhs)
                if !matches!(**lhs, Self::True) || !matches!(**rhs, Self::True) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **lhs, Self::True));
                out.push(mem::replace(&mut **rhs, Self::True));
                out
            }
            Self::NotExists { predicate, .. }
            | Self::Exists { predicate, .. }
            | Self::Count { predicate, .. }
                if !matches!(**predicate, Self::True) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **predicate, Self::True));
                out
            }
            Self::True
            | Self::Compare { .. }
            | Self::Cyclic { .. }
            | Self::And(..)
            | Self::Or(..)
            | Self::NotExists { .. }
            | Self::Exists { .. }
            | Self::Count { .. } => return,
        };
        while let Some(mut cur) = stack.pop() {
            match &mut cur {
                Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                    stack.push(mem::replace(&mut **lhs, Self::True));
                    stack.push(mem::replace(&mut **rhs, Self::True));
                }
                Self::NotExists { predicate, .. }
                | Self::Exists { predicate, .. }
                | Self::Count { predicate, .. } => {
                    stack.push(mem::replace(&mut **predicate, Self::True));
                }
                Self::True | Self::Compare { .. } | Self::Cyclic { .. } => {}
            }
        }
    }
}
