//! Construct the float text gte scalar operation.
use super::super::interface::FunctionsItem;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;

/// Borrow the worker's observer for this operation.
pub(crate) fn new(owner: &impl OperationInstruments) -> impl FunctionsItem {
    super::item::FloatTextGreaterOrEqualItem(owner)
}
