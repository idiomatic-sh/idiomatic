//! Construct the file reader behind its contract.

/// Bind the worker's measuring kit and node identifier codec.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    node_id: C,
) -> impl super::interface::FileViewServicePort<Instruments = I> + Clone
where
    I: ryo_language::Instruments,
    C: Fn(ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId
        + Clone
        + Send
        + Sync
        + 'static,
{
    super::service::FileViewService::new(instruments, dictionaries, node_id)
}
