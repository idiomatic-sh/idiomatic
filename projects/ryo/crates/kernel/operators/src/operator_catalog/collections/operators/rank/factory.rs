//! Construct the `rank` catalog item.
use super::super::interface::OperatorsItem;
use super::item::RankItem;
use crate::operator_catalog::types::RankArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &RankArguments) -> impl OperatorsItem {
    RankItem(arguments)
}
