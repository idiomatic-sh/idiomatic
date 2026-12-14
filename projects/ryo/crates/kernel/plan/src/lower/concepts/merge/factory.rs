//! Construct a merge service borrowing a planner's catalog, operators and recorder.

use super::interface::MergeServicePort;
use crate::lower::concepts::canonical::interface::{
    CanonicalServicePort, MergeKeyServicePort, ProjectionColumnsServicePort,
    ScanConditionServicePort,
};
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_relations::catalog::interface::Catalog;

/// Bind the normalization contracts selected by the planner.
pub(crate) fn new<'i>(
    catalog: &'i impl Catalog,
    operators: &'i impl OperatorCatalog,
    instruments: &'i impl Instruments,
    normalization: impl CanonicalServicePort
    + MergeKeyServicePort
    + ProjectionColumnsServicePort
    + ScanConditionServicePort
    + Clone,
) -> impl MergeServicePort {
    super::service::MergeService::new(catalog, operators, instruments, normalization)
}
