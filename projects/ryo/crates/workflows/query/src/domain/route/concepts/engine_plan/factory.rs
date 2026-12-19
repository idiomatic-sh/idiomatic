//! Construct the `engine_plan` domain service behind its contract.

use super::interface::EnginePlanServicePort;
use super::service::EnginePlanService;
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::route::interface::RouteServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::interface::DescriptionServicePort;

/// Bind relation metadata, admission, routing, and measurement recorder for engine planning.
#[must_use = "supply the constructed EnginePlanServicePort to dependent services"]
pub(crate) fn new<C, D, A, R, I>(
    catalog: C,
    description: D,
    admit: A,
    route: R,
    instruments: I,
) -> impl EnginePlanServicePort
where
    C: CatalogServicePort + Send + Sync,
    D: DescriptionServicePort + Send + Sync,
    A: AdmitServicePort,
    R: RouteServicePort,
    I: Instruments,
{
    EnginePlanService::new(catalog, description, admit, route, instruments)
}
