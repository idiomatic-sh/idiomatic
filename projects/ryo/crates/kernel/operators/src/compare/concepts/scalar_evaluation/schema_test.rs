//! Verify that nested predicates need only the columns their expressions name.
use super::schema::{EvaluationScope, OrderedComparison};
use crate::compare::concepts::scalar_evaluation::schema::OrderedScalar;
use crate::compare::schema::{CellOrder, ScalarCell};
use crate::compare::types::{Comparator, Function, Membership, Scalar};
use crate::operands::types::FileDomain;
use ryo_table::table::types::CellKind;
use std::cmp::Ordering;

#[test]
fn file_columns_are_constant_only_on_a_clean_single_file() {
    let file = Scalar::Column(0.into(), 0.into(), CellKind::File);
    let path = Scalar::Call(Function::Lower, vec![file]);
    assert_eq!(
        EvaluationScope::from((&path, FileDomain::General)),
        EvaluationScope::Row
    );
    assert_eq!(
        EvaluationScope::from((&path, FileDomain::SingleFileClean)),
        EvaluationScope::File
    );
}

#[test]
fn a_row_dependent_alternative_prevents_a_file_wide_membership_decision() {
    let literal = || Scalar::Value(CellKind::Number, 7_u64.into());
    let constant = Scalar::Member(Box::new(literal()), vec![literal()], Membership::Inside);
    let row = Scalar::Column(0.into(), 1.into(), CellKind::Number);
    let mixed = Scalar::Member(
        Box::new(literal()),
        vec![literal(), row],
        Membership::Inside,
    );
    assert_eq!(
        EvaluationScope::from((&constant, FileDomain::General)),
        EvaluationScope::File
    );
    assert_eq!(
        EvaluationScope::from((&mixed, FileDomain::SingleFileClean)),
        EvaluationScope::Row
    );
}

#[test]
fn ordered_inequality_requires_a_present_ordering() {
    let unequal = |order| OrderedScalar::from(OrderedComparison(Comparator::NotEqual, order)).0;
    assert_eq!(unequal(CellOrder::Incomparable), ScalarCell::from(false));
    assert_eq!(
        unequal(CellOrder::Ordered(Ordering::Equal)),
        ScalarCell::from(false)
    );
    assert_eq!(
        unequal(CellOrder::Ordered(Ordering::Less)),
        ScalarCell::from(true)
    );
    assert_eq!(
        unequal(CellOrder::Ordered(Ordering::Greater)),
        ScalarCell::from(true)
    );
}
