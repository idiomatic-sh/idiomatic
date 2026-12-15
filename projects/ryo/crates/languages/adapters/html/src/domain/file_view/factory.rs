//! Construct the measured file view behind its contract.

use super::interface::FileViewServicePort;
use ryo_language::{FileId, NodeId, Position};

/// Bind the worker's recorder and node codec once for every relation.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    lookup: impl ryo_language::TreeLookup,
    codec: C,
    node_id: fn(&C, FileId, Position) -> NodeId,
) -> impl FileViewServicePort<I> + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
    C: Clone + Send + Sync + 'static,
{
    super::service::FileViewService::new(instruments, dictionaries, lookup, move |file, at| {
        node_id(&codec, file, at)
    })
}
