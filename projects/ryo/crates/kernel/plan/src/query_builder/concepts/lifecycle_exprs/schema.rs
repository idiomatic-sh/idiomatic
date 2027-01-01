//! Stack-independent total iterative `Clone` and strictly zero-allocation `Drop` implementations for recursive expression and predicate types.

use crate::query_builder::concepts::lifecycle_frames::schema::{
    QbBinaryFactBuild, QbBinaryFactFrame, QbBinaryFactSeriesFrame, QbBinarySeriesBuild, QbCapBuf,
    QbCmpBinaryOp, QbCmpCountHeader, QbCmpExprStep, QbCmpPredStep, QbCmpUnaryArg, QbCmpUnaryOp,
    QbFactCloneStep, QbFactSeriesCloneStep, QbFactSeriesWrapFrame, QbSeriesWrapBuild,
    QbUnaryFactBuild, QbUnaryFactFrame,
};
use crate::query_builder::schema::{CompareBindingSpec, ComparePredSpec, CompareValueExpr};
use crate::query_builder::types::FactExpr;
use crate::query_builder::types::FactSeries;

/// Binary continuation frame for `FactSeries` inside iterative cloning.
enum QbSeriesBinCont<'a> {
    /// Finished LHS; visit RHS next.
    Lhs(QbBinaryFactSeriesFrame, &'a FactSeries),
    /// Finished RHS; combine with cloned LHS.
    Rhs(QbBinaryFactSeriesFrame, FactSeries),
}

/// Continuation frame for total iterative `FactExpr::clone`.
enum QbFactExprCont<'a> {
    /// Wrap the returned `FactExpr` with a unary constructor.
    Unary(QbUnaryFactFrame),
    /// Finished LHS of a binary `FactExpr`; visit RHS next.
    BinLhs(QbBinaryFactFrame, &'a FactExpr),
    /// Finished RHS of a binary `FactExpr`; combine with cloned LHS.
    BinRhs(QbBinaryFactFrame, FactExpr),
    /// Collect cloned tuple items sequentially.
    Tuple {
        /// Cloned tuple items completed so far.
        done: Vec<FactExpr>,
        /// Remaining tuple items to clone.
        rest: &'a [FactExpr],
    },
    /// Wrap the returned `FactExpr` into `FactSeries::Value` and resume enclosing series ops.
    SeriesValue {
        /// Enclosing `Maximum` / `DistinctCount` wrapper.
        wrap: QbFactSeriesWrapFrame,
        /// Pending binary series continuations for the enclosing series expression.
        ops: Vec<QbSeriesBinCont<'a>>,
    },
}

/// Active step for total iterative `FactExpr::clone`.
enum QbFactExprStep<'a> {
    /// Descend into a `FactExpr`.
    VisitExpr(&'a FactExpr),
    /// Return a finished `FactExpr` to `expr_conts` (or return root when empty).
    ReturnExpr(FactExpr),
    /// Descend into a `FactSeries` bounded by its enclosing wrapper and local binary stack.
    VisitSeries {
        /// Series node being visited.
        node: &'a FactSeries,
        /// Enclosing `Maximum` / `DistinctCount` wrapper.
        wrap: QbFactSeriesWrapFrame,
        /// Local binary series continuations.
        ops: Vec<QbSeriesBinCont<'a>>,
    },
    /// Return a finished `FactSeries` to `ops` (or wrap into `ReturnExpr` when `ops` is empty).
    ReturnSeries {
        /// Completed cloned `FactSeries`.
        built: FactSeries,
        /// Enclosing `Maximum` / `DistinctCount` wrapper.
        wrap: QbFactSeriesWrapFrame,
        /// Remaining local binary series continuations.
        ops: Vec<QbSeriesBinCont<'a>>,
    },
}

/// Local expression continuation frame used inside total iterative `FactSeries::clone`.
enum QbLocalExprCont<'a> {
    /// Wrap the returned `FactExpr` with a unary constructor.
    Unary(QbUnaryFactFrame),
    /// Finished LHS of a binary `FactExpr`; visit RHS next.
    BinLhs(QbBinaryFactFrame, &'a FactExpr),
    /// Finished RHS of a binary `FactExpr`; combine with cloned LHS.
    BinRhs(QbBinaryFactFrame, FactExpr),
    /// Collect cloned tuple items sequentially.
    Tuple {
        /// Cloned tuple items completed so far.
        done: Vec<FactExpr>,
        /// Remaining tuple items to clone.
        rest: &'a [FactExpr],
    },
}

/// Outer continuation frame for total iterative `FactSeries::clone`.
enum QbFactSeriesCont<'a> {
    /// Finished LHS of a binary `FactSeries`; visit RHS next.
    BinLhs(QbBinaryFactSeriesFrame, &'a FactSeries),
    /// Finished RHS of a binary `FactSeries`; combine with cloned LHS.
    BinRhs(QbBinaryFactSeriesFrame, FactSeries),
    /// Wrap the returned `FactSeries` into `FactExpr::Maximum`/`DistinctCount` and resume `expr_ops`.
    Wrap {
        /// Enclosing wrapper kind.
        wrap: QbFactSeriesWrapFrame,
        /// Local expression continuations suspended when entering this series.
        expr_ops: Vec<QbLocalExprCont<'a>>,
    },
}

/// Active step for total iterative `FactSeries::clone`.
enum QbFactSeriesStep<'a> {
    /// Descend into a `FactSeries`.
    VisitSeries(&'a FactSeries),
    /// Return a finished `FactSeries` to `series_conts` (or return root when empty).
    ReturnSeries(FactSeries),
    /// Descend into a `FactExpr` inside `FactSeries::Value` with its local expression stack.
    VisitExpr {
        /// Expression node being visited.
        node: &'a FactExpr,
        /// Local expression continuations.
        expr_ops: Vec<QbLocalExprCont<'a>>,
    },
    /// Return a finished `FactExpr` to `expr_ops` (or wrap into `FactSeries::Value` when empty).
    ReturnExpr {
        /// Completed cloned `FactExpr`.
        built: FactExpr,
        /// Remaining local expression continuations.
        expr_ops: Vec<QbLocalExprCont<'a>>,
    },
}

/// Continuation frame for total iterative `CompareValueExpr::clone`.
enum QbCmpExprCont<'a> {
    /// Collect cloned tuple elements sequentially.
    Tuple {
        /// Cloned items completed so far.
        done: Vec<CompareValueExpr>,
        /// Remaining items to clone.
        rest: &'a [CompareValueExpr],
    },
    /// Wrap the returned `CompareValueExpr` in a unary op.
    Unary(QbCmpUnaryOp),
    /// Wrap the returned `CompareValueExpr` in a unary op with payload.
    UnaryArg(QbCmpUnaryArg),
    /// Finished LHS of a binary `CompareValueExpr`; visit RHS next.
    BinLhs(QbCmpBinaryOp, &'a CompareValueExpr),
    /// Finished RHS of a binary `CompareValueExpr`; combine with cloned LHS.
    BinRhs(QbCmpBinaryOp, CompareValueExpr),
}

/// Active step for total iterative `CompareValueExpr::clone`.
enum QbCmpExprMachineStep<'a> {
    /// Descend into `expr`.
    Visit(&'a CompareValueExpr),
    /// Return a finished `CompareValueExpr` to `conts` (or return root when empty).
    Return(CompareValueExpr),
}

/// Continuation frame for total iterative `ComparePredSpec::clone`.
enum QbCmpPredCont<'a> {
    /// Finished LHS of `And`; visit RHS next.
    AndLhs(&'a ComparePredSpec),
    /// Finished RHS of `And`; combine with cloned LHS.
    AndRhs(ComparePredSpec),
    /// Finished LHS of `Or`; visit RHS next.
    OrLhs(&'a ComparePredSpec),
    /// Finished RHS of `Or`; combine with cloned LHS.
    OrRhs(ComparePredSpec),
    /// Wrap the returned predicate in `NotExists`.
    NotExists(CompareBindingSpec),
    /// Wrap the returned predicate in `Exists`.
    Exists(CompareBindingSpec),
    /// Wrap the returned predicate in `Count`.
    Count(Box<QbCmpCountHeader>),
}

/// Active step for total iterative `ComparePredSpec::clone`.
enum QbCmpPredMachineStep<'a> {
    /// Descend into `pred`.
    Visit(&'a ComparePredSpec),
    /// Return a finished `ComparePredSpec` to `conts` (or return root when empty).
    Return(ComparePredSpec),
}

impl Clone for FactExpr {
    fn clone(&self) -> Self {
        if let QbFactCloneStep::Leaf(built) = QbFactCloneStep::from(self) {
            return built;
        }
        let mut expr_conts: Vec<QbFactExprCont<'_>> = Vec::with_capacity(8_usize);
        let mut step = QbFactExprStep::VisitExpr(self);
        loop {
            step = match step {
                QbFactExprStep::VisitExpr(node) => match QbFactCloneStep::from(node) {
                    QbFactCloneStep::Leaf(built) => QbFactExprStep::ReturnExpr(built),
                    QbFactCloneStep::Unary(op, child) => {
                        expr_conts.push(QbFactExprCont::Unary(op));
                        QbFactExprStep::VisitExpr(child)
                    }
                    QbFactCloneStep::Binary(op, lhs, rhs) => {
                        expr_conts.push(QbFactExprCont::BinLhs(op, rhs));
                        QbFactExprStep::VisitExpr(lhs)
                    }
                    QbFactCloneStep::Tuple(count, items) => {
                        if let Some((first, rest)) = items.split_first() {
                            expr_conts.push(QbFactExprCont::Tuple {
                                done: QbCapBuf::from(count).0,
                                rest,
                            });
                            QbFactExprStep::VisitExpr(first)
                        } else {
                            QbFactExprStep::ReturnExpr(Self::Tuple(QbCapBuf::from(0_usize).0))
                        }
                    }
                    QbFactCloneStep::SeriesWrap(wrap, inner) => QbFactExprStep::VisitSeries {
                        node: inner,
                        wrap,
                        ops: QbCapBuf::from(0_usize).0,
                    },
                },
                QbFactExprStep::ReturnExpr(built) => {
                    let Some(cont) = expr_conts.pop() else {
                        return built;
                    };
                    match cont {
                        QbFactExprCont::Unary(op) => {
                            QbFactExprStep::ReturnExpr(Self::from(QbUnaryFactBuild {
                                op,
                                inner: built,
                            }))
                        }
                        QbFactExprCont::BinLhs(op, rhs) => {
                            expr_conts.push(QbFactExprCont::BinRhs(op, built));
                            QbFactExprStep::VisitExpr(rhs)
                        }
                        QbFactExprCont::BinRhs(op, lhs) => QbFactExprStep::ReturnExpr(Self::from(
                            QbBinaryFactBuild(op, lhs, built),
                        )),
                        QbFactExprCont::Tuple { mut done, rest } => {
                            done.push(built);
                            if let Some((next, tail)) = rest.split_first() {
                                expr_conts.push(QbFactExprCont::Tuple { done, rest: tail });
                                QbFactExprStep::VisitExpr(next)
                            } else {
                                QbFactExprStep::ReturnExpr(Self::Tuple(done))
                            }
                        }
                        QbFactExprCont::SeriesValue { wrap, ops } => QbFactExprStep::ReturnSeries {
                            built: FactSeries::Value(Box::new(built)),
                            wrap,
                            ops,
                        },
                    }
                }
                QbFactExprStep::VisitSeries {
                    node,
                    wrap,
                    mut ops,
                } => match QbFactSeriesCloneStep::from(node) {
                    QbFactSeriesCloneStep::Leaf(built) => {
                        QbFactExprStep::ReturnSeries { built, wrap, ops }
                    }
                    QbFactSeriesCloneStep::Binary(op, lhs, rhs) => {
                        ops.push(QbSeriesBinCont::Lhs(op, rhs));
                        QbFactExprStep::VisitSeries {
                            node: lhs,
                            wrap,
                            ops,
                        }
                    }
                    QbFactSeriesCloneStep::Value(inner) => {
                        expr_conts.push(QbFactExprCont::SeriesValue { wrap, ops });
                        QbFactExprStep::VisitExpr(inner)
                    }
                },
                QbFactExprStep::ReturnSeries {
                    built,
                    wrap,
                    mut ops,
                } => match ops.pop() {
                    Some(QbSeriesBinCont::Lhs(op, rhs)) => {
                        ops.push(QbSeriesBinCont::Rhs(op, built));
                        QbFactExprStep::VisitSeries {
                            node: rhs,
                            wrap,
                            ops,
                        }
                    }
                    Some(QbSeriesBinCont::Rhs(op, lhs)) => QbFactExprStep::ReturnSeries {
                        built: FactSeries::from(QbBinarySeriesBuild(op, lhs, built)),
                        wrap,
                        ops,
                    },
                    None => QbFactExprStep::ReturnExpr(Self::from(QbSeriesWrapBuild(wrap, built))),
                },
            };
        }
    }
}

impl Clone for FactSeries {
    fn clone(&self) -> Self {
        if let QbFactSeriesCloneStep::Leaf(built) = QbFactSeriesCloneStep::from(self) {
            return built;
        }
        let mut series_conts: Vec<QbFactSeriesCont<'_>> = Vec::with_capacity(8_usize);
        let mut step = QbFactSeriesStep::VisitSeries(self);
        loop {
            step = match step {
                QbFactSeriesStep::VisitSeries(node) => match QbFactSeriesCloneStep::from(node) {
                    QbFactSeriesCloneStep::Leaf(built) => QbFactSeriesStep::ReturnSeries(built),
                    QbFactSeriesCloneStep::Binary(op, lhs, rhs) => {
                        series_conts.push(QbFactSeriesCont::BinLhs(op, rhs));
                        QbFactSeriesStep::VisitSeries(lhs)
                    }
                    QbFactSeriesCloneStep::Value(inner) => QbFactSeriesStep::VisitExpr {
                        node: inner,
                        expr_ops: QbCapBuf::from(0_usize).0,
                    },
                },
                QbFactSeriesStep::ReturnSeries(built) => {
                    let Some(cont) = series_conts.pop() else {
                        return built;
                    };
                    match cont {
                        QbFactSeriesCont::BinLhs(op, rhs) => {
                            series_conts.push(QbFactSeriesCont::BinRhs(op, built));
                            QbFactSeriesStep::VisitSeries(rhs)
                        }
                        QbFactSeriesCont::BinRhs(op, lhs) => QbFactSeriesStep::ReturnSeries(
                            Self::from(QbBinarySeriesBuild(op, lhs, built)),
                        ),
                        QbFactSeriesCont::Wrap { wrap, expr_ops } => QbFactSeriesStep::ReturnExpr {
                            built: FactExpr::from(QbSeriesWrapBuild(wrap, built)),
                            expr_ops,
                        },
                    }
                }
                QbFactSeriesStep::VisitExpr { node, mut expr_ops } => {
                    match QbFactCloneStep::from(node) {
                        QbFactCloneStep::Leaf(built) => {
                            QbFactSeriesStep::ReturnExpr { built, expr_ops }
                        }
                        QbFactCloneStep::Unary(op, child) => {
                            expr_ops.push(QbLocalExprCont::Unary(op));
                            QbFactSeriesStep::VisitExpr {
                                node: child,
                                expr_ops,
                            }
                        }
                        QbFactCloneStep::Binary(op, lhs, rhs) => {
                            expr_ops.push(QbLocalExprCont::BinLhs(op, rhs));
                            QbFactSeriesStep::VisitExpr {
                                node: lhs,
                                expr_ops,
                            }
                        }
                        QbFactCloneStep::Tuple(count, items) => {
                            if let Some((first, rest)) = items.split_first() {
                                expr_ops.push(QbLocalExprCont::Tuple {
                                    done: QbCapBuf::from(count).0,
                                    rest,
                                });
                                QbFactSeriesStep::VisitExpr {
                                    node: first,
                                    expr_ops,
                                }
                            } else {
                                QbFactSeriesStep::ReturnExpr {
                                    built: FactExpr::Tuple(QbCapBuf::from(0_usize).0),
                                    expr_ops,
                                }
                            }
                        }
                        QbFactCloneStep::SeriesWrap(wrap, inner) => {
                            series_conts.push(QbFactSeriesCont::Wrap { wrap, expr_ops });
                            QbFactSeriesStep::VisitSeries(inner)
                        }
                    }
                }
                QbFactSeriesStep::ReturnExpr {
                    built,
                    mut expr_ops,
                } => match expr_ops.pop() {
                    Some(QbLocalExprCont::Unary(op)) => QbFactSeriesStep::ReturnExpr {
                        built: FactExpr::from(QbUnaryFactBuild { op, inner: built }),
                        expr_ops,
                    },
                    Some(QbLocalExprCont::BinLhs(op, rhs)) => {
                        expr_ops.push(QbLocalExprCont::BinRhs(op, built));
                        QbFactSeriesStep::VisitExpr {
                            node: rhs,
                            expr_ops,
                        }
                    }
                    Some(QbLocalExprCont::BinRhs(op, lhs)) => QbFactSeriesStep::ReturnExpr {
                        built: FactExpr::from(QbBinaryFactBuild(op, lhs, built)),
                        expr_ops,
                    },
                    Some(QbLocalExprCont::Tuple { mut done, rest }) => {
                        done.push(built);
                        if let Some((next, tail)) = rest.split_first() {
                            expr_ops.push(QbLocalExprCont::Tuple { done, rest: tail });
                            QbFactSeriesStep::VisitExpr {
                                node: next,
                                expr_ops,
                            }
                        } else {
                            QbFactSeriesStep::ReturnExpr {
                                built: FactExpr::Tuple(done),
                                expr_ops,
                            }
                        }
                    }
                    None => QbFactSeriesStep::ReturnSeries(Self::Value(Box::new(built))),
                },
            };
        }
    }
}

impl Clone for CompareValueExpr {
    fn clone(&self) -> Self {
        if let QbCmpExprStep::Leaf(built) = QbCmpExprStep::from(self) {
            return built;
        }
        let mut conts: Vec<QbCmpExprCont<'_>> = Vec::with_capacity(8_usize);
        let mut step = QbCmpExprMachineStep::Visit(self);
        loop {
            step = match step {
                QbCmpExprMachineStep::Visit(node) => match QbCmpExprStep::from(node) {
                    QbCmpExprStep::Leaf(built) => QbCmpExprMachineStep::Return(built),
                    QbCmpExprStep::Tuple(items) => {
                        if let Some((first, rest)) = items.split_first() {
                            conts.push(QbCmpExprCont::Tuple {
                                done: QbCapBuf::from(items.len()).0,
                                rest,
                            });
                            QbCmpExprMachineStep::Visit(first)
                        } else {
                            QbCmpExprMachineStep::Return(Self::Tuple(QbCapBuf::from(0_usize).0))
                        }
                    }
                    QbCmpExprStep::Unary(op, inner) => {
                        conts.push(QbCmpExprCont::Unary(op));
                        QbCmpExprMachineStep::Visit(inner)
                    }
                    QbCmpExprStep::UnaryArg(arg, inner) => {
                        conts.push(QbCmpExprCont::UnaryArg(arg));
                        QbCmpExprMachineStep::Visit(inner)
                    }
                    QbCmpExprStep::Binary(op, lhs, rhs) => {
                        conts.push(QbCmpExprCont::BinLhs(op, rhs));
                        QbCmpExprMachineStep::Visit(lhs)
                    }
                },
                QbCmpExprMachineStep::Return(built) => {
                    let Some(cont) = conts.pop() else {
                        return built;
                    };
                    match cont {
                        QbCmpExprCont::Tuple { mut done, rest } => {
                            done.push(built);
                            if let Some((next, tail)) = rest.split_first() {
                                conts.push(QbCmpExprCont::Tuple { done, rest: tail });
                                QbCmpExprMachineStep::Visit(next)
                            } else {
                                QbCmpExprMachineStep::Return(Self::Tuple(done))
                            }
                        }
                        QbCmpExprCont::Unary(op) => QbCmpExprMachineStep::Return(match op {
                            QbCmpUnaryOp::Lower => Self::Lower(Box::new(built)),
                            QbCmpUnaryOp::CharLen => Self::CharLen(Box::new(built)),
                            QbCmpUnaryOp::NaturalKey => Self::NaturalKey(Box::new(built)),
                        }),
                        QbCmpExprCont::UnaryArg(arg) => QbCmpExprMachineStep::Return(match arg {
                            QbCmpUnaryArg::Capture(re) => Self::Capture(Box::new(built), re),
                            QbCmpUnaryArg::StripPrefix(lit) => {
                                Self::StripPrefix(Box::new(built), lit)
                            }
                            QbCmpUnaryArg::StripSuffix(lit) => {
                                Self::StripSuffix(Box::new(built), lit)
                            }
                        }),
                        QbCmpExprCont::BinLhs(op, rhs) => {
                            conts.push(QbCmpExprCont::BinRhs(op, built));
                            QbCmpExprMachineStep::Visit(rhs)
                        }
                        QbCmpExprCont::BinRhs(op, lhs) => QbCmpExprMachineStep::Return(match op {
                            QbCmpBinaryOp::Concat => Self::Concat(Box::new(lhs), Box::new(built)),
                            QbCmpBinaryOp::Add => Self::Add(Box::new(lhs), Box::new(built)),
                            QbCmpBinaryOp::Subtract => {
                                Self::Subtract(Box::new(lhs), Box::new(built))
                            }
                        }),
                    }
                }
            };
        }
    }
}

impl Clone for ComparePredSpec {
    fn clone(&self) -> Self {
        if let QbCmpPredStep::Leaf(built) = QbCmpPredStep::from(self) {
            return built;
        }
        let mut conts: Vec<QbCmpPredCont<'_>> = Vec::with_capacity(8_usize);
        let mut step = QbCmpPredMachineStep::Visit(self);
        loop {
            step = match step {
                QbCmpPredMachineStep::Visit(node) => match QbCmpPredStep::from(node) {
                    QbCmpPredStep::Leaf(built) => QbCmpPredMachineStep::Return(built),
                    QbCmpPredStep::And(lhs, rhs) => {
                        conts.push(QbCmpPredCont::AndLhs(rhs));
                        QbCmpPredMachineStep::Visit(lhs)
                    }
                    QbCmpPredStep::Or(lhs, rhs) => {
                        conts.push(QbCmpPredCont::OrLhs(rhs));
                        QbCmpPredMachineStep::Visit(lhs)
                    }
                    QbCmpPredStep::NotExists(binding, pred) => {
                        conts.push(QbCmpPredCont::NotExists(binding));
                        QbCmpPredMachineStep::Visit(pred)
                    }
                    QbCmpPredStep::Exists(binding, pred) => {
                        conts.push(QbCmpPredCont::Exists(binding));
                        QbCmpPredMachineStep::Visit(pred)
                    }
                    QbCmpPredStep::Count(hdr, pred) => {
                        conts.push(QbCmpPredCont::Count(hdr));
                        QbCmpPredMachineStep::Visit(pred)
                    }
                },
                QbCmpPredMachineStep::Return(built) => {
                    let Some(cont) = conts.pop() else {
                        return built;
                    };
                    match cont {
                        QbCmpPredCont::AndLhs(rhs) => {
                            conts.push(QbCmpPredCont::AndRhs(built));
                            QbCmpPredMachineStep::Visit(rhs)
                        }
                        QbCmpPredCont::AndRhs(lhs) => {
                            QbCmpPredMachineStep::Return(Self::And(Box::new(lhs), Box::new(built)))
                        }
                        QbCmpPredCont::OrLhs(rhs) => {
                            conts.push(QbCmpPredCont::OrRhs(built));
                            QbCmpPredMachineStep::Visit(rhs)
                        }
                        QbCmpPredCont::OrRhs(lhs) => {
                            QbCmpPredMachineStep::Return(Self::Or(Box::new(lhs), Box::new(built)))
                        }
                        QbCmpPredCont::NotExists(binding) => {
                            QbCmpPredMachineStep::Return(Self::NotExists {
                                binding,
                                predicate: Box::new(built),
                            })
                        }
                        QbCmpPredCont::Exists(binding) => {
                            QbCmpPredMachineStep::Return(Self::Exists {
                                binding,
                                predicate: Box::new(built),
                            })
                        }
                        QbCmpPredCont::Count(hdr) => QbCmpPredMachineStep::Return(Self::Count {
                            binding: hdr.binding,
                            distinct: hdr.distinct,
                            predicate: Box::new(built),
                            comparison: hdr.comparison,
                            rhs: hdr.rhs,
                        }),
                    }
                }
            };
        }
    }
}
