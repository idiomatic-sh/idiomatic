//! Iterative typed-zipper `Clone` and worklist `Drop` for `WrittenValue` and `WrittenComparePredicate`.
use crate::pattern::concepts::value_steps::schema::{
    EmptyPredLeaf, PredAttach, PredEnter, ValueAttach, ValueEnter, ValueParentFrame,
};
use crate::pattern::types::{WrittenComparePredicate, WrittenOptionalPredicate, WrittenValue};
use ryo_relations::cells::types::Integer;
use std::mem;

/// Explicit heap worklist stack for iterative `WrittenValue::clone`.
struct ValueCloneStack<'a>(Vec<ValueParentFrame<'a>>);

impl Clone for WrittenValue {
    fn clone(&self) -> Self {
        let mut step = ValueEnter::from(self);
        if let ValueEnter::Done(built) = step {
            return built;
        }
        let mut stack = ValueCloneStack(Vec::with_capacity(8));
        loop {
            match step {
                ValueEnter::Descend { parent, child } => {
                    stack.0.push(parent);
                    step = ValueEnter::from(child);
                }
                ValueEnter::Done(built) => {
                    let Some(parent) = stack.0.pop() else {
                        return built;
                    };
                    step = ValueEnter::from(ValueAttach { parent, built });
                }
            }
        }
    }
}

impl Drop for WrittenValue {
    fn drop(&mut self) {
        if !matches!(
            self,
            Self::Tuple(_) | Self::Call(..) | Self::Add(..) | Self::Subtract(..)
        ) {
            return;
        }
        let mut stack = Vec::with_capacity(8);
        match self {
            Self::Tuple(items) | Self::Call(_, items) => stack.append(items),
            Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                stack.push(mem::replace(&mut **lhs, Self::Number(Integer::from(0_i64))));
                stack.push(mem::replace(&mut **rhs, Self::Number(Integer::from(0_i64))));
            }
            Self::Path(_)
            | Self::Bytes(_)
            | Self::ByteSet(_)
            | Self::NumberSet(_)
            | Self::Param(_)
            | Self::TupleSet(_)
            | Self::Number(_)
            | Self::Property(..) => {}
        }
        while let Some(mut cur) = stack.pop() {
            match &mut cur {
                Self::Tuple(items) | Self::Call(_, items) => stack.append(items),
                Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                    stack.push(mem::replace(&mut **lhs, Self::Number(Integer::from(0_i64))));
                    stack.push(mem::replace(&mut **rhs, Self::Number(Integer::from(0_i64))));
                }
                Self::Path(_)
                | Self::Bytes(_)
                | Self::ByteSet(_)
                | Self::NumberSet(_)
                | Self::Param(_)
                | Self::TupleSet(_)
                | Self::Number(_)
                | Self::Property(..) => {}
            }
        }
    }
}

impl Clone for WrittenOptionalPredicate {
    fn clone(&self) -> Self {
        match self {
            Self::Unconditional => Self::Unconditional,
            Self::Predicate(inner) => Self::Predicate(Box::new((**inner).clone())),
        }
    }
}

impl Drop for WrittenOptionalPredicate {
    fn drop(&mut self) {
        if let Self::Predicate(inner) = self {
            let owned = mem::replace(&mut **inner, EmptyPredLeaf::from(Integer::from(0_i64)).0);
            drop(owned);
        }
    }
}

impl Clone for WrittenComparePredicate {
    fn clone(&self) -> Self {
        let mut step = PredEnter::from(self);
        if let PredEnter::Done(built) = step {
            return built;
        }
        let mut stack = Vec::with_capacity(8);
        loop {
            match step {
                PredEnter::Descend { parent, child } => {
                    stack.push(parent);
                    step = PredEnter::from(child);
                }
                PredEnter::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = PredEnter::from(PredAttach { parent, built });
                }
            }
        }
    }
}

impl Drop for WrittenComparePredicate {
    fn drop(&mut self) {
        if matches!(
            self,
            Self::Compare(_)
                | Self::Cyclic { .. }
                | Self::NotExists {
                    predicate: WrittenOptionalPredicate::Unconditional,
                    ..
                }
                | Self::Exists {
                    predicate: WrittenOptionalPredicate::Unconditional,
                    ..
                }
                | Self::Count {
                    predicate: WrittenOptionalPredicate::Unconditional,
                    ..
                }
        ) {
            return;
        }
        let mut stack = Vec::with_capacity(8);
        match self {
            Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                stack.push(mem::replace(
                    &mut **lhs,
                    EmptyPredLeaf::from(Integer::from(0_i64)).0,
                ));
                stack.push(mem::replace(
                    &mut **rhs,
                    EmptyPredLeaf::from(Integer::from(0_i64)).0,
                ));
            }
            Self::NotExists { predicate, .. }
            | Self::Exists { predicate, .. }
            | Self::Count { predicate, .. } => {
                if let WrittenOptionalPredicate::Predicate(inner) = predicate {
                    stack.push(mem::replace(
                        &mut **inner,
                        EmptyPredLeaf::from(Integer::from(0_i64)).0,
                    ));
                }
            }
            Self::Compare(_) | Self::Cyclic { .. } => {}
        }
        while let Some(mut cur) = stack.pop() {
            match &mut cur {
                Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                    stack.push(mem::replace(
                        &mut **lhs,
                        EmptyPredLeaf::from(Integer::from(0_i64)).0,
                    ));
                    stack.push(mem::replace(
                        &mut **rhs,
                        EmptyPredLeaf::from(Integer::from(0_i64)).0,
                    ));
                }
                Self::NotExists { predicate, .. }
                | Self::Exists { predicate, .. }
                | Self::Count { predicate, .. } => {
                    if let WrittenOptionalPredicate::Predicate(inner) = predicate {
                        stack.push(mem::replace(
                            &mut **inner,
                            EmptyPredLeaf::from(Integer::from(0_i64)).0,
                        ));
                    }
                }
                Self::Compare(_) | Self::Cyclic { .. } => {}
            }
        }
    }
}
