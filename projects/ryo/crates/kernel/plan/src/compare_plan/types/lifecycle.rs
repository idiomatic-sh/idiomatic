//! Stack-independent iterative `Drop` and typed-zipper `Clone` drivers for `CompareExpr` and `ComparePredicate`.

mod steps;

use self::steps::{
    ExprStep, PredStep, attach_compare_expr, attach_compare_pred, enter_compare_expr,
    enter_compare_pred,
};
use super::{CompareExpr, ComparePredicate};
use ryo_relations::cells::types::Integer;
use std::mem;

impl Clone for CompareExpr {
    fn clone(&self) -> Self {
        let mut stack = Vec::with_capacity(8);
        let mut step = enter_compare_expr(self);
        loop {
            match step {
                ExprStep::Descend { parent, child } => {
                    stack.push(parent);
                    step = enter_compare_expr(child);
                }
                ExprStep::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_compare_expr(parent, built);
                }
            }
        }
    }
}

/// Worklist driver dismantling recursive [`CompareExpr`] trees iteratively.
struct ExprDropper {
    /// Pending child expressions awaiting iterative dismantling.
    stack: Vec<CompareExpr>,
}

impl ExprDropper {
    /// Move child expressions out of `expr` onto `self.stack`, neutralizing `expr` into a leaf.
    fn drain_node(&mut self, expr: &mut CompareExpr) {
        match expr {
            CompareExpr::Tuple(items) => {
                self.stack.append(items);
            }
            CompareExpr::Concat(lhs, rhs)
            | CompareExpr::Add(lhs, rhs)
            | CompareExpr::Subtract(lhs, rhs) => {
                self.stack.push(mem::replace(
                    &mut **lhs,
                    CompareExpr::Number(Integer::from(0_i64)),
                ));
                self.stack.push(mem::replace(
                    &mut **rhs,
                    CompareExpr::Number(Integer::from(0_i64)),
                ));
            }
            CompareExpr::Capture(inner, _)
            | CompareExpr::Lower(inner)
            | CompareExpr::StripPrefix(inner, _)
            | CompareExpr::StripSuffix(inner, _)
            | CompareExpr::CharLen(inner)
            | CompareExpr::NaturalKey(inner) => {
                self.stack.push(mem::replace(
                    &mut **inner,
                    CompareExpr::Number(Integer::from(0_i64)),
                ));
            }
            CompareExpr::Column(_)
            | CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_) => {}
        }
    }
}

/// Iteratively dismantle `root` without thread-stack recursion.
pub(super) fn drop_compare_expr(root: &mut CompareExpr) {
    if matches!(
        root,
        CompareExpr::Column(_)
            | CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_)
    ) {
        return;
    }
    let mut dropper = ExprDropper {
        stack: Vec::with_capacity(8),
    };
    dropper.drain_node(root);
    while let Some(mut cur) = dropper.stack.pop() {
        dropper.drain_node(&mut cur);
    }
}

impl Clone for ComparePredicate {
    fn clone(&self) -> Self {
        let mut stack = Vec::with_capacity(8);
        let mut step = enter_compare_pred(self);
        loop {
            match step {
                PredStep::Descend { parent, child } => {
                    stack.push(parent);
                    step = enter_compare_pred(child);
                }
                PredStep::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_compare_pred(parent, built);
                }
            }
        }
    }
}

/// Worklist driver dismantling recursive [`ComparePredicate`] trees iteratively.
struct PredDropper {
    /// Pending child predicates awaiting iterative dismantling.
    stack: Vec<ComparePredicate>,
}

impl PredDropper {
    /// Move child predicates out of `pred` onto `self.stack`, neutralizing `pred` into `True`.
    fn drain_node(&mut self, pred: &mut ComparePredicate) {
        match pred {
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                self.stack
                    .push(mem::replace(&mut **lhs, ComparePredicate::True));
                self.stack
                    .push(mem::replace(&mut **rhs, ComparePredicate::True));
            }
            ComparePredicate::NotExists { predicate, .. }
            | ComparePredicate::Exists { predicate, .. }
            | ComparePredicate::Count { predicate, .. } => {
                self.stack
                    .push(mem::replace(&mut **predicate, ComparePredicate::True));
            }
            ComparePredicate::True
            | ComparePredicate::Compare(_)
            | ComparePredicate::Cyclic { .. } => {}
        }
    }
}

/// Iteratively dismantle `root` without thread-stack recursion.
pub(super) fn drop_compare_predicate(root: &mut ComparePredicate) {
    if matches!(
        root,
        ComparePredicate::True | ComparePredicate::Compare(_) | ComparePredicate::Cyclic { .. }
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
