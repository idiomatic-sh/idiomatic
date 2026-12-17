//! Construct the measured file view behind its contract.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::TreeLookupServicePort as TreeLookup;

/// Bind the worker's recorder and node codec once for every relation.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    lookup: impl TreeLookup,
    codec: C,
    node_id: fn(&C, FileId, Position) -> NodeId,
) -> impl FileViewServicePort<I> + Clone + Send + Sync + 'static
where
    I: Instruments,
    C: Clone + Send + Sync + 'static,
{
    FileViewService::new(instruments, dictionaries, lookup, move |file, at| {
        node_id(&codec, file, at)
    })
}
