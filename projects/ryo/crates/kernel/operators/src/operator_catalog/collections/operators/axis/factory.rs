//! Construct the `axis` catalog item.
use super::super::interface::OperatorsItem;
use super::item::AxisItem;
use crate::operator_catalog::types::AxisArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &AxisArguments) -> impl OperatorsItem {
    AxisItem(arguments)
}
