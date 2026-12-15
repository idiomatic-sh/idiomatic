//! Construct the `union` catalog item.
use super::super::interface::OperatorsItem;
use super::item::UnionItem;
use crate::operator_catalog::types::UnionArguments;

/// Borrow the union arguments, keeping repeated sources in their authored order.
///
/// ```
/// use ryo_operators::operands::types::StepInputs;
/// use ryo_operators::operator_catalog::collections::operators::{interface::OperatorsItem, union};
/// use ryo_operators::operator_catalog::types::{OperatorName, UnionArguments};
///
/// let args = UnionArguments { left: 2.into(), right: 0.into(), extra: vec![2.into()] };
/// let member = union::factory::new(&args);
/// assert_eq!(member.name(), OperatorName::Union);
/// assert_eq!(member.inputs(), StepInputs(vec![2.into(), 0.into(), 2.into()]));
/// ```
///
/// ```compile_fail,E0603
/// use ryo_operators::operator_catalog::collections::operators::union::item::UnionItem;
/// ```
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &UnionArguments) -> impl OperatorsItem {
    UnionItem(arguments)
}
