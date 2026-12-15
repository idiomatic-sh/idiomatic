//! Install the caller's collaborators once, before processing any requests.
use super::{interface::CatalogParseServicePort, service::CatalogParseService};
use instrumentation::Instruments;
use ryo_ryoql::parse::interface::ParseServicePort;

/// Bind the collaborators and recorder selected by the loader.
pub(crate) fn new(
    parse: impl ParseServicePort,
    instruments: impl Instruments,
) -> impl CatalogParseServicePort {
    CatalogParseService::new(parse, instruments)
}
