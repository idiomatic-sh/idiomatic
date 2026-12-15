//! Install the caller's collaborators once, before processing any requests.
use super::{interface::LoadServicePort, service::LoadService};
use crate::load::concepts::{
    assembly::interface::AssemblyServicePort, catalog_parse::interface::CatalogParseServicePort,
};
use instrumentation::Instruments;

/// Bind the collaborators and recorder selected by the loader.
pub(crate) fn new(
    parse: impl CatalogParseServicePort,
    assembly: impl AssemblyServicePort,
    instruments: impl Instruments,
) -> impl LoadServicePort {
    LoadService::new(parse, assembly, instruments)
}
