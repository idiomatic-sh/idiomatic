//! Construct the concat scalar operation.
use super::super::interface::FunctionsItem;
use super::item::ConcatItem;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

/// Bind the worker's observer to this operation.
pub(crate) fn new(owner: impl ObservationServicePort) -> impl FunctionsItem {
    ConcatItem(owner)
}
