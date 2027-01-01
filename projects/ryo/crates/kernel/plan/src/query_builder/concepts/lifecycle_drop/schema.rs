//! Strictly zero-allocation iterative `Drop` implementations using intrusive right-rotation and tuple slot recycling.

use super::constants::EMPTY_CAPTURE;
use crate::query_builder::schema::{ComparePredSpec, CompareValueExpr};
use crate::query_builder::types::{CaptureName, FactExpr, FactSeries, IntLiteral};
use std::mem;

/// Single-level triviality check preventing re-entrant `Drop` loops on already-dismantled nodes.
enum TrivialDrop {
    /// Node contains only trivial leaves and can drop immediately in O(1).
    Trivial,
    /// Node requires iterative zero-allocation dismantling.
    Complex,
}

impl From<&FactExpr> for TrivialDrop {
    fn from(expr: &FactExpr) -> Self {
        let is_trivial = match expr {
            FactExpr::Tuple(items) => items.is_empty(),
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
            | FactExpr::CountInFile(inner) => matches!(**inner, FactExpr::Number(_)),
            FactExpr::Concat(lhs, rhs) | FactExpr::Add(lhs, rhs) | FactExpr::Subtract(lhs, rhs) => {
                matches!(**lhs, FactExpr::Number(_)) && matches!(**rhs, FactExpr::Number(_))
            }
            FactExpr::Maximum(series) | FactExpr::DistinctCount(series) => {
                matches!(series, FactSeries::Start(_) | FactSeries::Column(..))
                    || matches!(series, FactSeries::Value(inner) if matches!(**inner, FactExpr::Number(_)))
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
            | FactExpr::ChildCount(..) => true,
        };
        if is_trivial {
            Self::Trivial
        } else {
            Self::Complex
        }
    }
}

/// Active zero-allocation drop cursor for `FactExpr`.
struct FactDropState {
    /// Current expression being dismantled.
    cur: FactExpr,
    /// Reversed tuple spine reusing freed `Vec<FactExpr>` slots with zero allocation.
    parent_tuple: Vec<FactExpr>,
}

/// One step of the zero-allocation `FactExpr` dismantling state machine.
enum FactDropStep {
    /// Advance to the main expression dispatcher.
    Continue(FactDropState),
    /// Dispatch binary `FactExpr` left-spine dismantling.
    Bin(FactDropState),
    /// Dispatch binary-LHS `Maximum`/`DistinctCount` dismantling.
    BinSeries(FactDropState),
    /// Dispatch top-level `Maximum`/`DistinctCount` dismantling.
    Max(FactDropState),
    /// Dispatch `Difference`/`PriorMax` left-`Value` dismantling.
    SeriesVal(FactDropState),
    /// All nested nodes have been dismantled.
    Done,
}

/// Wrapper dispatching binary `FactExpr` left-spine dismantling without deep nesting.
struct FactBinState(FactDropState);
/// Wrapper dispatching `Maximum`/`DistinctCount` dismantling without deep nesting.
struct FactMaxState(FactDropState);
/// Wrapper dispatching `Difference`/`PriorMax` left-`Value` dismantling without deep nesting.
struct FactSeriesValState(FactDropState);
/// Wrapper dispatching binary-LHS `Maximum` dismantling without deep nesting.
struct FactBinSeriesState(FactDropState);

impl From<FactBinSeriesState> for FactDropStep {
    fn from(FactBinSeriesState(mut state): FactBinSeriesState) -> Self {
        let zero = || FactExpr::Number(IntLiteral(0_i64));
        let empty_series = || FactSeries::Start(CaptureName(Box::from(EMPTY_CAPTURE)));
        let (FactExpr::Concat(lhs, rhs) | FactExpr::Add(lhs, rhs) | FactExpr::Subtract(lhs, rhs)) =
            &mut state.cur
        else {
            return Self::Done;
        };
        let (FactExpr::Maximum(series) | FactExpr::DistinctCount(series)) = lhs.as_mut() else {
            return Self::Continue(state);
        };
        match series {
            FactSeries::Start(_) | FactSeries::Column(..) => {
                *lhs.as_mut() = zero();
                let next = mem::replace(rhs.as_mut(), zero());
                state.cur = next;
            }
            FactSeries::Value(eb) => {
                let next = mem::replace(eb.as_mut(), zero());
                *lhs.as_mut() = next;
            }
            FactSeries::Difference(sl, sr) | FactSeries::PriorMax(sl, sr) => match sl.as_mut() {
                FactSeries::Start(_) | FactSeries::Column(..) => {
                    let next = mem::replace(sr.as_mut(), empty_series());
                    *series = next;
                }
                FactSeries::Difference(sll, slr) | FactSeries::PriorMax(sll, slr) => {
                    mem::swap(sll, sr);
                    mem::swap(sll, slr);
                    mem::swap(sl, sr);
                }
                FactSeries::Value(eb) => {
                    mem::swap(eb, rhs);
                    mem::swap(sl, sr);
                    mem::swap(lhs, rhs);
                }
            },
        }
        Self::Continue(state)
    }
}

impl From<FactBinState> for FactDropStep {
    fn from(FactBinState(mut state): FactBinState) -> Self {
        let zero = || FactExpr::Number(IntLiteral(0_i64));
        let (FactExpr::Concat(lhs, rhs) | FactExpr::Add(lhs, rhs) | FactExpr::Subtract(lhs, rhs)) =
            &mut state.cur
        else {
            return Self::Done;
        };
        match lhs.as_mut() {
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
            | FactExpr::ChildCount(..) => {
                *lhs.as_mut() = zero();
                let next = mem::replace(rhs.as_mut(), zero());
                state.cur = next;
                Self::Continue(state)
            }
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
            | FactExpr::CountInFile(inner) => {
                let next = mem::replace(inner.as_mut(), zero());
                *lhs.as_mut() = next;
                Self::Continue(state)
            }
            FactExpr::Concat(ll, lr) | FactExpr::Add(ll, lr) | FactExpr::Subtract(ll, lr) => {
                mem::swap(ll, rhs);
                mem::swap(ll, lr);
                mem::swap(lhs, rhs);
                Self::Continue(state)
            }
            FactExpr::Tuple(items) => {
                let mut taken = mem::take(items);
                match taken.pop() {
                    None => {
                        *lhs.as_mut() = zero();
                        let next = mem::replace(rhs.as_mut(), zero());
                        state.cur = next;
                    }
                    Some(child) => {
                        if let Some(first_slot) = taken.first_mut() {
                            if !state.parent_tuple.is_empty() {
                                let prev = mem::replace(
                                    first_slot,
                                    FactExpr::Tuple(mem::take(&mut state.parent_tuple)),
                                );
                                taken.push(prev);
                            }
                            state.parent_tuple = taken;
                        }
                        *lhs.as_mut() = child;
                    }
                }
                Self::Continue(state)
            }
            FactExpr::Maximum(_) | FactExpr::DistinctCount(_) => Self::BinSeries(state),
        }
    }
}

impl From<FactSeriesValState> for FactDropStep {
    fn from(FactSeriesValState(mut state): FactSeriesValState) -> Self {
        let zero = || FactExpr::Number(IntLiteral(0_i64));
        let empty_series = || FactSeries::Start(CaptureName(Box::from(EMPTY_CAPTURE)));
        let (FactExpr::Maximum(series) | FactExpr::DistinctCount(series)) = &mut state.cur else {
            return Self::Done;
        };
        let (FactSeries::Difference(sl, sr) | FactSeries::PriorMax(sl, sr)) = series else {
            return Self::Continue(state);
        };
        let FactSeries::Value(eb) = sl.as_mut() else {
            return Self::Continue(state);
        };
        match eb.as_mut() {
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
            | FactExpr::ChildCount(..) => {
                *eb.as_mut() = zero();
                let next = mem::replace(sr.as_mut(), empty_series());
                *series = next;
            }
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
            | FactExpr::CountInFile(inner) => {
                let next = mem::replace(inner.as_mut(), zero());
                *eb.as_mut() = next;
            }
            FactExpr::Maximum(inner_s) | FactExpr::DistinctCount(inner_s) => {
                let next = mem::replace(inner_s, empty_series());
                *eb.as_mut() = zero();
                *sl.as_mut() = next;
            }
            FactExpr::Tuple(items) => {
                let mut taken = mem::take(items);
                match taken.pop() {
                    None => {
                        *eb.as_mut() = zero();
                        let next = mem::replace(sr.as_mut(), empty_series());
                        *series = next;
                    }
                    Some(child) => {
                        if let Some(first_slot) = taken.first_mut() {
                            if !state.parent_tuple.is_empty() {
                                let prev = mem::replace(
                                    first_slot,
                                    FactExpr::Tuple(mem::take(&mut state.parent_tuple)),
                                );
                                taken.push(prev);
                            }
                            state.parent_tuple = taken;
                        }
                        *eb.as_mut() = child;
                    }
                }
            }
            FactExpr::Concat(..) | FactExpr::Add(..) | FactExpr::Subtract(..) => {
                let mut bin = mem::replace(eb.as_mut(), zero());
                if let FactExpr::Concat(_, bin_r)
                | FactExpr::Add(_, bin_r)
                | FactExpr::Subtract(_, bin_r) = &mut bin
                {
                    mem::swap(eb, bin_r);
                    mem::swap(sl, sr);
                    let combined = mem::replace(series, empty_series());
                    *bin_r.as_mut() = FactExpr::Maximum(combined);
                }
                state.cur = bin;
            }
        }
        Self::Continue(state)
    }
}

impl From<FactMaxState> for FactDropStep {
    fn from(FactMaxState(mut state): FactMaxState) -> Self {
        let zero = || FactExpr::Number(IntLiteral(0_i64));
        let empty_series = || FactSeries::Start(CaptureName(Box::from(EMPTY_CAPTURE)));
        let (FactExpr::Maximum(series) | FactExpr::DistinctCount(series)) = &mut state.cur else {
            return Self::Done;
        };
        match series {
            FactSeries::Start(_) | FactSeries::Column(..) => {
                state.cur = zero();
                Self::Continue(state)
            }
            FactSeries::Value(eb) => {
                let next = mem::replace(eb.as_mut(), zero());
                state.cur = next;
                Self::Continue(state)
            }
            FactSeries::Difference(sl, sr) | FactSeries::PriorMax(sl, sr) => match sl.as_mut() {
                FactSeries::Start(_) | FactSeries::Column(..) => {
                    let next = mem::replace(sr.as_mut(), empty_series());
                    *series = next;
                    Self::Continue(state)
                }
                FactSeries::Difference(sll, slr) | FactSeries::PriorMax(sll, slr) => {
                    mem::swap(sll, sr);
                    mem::swap(sll, slr);
                    mem::swap(sl, sr);
                    Self::Continue(state)
                }
                FactSeries::Value(_) => Self::SeriesVal(state),
            },
        }
    }
}

impl From<FactDropState> for FactDropStep {
    fn from(mut state: FactDropState) -> Self {
        let zero = || FactExpr::Number(IntLiteral(0_i64));
        match &mut state.cur {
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
            | FactExpr::ChildCount(..) => match state.parent_tuple.pop() {
                Some(next) => {
                    state.cur = next;
                    Self::Continue(state)
                }
                None => Self::Done,
            },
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
            | FactExpr::CountInFile(inner) => {
                let next = mem::replace(inner.as_mut(), zero());
                state.cur = next;
                Self::Continue(state)
            }
            FactExpr::Tuple(items) => {
                let mut taken = mem::take(items);
                match taken.pop() {
                    None => state.cur = zero(),
                    Some(child) => {
                        if let Some(first_slot) = taken.first_mut() {
                            if !state.parent_tuple.is_empty() {
                                let prev = mem::replace(
                                    first_slot,
                                    FactExpr::Tuple(mem::take(&mut state.parent_tuple)),
                                );
                                taken.push(prev);
                            }
                            state.parent_tuple = taken;
                        }
                        state.cur = child;
                    }
                }
                Self::Continue(state)
            }
            FactExpr::Concat(..) | FactExpr::Add(..) | FactExpr::Subtract(..) => Self::Bin(state),
            FactExpr::Maximum(_) | FactExpr::DistinctCount(_) => Self::Max(state),
        }
    }
}

impl Drop for FactExpr {
    fn drop(&mut self) {
        if matches!(TrivialDrop::from(&*self), TrivialDrop::Trivial) {
            return;
        }
        let mut step = FactDropStep::Continue(FactDropState {
            cur: mem::replace(self, Self::Number(IntLiteral(0_i64))),
            parent_tuple: Vec::new(),
        });
        loop {
            step = match step {
                FactDropStep::Continue(state) => FactDropStep::from(state),
                FactDropStep::Bin(state) => FactDropStep::from(FactBinState(state)),
                FactDropStep::BinSeries(state) => FactDropStep::from(FactBinSeriesState(state)),
                FactDropStep::Max(state) => FactDropStep::from(FactMaxState(state)),
                FactDropStep::SeriesVal(state) => FactDropStep::from(FactSeriesValState(state)),
                FactDropStep::Done => break,
            };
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
        let root = mem::replace(self, Self::Start(CaptureName(Box::from(EMPTY_CAPTURE))));
        drop(FactExpr::Maximum(root));
    }
}

/// Active zero-allocation drop cursor for `CompareValueExpr`.
struct CmpValDropState {
    /// Current comparison value expression being dismantled.
    cur: CompareValueExpr,
    /// Reversed tuple spine reusing freed `Vec<CompareValueExpr>` slots.
    parent_tuple: Vec<CompareValueExpr>,
}

/// One step of the zero-allocation `CompareValueExpr` dismantling state machine.
enum CmpValDropStep {
    /// Advance to the main expression dispatcher.
    Continue(CmpValDropState),
    /// Dispatch binary `CompareValueExpr` dismantling.
    Bin(CmpValDropState),
    /// All nested nodes have been dismantled.
    Done,
}

/// Wrapper dispatching binary `CompareValueExpr` dismantling without deep nesting.
struct CmpValBinState(CmpValDropState);

impl From<CmpValBinState> for CmpValDropStep {
    fn from(CmpValBinState(mut state): CmpValBinState) -> Self {
        let zero = || CompareValueExpr::Number(IntLiteral(0_i64));
        let (CompareValueExpr::Concat(lhs, rhs)
        | CompareValueExpr::Add(lhs, rhs)
        | CompareValueExpr::Subtract(lhs, rhs)) = &mut state.cur
        else {
            return Self::Done;
        };
        match lhs.as_mut() {
            CompareValueExpr::Column { .. }
            | CompareValueExpr::Text(_)
            | CompareValueExpr::Number(_)
            | CompareValueExpr::TextSet(_)
            | CompareValueExpr::NumberSet(_)
            | CompareValueExpr::TupleSet(_) => {
                *lhs.as_mut() = zero();
                let next = mem::replace(rhs.as_mut(), zero());
                state.cur = next;
            }
            CompareValueExpr::Capture(inner, _)
            | CompareValueExpr::Lower(inner)
            | CompareValueExpr::StripPrefix(inner, _)
            | CompareValueExpr::StripSuffix(inner, _)
            | CompareValueExpr::CharLen(inner)
            | CompareValueExpr::NaturalKey(inner) => {
                let next = mem::replace(inner.as_mut(), zero());
                *lhs.as_mut() = next;
            }
            CompareValueExpr::Concat(ll, lr)
            | CompareValueExpr::Add(ll, lr)
            | CompareValueExpr::Subtract(ll, lr) => {
                mem::swap(ll, rhs);
                mem::swap(ll, lr);
                mem::swap(lhs, rhs);
            }
            CompareValueExpr::Tuple(items) => {
                let mut taken = mem::take(items);
                match taken.pop() {
                    None => {
                        *lhs.as_mut() = zero();
                        let next = mem::replace(rhs.as_mut(), zero());
                        state.cur = next;
                    }
                    Some(child) => {
                        if let Some(first_slot) = taken.first_mut() {
                            if !state.parent_tuple.is_empty() {
                                let prev = mem::replace(
                                    first_slot,
                                    CompareValueExpr::Tuple(mem::take(&mut state.parent_tuple)),
                                );
                                taken.push(prev);
                            }
                            state.parent_tuple = taken;
                        }
                        *lhs.as_mut() = child;
                    }
                }
            }
        }
        Self::Continue(state)
    }
}

impl From<CmpValDropState> for CmpValDropStep {
    fn from(mut state: CmpValDropState) -> Self {
        let zero = || CompareValueExpr::Number(IntLiteral(0_i64));
        match &mut state.cur {
            CompareValueExpr::Column { .. }
            | CompareValueExpr::Text(_)
            | CompareValueExpr::Number(_)
            | CompareValueExpr::TextSet(_)
            | CompareValueExpr::NumberSet(_)
            | CompareValueExpr::TupleSet(_) => match state.parent_tuple.pop() {
                Some(next) => {
                    state.cur = next;
                    Self::Continue(state)
                }
                None => Self::Done,
            },
            CompareValueExpr::Capture(inner, _)
            | CompareValueExpr::Lower(inner)
            | CompareValueExpr::StripPrefix(inner, _)
            | CompareValueExpr::StripSuffix(inner, _)
            | CompareValueExpr::CharLen(inner)
            | CompareValueExpr::NaturalKey(inner) => {
                let next = mem::replace(inner.as_mut(), zero());
                state.cur = next;
                Self::Continue(state)
            }
            CompareValueExpr::Tuple(items) => {
                let mut taken = mem::take(items);
                match taken.pop() {
                    None => state.cur = zero(),
                    Some(child) => {
                        if let Some(first_slot) = taken.first_mut() {
                            if !state.parent_tuple.is_empty() {
                                let prev = mem::replace(
                                    first_slot,
                                    CompareValueExpr::Tuple(mem::take(&mut state.parent_tuple)),
                                );
                                taken.push(prev);
                            }
                            state.parent_tuple = taken;
                        }
                        state.cur = child;
                    }
                }
                Self::Continue(state)
            }
            CompareValueExpr::Concat(..)
            | CompareValueExpr::Add(..)
            | CompareValueExpr::Subtract(..) => Self::Bin(state),
        }
    }
}

impl Drop for CompareValueExpr {
    fn drop(&mut self) {
        let trivial = match self {
            Self::Tuple(items) => items.is_empty(),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                matches!(**lhs, Self::Number(_)) && matches!(**rhs, Self::Number(_))
            }
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner) => matches!(**inner, Self::Number(_)),
            Self::Column { .. }
            | Self::Text(_)
            | Self::Number(_)
            | Self::TextSet(_)
            | Self::NumberSet(_)
            | Self::TupleSet(_) => true,
        };
        if trivial {
            return;
        }
        let mut step = CmpValDropStep::Continue(CmpValDropState {
            cur: mem::replace(self, Self::Number(IntLiteral(0_i64))),
            parent_tuple: Vec::new(),
        });
        loop {
            step = match step {
                CmpValDropStep::Continue(state) => CmpValDropStep::from(state),
                CmpValDropStep::Bin(state) => CmpValDropStep::from(CmpValBinState(state)),
                CmpValDropStep::Done => break,
            };
        }
    }
}

impl Drop for ComparePredSpec {
    fn drop(&mut self) {
        let trivial = match self {
            Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                matches!(**lhs, Self::True) && matches!(**rhs, Self::True)
            }
            Self::NotExists { predicate, .. }
            | Self::Exists { predicate, .. }
            | Self::Count { predicate, .. } => matches!(**predicate, Self::True),
            Self::True
            | Self::Compare { .. }
            | Self::Cyclic { .. }
            | Self::ReachableCount { .. } => true,
        };
        if trivial {
            return;
        }
        let mut cur = mem::replace(self, Self::True);
        loop {
            match &mut cur {
                Self::True
                | Self::Compare { .. }
                | Self::Cyclic { .. }
                | Self::ReachableCount { .. } => break,
                Self::NotExists { predicate, .. }
                | Self::Exists { predicate, .. }
                | Self::Count { predicate, .. } => {
                    let next = mem::replace(predicate.as_mut(), Self::True);
                    cur = next;
                }
                Self::And(lhs, rhs) | Self::Or(lhs, rhs) => match lhs.as_mut() {
                    Self::True
                    | Self::Compare { .. }
                    | Self::Cyclic { .. }
                    | Self::ReachableCount { .. } => {
                        *lhs.as_mut() = Self::True;
                        let next = mem::replace(rhs.as_mut(), Self::True);
                        cur = next;
                    }
                    Self::NotExists { predicate, .. }
                    | Self::Exists { predicate, .. }
                    | Self::Count { predicate, .. } => {
                        let next = mem::replace(predicate.as_mut(), Self::True);
                        *lhs.as_mut() = next;
                    }
                    Self::And(ll, lr) | Self::Or(ll, lr) => {
                        mem::swap(ll, rhs);
                        mem::swap(ll, lr);
                        mem::swap(lhs, rhs);
                    }
                },
            }
        }
    }
}
