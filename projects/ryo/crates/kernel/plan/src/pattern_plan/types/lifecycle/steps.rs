//! Single-node typed-zipper transition steps for iterative `StructuralMatch`, `MatchValue`, and `Series` cloning.

use super::super::{
    EdgeKey, EdgePath, MatchValue, Navigation, Seal, Series, StructuralEdge, StructuralMatch,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::slice;

/// Non-recursive metadata of one `StructuralEdge` preserved across iterative cloning.
pub(super) struct StructuralEdgeHeader {
    /// Navigation axis.
    pub(super) navigation: Navigation,
    /// Path specification.
    pub(super) through: EdgePath,
    /// Quantifier seal.
    pub(super) seal: Seal,
    /// Optional inferred equality key.
    pub(super) key: EdgeKey,
}

/// Typed zipper parent frame for iterative `StructuralMatch::clone`.
pub(super) struct MatchParentFrame<'a> {
    /// Partially constructed parent `StructuralMatch`.
    pub(super) node: StructuralMatch,
    /// Metadata of the currently cloning child edge.
    pub(super) header: StructuralEdgeHeader,
    /// Remaining outgoing edges of `node` after the active child.
    pub(super) rest_edges: slice::Iter<'a, StructuralEdge>,
}

/// Next step while advancing a `StructuralMatch` through its outgoing edges.
pub(super) enum MatchAdvance<'a> {
    /// Descend into `target` after pushing `parent` onto the zipper stack.
    Descend {
        /// Suspended parent frame awaiting `target`'s clone.
        parent: MatchParentFrame<'a>,
        /// Child shape to clone next.
        target: &'a StructuralMatch,
    },
    /// All edges of `node` are cloned and attached.
    Done(StructuralMatch),
}

/// Clone non-recursive fields of `shape`, pre-sizing its edge vector for iterative population.
pub(super) fn clone_match_shell(shape: &StructuralMatch) -> StructuralMatch {
    StructuralMatch {
        element: shape.element,
        kinds: Vec::from(shape.kinds.as_slice()),
        line_spatial: shape.line_spatial.clone(),
        tests: Vec::from(shape.tests.as_slice()),
        edges: Vec::with_capacity(shape.edges.len()),
        capture: shape.capture,
    }
}

/// Advance `node` to its next unvisited edge or completion.
pub(super) fn advance_match(
    node: StructuralMatch,
    mut rest_edges: slice::Iter<'_, StructuralEdge>,
) -> MatchAdvance<'_> {
    match rest_edges.next() {
        Some(edge) => MatchAdvance::Descend {
            parent: MatchParentFrame {
                node,
                header: StructuralEdgeHeader {
                    navigation: edge.navigation,
                    through: edge.through.clone(),
                    seal: edge.seal,
                    key: edge.key,
                },
                rest_edges,
            },
            target: &edge.target,
        },
        None => MatchAdvance::Done(node),
    }
}

/// Unary `MatchValue -> MatchValue` wrapper kind.
enum UnaryValOp {
    /// `MatchValue::StripPrefix`.
    StripPrefix(WordText),
    /// `MatchValue::StripSuffix`.
    StripSuffix(WordText),
    /// `MatchValue::Lower`.
    Lower,
    /// `MatchValue::NaturalKey`.
    NaturalKey,
    /// `MatchValue::CharLen`.
    CharLen,
    /// `MatchValue::CountMatches`.
    CountMatches(WordText),
    /// `MatchValue::DistinctMatches`.
    DistinctMatches(WordText),
    /// `MatchValue::FirstInFile`.
    FirstInFile,
    /// `MatchValue::PrevInFile`.
    PrevInFile,
    /// `MatchValue::PriorCountInFile`.
    PriorCountInFile,
    /// `MatchValue::CountInFile`.
    CountInFile,
}

/// Binary `(MatchValue, MatchValue) -> MatchValue` operator kind.
#[derive(Clone, Copy)]
enum BinaryValOp {
    /// `MatchValue::Concat`.
    Concat,
    /// `MatchValue::Add`.
    Add,
    /// `MatchValue::Subtract`.
    Subtract,
}

/// Wrapper converting a cloned `Series` into a `MatchValue`.
#[derive(Clone, Copy)]
enum SeriesToValOp {
    /// `MatchValue::Maximum`.
    Maximum,
    /// `MatchValue::DistinctCount`.
    DistinctCount,
}

/// Binary `(Series, Series) -> Series` operator kind.
#[derive(Clone, Copy)]
pub(super) enum BinarySeriesOp {
    /// `Series::Difference`.
    Difference,
    /// `Series::PriorMax`.
    PriorMax,
}

/// Binary `(Series, Series) -> Series` parent frame inside one `Series` subtree.
pub(super) enum InnerSeriesParent<'a> {
    /// Cloning the left series operand of `Difference` or `PriorMax`.
    BinaryLhs {
        /// Binary series operator kind.
        op: BinarySeriesOp,
        /// Right series operand awaiting cloning.
        rhs: &'a Series,
    },
    /// Cloning the right series operand of `Difference` or `PriorMax`.
    BinaryRhs {
        /// Binary series operator kind.
        op: BinarySeriesOp,
        /// Already-cloned left series operand.
        lhs: Box<Series>,
    },
}

/// Active `Series` subtree owned by a `MatchValue::Maximum` or `MatchValue::DistinctCount` wrapper.
pub(super) struct WrappedSeriesFrame<'a> {
    /// Enclosing `MatchValue` constructor waiting for this `Series` subtree.
    wrap_op: SeriesToValOp,
    /// Binary operator frames active within this `Series` subtree.
    inner_parents: Vec<InnerSeriesParent<'a>>,
}

/// Typed zipper parent frame awaiting a completed `MatchValue`.
enum ValParent<'a> {
    /// Cloning elements of `MatchValue::Tuple`.
    Tuple {
        /// Already-cloned leading elements.
        out: Vec<MatchValue>,
        /// Remaining elements after the active child.
        rest: slice::Iter<'a, MatchValue>,
    },
    /// Cloning the inner operand of a unary `MatchValue`.
    Unary(UnaryValOp),
    /// Cloning the left operand of a binary `MatchValue`.
    BinaryLhs {
        /// Binary operator kind.
        op: BinaryValOp,
        /// Right operand awaiting cloning.
        rhs: &'a MatchValue,
    },
    /// Cloning the right operand of a binary `MatchValue`.
    BinaryRhs {
        /// Binary operator kind.
        op: BinaryValOp,
        /// Already-cloned left operand.
        lhs: Box<MatchValue>,
    },
    /// Cloning the inner value of a `Series::Value` nested inside a `WrappedSeriesFrame`.
    ReturnToSeries(WrappedSeriesFrame<'a>),
}

/// Active state of a `MatchValue`-rooted typed zipper (zero impossible states, zero fallbacks).
pub(super) enum ValZipperStep<'a> {
    /// Enter and clone a `MatchValue`.
    EnterVal(&'a MatchValue),
    /// Deliver a completed `MatchValue` to the top `ValParent` (or return the cloned root).
    DeliverVal(MatchValue),
    /// Enter and clone a `Series` owned by `frame`.
    EnterSeries(&'a Series, WrappedSeriesFrame<'a>),
    /// Deliver a completed `Series` into `frame` (winding up to `DeliverVal` once `frame` empties).
    DeliverSeries(Series, WrappedSeriesFrame<'a>),
}

/// Single-step outcome of `ValZipper::advance`.
pub(super) enum ValZipperAdvance<'a> {
    /// Continue iterating with the next zipper step.
    Next(ValZipperStep<'a>),
    /// The root `MatchValue` has completed.
    Done(MatchValue),
}

/// Cohesive zipper parent stack for iterative `MatchValue` cloning.
pub(super) struct ValZipper<'a> {
    /// Suspended parent frames awaiting child clones.
    val_parents: Vec<ValParent<'a>>,
}

impl<'a> ValZipper<'a> {
    /// Create an empty zipper without eager heap allocation for leaf values.
    pub(super) const fn new() -> Self {
        Self {
            val_parents: Vec::new(),
        }
    }

    /// Push a parent frame, reserving initial slack once on first non-leaf descent.
    fn push_parent(&mut self, parent: ValParent<'a>) {
        if self.val_parents.is_empty() {
            self.val_parents.reserve(4_usize);
        }
        self.val_parents.push(parent);
    }

    /// Enter a compound `MatchValue`, pushing its typed parent frame and descending into its first child.
    fn enter_compound(&mut self, val: &'a MatchValue) -> ValZipperStep<'a> {
        match val {
            MatchValue::Tuple(items) => {
                let mut rest = items.iter();
                match rest.next() {
                    Some(first) => {
                        self.push_parent(ValParent::Tuple {
                            out: Vec::with_capacity(items.len()),
                            rest,
                        });
                        ValZipperStep::EnterVal(first)
                    }
                    None => ValZipperStep::DeliverVal(MatchValue::Tuple(Vec::new())),
                }
            }
            MatchValue::StripPrefix(inner, text) => {
                self.push_parent(ValParent::Unary(UnaryValOp::StripPrefix(text.clone())));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::StripSuffix(inner, text) => {
                self.push_parent(ValParent::Unary(UnaryValOp::StripSuffix(text.clone())));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::Lower(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::Lower));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::NaturalKey(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::NaturalKey));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::CharLen(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::CharLen));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::CountMatches(inner, text) => {
                self.push_parent(ValParent::Unary(UnaryValOp::CountMatches(text.clone())));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::DistinctMatches(inner, text) => {
                self.push_parent(ValParent::Unary(UnaryValOp::DistinctMatches(text.clone())));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::FirstInFile(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::FirstInFile));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::PrevInFile(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::PrevInFile));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::PriorCountInFile(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::PriorCountInFile));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::CountInFile(inner) => {
                self.push_parent(ValParent::Unary(UnaryValOp::CountInFile));
                ValZipperStep::EnterVal(inner)
            }
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                let op = if matches!(val, MatchValue::Concat(..)) {
                    BinaryValOp::Concat
                } else if matches!(val, MatchValue::Add(..)) {
                    BinaryValOp::Add
                } else {
                    BinaryValOp::Subtract
                };
                self.push_parent(ValParent::BinaryLhs { op, rhs });
                ValZipperStep::EnterVal(lhs)
            }
            MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                let wrap_op = if matches!(val, MatchValue::Maximum(_)) {
                    SeriesToValOp::Maximum
                } else {
                    SeriesToValOp::DistinctCount
                };
                ValZipperStep::EnterSeries(
                    series,
                    WrappedSeriesFrame {
                        wrap_op,
                        inner_parents: Vec::new(),
                    },
                )
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..) => ValZipperStep::EnterVal(val),
        }
    }

    /// Enter `val`, producing a cloned leaf directly or pushing a typed parent frame.
    pub(super) fn enter_val(&mut self, val: &'a MatchValue) -> ValZipperStep<'a> {
        match val {
            MatchValue::Path(query) => ValZipperStep::DeliverVal(MatchValue::Path(query.clone())),
            MatchValue::Bytes(word) => ValZipperStep::DeliverVal(MatchValue::Bytes(word.clone())),
            MatchValue::ByteSet(set) => ValZipperStep::DeliverVal(MatchValue::ByteSet(set.clone())),
            MatchValue::TupleSet(set) => {
                ValZipperStep::DeliverVal(MatchValue::TupleSet(set.clone()))
            }
            MatchValue::Number(num) => ValZipperStep::DeliverVal(MatchValue::Number(*num)),
            MatchValue::Read(slot, prop) => {
                ValZipperStep::DeliverVal(MatchValue::Read(*slot, *prop))
            }
            MatchValue::Between(lhs, rhs) => {
                ValZipperStep::DeliverVal(MatchValue::Between(*lhs, *rhs))
            }
            MatchValue::LeadingGap(slot) => {
                ValZipperStep::DeliverVal(MatchValue::LeadingGap(*slot))
            }
            MatchValue::TrailingGap(slot) => {
                ValZipperStep::DeliverVal(MatchValue::TrailingGap(*slot))
            }
            MatchValue::AncestorCount(slot, kinds) => ValZipperStep::DeliverVal(
                MatchValue::AncestorCount(*slot, Vec::from(kinds.as_slice())),
            ),
            MatchValue::ChildCount(slot, kinds) => ValZipperStep::DeliverVal(
                MatchValue::ChildCount(*slot, Vec::from(kinds.as_slice())),
            ),
            MatchValue::Tuple(_)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_)
            | MatchValue::Concat(..)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => self.enter_compound(val),
        }
    }

    /// Enter `series` owned by `frame`, pushing onto `frame.inner_parents` or transitioning to `EnterVal`.
    fn enter_wrapped_series(
        &mut self,
        series: &'a Series,
        mut frame: WrappedSeriesFrame<'a>,
    ) -> ValZipperStep<'a> {
        match series {
            Series::Start(slot) => ValZipperStep::DeliverSeries(Series::Start(*slot), frame),
            Series::Column(slot, prop) => {
                ValZipperStep::DeliverSeries(Series::Column(*slot, *prop), frame)
            }
            Series::Difference(lhs, rhs) => {
                frame.inner_parents.push(InnerSeriesParent::BinaryLhs {
                    op: BinarySeriesOp::Difference,
                    rhs,
                });
                ValZipperStep::EnterSeries(lhs, frame)
            }
            Series::PriorMax(lhs, rhs) => {
                frame.inner_parents.push(InnerSeriesParent::BinaryLhs {
                    op: BinarySeriesOp::PriorMax,
                    rhs,
                });
                ValZipperStep::EnterSeries(lhs, frame)
            }
            Series::Value(inner) => {
                self.push_parent(ValParent::ReturnToSeries(frame));
                ValZipperStep::EnterVal(inner)
            }
        }
    }

    /// Deliver a completed `MatchValue` to its `parent` frame.
    fn deliver_val(&mut self, parent: ValParent<'a>, built: MatchValue) -> ValZipperStep<'a> {
        match parent {
            ValParent::Tuple { mut out, mut rest } => {
                out.push(built);
                match rest.next() {
                    Some(next) => {
                        self.push_parent(ValParent::Tuple { out, rest });
                        ValZipperStep::EnterVal(next)
                    }
                    None => ValZipperStep::DeliverVal(MatchValue::Tuple(out)),
                }
            }
            ValParent::Unary(op) => ValZipperStep::DeliverVal(match op {
                UnaryValOp::StripPrefix(word) => MatchValue::StripPrefix(Box::new(built), word),
                UnaryValOp::StripSuffix(word) => MatchValue::StripSuffix(Box::new(built), word),
                UnaryValOp::Lower => MatchValue::Lower(Box::new(built)),
                UnaryValOp::NaturalKey => MatchValue::NaturalKey(Box::new(built)),
                UnaryValOp::CharLen => MatchValue::CharLen(Box::new(built)),
                UnaryValOp::CountMatches(word) => MatchValue::CountMatches(Box::new(built), word),
                UnaryValOp::DistinctMatches(word) => {
                    MatchValue::DistinctMatches(Box::new(built), word)
                }
                UnaryValOp::FirstInFile => MatchValue::FirstInFile(Box::new(built)),
                UnaryValOp::PrevInFile => MatchValue::PrevInFile(Box::new(built)),
                UnaryValOp::PriorCountInFile => MatchValue::PriorCountInFile(Box::new(built)),
                UnaryValOp::CountInFile => MatchValue::CountInFile(Box::new(built)),
            }),
            ValParent::BinaryLhs { op, rhs } => {
                self.push_parent(ValParent::BinaryRhs {
                    op,
                    lhs: Box::new(built),
                });
                ValZipperStep::EnterVal(rhs)
            }
            ValParent::BinaryRhs { op, lhs } => ValZipperStep::DeliverVal(match op {
                BinaryValOp::Concat => MatchValue::Concat(lhs, Box::new(built)),
                BinaryValOp::Add => MatchValue::Add(lhs, Box::new(built)),
                BinaryValOp::Subtract => MatchValue::Subtract(lhs, Box::new(built)),
            }),
            ValParent::ReturnToSeries(frame) => {
                ValZipperStep::DeliverSeries(Series::Value(Box::new(built)), frame)
            }
        }
    }

    /// Advance one step of the `ValZipperStep` machine.
    pub(super) fn advance(&mut self, step: ValZipperStep<'a>) -> ValZipperAdvance<'a> {
        match step {
            ValZipperStep::EnterVal(val) => ValZipperAdvance::Next(self.enter_val(val)),
            ValZipperStep::EnterSeries(series, frame) => {
                ValZipperAdvance::Next(self.enter_wrapped_series(series, frame))
            }
            ValZipperStep::DeliverSeries(built, mut frame) => match frame.inner_parents.pop() {
                Some(InnerSeriesParent::BinaryLhs { op, rhs }) => {
                    frame.inner_parents.push(InnerSeriesParent::BinaryRhs {
                        op,
                        lhs: Box::new(built),
                    });
                    ValZipperAdvance::Next(ValZipperStep::EnterSeries(rhs, frame))
                }
                Some(InnerSeriesParent::BinaryRhs { op, lhs }) => {
                    let combined = match op {
                        BinarySeriesOp::Difference => Series::Difference(lhs, Box::new(built)),
                        BinarySeriesOp::PriorMax => Series::PriorMax(lhs, Box::new(built)),
                    };
                    ValZipperAdvance::Next(ValZipperStep::DeliverSeries(combined, frame))
                }
                None => {
                    let wrapped = match frame.wrap_op {
                        SeriesToValOp::Maximum => MatchValue::Maximum(built),
                        SeriesToValOp::DistinctCount => MatchValue::DistinctCount(built),
                    };
                    ValZipperAdvance::Next(ValZipperStep::DeliverVal(wrapped))
                }
            },
            ValZipperStep::DeliverVal(built) => match self.val_parents.pop() {
                Some(parent) => ValZipperAdvance::Next(self.deliver_val(parent, built)),
                None => ValZipperAdvance::Done(built),
            },
        }
    }
}
