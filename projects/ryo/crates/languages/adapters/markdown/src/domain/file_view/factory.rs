//! Construct the component behind its contract.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::{Dictionaries, FileId, Instruments, NodeId, Position, Targets};

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    cells: C,
    node_id: fn(&C, FileId, Position) -> NodeId,
    targets: impl Targets + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I>
where
    I: Instruments,
    C: Clone + Send + Sync + 'static,
{
    FileViewService::new(
        instruments,
        dictionaries,
        move |file, at| node_id(&cells, file, at),
        targets,
    )
}
