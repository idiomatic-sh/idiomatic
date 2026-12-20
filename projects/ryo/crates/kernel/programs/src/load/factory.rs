//! Install the caller's collaborators once, before processing any requests.
use super::{interface::LoadServicePort, service::LoadService};
use crate::load::concepts::{
    assembly::interface::AssemblyServicePort, catalog_parse::interface::CatalogParseServicePort,
};
use crate::selection::interface::SelectedServicePort;
use instrumentation::Instruments;

/// Bind the collaborators and recorder selected by the loader.
pub fn new(
    parse: impl CatalogParseServicePort,
    assembly: impl AssemblyServicePort,
    instruments: impl Instruments,
) -> impl LoadServicePort + SelectedServicePort {
    LoadService::new(parse, assembly, instruments)
}
