//! Construct the component behind its contract.

use super::interface::FileViewServicePort;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(
    instruments: I,
    node_id: impl Fn(ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId
    + Clone
    + Send
    + Sync
    + 'static,
    targets: impl ryo_language::Targets + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<I>
where
    I: ryo_language::Instruments,
{
    super::service::FileViewService::new(instruments, node_id, targets)
}
