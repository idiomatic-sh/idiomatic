//! Stack-independent iterative `Drop` and typed-zipper `Clone` implementations for recursive `pattern_plan` types.

use super::{
    EdgeKey, EdgePath, MatchValue, Navigation, Seal, Series, StructuralEdge, StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::{mem, slice};

/// Non-recursive metadata of one `StructuralEdge` preserved across iterative cloning.
struct StructuralEdgeHeader {
    /// Navigation axis.
    navigation: Navigation,
    /// Path specification.
    through: EdgePath,
    /// Quantifier seal.
    seal: Seal,
    /// Optional inferred equality key.
    key: EdgeKey,
}

/// Clone non-recursive metadata of one `StructuralEdge`.
fn clone_structural_edge_header(edge: &StructuralEdge) -> StructuralEdgeHeader {
    StructuralEdgeHeader {
        navigation: edge.navigation,
        through: edge.through.clone(),
        seal: edge.seal,
        key: edge.key,
    }
}

/// Clone non-recursive fields of `shape`, pre-sizing its edge vector for iterative population.
fn clone_match_shell(shape: &StructuralMatch) -> StructuralMatch {
    StructuralMatch {
        element: shape.element,
        kinds: Vec::from(shape.kinds.as_slice()),
        line_spatial: shape.line_spatial.clone(),
        tests: Vec::from(shape.tests.as_slice()),
        edges: Vec::with_capacity(shape.edges.len()),
        capture: shape.capture,
    }
}

/// Typed zipper parent frame for iterative `StructuralMatch::clone`.
struct MatchParentFrame<'a> {
    /// Partially constructed parent `StructuralMatch`.
    node: StructuralMatch,
    /// Metadata of the currently cloning child edge.
    header: StructuralEdgeHeader,
    /// Remaining outgoing edges of `node` after the active child.
    rest_edges: slice::Iter<'a, StructuralEdge>,
}

/// Next step while advancing a `StructuralMatch` through its outgoing edges.
enum MatchAdvance<'a> {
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

/// Advance `node` to its next unvisited edge or completion.
fn advance_match(
    node: StructuralMatch,
    mut rest_edges: slice::Iter<'_, StructuralEdge>,
) -> MatchAdvance<'_> {
    match rest_edges.next() {
        Some(edge) => MatchAdvance::Descend {
            parent: MatchParentFrame {
                node,
                header: clone_structural_edge_header(edge),
                rest_edges,
            },
            target: &edge.target,
        },
        None => MatchAdvance::Done(node),
    }
}

impl Clone for StructuralMatch {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return clone_match_shell(self);
        }
        let mut stack: Vec<MatchParentFrame<'_>> = Vec::new();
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

impl Drop for StructuralMatch {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<StructuralEdge> = Vec::new();
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}

/// Owned child item dismantled iteratively while dropping mutually recursive `MatchValue` / `Series`.
enum ValueOrSeries {
    /// Lowered scalar expression.
    Value(MatchValue),
    /// Lowered window series expression.
    Series(Series),
}

/// Neutralize a `MatchValue` into a leaf and push its owned children onto `stack`.
fn drain_match_value_children(val: &mut MatchValue, stack: &mut Vec<ValueOrSeries>) {
    match val {
        MatchValue::Tuple(items) => {
            stack.extend(items.drain(..).map(ValueOrSeries::Value));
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
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **inner,
                MatchValue::Number(Integer::from(0_i64)),
            )));
        }
        MatchValue::Concat(lhs, rhs)
        | MatchValue::Add(lhs, rhs)
        | MatchValue::Subtract(lhs, rhs) => {
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **lhs,
                MatchValue::Number(Integer::from(0_i64)),
            )));
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **rhs,
                MatchValue::Number(Integer::from(0_i64)),
            )));
        }
        MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
            stack.push(ValueOrSeries::Series(mem::replace(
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

/// Neutralize a `Series` into a leaf and push its owned children onto `stack`.
fn drain_series_children(series: &mut Series, stack: &mut Vec<ValueOrSeries>) {
    match series {
        Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
            stack.push(ValueOrSeries::Series(mem::replace(
                &mut **lhs,
                Series::Start(Count(0)),
            )));
            stack.push(ValueOrSeries::Series(mem::replace(
                &mut **rhs,
                Series::Start(Count(0)),
            )));
        }
        Series::Value(inner) => {
            stack.push(ValueOrSeries::Value(mem::replace(
                &mut **inner,
                MatchValue::Number(Integer::from(0_i64)),
            )));
        }
        Series::Start(_) | Series::Column(..) => {}
    }
}

/// Drain `stack` iteratively so mutual recursion between `MatchValue` and `Series` uses O(1) call stack.
fn drop_value_or_series_stack(mut stack: Vec<ValueOrSeries>) {
    while let Some(item) = stack.pop() {
        match item {
            ValueOrSeries::Value(mut val) => drain_match_value_children(&mut val, &mut stack),
            ValueOrSeries::Series(mut series) => drain_series_children(&mut series, &mut stack),
        }
    }
}

impl Drop for MatchValue {
    fn drop(&mut self) {
        if matches!(
            self,
            Self::Path(_)
                | Self::Bytes(_)
                | Self::ByteSet(_)
                | Self::TupleSet(_)
                | Self::Number(_)
                | Self::Read(..)
                | Self::Between(..)
                | Self::LeadingGap(_)
                | Self::TrailingGap(_)
                | Self::AncestorCount(..)
                | Self::ChildCount(..)
        ) {
            return;
        }
        let mut stack = Vec::new();
        drain_match_value_children(self, &mut stack);
        drop_value_or_series_stack(stack);
    }
}

impl Drop for Series {
    fn drop(&mut self) {
        if matches!(self, Self::Start(_) | Self::Column(..)) {
            return;
        }
        let mut stack = Vec::new();
        drain_series_children(self, &mut stack);
        drop_value_or_series_stack(stack);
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
enum BinarySeriesOp {
    /// `Series::Difference`.
    Difference,
    /// `Series::PriorMax`.
    PriorMax,
}

/// Binary `(Series, Series) -> Series` parent frame inside one `Series` subtree.
enum InnerSeriesParent<'a> {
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
struct WrappedSeriesFrame<'a> {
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
enum ValZipperStep<'a> {
    /// Enter and clone a `MatchValue`.
    EnterVal(&'a MatchValue),
    /// Deliver a completed `MatchValue` to the top `ValParent` (or return the cloned root).
    DeliverVal(MatchValue),
    /// Enter and clone a `Series` owned by `frame`.
    EnterSeries(&'a Series, WrappedSeriesFrame<'a>),
    /// Deliver a completed `Series` into `frame` (winding up to `DeliverVal` once `frame` empties).
    DeliverSeries(Series, WrappedSeriesFrame<'a>),
}

/// Wrap a completed `Series` into its enclosing `MatchValue`.
const fn wrap_series_to_val(op: SeriesToValOp, series: Series) -> MatchValue {
    match op {
        SeriesToValOp::Maximum => MatchValue::Maximum(series),
        SeriesToValOp::DistinctCount => MatchValue::DistinctCount(series),
    }
}

/// Push a unary `MatchValue` parent frame and return its `EnterVal` step.
fn enter_unary_val<'a>(
    op: UnaryValOp,
    inner: &'a MatchValue,
    val_parents: &mut Vec<ValParent<'a>>,
) -> ValZipperStep<'a> {
    val_parents.push(ValParent::Unary(op));
    ValZipperStep::EnterVal(inner)
}

/// Push a binary `MatchValue` parent frame and return its left-operand `EnterVal` step.
fn enter_binary_val<'a>(
    op: BinaryValOp,
    lhs: &'a MatchValue,
    rhs: &'a MatchValue,
    val_parents: &mut Vec<ValParent<'a>>,
) -> ValZipperStep<'a> {
    val_parents.push(ValParent::BinaryLhs { op, rhs });
    ValZipperStep::EnterVal(lhs)
}

/// Enter a compound `MatchValue`, pushing its typed parent frame and descending into its first child.
fn step_enter_compound_val<'a>(
    val: &'a MatchValue,
    val_parents: &mut Vec<ValParent<'a>>,
) -> ValZipperStep<'a> {
    match val {
        MatchValue::Tuple(items) => {
            let mut rest = items.iter();
            match rest.next() {
                Some(first) => {
                    val_parents.push(ValParent::Tuple {
                        out: Vec::with_capacity(items.len()),
                        rest,
                    });
                    ValZipperStep::EnterVal(first)
                }
                None => ValZipperStep::DeliverVal(MatchValue::Tuple(Vec::new())),
            }
        }
        MatchValue::StripPrefix(inner, text) => {
            enter_unary_val(UnaryValOp::StripPrefix(text.clone()), inner, val_parents)
        }
        MatchValue::StripSuffix(inner, text) => {
            enter_unary_val(UnaryValOp::StripSuffix(text.clone()), inner, val_parents)
        }
        MatchValue::Lower(inner) => enter_unary_val(UnaryValOp::Lower, inner, val_parents),
        MatchValue::NaturalKey(inner) => {
            enter_unary_val(UnaryValOp::NaturalKey, inner, val_parents)
        }
        MatchValue::CharLen(inner) => enter_unary_val(UnaryValOp::CharLen, inner, val_parents),
        MatchValue::CountMatches(inner, text) => {
            enter_unary_val(UnaryValOp::CountMatches(text.clone()), inner, val_parents)
        }
        MatchValue::DistinctMatches(inner, text) => enter_unary_val(
            UnaryValOp::DistinctMatches(text.clone()),
            inner,
            val_parents,
        ),
        MatchValue::FirstInFile(inner) => {
            enter_unary_val(UnaryValOp::FirstInFile, inner, val_parents)
        }
        MatchValue::PrevInFile(inner) => {
            enter_unary_val(UnaryValOp::PrevInFile, inner, val_parents)
        }
        MatchValue::PriorCountInFile(inner) => {
            enter_unary_val(UnaryValOp::PriorCountInFile, inner, val_parents)
        }
        MatchValue::CountInFile(inner) => {
            enter_unary_val(UnaryValOp::CountInFile, inner, val_parents)
        }
        MatchValue::Concat(lhs, rhs) => {
            enter_binary_val(BinaryValOp::Concat, lhs, rhs, val_parents)
        }
        MatchValue::Add(lhs, rhs) => enter_binary_val(BinaryValOp::Add, lhs, rhs, val_parents),
        MatchValue::Subtract(lhs, rhs) => {
            enter_binary_val(BinaryValOp::Subtract, lhs, rhs, val_parents)
        }
        MatchValue::Maximum(series) => ValZipperStep::EnterSeries(
            series,
            WrappedSeriesFrame {
                wrap_op: SeriesToValOp::Maximum,
                inner_parents: Vec::new(),
            },
        ),
        MatchValue::DistinctCount(series) => ValZipperStep::EnterSeries(
            series,
            WrappedSeriesFrame {
                wrap_op: SeriesToValOp::DistinctCount,
                inner_parents: Vec::new(),
            },
        ),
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

/// Enter `val`, either producing a cloned leaf directly or delegating to `step_enter_compound_val`.
fn step_enter_val<'a>(
    val: &'a MatchValue,
    val_parents: &mut Vec<ValParent<'a>>,
) -> ValZipperStep<'a> {
    match val {
        MatchValue::Path(query) => ValZipperStep::DeliverVal(MatchValue::Path(query.clone())),
        MatchValue::Bytes(word) => ValZipperStep::DeliverVal(MatchValue::Bytes(word.clone())),
        MatchValue::ByteSet(set) => ValZipperStep::DeliverVal(MatchValue::ByteSet(set.clone())),
        MatchValue::TupleSet(set) => ValZipperStep::DeliverVal(MatchValue::TupleSet(set.clone())),
        MatchValue::Number(num) => ValZipperStep::DeliverVal(MatchValue::Number(*num)),
        MatchValue::Read(slot, prop) => ValZipperStep::DeliverVal(MatchValue::Read(*slot, *prop)),
        MatchValue::Between(lhs, rhs) => ValZipperStep::DeliverVal(MatchValue::Between(*lhs, *rhs)),
        MatchValue::LeadingGap(slot) => ValZipperStep::DeliverVal(MatchValue::LeadingGap(*slot)),
        MatchValue::TrailingGap(slot) => ValZipperStep::DeliverVal(MatchValue::TrailingGap(*slot)),
        MatchValue::AncestorCount(slot, kinds) => ValZipperStep::DeliverVal(
            MatchValue::AncestorCount(*slot, Vec::from(kinds.as_slice())),
        ),
        MatchValue::ChildCount(slot, kinds) => {
            ValZipperStep::DeliverVal(MatchValue::ChildCount(*slot, Vec::from(kinds.as_slice())))
        }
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
        | MatchValue::DistinctCount(_) => step_enter_compound_val(val, val_parents),
    }
}

/// Enter `series` owned by `frame`, pushing onto `frame.inner_parents` or transitioning to `EnterVal`.
fn step_enter_wrapped_series<'a>(
    series: &'a Series,
    mut frame: WrappedSeriesFrame<'a>,
    val_parents: &mut Vec<ValParent<'a>>,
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
            val_parents.push(ValParent::ReturnToSeries(frame));
            ValZipperStep::EnterVal(inner)
        }
    }
}

/// Apply a unary `MatchValue` constructor to its cloned `inner` operand.
fn apply_unary_val(op: UnaryValOp, inner: MatchValue) -> MatchValue {
    match op {
        UnaryValOp::StripPrefix(word) => MatchValue::StripPrefix(Box::new(inner), word),
        UnaryValOp::StripSuffix(word) => MatchValue::StripSuffix(Box::new(inner), word),
        UnaryValOp::Lower => MatchValue::Lower(Box::new(inner)),
        UnaryValOp::NaturalKey => MatchValue::NaturalKey(Box::new(inner)),
        UnaryValOp::CharLen => MatchValue::CharLen(Box::new(inner)),
        UnaryValOp::CountMatches(word) => MatchValue::CountMatches(Box::new(inner), word),
        UnaryValOp::DistinctMatches(word) => MatchValue::DistinctMatches(Box::new(inner), word),
        UnaryValOp::FirstInFile => MatchValue::FirstInFile(Box::new(inner)),
        UnaryValOp::PrevInFile => MatchValue::PrevInFile(Box::new(inner)),
        UnaryValOp::PriorCountInFile => MatchValue::PriorCountInFile(Box::new(inner)),
        UnaryValOp::CountInFile => MatchValue::CountInFile(Box::new(inner)),
    }
}

/// Deliver a completed `MatchValue` to its `parent` frame.
fn step_deliver_val<'a>(
    parent: ValParent<'a>,
    built: MatchValue,
    val_parents: &mut Vec<ValParent<'a>>,
) -> ValZipperStep<'a> {
    match parent {
        ValParent::Tuple { mut out, mut rest } => {
            out.push(built);
            match rest.next() {
                Some(next) => {
                    val_parents.push(ValParent::Tuple { out, rest });
                    ValZipperStep::EnterVal(next)
                }
                None => ValZipperStep::DeliverVal(MatchValue::Tuple(out)),
            }
        }
        ValParent::Unary(op) => ValZipperStep::DeliverVal(apply_unary_val(op, built)),
        ValParent::BinaryLhs { op, rhs } => {
            val_parents.push(ValParent::BinaryRhs {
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

/// Deliver a completed `Series` into `frame`, winding up to `DeliverVal` once `frame` finishes.
fn step_deliver_wrapped_series(
    built: Series,
    mut frame: WrappedSeriesFrame<'_>,
) -> ValZipperStep<'_> {
    match frame.inner_parents.pop() {
        Some(InnerSeriesParent::BinaryLhs { op, rhs }) => {
            frame.inner_parents.push(InnerSeriesParent::BinaryRhs {
                op,
                lhs: Box::new(built),
            });
            ValZipperStep::EnterSeries(rhs, frame)
        }
        Some(InnerSeriesParent::BinaryRhs { op, lhs }) => {
            let combined = match op {
                BinarySeriesOp::Difference => Series::Difference(lhs, Box::new(built)),
                BinarySeriesOp::PriorMax => Series::PriorMax(lhs, Box::new(built)),
            };
            ValZipperStep::DeliverSeries(combined, frame)
        }
        None => ValZipperStep::DeliverVal(wrap_series_to_val(frame.wrap_op, built)),
    }
}

/// Advance one step of the `ValZipperStep` machine, returning `Some(root_val)` only when `val_parents` empties.
fn advance_val_zipper<'a>(
    step: ValZipperStep<'a>,
    val_parents: &mut Vec<ValParent<'a>>,
) -> ValZipperAdvance<'a> {
    match step {
        ValZipperStep::EnterVal(val) => ValZipperAdvance::Next(step_enter_val(val, val_parents)),
        ValZipperStep::EnterSeries(series, frame) => {
            ValZipperAdvance::Next(step_enter_wrapped_series(series, frame, val_parents))
        }
        ValZipperStep::DeliverSeries(built, frame) => {
            ValZipperAdvance::Next(step_deliver_wrapped_series(built, frame))
        }
        ValZipperStep::DeliverVal(built) => match val_parents.pop() {
            Some(parent) => ValZipperAdvance::Next(step_deliver_val(parent, built, val_parents)),
            None => ValZipperAdvance::Done(built),
        },
    }
}

/// Single-step outcome of `advance_val_zipper`.
enum ValZipperAdvance<'a> {
    /// Continue iterating with the next zipper step.
    Next(ValZipperStep<'a>),
    /// The root `MatchValue` has completed.
    Done(MatchValue),
}

impl Clone for MatchValue {
    fn clone(&self) -> Self {
        let mut val_parents = Vec::new();
        let mut step = step_enter_val(self, &mut val_parents);
        loop {
            match advance_val_zipper(step, &mut val_parents) {
                ValZipperAdvance::Next(next) => step = next,
                ValZipperAdvance::Done(built) => return built,
            }
        }
    }
}

/// Active state of a `Series`-rooted typed zipper reusing `ValZipperStep` for any `Series::Value` subtree.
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
        let mut val_parents: Vec<ValParent<'_>> = Vec::new();
        let mut step = SeriesZipperStep::EnterRoot(self);
        loop {
            step = match step {
                SeriesZipperStep::EnterRoot(series) => match series {
                    Self::Start(slot) => SeriesZipperStep::DeliverRoot(Self::Start(*slot)),
                    Self::Column(slot, prop) => {
                        SeriesZipperStep::DeliverRoot(Self::Column(*slot, *prop))
                    }
                    Self::Difference(lhs, rhs) => {
                        root_parents.push(InnerSeriesParent::BinaryLhs {
                            op: BinarySeriesOp::Difference,
                            rhs,
                        });
                        SeriesZipperStep::EnterRoot(lhs)
                    }
                    Self::PriorMax(lhs, rhs) => {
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
                SeriesZipperStep::NestedVal(val_step) => {
                    match advance_val_zipper(val_step, &mut val_parents) {
                        ValZipperAdvance::Next(next) => SeriesZipperStep::NestedVal(next),
                        ValZipperAdvance::Done(built_val) => {
                            SeriesZipperStep::DeliverRoot(Self::Value(Box::new(built_val)))
                        }
                    }
                }
            };
        }
    }
}
