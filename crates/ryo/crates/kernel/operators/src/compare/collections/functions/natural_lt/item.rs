//! The natural lt comparison.
use crate::compare::types::ScalarText;
use std::cmp::Ordering;
/// Read digit runs and non-whitespace Unicode characters without allocating site-local buffers.
fn units(text: ScalarText<'_>) -> impl Iterator<Item = ScalarText<'_>> {
    let mut rest = text.0;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        let width = if first.is_ascii_digit() {
            rest.as_bytes()
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count()
        } else {
            first.len_utf8()
        };
        let (unit, tail) = rest.split_at(width);
        rest = tail;
        Some(ScalarText(unit))
    })
}
/// Compare the real natural-order units; a leading zero makes a numeric pair lexical.
pub(crate) fn order(left: ScalarText<'_>, right: ScalarText<'_>) -> Ordering {
    let mut left = units(left);
    let mut right = units(right);
    loop {
        match (left.next(), right.next()) {
            (Some(left_unit), Some(right_unit)) => {
                let numeric =
                    |unit: ScalarText<'_>| matches!(unit.0.as_bytes().first(), Some(b'1'..=b'9'));
                let order = if numeric(left_unit) && numeric(right_unit) {
                    left_unit
                        .0
                        .len()
                        .cmp(&right_unit.0.len())
                        .then_with(|| left_unit.0.cmp(right_unit.0))
                } else {
                    left_unit.0.cmp(right_unit.0)
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};

/// The scalar implementation registered for this function.
pub(crate) struct NaturalLessItem;
impl FunctionsItem for NaturalLessItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::NaturalLess;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        Ok(BoundComparison::from(BoundPredicate::Natural(
            String::from_utf8_lossy(right.into()).into_owned().into(),
        )))
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::NATURAL_LT;
}
