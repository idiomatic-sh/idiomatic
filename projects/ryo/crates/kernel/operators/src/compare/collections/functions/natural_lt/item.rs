//! The natural lt comparison.
use crate::compare::types::NaturalKey;
use std::cmp::Ordering;
/// Read digit runs and non-whitespace Unicode characters without allocating site-local buffers.
fn units(text: NaturalKey<'_>) -> impl Iterator<Item = NaturalKey<'_>> {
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
        Some(NaturalKey(unit))
    })
}
/// Compare the real natural-order units; a leading zero makes a numeric pair lexical.
impl Ord for NaturalKey<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        let mut left = units(*self);
        let mut right = units(*other);
        loop {
            match (left.next(), right.next()) {
                (Some(left_unit), Some(right_unit)) => {
                    let numeric = |unit: NaturalKey<'_>| {
                        matches!(unit.0.as_bytes().first(), Some(b'1'..=b'9'))
                    };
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
}
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct NaturalLessItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for NaturalLessItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::NaturalLess;
    fn apply(
        &self,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, crate::operator_catalog::errors::OperatorFault> {
        let FunctionInput::Bind(super::super::interface::PredicateInput::Single(right)) = input
        else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Natural(
                        String::from_utf8_lossy(right.into()).into_owned().into(),
                    ),
                )))
            },
        )
    }
}

impl PartialOrd for NaturalKey<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for NaturalKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for NaturalKey<'_> {}
