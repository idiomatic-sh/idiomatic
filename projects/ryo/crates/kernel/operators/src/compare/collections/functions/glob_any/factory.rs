//! Construct the glob any scalar operation.
use super::super::interface::FunctionsItem;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

/// Bind the worker's observer to this operation.
pub(crate) fn new(
    owner: impl ObservationServicePort,
    compiler: impl GlobMatchingServicePort,
) -> impl FunctionsItem {
    super::item::GlobAnyItem { owner, compiler }
}
