//! Construct the component behind its contract.

use super::interface::FileViewServicePort;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    cells: C,
    node_id: fn(&C, ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId,
    targets: impl ryo_language::Targets + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
    C: Clone + Send + Sync + 'static,
{
    super::service::FileViewService::new(
        instruments,
        dictionaries,
        move |file, at| node_id(&cells, file, at),
        targets,
    )
}
