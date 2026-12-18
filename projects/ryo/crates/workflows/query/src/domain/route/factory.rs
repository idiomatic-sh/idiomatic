//! Construct the `route` domain service behind its contract.

use super::interface::RouteServicePort;
use super::service::RouteService;
use instrumentation::Instruments;

/// Bind the selected measurement recorder for file routing and host-table construction.
#[must_use = "supply the constructed RouteServicePort to dependent services"]
pub fn new<I>(instruments: I) -> impl RouteServicePort + Clone
where
    I: Instruments,
{
    RouteService::new(instruments)
}
