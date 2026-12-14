//! Bind the walk's node reader and measuring kit to import extraction.

use super::interface::FactNotesServicePort;
use crate::domain::node::interface::Node;

/// Construct the import reader for a linked walk.
pub(crate) fn new(
    nodes: impl Node + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl FactNotesServicePort {
    super::service::FactNotesService::new(nodes, instruments)
}
