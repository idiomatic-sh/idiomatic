//! Construct the file reader behind its contract.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NodeId;
use ryo_language::Position;

/// Bind the worker's measuring kit and node identifier codec.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    codec: C,
    node_id: fn(&C, FileId, Position) -> NodeId,
) -> impl FileViewServicePort<Instruments = I> + Clone
where
    I: Instruments,
    C: Clone + Send + Sync + 'static,
{
    FileViewService::new(instruments, dictionaries, move |file, at| {
        node_id(&codec, file, at)
    })
}
