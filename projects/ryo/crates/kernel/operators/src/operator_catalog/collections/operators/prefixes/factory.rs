//! Construct the `prefixes` catalog item.
use super::super::interface::OperatorsItem;
use super::item::PrefixesItem;
use crate::operator_catalog::types::PrefixesArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &PrefixesArguments) -> impl OperatorsItem {
    PrefixesItem(arguments)
}
