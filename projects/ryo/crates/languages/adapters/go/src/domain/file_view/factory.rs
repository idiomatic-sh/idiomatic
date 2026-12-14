//! Bind the worker's view to its observer and node encoding.

use super::interface::FileViewServicePort;
use ryo_language::{FileId, Instruments, NodeId, Position};

/// Share the worker's selected view with its walk and relation readers.
pub(crate) fn new<I>(
    instruments: I,
    node_id: impl Fn(FileId, Position) -> NodeId + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I> + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    super::service::FileViewService::new(instruments, node_id)
}
