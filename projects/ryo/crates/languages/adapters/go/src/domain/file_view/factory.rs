//! Bind the worker's view to its observer and node encoding.

use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::Position;
/// Share the worker's selected view with its walk and relation readers.
pub(crate) fn new<I, C>(
    instruments: I,
    codec: C,
    node_id: fn(&C, FileId, Position) -> NodeId,
) -> impl FileViewServicePort<I> + Clone + Send + Sync + 'static
where
    I: Instruments,
    C: Clone + Send + Sync + 'static,
{
    FileViewService::new(instruments, move |file, at| node_id(&codec, file, at))
}
