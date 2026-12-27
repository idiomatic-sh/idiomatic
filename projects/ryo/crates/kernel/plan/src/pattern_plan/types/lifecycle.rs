//! Stack-independent iterative `Drop` and typed-zipper `Clone` implementations for recursive `pattern_plan` types.

mod steps;

use self::steps::{
    BinarySeriesOp, InnerSeriesParent, MatchAdvance, ValZipper, ValZipperAdvance, ValZipperStep,
    advance_match, clone_match_shell,
};
use super::{MatchValue, Series, StructuralEdge, StructuralMatch};
use ryo_relations::cells::types::Integer;
use ryo_table::table::types::Count;
use std::mem;

impl Clone for StructuralMatch {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return clone_match_shell(self);
        }
        let mut stack = Vec::with_capacity(4_usize);
        let mut step = advance_match(clone_match_shell(self), self.edges.iter());
        loop {
            match step {
                MatchAdvance::Descend { parent, target } => {
                    stack.push(parent);
                    step = advance_match(clone_match_shell(target), target.edges.iter());
                }
                MatchAdvance::Done(built) => {
                    let Some(mut parent) = stack.pop() else {
                        return built;
                    };
                    parent.node.edges.push(StructuralEdge {
                        navigation: parent.header.navigation,
                        through: parent.header.through,
                        seal: parent.header.seal,
                        key: parent.header.key,
                        target: built,
                    });
                    step = advance_match(parent.node, parent.rest_edges);
                }
            }
        }
    }
}

/// Iteratively dismantle `shape`'s descendant edge tree without call-stack recursion.
pub(super) fn drop_structural_match(shape: &mut StructuralMatch) {
    if shape.edges.is_empty() {
        return;
    }
    let mut stack: Vec<StructuralEdge> = Vec::with_capacity(shape.edges.len());
    stack.append(&mut shape.edges);
    while let Some(mut edge) = stack.pop() {
        stack.append(&mut edge.target.edges);
    }
}

/// Owned child item dismantled iteratively while dropping mutually recursive `MatchValue` / `Series`.
enum ValueOrSeries {
    /// Lowered scalar expression.
    Value(MatchValue),
    /// Lowered window series expression.
    Series(Series),
}

/// Iterative destructor draining mutually recursive `MatchValue` / `Series` trees in O(1) stack.
struct ValueDropper {
    /// Explicit owned worklist awaiting dismantling.
    stack: Vec<ValueOrSeries>,
}

impl ValueDropper {
    /// Neutralize a `MatchValue` into a leaf and push its owned children onto `self.stack`.
    fn drain_value(&mut self, val: &mut MatchValue) {
        match val {
            MatchValue::Tuple(items) => {
                self.stack.extend(items.drain(..).map(ValueOrSeries::Value));
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => {
                self.stack.push(ValueOrSeries::Value(mem::replace(
                    &mut **inner,
                    MatchValue::Number(Integer::from(0_i64)),
                )));
            }
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                self.stack.push(ValueOrSeries::Value(mem::replace(
                    &mut **lhs,
                    MatchValue::Number(Integer::from(0_i64)),
                )));
                self.stack.push(ValueOrSeries::Value(mem::replace(
                    &mut **rhs,
                    MatchValue::Number(Integer::from(0_i64)),
                )));
            }
            MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                self.stack.push(ValueOrSeries::Series(mem::replace(
                    series,
                    Series::Start(Count(0)),
                )));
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
            | MatchValue::ChildCount(..) => {}
        }
    }

    /// Neutralize a `Series` into a leaf and push its owned children onto `self.stack`.
    fn drain_series(&mut self, series: &mut Series) {
        match series {
            Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                self.stack.push(ValueOrSeries::Series(mem::replace(
                    &mut **lhs,
                    Series::Start(Count(0)),
                )));
                self.stack.push(ValueOrSeries::Series(mem::replace(
                    &mut **rhs,
                    Series::Start(Count(0)),
                )));
            }
            Series::Value(inner) => {
                self.stack.push(ValueOrSeries::Value(mem::replace(
                    &mut **inner,
                    MatchValue::Number(Integer::from(0_i64)),
                )));
            }
            Series::Start(_) | Series::Column(..) => {}
        }
    }

    /// Drain `self.stack` iteratively so mutual recursion uses O(1) call stack.
    fn run(&mut self) {
        while let Some(item) = self.stack.pop() {
            match item {
                ValueOrSeries::Value(mut val) => self.drain_value(&mut val),
                ValueOrSeries::Series(mut series) => self.drain_series(&mut series),
            }
        }
    }
}

/// Iteratively drop a `MatchValue` tree in O(1) call stack.
pub(super) fn drop_match_value(val: &mut MatchValue) {
    if matches!(
        val,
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
            | MatchValue::ChildCount(..)
    ) {
        return;
    }
    let mut dropper = ValueDropper {
        stack: Vec::with_capacity(4_usize),
    };
    dropper.drain_value(val);
    dropper.run();
}

/// Iteratively drop a `Series` tree in O(1) call stack.
pub(super) fn drop_series(series: &mut Series) {
    if matches!(series, Series::Start(_) | Series::Column(..)) {
        return;
    }
    let mut dropper = ValueDropper {
        stack: Vec::with_capacity(4_usize),
    };
    dropper.drain_series(series);
    dropper.run();
}

impl Clone for MatchValue {
    fn clone(&self) -> Self {
        let mut zipper = ValZipper::new();
        let mut step = zipper.enter_val(self);
        loop {
            match zipper.advance(step) {
                ValZipperAdvance::Next(next) => step = next,
                ValZipperAdvance::Done(built) => return built,
            }
        }
    }
}

/// Active state of a `Series`-rooted typed zipper reusing `ValZipper` for any `Series::Value` subtree.
enum SeriesZipperStep<'a> {
    /// Enter and clone a node in the root `Series` tree.
    EnterRoot(&'a Series),
    /// Deliver a completed `Series` to `root_parents` (or return the cloned root).
    DeliverRoot(Series),
    /// Execute a nested `MatchValue` zipper step whose completion delivers `Series::Value` back to `root_parents`.
    NestedVal(ValZipperStep<'a>),
}

impl Clone for Series {
    fn clone(&self) -> Self {
        let mut root_parents: Vec<InnerSeriesParent<'_>> = Vec::new();
        let mut zipper = ValZipper::new();
        let mut step = SeriesZipperStep::EnterRoot(self);
        loop {
            step = match step {
                SeriesZipperStep::EnterRoot(series) => match series {
                    Self::Start(slot) => SeriesZipperStep::DeliverRoot(Self::Start(*slot)),
                    Self::Column(slot, prop) => {
                        SeriesZipperStep::DeliverRoot(Self::Column(*slot, *prop))
                    }
                    Self::Difference(lhs, rhs) => {
                        if root_parents.is_empty() {
                            root_parents.reserve(4_usize);
                        }
                        root_parents.push(InnerSeriesParent::BinaryLhs {
                            op: BinarySeriesOp::Difference,
                            rhs,
                        });
                        SeriesZipperStep::EnterRoot(lhs)
                    }
                    Self::PriorMax(lhs, rhs) => {
                        if root_parents.is_empty() {
                            root_parents.reserve(4_usize);
                        }
                        root_parents.push(InnerSeriesParent::BinaryLhs {
                            op: BinarySeriesOp::PriorMax,
                            rhs,
                        });
                        SeriesZipperStep::EnterRoot(lhs)
                    }
                    Self::Value(inner) => {
                        SeriesZipperStep::NestedVal(ValZipperStep::EnterVal(inner))
                    }
                },
                SeriesZipperStep::DeliverRoot(built) => match root_parents.pop() {
                    Some(InnerSeriesParent::BinaryLhs { op, rhs }) => {
                        root_parents.push(InnerSeriesParent::BinaryRhs {
                            op,
                            lhs: Box::new(built),
                        });
                        SeriesZipperStep::EnterRoot(rhs)
                    }
                    Some(InnerSeriesParent::BinaryRhs { op, lhs }) => {
                        let combined = match op {
                            BinarySeriesOp::Difference => Self::Difference(lhs, Box::new(built)),
                            BinarySeriesOp::PriorMax => Self::PriorMax(lhs, Box::new(built)),
                        };
                        SeriesZipperStep::DeliverRoot(combined)
                    }
                    None => return built,
                },
                SeriesZipperStep::NestedVal(val_step) => match zipper.advance(val_step) {
                    ValZipperAdvance::Next(next) => SeriesZipperStep::NestedVal(next),
                    ValZipperAdvance::Done(built_val) => {
                        SeriesZipperStep::DeliverRoot(Self::Value(Box::new(built_val)))
                    }
                },
            };
        }
    }
}
