//! Stack-independent iterative `Drop` and typed-zipper `Clone` drivers for recursive RyoQL AST types.

mod steps;

use self::steps::{
    PatternAdvance, PredEnter, ValueEnter, advance_pattern_main, attach_compare_pred,
    attach_pattern_child, attach_written_value, clone_pattern_shell, enter_compare_pred,
    enter_written_value,
};
use super::{
    PatternEdge, WrittenComparePredicate, WrittenComparison, WrittenOptionalPredicate,
    WrittenPattern, WrittenValue,
};
use crate::query_tokens::types::WordText;
use ryo_relations::cells::types::Integer;
use std::mem;

impl Clone for WrittenPattern {
    fn clone(&self) -> Self {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return clone_pattern_shell(self);
        }
        let mut stack = Vec::with_capacity(8);
        let mut step = advance_pattern_main(
            clone_pattern_shell(self),
            self.edges.iter(),
            self.edge_alternatives.iter(),
        );
        loop {
            match step {
                PatternAdvance::Descend { parent, target } => {
                    stack.push(parent);
                    step = advance_pattern_main(
                        clone_pattern_shell(target),
                        target.edges.iter(),
                        target.edge_alternatives.iter(),
                    );
                }
                PatternAdvance::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_pattern_child(parent, built);
                }
            }
        }
    }
}

impl Drop for WrittenPattern {
    fn drop(&mut self) {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return;
        }
        let mut stack: Vec<PatternEdge> =
            Vec::with_capacity(self.edges.len() + self.edge_alternatives.len());
        stack.append(&mut self.edges);
        stack.extend(self.edge_alternatives.drain(..).flatten());
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
            stack.extend(edge.target.edge_alternatives.drain(..).flatten());
        }
    }
}

impl Clone for WrittenValue {
    fn clone(&self) -> Self {
        let mut stack = Vec::with_capacity(8);
        let mut step = enter_written_value(self);
        loop {
            match step {
                ValueEnter::Descend { parent, child } => {
                    stack.push(parent);
                    step = enter_written_value(child);
                }
                ValueEnter::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_written_value(parent, built);
                }
            }
        }
    }
}

/// Worklist driver dismantling recursive [`WrittenValue`] trees iteratively.
struct ValueDropper {
    /// Pending child values awaiting iterative dismantling.
    stack: Vec<WrittenValue>,
}

impl ValueDropper {
    /// Push child `WrittenValue` nodes from `val` onto `self.stack`, neutralizing `val` into a leaf.
    fn drain_node(&mut self, val: &mut WrittenValue) {
        match val {
            WrittenValue::Tuple(items) | WrittenValue::Call(_, items) => {
                self.stack.append(items);
            }
            WrittenValue::Add(lhs, rhs) | WrittenValue::Subtract(lhs, rhs) => {
                self.stack.push(mem::replace(
                    &mut **lhs,
                    WrittenValue::Number(Integer::from(0_i64)),
                ));
                self.stack.push(mem::replace(
                    &mut **rhs,
                    WrittenValue::Number(Integer::from(0_i64)),
                ));
            }
            WrittenValue::Path(_)
            | WrittenValue::Bytes(_)
            | WrittenValue::ByteSet(_)
            | WrittenValue::NumberSet(_)
            | WrittenValue::Param(_)
            | WrittenValue::TupleSet(_)
            | WrittenValue::Number(_)
            | WrittenValue::Property(..) => {}
        }
    }
}

/// Iteratively dismantle `root` without thread-stack recursion.
pub(super) fn drop_written_value(root: &mut WrittenValue) {
    if !matches!(
        root,
        WrittenValue::Tuple(_)
            | WrittenValue::Call(..)
            | WrittenValue::Add(..)
            | WrittenValue::Subtract(..)
    ) {
        return;
    }
    let mut dropper = ValueDropper {
        stack: Vec::with_capacity(8),
    };
    dropper.drain_node(root);
    while let Some(mut cur) = dropper.stack.pop() {
        dropper.drain_node(&mut cur);
    }
}

impl Clone for WrittenComparePredicate {
    fn clone(&self) -> Self {
        let mut stack = Vec::with_capacity(8);
        let mut step = enter_compare_pred(self);
        loop {
            match step {
                PredEnter::Descend { parent, child } => {
                    stack.push(parent);
                    step = enter_compare_pred(child);
                }
                PredEnter::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_compare_pred(parent, built);
                }
            }
        }
    }
}

/// Construct a zero-allocation leaf sentinel predicate used only when dismantling predicates in `Drop`.
fn empty_compare_pred() -> WrittenComparePredicate {
    WrittenComparePredicate::Compare(WrittenComparison {
        left: WrittenValue::Number(Integer::from(0_i64)),
        operator: WordText::from(""),
        right: WrittenValue::Number(Integer::from(0_i64)),
    })
}

/// Worklist driver dismantling recursive [`WrittenComparePredicate`] trees iteratively.
struct PredDropper {
    /// Pending child predicates awaiting iterative dismantling.
    stack: Vec<WrittenComparePredicate>,
}

impl PredDropper {
    /// Push child predicates from `pred` onto `self.stack`, neutralizing `pred` into a leaf.
    fn drain_node(&mut self, pred: &mut WrittenComparePredicate) {
        match pred {
            WrittenComparePredicate::And(lhs, rhs) | WrittenComparePredicate::Or(lhs, rhs) => {
                self.stack
                    .push(mem::replace(&mut **lhs, empty_compare_pred()));
                self.stack
                    .push(mem::replace(&mut **rhs, empty_compare_pred()));
            }
            WrittenComparePredicate::NotExists { predicate, .. }
            | WrittenComparePredicate::Exists { predicate, .. }
            | WrittenComparePredicate::Count { predicate, .. } => {
                if let WrittenOptionalPredicate::Predicate(inner) =
                    mem::replace(predicate, WrittenOptionalPredicate::Unconditional)
                {
                    self.stack.push(*inner);
                }
            }
            WrittenComparePredicate::Compare(_) | WrittenComparePredicate::Cyclic { .. } => {}
        }
    }
}

/// Iteratively dismantle `root` without thread-stack recursion.
pub(super) fn drop_compare_predicate(root: &mut WrittenComparePredicate) {
    if matches!(
        root,
        WrittenComparePredicate::Compare(_)
            | WrittenComparePredicate::Cyclic { .. }
            | WrittenComparePredicate::NotExists {
                predicate: WrittenOptionalPredicate::Unconditional,
                ..
            }
            | WrittenComparePredicate::Exists {
                predicate: WrittenOptionalPredicate::Unconditional,
                ..
            }
            | WrittenComparePredicate::Count {
                predicate: WrittenOptionalPredicate::Unconditional,
                ..
            }
    ) {
        return;
    }
    let mut dropper = PredDropper {
        stack: Vec::with_capacity(8),
    };
    dropper.drain_node(root);
    while let Some(mut cur) = dropper.stack.pop() {
        dropper.drain_node(&mut cur);
    }
}
