//! Bind the evidence required to certify a compiled witness.
use super::interface::ExactServicePort;
use super::service::ExactService;
use crate::screen::concepts::column_mapping::interface::ColumnMappingServicePort;
use crate::screen::concepts::rule_clauses::interface::RuleClausesServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;

/// Select the caller's catalogs for both column analysis and rule clauses.
pub fn new(
    catalog: impl Catalog + Send + Sync,
    operators: impl OperatorCatalog + Send + Sync,
    instruments: impl Instruments,
) -> impl ExactServicePort + ColumnMappingServicePort + RuleClausesServicePort + Send + Sync {
    ExactService::new(catalog, operators, instruments)
}
