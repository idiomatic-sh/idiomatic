//! Construct the float text gte scalar operation.
use super::super::interface::FunctionsItem;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

/// Bind the worker's observer to this operation.
pub(crate) fn new(owner: impl ObservationServicePort) -> impl FunctionsItem {
    super::item::FloatTextGreaterOrEqualItem(owner)
}
