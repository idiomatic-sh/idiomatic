//! Bind the walk's node reader and measuring kit to import extraction.
use super::interface::FactNotesServicePort;
use super::service::FactNotesService;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Construct the import reader for a linked walk.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl FactNotesServicePort {
    FactNotesService::new(nodes, instruments)
}
