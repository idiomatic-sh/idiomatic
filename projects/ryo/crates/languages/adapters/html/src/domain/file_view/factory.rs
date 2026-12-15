//! Construct the measured file view behind its contract.

use super::interface::FileViewServicePort;
use ryo_language::{FileId, NodeId, Position};

/// Bind the worker's recorder and node codec once for every relation.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    node_id: impl Fn(FileId, Position) -> NodeId + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<I> + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::FileViewService::new(instruments, dictionaries, node_id)
}
