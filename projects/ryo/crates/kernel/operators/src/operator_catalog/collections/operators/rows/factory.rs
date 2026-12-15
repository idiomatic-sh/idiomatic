//! Construct the `rows` catalog item.
use super::super::interface::OperatorsItem;
use super::item::RowsItem;
use crate::operator_catalog::types::SharedRows;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &SharedRows) -> impl OperatorsItem {
    RowsItem(arguments)
}
